//! The test read of a Modbus device (05-12-2026, plan
//! `docs/plans/2026-12-05-valori-live-dei-dispositivi.md`, phase 1).
//!
//! The IDE shows the value of each mapping row of a device **before** its tags
//! exist: the maintainer wants to see which register is which, and keep only
//! the right ones. The runtime reads the rows once and gives the values back;
//! no tag is written.
//!
//! Two ways to the device:
//! - **the bus is running** (the same serial port, or the same host and port):
//!   the request goes into its session ([`sessione`](crate::sessione)), between
//!   two rounds. A serial port, and a Solarman stick that takes one client
//!   only, are never opened twice;
//! - **the bus is not running** (a new bus, not yet sent to the panel): a
//!   temporary connection with the configuration the IDE sends, closed after
//!   the read.
//!
//! «Applica ora» (17-12-2026) takes the same two ways: the setup of one
//! device, written now, with the outcome of each parameter ([`ApplySetup`]).
//! The commissioning of a module ([`crate::messa_in_servizio`]) too, with a
//! check of the serial first.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex as StdMutex};
use std::time::Duration;

use hmi_core::{
    AreaModbus, ModbusRtuConfig, ModbusTcpConfig, OrdineModbus, ParametroSetup, TagValue,
    TestiRegistro, TipoScalare,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_modbus::prelude::*;
use tokio_serial::SerialPortBuilderExt;

use crate::codec::Slot;
use crate::messa_in_servizio::{EsitoPasso, Ricetta};
use crate::{decode_slot, e_trasporto, testo_di, trasporti, Dispositivo, EsitoSetup, Letti};

/// The most rows in one request: a device of the catalogue has about 150.
pub const MAX_ROWS: usize = 500;
/// The longest read of a block, in registers (the protocol allows 125).
const MAX_BLOCK_REGISTERS: u16 = 120;
/// The longest read of a block, in bits (the protocol allows 2000).
const MAX_BLOCK_BITS: u16 = 1000;
/// Two rows farther apart than this are two reads.
const MAX_GAP: u16 = 8;

/// One row to read: the fields of a mapping row that say where and how. The
/// IDE sends the wire format already resolved, also for a row «from type».
#[derive(Debug, Clone, Deserialize)]
pub struct TestRow {
    #[serde(default)]
    pub area: AreaModbus,
    pub address: u16,
    /// The type on the wire (`u16`, `f32`…). Absent = one register, u16.
    #[serde(default)]
    pub formato: Option<String>,
    #[serde(default)]
    pub bit: Option<u8>,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub testi: Option<TestiRegistro>,
}

fn one() -> f64 {
    1.0
}

fn timeout_default() -> u64 {
    1000
}

/// The test read of one device of a bus.
#[derive(Debug, Clone, Deserialize)]
pub struct TestRead {
    pub unit_id: u8,
    #[serde(default)]
    pub ordine: OrdineModbus,
    #[serde(default = "timeout_default")]
    pub timeout_ms: u64,
    pub rows: Vec<TestRow>,
}

/// The result of one row: a value, or the reason there is none.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RowResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<TagValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RowResult {
    fn ok(v: TagValue) -> Self {
        Self {
            value: Some(v),
            error: None,
        }
    }
    fn err(e: impl Into<String>) -> Self {
        Self {
            value: None,
            error: Some(e.into()),
        }
    }
}

/// How one row sits on the wire: the slot to decode and the wire format.
fn row_slot(r: &TestRow) -> (Slot, Option<TipoScalare>) {
    if r.area.a_bit() {
        return (
            Slot {
                percorso: String::new(),
                tipo: Some(TipoScalare::Bool),
                offset: 0,
                n: 1,
            },
            None,
        );
    }
    let formato = if r.bit.is_some() {
        None
    } else {
        r.formato.as_deref().and_then(TipoScalare::parse)
    };
    let n = formato.as_ref().map(|f| f.registri()).unwrap_or(1);
    (
        Slot {
            percorso: String::new(),
            tipo: Some(TipoScalare::U16),
            offset: 0,
            n,
        },
        formato,
    )
}

/// The value of a row from what the device answered for it.
fn decode_row(r: &TestRow, letti: &Letti, ordine: OrdineModbus) -> RowResult {
    let (slot, formato) = row_slot(r);
    match decode_slot(letti, &slot, r.bit, formato.as_ref(), ordine, r.scale) {
        Ok(v) => RowResult::ok(match &r.testi {
            Some(t) => testo_di(t, &v),
            None => v,
        }),
        Err(e) => RowResult::err(e),
    }
}

/// A read that serves several rows: the area, the first address, the count,
/// and the indexes of the rows.
#[derive(Debug, PartialEq)]
struct Block {
    area: AreaModbus,
    from: u16,
    n: u16,
    rows: Vec<usize>,
}

