//! Siemens S7 ISO-on-TCP plugin for SWS.
//!
//! Connects to S7-300/400/1200/1500 PLCs via port 102 (ISO-on-TCP).
//! Uses the `s7` crate (pure Rust, no C deps) wrapped in `spawn_blocking`.
//!
//! Supported memory areas: DB (Data Block), M (Merker), I (inputs), Q (outputs).
//! Supported data types: BOOL, BYTE, INT (16-bit signed), WORD (16-bit unsigned),
//! DINT (32-bit signed), REAL (32-bit float).

use std::{collections::HashMap, net::IpAddr, sync::Arc, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use hmi_core::{
    S7Config, S7DataType, S7TagMapping, TagDb, TagQuality, TagValue, TagWriteBus, WriteRequest,
};
use s7::{client, tcp, transport};

/// Giri consecutivi in cui **nessun** tag ha risposto: il PLC non c'è più, si
/// riconnette (04-10-2026, come Modbus).
const GIRI_MUTI_PER_RICONNETTERE: u32 = 3;

/// Entry point. Runs the S7 polling loop for `cfg` until `cancel` fires,
/// reopening the session with a growing wait when it falls
/// (`hmi_core::riconnessione`, 04-10-2026: before, the first error ended the task
/// and the log said «stopped (save config to retry)», which was not true — the
/// supervisor's watchdog restarted it every 30 s).
pub async fn run(
    cfg: S7Config,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    cancel: CancellationToken,
    stato: Arc<hmi_core::stato_sorgenti::StatoSorgenti>,
) {
    // Register writable tags on the write bus.
    let (write_tx, write_rx) = mpsc::channel::<WriteRequest>(32);
    for tm in cfg.tags.iter().filter(|t| t.writable) {
        bus.register(tm.tag.clone(), write_tx.clone()).await;
    }
    drop(write_tx);
    let write_rx = tokio::sync::Mutex::new(write_rx);

    hmi_core::riconnessione::con_attesa_e_stato(
        &cfg.id,
        &stato,
        cancel.clone(),
        || async {
            session(
                &cfg,
                &db,
                &mut *write_rx.lock().await,
                cancel.clone(),
                &stato,
            )
            .await
        },
        || async {
            for tm in &cfg.tags {
                db.marca_qualita(&tm.tag, TagQuality::Bad).await;
            }
        },
    )
    .await;
}

/// Quanto si aspetta una risposta del PLC prima di dare la sessione per caduta.
const TIMEOUT_S7: std::time::Duration = std::time::Duration::from_secs(5);

async fn session(
    cfg: &S7Config,
    db: &TagDb,
    write_rx: &mut mpsc::Receiver<WriteRequest>,
    cancel: CancellationToken,
    stato: &hmi_core::stato_sorgenti::StatoSorgenti,
) -> anyhow::Result<()> {
    let ip: IpAddr = cfg
        .ip
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid IP '{}': {e}", cfg.ip))?;
    let rack = cfg.rack;
    let slot = cfg.slot;
    let port = cfg.port.unwrap_or(102);

    // Connect (blocking — use spawn_blocking).
    let client = tokio::task::spawn_blocking(move || {
        // `with_port` è la patch del crate vendorizzato (patches/s7/): `new` fissa la 102.
        let mut opts = tcp::Options::new(ip, rack, slot, transport::Connection::PG).with_port(port);
        // `new` lascia i timeout a zero, e `TcpStream::set_read_timeout(Some(0))` è un
        // errore (`InvalidInput`): con quei valori la sorgente non si è mai collegata a
        // nessun PLC. Trovato il 20-10-2026 col laboratorio OpenPLC.
        opts.read_timeout = TIMEOUT_S7;
        opts.write_timeout = TIMEOUT_S7;
        let transport = tcp::Transport::connect(opts)
            .map_err(|e| anyhow::anyhow!("S7 connect to {ip}:{port}: {e}"))?;
        client::Client::new(transport).map_err(|e| anyhow::anyhow!("S7 negotiate with {ip}: {e}"))
    })
    .await
    .map_err(|e| anyhow::anyhow!("spawn_blocking panic: {e}"))??;

    info!(source = %cfg.id, ip = %cfg.ip, port, "S7 connected");
    stato.bus(&cfg.id, hmi_core::stato_sorgenti::Collegamento::Ok, None);

    // The Client is not Send, so wrap it in a channel-based bridge.
    // Requests go in, responses come out.
    let (req_tx, req_rx) = std::sync::mpsc::channel::<S7Request>();
    let (resp_tx, resp_rx) = std::sync::mpsc::channel::<S7Response>();

    // Spin the blocking worker thread.
    std::thread::spawn(move || {
        s7_worker(client, req_rx, resp_tx);
    });

    let tags = cfg.tags.clone();
    let poll_dur = Duration::from_millis(cfg.poll_interval_ms);
    let mut ticker = tokio::time::interval(poll_dur);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Build writable-tag lookup.
    let write_map: HashMap<String, usize> = tags
        .iter()
        .enumerate()
        .filter(|(_, t)| t.writable)
        .map(|(i, t)| (t.tag.clone(), i))
        .collect();

    let mut in_errore: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut giri_muti = 0u32;
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = req_tx.send(S7Request::Stop);
                return Ok(());
            }

            _ = ticker.tick() => {
                let _giro = hmi_core::prestazioni::Misura::nuova(format!("sorgente.s7.{}", cfg.id));
                // Poll all tags. Un tag che il PLC rifiuta (indirizzo sbagliato,
                // DB inesistente) diventa Bad e gli altri continuano; il worker
                // caduto o nessuna risposta per alcuni giri chiudono la sessione.
                let mut risposte = 0usize;
                for tm in &tags {
                    match read_tag(&req_tx, &resp_rx, tm) {
                        Ok(bytes) => {
                            risposte += 1;
                            if in_errore.remove(&tm.tag) {
                                info!(source = %cfg.id, tag = %tm.tag, "S7: il tag risponde di nuovo");
                            }
                            let val = bytes_to_tagvalue(&bytes, tm);
                            db.ingest(tm.tag.clone(), val, TagQuality::Good).await;
                        }
                        Err(ErroreLettura::Worker) => return Err(anyhow::anyhow!("worker S7 caduto")),
                        Err(ErroreLettura::Plc(e)) => {
                            if in_errore.insert(tm.tag.clone()) {
                                warn!(source = %cfg.id, tag = %tm.tag, "S7: lettura rifiutata: {e} — tag Bad, gli altri continuano");
                            }
                            db.marca_qualita(&tm.tag, TagQuality::Bad).await;
                        }
                    }
                }
                if !tags.is_empty() && risposte == 0 {
                    giri_muti += 1;
                    if giri_muti >= GIRI_MUTI_PER_RICONNETTERE {
                        return Err(anyhow::anyhow!("nessuna risposta per {GIRI_MUTI_PER_RICONNETTERE} giri"));
                    }
                } else {
                    giri_muti = 0;
                }
            }

            Some((tag, percorso, value)) = write_rx.recv() => {
                // Fase 1d: una scrittura su una FOGLIA di una radice che
                // questo plugin possiede. Nessun protocollo sa ancora
                // scrivere dentro un blocco (arriva con le Fasi 3-4): meglio
                // dirlo che scrivere la cosa sbagliata.
                if let Some(p) = &percorso {
                    warn!(tag = %tag, percorso = %p, "scrittura su una foglia: non ancora supportata da questa sorgente");
                    continue;
                }
                if let Some(&idx) = write_map.get(&tag) {
                    let tm = &tags[idx];
                    let bytes = tagvalue_to_bytes(&value, tm);
                    if let Err(e) = write_tag(&req_tx, &resp_rx, tm, bytes) {
                        warn!(source = %tm.tag, "S7 write failed: {e}");
                    } else {
                        // Echo back.
                        db.ingest(tag, value, TagQuality::Good).await;
                    }
                }
            }
        }
    }
}

