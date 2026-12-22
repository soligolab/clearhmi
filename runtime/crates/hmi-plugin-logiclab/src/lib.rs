//! Source `logiclab`: the variables of a LogicLab PLC on the same device, read
//! from the memory of LLExec through the plugin `LLXPlugin_SwsBridge`
//! (plan docs/plans/2026-11-23-logiclab-memoria-diretta.md, phases 1 and 2a,
//! read only). A point is a scalar, a field, an element, or a whole structure
//! or array (one range, one composite value).
//!
//! Quality: Good while the PLC runs; Uncertain while it is stopped (the values
//! stay readable but do not move); Bad without the channel. A hot download
//! restarts LLExec without a notice (measured on 30-11-2026): the channel
//! closes, the tags go Bad, and the source connects again every 500 ms.

pub mod codec;
pub mod discovery;
pub mod sym;
pub mod transport;

use std::{collections::HashMap, sync::Arc, time::Duration};

use hmi_core::{LogicLabConfig, TagDb, TagQuality, TagValue, TagWriteBus, WriteRequest};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use sym::{Layout, SymTable};
use transport::{Conn, PlcState, Status, MAX_RANGES, MAX_READ};

/// A point of the project, resolved against the symbol table.
#[derive(Debug, Clone)]
struct Point {
    tag: String,
    addr: u64,
    layout: Layout,
    size: u32,
}