/// The rows in reads: the rows of an area, by address, close together and
/// within the protocol limits, become one read.
fn blocks(rows: &[TestRow]) -> Vec<Block> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| (rows[i].area as u8, rows[i].address));
    let mut out: Vec<Block> = Vec::new();
    for i in order {
        let r = &rows[i];
        let n = row_slot(r).0.n;
        let end = r.address as u32 + n as u32; // one past the last
        let max = if r.area.a_bit() {
            MAX_BLOCK_BITS
        } else {
            MAX_BLOCK_REGISTERS
        } as u32;
        if let Some(b) = out.last_mut() {
            let b_end = b.from as u32 + b.n as u32;
            if b.area == r.area
                && (r.address as u32) <= b_end + MAX_GAP as u32
                && end.max(b_end) - b.from as u32 <= max
            {
                b.n = (end.max(b_end) - b.from as u32) as u16;
                b.rows.push(i);
                continue;
            }
        }
        out.push(Block {
            area: r.area,
            from: r.address,
            n: n.max(1),
            rows: vec![i],
        });
    }
    out
}

/// Reads the rows of `req` on `dev`. `Err` only for a transport fault: the
/// connection is gone, and a running session must reconnect.
pub async fn read_rows<D: Dispositivo>(
    dev: &mut D,
    req: &TestRead,
) -> anyhow::Result<Vec<RowResult>> {
    let timeout = Duration::from_millis(req.timeout_ms.max(50));
    let mut out = vec![RowResult::err("non letta"); req.rows.len()];
    dev.imposta_unita(req.unit_id);
    for b in blocks(&req.rows) {
        match tokio::time::timeout(timeout, dev.leggi(b.area, b.from, b.n)).await {
            Ok(Ok(letti)) => {
                for &i in &b.rows {
                    let r = &req.rows[i];
                    let n = row_slot(r).0.n;
                    out[i] = match crate::ritaglia(&letti, b.from, r.address, n) {
                        Some(l) => decode_row(r, &l, req.ordine),
                        None => RowResult::err("risposta più corta del blocco"),
                    };
                }
            }
            Ok(Err(e)) if e_trasporto(&e) => {
                return Err(anyhow::anyhow!("lettura @{}: {e}", b.from))
            }
            // An exception for the block: one address inside may not exist.
            // Each row on its own says which.
            Ok(Err(_)) if b.rows.len() > 1 => {
                for &i in &b.rows {
                    let r = &req.rows[i];
                    let n = row_slot(r).0.n;
                    out[i] = match tokio::time::timeout(timeout, dev.leggi(r.area, r.address, n))
                        .await
                    {
                        Ok(Ok(l)) => decode_row(r, &l, req.ordine),
                        Ok(Err(e)) if e_trasporto(&e) => {
                            return Err(anyhow::anyhow!("lettura @{}: {e}", r.address))
                        }
                        Ok(Err(e)) => RowResult::err(e.to_string()),
                        Err(_) => RowResult::err(format!(
                            "nessuna risposta in {} ms",
                            timeout.as_millis()
                        )),
                    };
                }
            }
            Ok(Err(e)) => {
                for &i in &b.rows {
                    out[i] = RowResult::err(e.to_string());
                }
            }
            Err(_) => {
                for &i in &b.rows {
                    out[i] =
                        RowResult::err(format!("nessuna risposta in {} ms", timeout.as_millis()));
                }
            }
        }
    }
    Ok(out)
}

// ── «Applica ora» (17-12-2026) ──────────────────────────────────────────────

/// «Applica ora» (17-12-2026, plan
/// `docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md`, phase
/// 2): the setup of one device, written now and not at the next session. The
/// IDE sends the setup of the draft, compiled from the catalogue as for the
/// project. The runtime reads each parameter and writes only the different
/// ones, as [`applica_setup`](crate::applica_setup) does at each session.
#[derive(Debug, Clone, Deserialize)]
pub struct ApplySetup {
    pub unit_id: u8,
    #[serde(default = "timeout_default")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub setup: Vec<ParametroSetup>,
}

/// The longest wait for one answer in «Applica ora»: the job holds the bus
/// of a running session, and a silent module must not hold it for long.
const MAX_SETUP_TIMEOUT_MS: u64 = 10_000;

/// How long «Applica ora» may take: a read and a write per parameter, plus a
/// round of the bus in progress.
fn wait_for_setup(req: &ApplySetup) -> Duration {
    let requests = 2 * req.setup.len() as u64 + 2;
    Duration::from_millis(
        req.timeout_ms
            .clamp(50, MAX_SETUP_TIMEOUT_MS)
            .saturating_mul(requests)
            .clamp(3_000, 60_000),
    )
}

// ── The running sessions ────────────────────────────────────────────────────

/// Where the answer of a job goes.
pub type Reply<T> = oneshot::Sender<anyhow::Result<T>>;