// ── Blocking worker bridge ────────────────────────────────────────────────────

enum S7Request {
    Read {
        area: String,
        db_num: i32,
        byte_offset: i32,
        len: i32,
    },
    Write {
        area: String,
        db_num: i32,
        byte_offset: i32,
        data: Vec<u8>,
    },
    Stop,
}

enum S7Response {
    Data(Vec<u8>),
    Ok,
    Err(String),
}

fn s7_worker<T: s7::transport::Transport>(
    mut cl: client::Client<T>,
    rx: std::sync::mpsc::Receiver<S7Request>,
    tx: std::sync::mpsc::Sender<S7Response>,
) {
    for req in rx {
        match req {
            S7Request::Stop => break,
            S7Request::Read {
                area,
                db_num,
                byte_offset,
                len,
            } => {
                let mut buf = vec![0u8; len as usize];
                let result = match area.as_str() {
                    "db" => cl.ag_read(db_num, byte_offset, len, &mut buf),
                    "m" => cl.mb_read(byte_offset, len, &mut buf),
                    "i" => cl.eb_read(byte_offset, len, &mut buf),
                    "q" => cl.ab_read(byte_offset, len, &mut buf),
                    other => {
                        let _ = tx.send(S7Response::Err(format!("unknown area '{other}'")));
                        continue;
                    }
                };
                match result {
                    Ok(()) => {
                        let _ = tx.send(S7Response::Data(buf));
                    }
                    Err(e) => {
                        let _ = tx.send(S7Response::Err(format!("{e:?}")));
                    }
                }
            }
            S7Request::Write {
                area,
                db_num,
                byte_offset,
                mut data,
            } => {
                let len = data.len() as i32;
                let result = match area.as_str() {
                    "db" => cl.ag_write(db_num, byte_offset, len, &mut data),
                    "m" => cl.mb_write(byte_offset, len, &mut data),
                    "q" => cl.ab_write(byte_offset, len, &mut data),
                    other => {
                        let _ = tx.send(S7Response::Err(format!("unknown area '{other}'")));
                        continue;
                    }
                };
                match result {
                    Ok(()) => {
                        let _ = tx.send(S7Response::Ok);
                    }
                    Err(e) => {
                        let _ = tx.send(S7Response::Err(format!("{e:?}")));
                    }
                }
            }
        }
    }
}