/// The READ requests for the points: at most `MAX_RANGES` ranges and
/// `MAX_READ` bytes each.
fn batches(points: &[Point]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    let (mut cur, mut bytes) = (vec![], 0usize);
    for (i, p) in points.iter().enumerate() {
        let n = p.size as usize;
        if !cur.is_empty() && (cur.len() == MAX_RANGES || bytes + n > MAX_READ) {
            out.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        cur.push(i);
        bytes += n;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn quality(plc: PlcState) -> TagQuality {
    if plc == PlcState::Running {
        TagQuality::Good
    } else {
        TagQuality::Uncertain
    }
}

/// The source loop. The channel is blocking, so the loop runs on a blocking
/// thread and hands the values to the tag database through the runtime.
pub async fn run(
    cfg: LogicLabConfig,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    cancel: CancellationToken,
) {
    let handle = tokio::runtime::Handle::current();
    // Writes (phase 2): the tags of the points take the writes of SWS, also
    // for their leaves (the bus routes `tag.a[2]` to `tag` with the rest).
    let (tx, mut rx) = mpsc::channel::<WriteRequest>(64);
    if cfg.writes {
        for p in &cfg.points {
            bus.register(p.tag.clone(), tx.clone()).await;
        }
        info!(source = %cfg.id, points = cfg.points.len(), "logiclab: writes on (the plugin must allow them too)");
    }
    drop(tx);
    let task = tokio::task::spawn_blocking(move || blocking_loop(cfg, db, cancel, handle, &mut rx));
    if let Err(e) = task.await {
        warn!("logiclab: the source loop stopped: {e}");
    }
}

fn blocking_loop(
    cfg: LogicLabConfig,
    db: Arc<TagDb>,
    cancel: CancellationToken,
    rt: tokio::runtime::Handle,
    rx: &mut mpsc::Receiver<WriteRequest>,
) {
    let poll = Duration::from_millis(cfg.poll_interval_ms.max(20));
    let all_tags: Vec<String> = cfg.points.iter().map(|p| p.tag.clone()).collect();
    let mark_all = |q: TagQuality, why: &str| {
        for t in &all_tags {
            rt.block_on(db.marca_qualita(t, q.clone()));
        }
        if matches!(q, TagQuality::Bad) {
            info!(source = %cfg.id, "logiclab: tags Bad ({why})");
        }
    };
    let mut announced_down = false;
    while !cancel.is_cancelled() {
        let mut conn = match Conn::connect(&cfg.socket, Duration::from_secs(1)) {
            Ok(c) => c,
            Err(e) => {
                if !announced_down {
                    warn!(source = %cfg.id, "logiclab: no plugin on @{}: {e} — trying again every 500 ms", cfg.socket);
                    mark_all(TagQuality::Bad, "no channel");
                    announced_down = true;
                }
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        announced_down = false;
        if let Err(e) = session(&cfg, &db, &cancel, &rt, &mut conn, poll, rx) {
            warn!(source = %cfg.id, "logiclab: channel lost: {e}");
        }
        mark_all(TagQuality::Bad, "channel lost");
        if !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

fn session(
    cfg: &LogicLabConfig,
    db: &Arc<TagDb>,
    cancel: &CancellationToken,
    rt: &tokio::runtime::Handle,
    conn: &mut Conn,
    poll: Duration,
    rx: &mut mpsc::Receiver<WriteRequest>,
) -> std::io::Result<()> {
    let mut ev = |_s: Status, _e: u32| {};
    let (proto, s) = conn.hello(&mut ev)?;
    let mut status_now = s;
    info!(source = %cfg.id, protocol = proto, generation = s.generation, "logiclab: connected to the plugin");
    let mut last: HashMap<String, (TagValue, TagQuality)> = HashMap::new();
    'symbols: loop {
        let xml = conn.symbols(&mut ev)?;
        let table = match SymTable::parse(&xml) {
            Ok(t) => t,
            Err(e) => return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        };
        let sym_generation = status_now.generation;
        let mut points = vec![];
        for p in &cfg.points {
            match table.resolve(&p.symbol) {
                Some(r) if r.size as usize > MAX_READ => {
                    warn!(source = %cfg.id, symbol = %p.symbol, bytes = r.size, "logiclab: the symbol is larger than one read: link its parts");
                    rt.block_on(db.marca_qualita(&p.tag, TagQuality::Bad));
                }
                Some(r) => points.push(Point {
                    tag: p.tag.clone(),
                    addr: r.addr,
                    layout: r.layout,
                    size: r.size,
                }),
                None if table.is_moving(&p.symbol) => {
                    warn!(source = %cfg.id, symbol = %p.symbol, "logiclab: the symbol is on a data block that moves at each start of LLExec: not read");
                    rt.block_on(db.marca_qualita(&p.tag, TagQuality::Bad));
                }
                None => {
                    warn!(source = %cfg.id, symbol = %p.symbol, "logiclab: the symbol is not in PLC.sym.xml, or its type is not readable");
                    rt.block_on(db.marca_qualita(&p.tag, TagQuality::Bad));
                }
            }
        }
        info!(source = %cfg.id, code_id = %table.code_id, points = points.len(), "logiclab: symbols resolved");
        let mut groups = batches(&points);
        loop {
            if cancel.is_cancelled() {
                return Ok(());
            }
            let mut latest = status_now;
            let mut unreadable: Option<usize> = None;
            for g in &groups {
                let ranges: Vec<(u64, u32)> = g
                    .iter()
                    .map(|&i| (points[i].addr, points[i].size))
                    .collect();
                let data = conn.read(&ranges, &mut |s, _| latest = s)?;
                latest = data.status;
                if data.error != 0 {
                    // One bad address must not stop the other points of the
                    // request: the point goes Bad and leaves the read list
                    // until the symbols are read again.
                    let i = g[data.bad_index as usize % g.len()];
                    let bad = &points[i];
                    warn!(source = %cfg.id, tag = %bad.tag, symbol_addr = format!("{:#x}", bad.addr), errno = data.error, "logiclab: the address cannot be read; the point is Bad until the next download");
                    rt.block_on(db.marca_qualita(&bad.tag, TagQuality::Bad));
                    unreadable = Some(i);
                    break;
                }
                let q = quality(data.status.plc);
                let mut off = 0usize;
                for &i in g {
                    let p = &points[i];
                    let n = p.size as usize;
                    let v = data
                        .bytes
                        .get(off..off + n)
                        .and_then(|b| codec::decode(&table, &chrono::Local, &p.layout, b));
                    off += n;
                    let Some(v) = v else { continue };
                    if last.get(&p.tag) != Some(&(v.clone(), q.clone())) {
                        rt.block_on(db.ingest(p.tag.clone(), v.clone(), q.clone()));
                        last.insert(p.tag.clone(), (v, q.clone()));
                    }
                }
            }
            if let Some(i) = unreadable {
                let tag = points.remove(i).tag;
                last.remove(&tag);
                groups = batches(&points);
                continue;
            }
            conn.drain_events(&mut |s, _| latest = s)?;
            status_now = latest;
            if status_now.generation != sym_generation {
                info!(source = %cfg.id, generation = status_now.generation, "logiclab: new PLC code, reading the symbols again");
                last.clear();
                continue 'symbols;
            }
            // The pause until the next read, serving the writes meanwhile.
            let fine = std::time::Instant::now() + poll;
            while std::time::Instant::now() < fine {
                match rx.try_recv() {
                    Ok(req) => {
                        scrivi(cfg, &table, sym_generation, conn, &req)?;
                    }
                    Err(mpsc::error::TryRecvError::Empty) => {
                        std::thread::sleep(Duration::from_millis(10).min(poll));
                    }
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        std::thread::sleep(
                            fine.saturating_duration_since(std::time::Instant::now()),
                        );
                    }
                }
            }
        }
    }
}

/// The errnos of the plugin for a refused write.
fn perche(errno: i32) -> &'static str {
    match errno {
        libc::EPERM => "the plugin does not allow writes (install.sh --writes)",
        libc::ESTALE => "the PLC is not running, or its code changed",
        libc::EACCES => "the address is outside the areas DATA and RETAIN",
        libc::ENOENT => "the plugin does not know the areas of the PLC",
        libc::EINVAL => "malformed request",
        _ => "write error",
    }
}

/// One write of SWS: tag (and rest of the path of a leaf) → symbol of the PLC →
/// bytes → WRITE with the generation of the symbols in use. A write the
/// plugin refuses is logged and dropped; only a lost channel is an error.
fn scrivi(
    cfg: &LogicLabConfig,
    table: &SymTable,
    generation: u32,
    conn: &mut Conn,
    (tag, resto, valore): &WriteRequest,
) -> std::io::Result<()> {
    let Some(p) = cfg.points.iter().find(|p| &p.tag == tag) else {
        return Ok(());
    };
    let simbolo = format!("{}{}", p.symbol.trim(), resto.as_deref().unwrap_or(""));
    let Some(r) = table.resolve(&simbolo) else {
        warn!(source = %cfg.id, %simbolo, "logiclab: write dropped, the symbol does not resolve");
        return Ok(());
    };
    if !r.writable {
        warn!(source = %cfg.id, %simbolo, "logiclab: write dropped, the variable is read only (system or Access=1)");
        return Ok(());
    }
    let bytes = match codec::encode(&chrono::Local, &r.layout, valore) {
        Some(Ok(b)) => b,
        Some(Err(e)) => {
            warn!(source = %cfg.id, %simbolo, "logiclab: write dropped, {e}");
            return Ok(());
        }
        None => {
            warn!(source = %cfg.id, %simbolo, "logiclab: write dropped, a structure or an array is written by its leaves");
            return Ok(());
        }
    };
    let mut ev = |_s: Status, _e: u32| {};
    let (errno, _, _) = conn.write(generation, &[(r.addr, bytes)], &mut ev)?;
    if errno == 0 {
        info!(source = %cfg.id, %simbolo, "logiclab: written");
    } else {
        warn!(source = %cfg.id, %simbolo, errno, "logiclab: write refused by the plugin: {}", perche(errno));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_large_reads() {
        let p = |n: u32| Point {
            tag: String::new(),
            addr: 0,
            layout: Layout::Scalar(sym::IecType::Str(n)),
            size: n + 1,
        };
        let points = vec![p(40000), p(40000), p(10)];
        assert_eq!(batches(&points), vec![vec![0], vec![1, 2]]);
        let many: Vec<Point> = (0..MAX_RANGES + 1)
            .map(|_| Point {
                tag: String::new(),
                addr: 0,
                layout: Layout::Scalar(sym::IecType::Bool),
                size: 1,
            })
            .collect();
        assert_eq!(batches(&many).len(), 2);
    }
}