/// A request of the IDE for a running session, with the place for the answer.
/// The session serves it between two rounds, on the connection it has.
pub enum Job {
    /// The test read of the rows of a device.
    Read {
        req: TestRead,
        reply: Reply<Vec<RowResult>>,
    },
    /// «Applica ora»: the setup of one device, with the outcome of each
    /// parameter.
    Setup {
        unit_id: u8,
        timeout: Duration,
        parametri: Vec<ParametroSetup>,
        reply: Reply<Vec<EsitoSetup>>,
    },
    /// The commissioning of a module (17-12-2026, phase 4): the identity
    /// read, then the FC06 writes of the recipe, one at a time, with the
    /// outcome of each step.
    Ops {
        ricetta: Ricetta,
        timeout: Duration,
        reply: Reply<Vec<EsitoPasso>>,
    },
    /// The port lent to the commissioning of a module at another serial
    /// (17-12-2026, phase 5): the session closes the port and the bus waits
    /// for it back ([`crate::prestito`]). Only a serial bus lends.
    Lend(crate::prestito::Lend),
}

impl Job {
    /// Does the job on `dev` and sends the answer. `Some(reason)` = a
    /// transport fault: the connection is gone, and a running session must
    /// reconnect.
    pub async fn serve<D: Dispositivo>(self, dev: &mut D, source: &str) -> Option<String> {
        if self.given_up() {
            // The request stopped waiting (its time ran out, or the IDE went
            // away) before its turn: nobody would see the outcome, and a
            // setup written late is a write the user was told did not happen.
            tracing::info!(source = %source, job = self.what(),
                "Modbus: IDE request given up before its turn, not done");
            return None;
        }
        match self {
            Job::Read { req, reply } => {
                answer(reply, "lettura di prova", read_rows(dev, &req).await)
            }
            Job::Setup {
                unit_id,
                timeout,
                parametri,
                reply,
            } => answer(
                reply,
                "setup del modulo",
                crate::setup_con_esiti(dev, unit_id, timeout, &parametri, source).await,
            ),
            Job::Ops {
                ricetta,
                timeout,
                reply,
            } => {
                // The steps done before a transport fault go back too: the
                // IDE must know which writes reached the module.
                let (steps, fault) =
                    crate::messa_in_servizio::esegui_finche(dev, &ricetta, timeout, source, || {
                        reply.is_closed()
                    })
                    .await;
                let _ = reply.send(Ok(steps));
                fault.map(|e| format!("messa in servizio: {e}"))
            }
            // Only a running serial session lends its port (it takes the job
            // before this point). Dropped here, the borrower hears «not lent».
            Job::Lend(_) => None,
        }
    }

    /// Nobody waits for the answer any more.
    fn given_up(&self) -> bool {
        match self {
            Job::Read { reply, .. } => reply.is_closed(),
            Job::Setup { reply, .. } => reply.is_closed(),
            Job::Ops { reply, .. } => reply.is_closed(),
            Job::Lend(lend) => lend.given_up(),
        }
    }

    fn what(&self) -> &'static str {
        match self {
            Job::Read { .. } => "test read",
            Job::Setup { .. } => "module setup",
            Job::Ops { .. } => "module commissioning",
            Job::Lend(_) => "port lending",
        }
    }

    /// Answers with `e`: the job could not reach the device.
    pub(crate) fn fail(self, e: anyhow::Error) {
        match self {
            Job::Read { reply, .. } => {
                let _ = reply.send(Err(e));
            }
            Job::Setup { reply, .. } => {
                let _ = reply.send(Err(e));
            }
            Job::Ops { reply, .. } => {
                let _ = reply.send(Err(e));
            }
            // Dropped: the borrower hears «not lent».
            Job::Lend(_) => {}
        }
    }
}

/// Sends `r` and gives back the transport fault, with what was running.
fn answer<T>(reply: Reply<T>, what: &str, r: anyhow::Result<T>) -> Option<String> {
    let fault = r.as_ref().err().map(|e| format!("{what}: {e}"));
    let _ = reply.send(r);
    fault
}

struct Running {
    generation: u64,
    endpoint: String,
    tx: mpsc::Sender<Job>,
    /// A serial bus: its line settings and its devices, for the
    /// commissioning (17-12-2026). `None` for TCP.
    line: Option<LineaRtu>,
}

/// What a running serial bus talks at, and who is on it: the commissioning
/// (17-12-2026) runs inside the session only at the same serial, and refuses
/// an address another device of the bus has.
#[derive(Debug, Clone, PartialEq)]
pub struct LineaRtu {
    pub seriale: crate::messa_in_servizio::Seriale,
    /// `(unit_id, nome)` of each configured device.
    pub devices: Vec<(u8, String)>,
}

impl LineaRtu {
    pub fn of(cfg: &ModbusRtuConfig) -> Self {
        Self {
            seriale: crate::messa_in_servizio::Seriale::of(cfg),
            devices: cfg
                .dispositivi()
                .iter()
                .map(|d| (d.unit_id, d.nome.clone()))
                .collect(),
        }
    }
}