// ── Read / write helpers ──────────────────────────────────────────────────────

fn tag_byte_len(tm: &S7TagMapping) -> i32 {
    match tm.data_type {
        S7DataType::Bool | S7DataType::Byte => 1,
        S7DataType::Int | S7DataType::Word => 2,
        S7DataType::Dint | S7DataType::Real => 4,
    }
}

/// Perché una lettura non è andata: il worker non c'è più (la sessione va
/// riaperta) o il PLC ha rifiutato quel tag (solo lui diventa Bad).
#[derive(Debug, PartialEq)]
enum ErroreLettura {
    Worker,
    Plc(String),
}

fn read_tag(
    tx: &std::sync::mpsc::Sender<S7Request>,
    rx: &std::sync::mpsc::Receiver<S7Response>,
    tm: &S7TagMapping,
) -> Result<Vec<u8>, ErroreLettura> {
    tx.send(S7Request::Read {
        area: tm.area.clone(),
        db_num: tm.db_num,
        byte_offset: tm.byte_offset,
        len: tag_byte_len(tm),
    })
    .map_err(|_| ErroreLettura::Worker)?;
    match rx.recv().map_err(|_| ErroreLettura::Worker)? {
        S7Response::Data(b) => Ok(b),
        S7Response::Err(e) => Err(ErroreLettura::Plc(e)),
        S7Response::Ok => Err(ErroreLettura::Plc("risposta inattesa a una lettura".into())),
    }
}

fn write_tag(
    tx: &std::sync::mpsc::Sender<S7Request>,
    rx: &std::sync::mpsc::Receiver<S7Response>,
    tm: &S7TagMapping,
    data: Vec<u8>,
) -> anyhow::Result<()> {
    tx.send(S7Request::Write {
        area: tm.area.clone(),
        db_num: tm.db_num,
        byte_offset: tm.byte_offset,
        data,
    })
    .map_err(|_| anyhow::anyhow!("worker thread gone"))?;

    match rx
        .recv()
        .map_err(|_| anyhow::anyhow!("worker thread gone"))?
    {
        S7Response::Ok => Ok(()),
        S7Response::Err(e) => Err(anyhow::anyhow!("{e}")),
        S7Response::Data(_) => Err(anyhow::anyhow!("unexpected data on write")),
    }
}

// ── Byte ↔ TagValue conversion ────────────────────────────────────────────────