static RUNNING: LazyLock<StdMutex<HashMap<String, Running>>> = LazyLock::new(Default::default);
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The key of the line a bus talks on: two sources on the same key are the
/// same wire.
pub fn endpoint_rtu(cfg: &ModbusRtuConfig) -> String {
    format!("rtu:{}", cfg.device)
}

pub fn endpoint_tcp(cfg: &ModbusTcpConfig) -> String {
    format!("tcp:{}:{}:{:?}", cfg.host, cfg.port, cfg.trasporto)
}

/// The jobs of a running bus: what `run` and `run_rtu` hold while the bus
/// runs. Dropped, the bus is no longer in the registry.
pub struct Registration {
    source: String,
    generation: u64,
    pub rx: Mutex<mpsc::Receiver<Job>>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut m) = RUNNING.lock() {
            // A restarted bus may have registered again meanwhile: only ours goes.
            if m.get(&self.source)
                .is_some_and(|r| r.generation == self.generation)
            {
                m.remove(&self.source);
            }
        }
    }
}

/// Registers a running bus.
pub fn register(source: &str, endpoint: String) -> Registration {
    register_line(source, endpoint, None)
}

/// Registers a running serial bus, with its line settings and devices.
pub fn register_rtu(cfg: &ModbusRtuConfig) -> Registration {
    register_line(&cfg.id, endpoint_rtu(cfg), Some(LineaRtu::of(cfg)))
}

fn register_line(source: &str, endpoint: String, line: Option<LineaRtu>) -> Registration {
    let (tx, rx) = mpsc::channel::<Job>(4);
    let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut m) = RUNNING.lock() {
        m.insert(
            source.to_string(),
            Running {
                generation,
                endpoint,
                tx,
                line,
            },
        );
    }
    Registration {
        source: source.to_string(),
        generation,
        rx: Mutex::new(rx),
    }
}

/// The sender of the running bus with id `source`, or of the one that talks on
/// `endpoint`.
fn running(source: &str, endpoint: &str) -> Option<mpsc::Sender<Job>> {
    running_line(source, endpoint).map(|(tx, _)| tx)
}

/// [`running`], with the line of a serial bus.
pub(crate) fn running_line(
    source: &str,
    endpoint: &str,
) -> Option<(mpsc::Sender<Job>, Option<LineaRtu>)> {
    let m = RUNNING.lock().ok()?;
    m.get(source)
        .filter(|r| r.endpoint == endpoint)
        .or_else(|| m.values().find(|r| r.endpoint == endpoint))
        .map(|r| (r.tx.clone(), r.line.clone()))
}

/// Runs `job` on its line: through the running bus on `endpoint` (the wait
/// includes the round in progress), or else with `temporary`, a connection of
/// its own that has `wait + connect` to finish.
async fn on_line<T, Fut>(
    source: &str,
    endpoint: &str,
    wait: Duration,
    connect: Duration,
    (job, answer): (Job, oneshot::Receiver<anyhow::Result<T>>),
    temporary: impl FnOnce(Job) -> Fut,
) -> anyhow::Result<T>
where
    Fut: std::future::Future<Output = ()>,
{
    // A bus that lent its port to a commissioning (phase 5): the port is
    // with the commissioning, nothing opens it.
    if let Some(source) = crate::prestito::lent_on(endpoint) {
        return Err(anyhow::Error::new(crate::prestito::BusLent { source }));
    }
    if let Some(tx) = running(source, endpoint) {
        return through(&tx, wait, (job, answer)).await;
    }
    on_its_own(wait + connect, (job, answer), temporary).await
}

/// Runs `job` through the running bus `tx`. The wait covers the queue too:
/// with the queue full (the live values of other cards), `send` waits for a
/// free place.
pub(crate) async fn through<T>(
    tx: &mpsc::Sender<Job>,
    wait: Duration,
    (job, answer): (Job, oneshot::Receiver<anyhow::Result<T>>),
) -> anyhow::Result<T> {
    let through = async {
        tx.send(job)
            .await
            .map_err(|_| anyhow::anyhow!("il bus si è appena fermato"))?;
        answer
            .await
            .map_err(|_| anyhow::anyhow!("il bus si è fermato durante la richiesta"))?
    };
    match tokio::time::timeout(wait, through).await {
        Ok(r) => r,
        Err(_) => Err(anyhow::anyhow!(
            "il bus non ha risposto in {} s",
            wait.as_secs()
        )),
    }
}

/// Runs `job` with `temporary`, a connection of its own that has `budget` to
/// finish.
pub(crate) async fn on_its_own<T, Fut>(
    budget: Duration,
    (job, answer): (Job, oneshot::Receiver<anyhow::Result<T>>),
    temporary: impl FnOnce(Job) -> Fut,
) -> anyhow::Result<T>
where
    Fut: std::future::Future<Output = ()>,
{
    if tokio::time::timeout(budget, temporary(job)).await.is_err() {
        anyhow::bail!("richiesta oltre {} s", budget.as_secs());
    }
    answer
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("la connessione si è chiusa senza risposta")))
}

/// How long a test read may take: the reads of the rows, plus a round of the
/// bus in progress.
fn wait_for(req: &TestRead) -> Duration {
    let reads = blocks(&req.rows).len().max(1) as u64;
    Duration::from_millis((req.timeout_ms.max(50) * (reads + 2)).clamp(3_000, 60_000))
}

// ── One writer per line ─────────────────────────────────────────────────────

static RESERVED: LazyLock<StdMutex<HashSet<String>>> = LazyLock::new(Default::default);

/// A line taken by a write of the IDE («Applica ora», and later the
/// commissioning). Dropped, the line is free again.
#[derive(Debug)]
pub struct Reservation(String);

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Ok(mut s) = RESERVED.lock() {
            s.remove(&self.0);
        }
    }
}

/// Takes `endpoint` for one write. `None` = another write of the IDE runs on
/// that line: two users must not write the same modules at once.
pub fn reserve(endpoint: &str) -> Option<Reservation> {
    let mut s = RESERVED.lock().ok()?;
    s.insert(endpoint.to_string())
        .then(|| Reservation(endpoint.to_string()))
}

// ── The two kinds of bus ────────────────────────────────────────────────────

/// The serial port is held by someone else: another program, or a bus of
/// this runtime that started meanwhile (EBUSY, or the exclusive lock).
#[derive(Debug, Clone, PartialEq)]
pub struct PortBusy {
    pub device: String,
}

impl std::fmt::Display for PortBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "la porta {} è occupata: la usa un altro programma, o un'altra richiesta in corso. Riprova fra qualche secondo",
            self.device
        )
    }
}

impl std::error::Error for PortBusy {}

/// The error of an open that failed: [`PortBusy`] when the port is held
/// (serialport maps EBUSY and the exclusive lock to `NoDevice`).
pub(crate) fn open_error(device: &str, e: tokio_serial::Error) -> anyhow::Error {
    if e.kind == tokio_serial::ErrorKind::NoDevice {
        anyhow::Error::new(PortBusy {
            device: device.to_string(),
        })
    } else {
        anyhow::anyhow!("apertura di {device}: {e}")
    }
}

/// Opens a temporary serial connection with the line settings of `cfg`. The
/// buffers are cleared: bytes left on the line before the new settings must
/// not become the answer to the first request.
async fn open_rtu(cfg: &ModbusRtuConfig, unit_id: u8) -> anyhow::Result<client::Context> {
    use tokio_serial::SerialPort;
    let (parity, data_bits, stop_bits) = crate::serial_settings(cfg);
    let stream = tokio_serial::new(&cfg.device, cfg.baud_rate)
        .parity(parity)
        .data_bits(data_bits)
        .stop_bits(stop_bits)
        .open_native_async()
        .map_err(|e| open_error(&cfg.device, e))?;
    if let Err(e) = stream.clear(tokio_serial::ClearBuffer::All) {
        tracing::debug!(device = %cfg.device, "Modbus RTU: clearing the port buffers failed: {e}");
    }
    rtu::connect_slave(stream, Slave(unit_id))
        .await
        .map_err(|e| anyhow::anyhow!("connessione RTU {}: {e}", cfg.device))
}

/// A job on a temporary serial connection, with the line settings of `cfg`.
pub(crate) async fn temporary_rtu(cfg: &ModbusRtuConfig, unit_id: u8, job: Job) {
    match open_rtu(cfg, unit_id).await {
        Ok(mut ctx) => {
            job.serve(&mut ctx, &cfg.id).await;
        }
        Err(e) => job.fail(e),
    }
}