fn bytes_to_tagvalue(buf: &[u8], tm: &S7TagMapping) -> TagValue {
    use byteorder::{BigEndian, ByteOrder};
    match tm.data_type {
        S7DataType::Bool => {
            let bit = (buf.first().copied().unwrap_or(0) >> tm.bit_offset) & 1;
            TagValue::Bool(bit != 0)
        }
        S7DataType::Byte => TagValue::Int(buf.first().copied().unwrap_or(0) as i64),
        S7DataType::Int if buf.len() >= 2 => TagValue::Int(BigEndian::read_i16(buf) as i64),
        S7DataType::Word if buf.len() >= 2 => TagValue::Int(BigEndian::read_u16(buf) as i64),
        S7DataType::Dint if buf.len() >= 4 => TagValue::Int(BigEndian::read_i32(buf) as i64),
        S7DataType::Real if buf.len() >= 4 => TagValue::Float(BigEndian::read_f32(buf) as f64),
        _ => TagValue::Float(0.0),
    }
}

fn tagvalue_to_bytes(val: &TagValue, tm: &S7TagMapping) -> Vec<u8> {
    use byteorder::{BigEndian, ByteOrder};
    let len = tag_byte_len(tm) as usize;
    let mut buf = vec![0u8; len];
    match tm.data_type {
        S7DataType::Bool => {
            let b: bool = match val {
                TagValue::Bool(b) => *b,
                TagValue::Int(i) => *i != 0,
                TagValue::Float(f) => *f != 0.0,
                TagValue::Str(s) => !s.is_empty() && s != "0",
                // Fase 1b: un composito non è un bit. Le radici a blocco
                // arrivano con le fasi dei protocolli.
                TagValue::Array(_) | TagValue::Struct(_) => false,
            };
            // Set or clear the single bit — read-modify-write is the safe way,
            // but for PoC we write the full byte (existing bits cleared).
            buf[0] = if b { 1u8 << tm.bit_offset } else { 0 };
        }
        S7DataType::Byte => {
            let v: u8 = match val {
                TagValue::Int(i) => *i as u8,
                TagValue::Float(f) => *f as u8,
                _ => 0,
            };
            buf[0] = v;
        }
        S7DataType::Int | S7DataType::Word => {
            let v: u16 = match val {
                TagValue::Int(i) => *i as u16,
                TagValue::Float(f) => *f as u16,
                TagValue::Bool(b) => {
                    if *b {
                        1
                    } else {
                        0
                    }
                }
                _ => 0,
            };
            BigEndian::write_u16(&mut buf, v);
        }
        S7DataType::Dint => {
            let v: i32 = match val {
                TagValue::Int(i) => *i as i32,
                TagValue::Float(f) => *f as i32,
                TagValue::Bool(b) => {
                    if *b {
                        1
                    } else {
                        0
                    }
                }
                _ => 0,
            };
            BigEndian::write_i32(&mut buf, v);
        }
        S7DataType::Real => {
            let v: f32 = match val {
                TagValue::Float(f) => *f as f32,
                TagValue::Int(i) => *i as f32,
                TagValue::Bool(b) => {
                    if *b {
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            BigEndian::write_f32(&mut buf, v);
        }
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mappatura() -> S7TagMapping {
        serde_yaml::from_str("tag: t\narea: db\ndb_num: 1\nbyte_offset: 0\ndata_type: int\n")
            .unwrap()
    }

    /// Il PLC che rifiuta un tag non è la connessione persa (04-10-2026): solo
    /// quel tag diventa Bad, e la sessione continua.
    #[test]
    fn un_rifiuto_del_plc_e_un_worker_caduto_sono_due_cose() {
        let (req_tx, req_rx) = std::sync::mpsc::channel::<S7Request>();
        let (resp_tx, resp_rx) = std::sync::mpsc::channel::<S7Response>();
        let h = std::thread::spawn(move || {
            if let Ok(S7Request::Read { .. }) = req_rx.recv() {
                let _ = resp_tx.send(S7Response::Err("address out of range".into()));
            }
            // poi il worker se ne va
        });
        let tm = mappatura();
        assert_eq!(
            read_tag(&req_tx, &resp_rx, &tm),
            Err(ErroreLettura::Plc("address out of range".into()))
        );
        h.join().unwrap();
        assert_eq!(read_tag(&req_tx, &resp_rx, &tm), Err(ErroreLettura::Worker));
    }
}