/// A job on a temporary TCP connection (MBAP, RTU over TCP, Solarman V5).
async fn temporary_tcp(cfg: &ModbusTcpConfig, unit_id: u8, connect: Duration, job: Job) {
    let indirizzo = format!("{}:{}", cfg.host, cfg.port);
    let addr = match tokio::net::lookup_host(&indirizzo).await {
        Ok(mut a) => match a.next() {
            Some(a) => a,
            None => return job.fail(anyhow::anyhow!("indirizzo «{indirizzo}»: nessun risultato")),
        },
        Err(e) => return job.fail(anyhow::anyhow!("indirizzo «{indirizzo}»: {e}")),
    };
    let socket = || async {
        tokio::time::timeout(connect, tokio::net::TcpStream::connect(addr))
            .await
            .map_err(|_| anyhow::anyhow!("connessione a {addr}: nessuna risposta"))?
            .map_err(|e| anyhow::anyhow!("connessione a {addr}: {e}"))
    };
    match cfg.trasporto {
        hmi_core::TrasportoTcp::Mbap => {
            let ctx = tokio::time::timeout(connect, tcp::connect_slave(addr, Slave(unit_id)))
                .await
                .map_err(|_| anyhow::anyhow!("connessione a {addr}: nessuna risposta"))
                .and_then(|r| r.map_err(|e| anyhow::anyhow!("connessione a {addr}: {e}")));
            match ctx {
                Ok(ctx) => {
                    let mut dev = trasporti::Ritmato::nuovo(ctx, cfg.pausa_ms, cfg.tentativi);
                    job.serve(&mut dev, &cfg.id).await;
                }
                Err(e) => job.fail(e),
            }
        }
        hmi_core::TrasportoTcp::RtuSuTcp => {
            let ctx = match socket().await {
                Ok(s) => rtu::connect_slave(s, Slave(unit_id))
                    .await
                    .map_err(|e| anyhow::anyhow!("RTU su TCP {addr}: {e}")),
                Err(e) => Err(e),
            };
            match ctx {
                Ok(ctx) => {
                    let mut dev = trasporti::Ritmato::nuovo(ctx, cfg.pausa_ms, cfg.tentativi);
                    job.serve(&mut dev, &cfg.id).await;
                }
                Err(e) => job.fail(e),
            }
        }
        hmi_core::TrasportoTcp::SolarmanV5 => {
            let Some(serial) = cfg.seriale_logger else {
                return job.fail(anyhow::anyhow!(
                    "manca il numero di serie della chiavetta Solarman"
                ));
            };
            match socket().await {
                Ok(s) => {
                    let client = trasporti::ClientSolarman::nuovo(s, serial, unit_id);
                    let mut dev = trasporti::Ritmato::nuovo(client, cfg.pausa_ms, cfg.tentativi);
                    job.serve(&mut dev, &cfg.id).await;
                }
                Err(e) => job.fail(e),
            }
        }
    }
}

/// The time to open a TCP connection of its own.
const CONNECT: Duration = Duration::from_secs(5);

fn read_job(req: TestRead) -> (Job, oneshot::Receiver<anyhow::Result<Vec<RowResult>>>) {
    let (reply, answer) = oneshot::channel();
    (Job::Read { req, reply }, answer)
}

fn setup_job(req: ApplySetup) -> (Job, oneshot::Receiver<anyhow::Result<Vec<EsitoSetup>>>) {
    let (reply, answer) = oneshot::channel();
    let job = Job::Setup {
        unit_id: req.unit_id,
        timeout: Duration::from_millis(req.timeout_ms.clamp(50, MAX_SETUP_TIMEOUT_MS)),
        parametri: req.setup,
        reply,
    };
    (job, answer)
}

/// The test read of a device of a Modbus RTU bus.
pub async fn read_rtu(cfg: &ModbusRtuConfig, req: TestRead) -> anyhow::Result<Vec<RowResult>> {
    check(&req)?;
    let (wait, unit_id) = (wait_for(&req), req.unit_id);
    on_line(
        &cfg.id,
        &endpoint_rtu(cfg),
        wait,
        Duration::ZERO,
        read_job(req),
        |job| temporary_rtu(cfg, unit_id, job),
    )
    .await
}

/// The test read of a device of a Modbus TCP bus (MBAP, RTU over TCP,
/// Solarman V5).
pub async fn read_tcp(cfg: &ModbusTcpConfig, req: TestRead) -> anyhow::Result<Vec<RowResult>> {
    check(&req)?;
    let (wait, unit_id) = (wait_for(&req), req.unit_id);
    on_line(
        &cfg.id,
        &endpoint_tcp(cfg),
        wait,
        CONNECT,
        read_job(req),
        |job| temporary_tcp(cfg, unit_id, CONNECT, job),
    )
    .await
}

/// «Applica ora» on a device of a Modbus RTU bus: one outcome per parameter.
pub async fn apply_rtu(cfg: &ModbusRtuConfig, req: ApplySetup) -> anyhow::Result<Vec<EsitoSetup>> {
    check_setup(&req)?;
    let (wait, unit_id) = (wait_for_setup(&req), req.unit_id);
    on_line(
        &cfg.id,
        &endpoint_rtu(cfg),
        wait,
        Duration::ZERO,
        setup_job(req),
        |job| temporary_rtu(cfg, unit_id, job),
    )
    .await
}

/// «Applica ora» on a device of a Modbus TCP bus.
pub async fn apply_tcp(cfg: &ModbusTcpConfig, req: ApplySetup) -> anyhow::Result<Vec<EsitoSetup>> {
    check_setup(&req)?;
    let (wait, unit_id) = (wait_for_setup(&req), req.unit_id);
    on_line(
        &cfg.id,
        &endpoint_tcp(cfg),
        wait,
        CONNECT,
        setup_job(req),
        |job| temporary_tcp(cfg, unit_id, CONNECT, job),
    )
    .await
}

fn check_setup(req: &ApplySetup) -> anyhow::Result<()> {
    if req.setup.len() > MAX_ROWS {
        anyhow::bail!(
            "troppi parametri in un setup: {} (al più {MAX_ROWS})",
            req.setup.len()
        );
    }
    Ok(())
}

fn check(req: &TestRead) -> anyhow::Result<()> {
    if req.rows.len() > MAX_ROWS {
        anyhow::bail!(
            "troppe righe in una lettura: {} (al più {MAX_ROWS})",
            req.rows.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(area: AreaModbus, address: u16, formato: Option<&str>, bit: Option<u8>) -> TestRow {
        TestRow {
            area,
            address,
            formato: formato.map(str::to_string),
            bit,
            scale: 1.0,
            testi: None,
        }
    }

    #[test]
    fn close_rows_of_an_area_are_one_read() {
        let rows = vec![
            row(AreaModbus::Holding, 6, None, Some(0)),
            row(AreaModbus::Holding, 0, Some("u16"), None),
            row(AreaModbus::Holding, 2, Some("f32"), None),
            row(AreaModbus::Holding, 6, None, Some(3)),
            row(AreaModbus::Input, 0, None, None),
            row(AreaModbus::Holding, 300, None, None),
        ];
        let b = blocks(&rows);
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].area, b[0].from, b[0].n), (AreaModbus::Holding, 0, 7));
        assert_eq!(b[0].rows.len(), 4);
        assert_eq!((b[1].from, b[1].n), (300, 1));
        assert_eq!((b[2].area, b[2].from), (AreaModbus::Input, 0));
    }

    #[test]
    fn a_block_stays_within_the_protocol_limit() {
        let rows: Vec<TestRow> = (0..200)
            .map(|a| row(AreaModbus::Holding, a, None, None))
            .collect();
        let b = blocks(&rows);
        assert!(b.iter().all(|b| b.n <= MAX_BLOCK_REGISTERS));
        assert_eq!(b.iter().map(|b| b.rows.len()).sum::<usize>(), 200);
    }

    /// A Modbus TCP server that answers «read holding registers» with
    /// register n = 100 + n, and an exception from address 500.
    async fn fake_server() -> std::net::SocketAddr {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut c, _) = l.accept().await.unwrap();
            let mut h = [0u8; 12];
            while c.read_exact(&mut h).await.is_ok() {
                let (unit, fc) = (h[6], h[7]);
                let start = u16::from_be_bytes([h[8], h[9]]);
                let qty = u16::from_be_bytes([h[10], h[11]]);
                let mut out = vec![h[0], h[1], 0, 0];
                if start >= 500 {
                    out.extend_from_slice(&3u16.to_be_bytes());
                    out.extend_from_slice(&[unit, fc | 0x80, 2]);
                } else {
                    out.extend_from_slice(&(3 + 2 * qty).to_be_bytes());
                    out.extend_from_slice(&[unit, fc, (2 * qty) as u8]);
                    for n in start..start + qty {
                        out.extend_from_slice(&(100 + n).to_be_bytes());
                    }
                }
                c.write_all(&out).await.unwrap();
            }
        });
        addr
    }

    #[tokio::test]
    async fn a_bus_not_running_is_read_with_a_temporary_connection() {
        let addr = fake_server().await;
        let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
            "id": "new_bus", "host": addr.ip().to_string(), "port": addr.port(),
        }))
        .unwrap();
        let req = TestRead {
            unit_id: 1,
            ordine: OrdineModbus::Abcd,
            timeout_ms: 500,
            rows: vec![
                row(AreaModbus::Holding, 2, Some("u16"), None),
                row(AreaModbus::Holding, 600, Some("u16"), None),
            ],
        };
        let out = read_tcp(&cfg, req).await.unwrap();
        assert_eq!(out[0].value, Some(TagValue::Int(102)));
        assert!(out[1].error.is_some(), "{:?}", out[1]);
    }

    /// A Modbus TCP server with registers in memory: FC03 reads them, FC06
    /// writes one and answers with the echo. Gives back the address and the
    /// registers, to look at after the writes.
    async fn fake_server_rw(
        regs: HashMap<u16, u16>,
    ) -> (
        std::net::SocketAddr,
        std::sync::Arc<StdMutex<HashMap<u16, u16>>>,
    ) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let regs = std::sync::Arc::new(StdMutex::new(regs));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let shared = regs.clone();
        tokio::spawn(async move {
            let (mut c, _) = l.accept().await.unwrap();
            let mut h = [0u8; 12];
            while c.read_exact(&mut h).await.is_ok() {
                let (unit, fc) = (h[6], h[7]);
                let a = u16::from_be_bytes([h[8], h[9]]);
                let b = u16::from_be_bytes([h[10], h[11]]);
                let mut out = vec![h[0], h[1], 0, 0];
                if fc == 6 {
                    shared.lock().unwrap().insert(a, b);
                    out.extend_from_slice(&6u16.to_be_bytes());
                    out.extend_from_slice(&h[6..12]);
                } else {
                    let m = shared.lock().unwrap();
                    out.extend_from_slice(&(3 + 2 * b).to_be_bytes());
                    out.extend_from_slice(&[unit, fc, (2 * b) as u8]);
                    for n in a..a + b {
                        out.extend_from_slice(&m.get(&n).copied().unwrap_or(0).to_be_bytes());
                    }
                }
                c.write_all(&out).await.unwrap();
            }
        });
        (addr, regs)
    }

    /// «Applica ora» on a bus not running: a temporary connection, one
    /// outcome per parameter, and only the different value is written.
    #[tokio::test]
    async fn the_setup_of_a_bus_not_running_uses_a_temporary_connection() {
        let (addr, regs) = fake_server_rw(HashMap::from([(10, 3), (11, 5)])).await;
        let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
            "id": "new_bus_setup", "host": addr.ip().to_string(), "port": addr.port(),
        }))
        .unwrap();
        let req: ApplySetup = serde_json::from_value(serde_json::json!({
            "unit_id": 1,
            "timeout_ms": 500,
            "setup": [
                {"nome": "a", "indirizzo": 10, "valore": 3},
                {"nome": "b", "indirizzo": 11, "valore": 9, "indirizzo_scrittura": 2011},
            ],
        }))
        .unwrap();
        let out = apply_tcp(&cfg, req).await.unwrap();
        assert_eq!(
            out[0].outcome,
            crate::EsitoParametro::Unchanged { value: 3 }
        );
        assert_eq!(
            out[1].outcome,
            crate::EsitoParametro::Written {
                old: Some(5),
                new: 9
            }
        );
        let regs = regs.lock().unwrap();
        assert_eq!(
            regs.get(&2011),
            Some(&9),
            "written where the catalogue says"
        );
        assert_eq!(regs.get(&11), Some(&5));
    }

    /// A running bus that does not take jobs (its queue is full, a round is
    /// slow): the setup gives up after its wait, the send included, and the
    /// session does not do it later.
    #[tokio::test(start_paused = true)]
    async fn a_full_queue_counts_in_the_wait_of_a_setup() {
        let cfg: ModbusTcpConfig = serde_json::from_value(serde_json::json!({
            "id": "busy_bus_setup", "host": "192.0.2.1", "port": 1502,
        }))
        .unwrap();
        let registration = register(&cfg.id, endpoint_tcp(&cfg));
        let tx = running(&cfg.id, &endpoint_tcp(&cfg)).unwrap();
        while tx
            .try_send(
                read_job(TestRead {
                    unit_id: 1,
                    ordine: OrdineModbus::default(),
                    timeout_ms: 100,
                    rows: vec![],
                })
                .0,
            )
            .is_ok()
        {}
        let req: ApplySetup = serde_json::from_value(serde_json::json!({
            "unit_id": 1, "timeout_ms": 100,
            "setup": [{"nome": "a", "indirizzo": 10, "valore": 3}],
        }))
        .unwrap();
        let e = apply_tcp(&cfg, req).await.unwrap_err().to_string();
        assert!(e.contains("non ha risposto"), "{e}");
        // The queue drains later: the setup is in it, given up, not done.
        let mut rx = registration.rx.lock().await;
        let mut setup = None;
        while let Ok(job) = rx.try_recv() {
            if matches!(job, Job::Setup { .. }) {
                setup = Some(job);
            }
        }
        if let Some(job) = setup {
            assert!(job.given_up());
        }
    }

    #[test]
    fn the_wait_of_a_setup_grows_with_the_parameters() {
        let req = |n: usize, timeout_ms: u64| ApplySetup {
            unit_id: 1,
            timeout_ms,
            setup: (0..n)
                .map(|i| ParametroSetup {
                    nome: format!("p{i}"),
                    indirizzo: i as u16,
                    valore: 0,
                    indirizzo_scrittura: None,
                })
                .collect(),
        };
        assert_eq!(wait_for_setup(&req(1, 100)), Duration::from_secs(3));
        assert_eq!(wait_for_setup(&req(4, 1000)), Duration::from_secs(10));
        assert_eq!(wait_for_setup(&req(100, 3000)), Duration::from_secs(60));
        // A huge timeout from the request neither overflows nor holds the
        // bus of a running session for long.
        assert_eq!(wait_for_setup(&req(4, u64::MAX)), Duration::from_secs(60));
        let (job, _answer) = setup_job(req(1, u64::MAX));
        let Job::Setup { timeout, .. } = job else {
            panic!("a setup job")
        };
        assert_eq!(timeout, Duration::from_millis(MAX_SETUP_TIMEOUT_MS));
    }

    #[test]
    fn a_row_decodes_as_in_the_round() {
        let l = Letti::Registri(vec![0b1000_0000_0000_1000, 2350]);
        assert_eq!(
            decode_row(
                &row(AreaModbus::Holding, 0, None, Some(3)),
                &l,
                OrdineModbus::Abcd
            )
            .value,
            Some(TagValue::Bool(true))
        );
        let mut scaled = row(AreaModbus::Holding, 0, Some("u16"), None);
        scaled.scale = 0.01;
        let l = Letti::Registri(vec![2350]);
        assert_eq!(
            decode_row(&scaled, &l, OrdineModbus::Abcd).value,
            Some(TagValue::Float(23.5))
        );
    }
}
