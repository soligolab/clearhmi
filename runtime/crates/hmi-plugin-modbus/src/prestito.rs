//! The serial port lent by a running bus (17-12-2026, plan
//! `docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md`, phase
//! 5).
//!
//! A module in setup position (the dips of the 2000.35.021) talks at a serial
//! that is not the one of the bus: 38400 while the bus runs at 9600. The port
//! cannot change its baud while the session holds it (tokio-modbus hides the
//! stream), and the tty is exclusive. So the bus **lends** the port:
//! 1. the commissioning sends a [`Lend`] job to the session of the bus;
//! 2. the session closes the port and the bus says so: the tags of the bus go
//!    `Uncertain`, the bus status is
//!    [`InMessaInServizio`](hmi_core::stato_sorgenti::Collegamento::InMessaInServizio), a
//!    test read gets [`BusLent`] without opening anything;
//! 3. the commissioning opens the tty at the serial of the recipe, does its
//!    steps and closes it;
//! 4. the [`Prestito`] it holds is dropped: the bus opens the port again.
//!
//! The bus takes the port back by itself after [`LEND_MAX`]: a lend that
//! nobody gives back (an IDE that went away) must not stop a plant bus. The
//! return is not a fall of the session: no backoff, no «sessione caduta» in
//! the log, no tolerance round.
//!
//! The lent buses are in a registry ([`is_lent`], [`wait_returned`]): the
//! source supervisor waits for a lend to end before it stops or restarts the
//! bus (a deploy, a save of the sources).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex as StdMutex};
use std::time::Duration;

use hmi_core::stato_sorgenti::StatoSorgenti;
use hmi_core::{TagDb, TagQuality, WriteRequest};
use tokio::sync::{mpsc, oneshot, Mutex, Notify};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::test_read::Job;
use crate::{prepara, Unita};

/// The longest lend: then the bus takes the port back by itself (decision of
/// the maintainer, 17-12-2026).
pub const LEND_MAX: Duration = Duration::from_secs(5 * 60);

/// The text of the bus status during a lend. An IDE older than this status
/// does not know `in_messa_in_servizio`: it shows the bus as
/// «responding, with errors» and this text as the reason.
pub const LENT_STATUS: &str = "porta prestata alla messa in servizio";

/// The answer to a request that needs a lent bus: the port is with the
/// commissioning, nothing is opened.
#[derive(Debug, Clone, PartialEq)]
pub struct BusLent {
    pub source: String,
}

impl std::fmt::Display for BusLent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "il bus «{}» è in messa in servizio: la porta è prestata. Riprova a messa in servizio finita",
            self.source
        )
    }
}

impl std::error::Error for BusLent {}

/// The request of a lend, as it travels to the session of the bus.
#[derive(Debug)]
pub struct Lend {
    /// The bus says here that the port is closed.
    released: oneshot::Sender<()>,
    /// The borrower gives the port back (or drops its [`Prestito`]).
    resume: oneshot::Receiver<()>,
}

impl Lend {
    /// The borrower no longer waits for the port.
    pub(crate) fn given_up(&self) -> bool {
        self.released.is_closed()
    }
}

/// The borrower's side: while it lives the port is free. Dropped, the bus
/// opens the port again.
#[derive(Debug)]
pub struct Prestito {
    resume: Option<oneshot::Sender<()>>,
}

impl Prestito {
    /// Gives the port back now.
    pub fn resume(mut self) {
        self.give_back();
    }

    fn give_back(&mut self) {
        if let Some(tx) = self.resume.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for Prestito {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// A lend job and the borrower's side of it.
pub fn new_lend() -> (Lend, oneshot::Receiver<()>, Prestito) {
    let (released, released_rx) = oneshot::channel();
    let (resume_tx, resume) = oneshot::channel();
    (
        Lend { released, resume },
        released_rx,
        Prestito {
            resume: Some(resume_tx),
        },
    )
}

/// Asks the running bus `tx` for its port, and waits at most `wait` for the
/// bus to close it (a round in progress ends first).
pub async fn borrow(tx: &mpsc::Sender<Job>, wait: Duration) -> anyhow::Result<Prestito> {
    let (lend, released, prestito) = new_lend();
    let ask = async {
        tx.send(Job::Lend(lend))
            .await
            .map_err(|_| anyhow::anyhow!("il bus si è appena fermato"))?;
        released
            .await
            .map_err(|_| anyhow::anyhow!("il bus non ha prestato la porta"))
    };
    match tokio::time::timeout(wait, ask).await {
        Ok(Ok(())) => Ok(prestito),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(anyhow::anyhow!(
            "il bus non ha liberato la porta in {} s",
            wait.as_secs()
        )),
    }
}

// ── The registry of the lent buses ──────────────────────────────────────────

struct Lent {
    endpoint: String,
    generation: u64,
}

static LENT: LazyLock<StdMutex<HashMap<String, Lent>>> = LazyLock::new(Default::default);
static RETURNED: LazyLock<Notify> = LazyLock::new(Notify::new);
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A bus in the registry of the lent buses: dropped, the bus is out of it.
#[derive(Debug)]
pub struct LentMark {
    source: String,
    generation: u64,
}

impl Drop for LentMark {
    fn drop(&mut self) {
        if let Ok(mut m) = LENT.lock() {
            if m.get(&self.source)
                .is_some_and(|l| l.generation == self.generation)
            {
                m.remove(&self.source);
            }
        }
        RETURNED.notify_waiters();
    }
}

/// Puts the bus `source` on the line `endpoint` in the registry of the lent
/// buses, until the mark is dropped.
pub fn mark_lent(source: &str, endpoint: &str) -> LentMark {
    let generation = GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut m) = LENT.lock() {
        m.insert(
            source.to_string(),
            Lent {
                endpoint: endpoint.to_string(),
                generation,
            },
        );
    }
    LentMark {
        source: source.to_string(),
        generation,
    }
}

/// The bus with id `source` has lent its port.
pub fn is_lent(source: &str) -> bool {
    LENT.lock().map(|m| m.contains_key(source)).unwrap_or(false)
}

/// The bus that lent the port of `endpoint`, if one did.
pub fn lent_on(endpoint: &str) -> Option<String> {
    let m = LENT.lock().ok()?;
    m.iter()
        .find(|(_, l)| l.endpoint == endpoint)
        .map(|(s, _)| s.clone())
}

/// Waits until none of `sources` is lent, at most `max`. `true` = none is
/// lent any more.
pub async fn wait_returned(sources: &[String], max: Duration) -> bool {
    let wait = async {
        loop {
            // Created before the check: a return between the check and the
            // wait still wakes it.
            let returned = RETURNED.notified();
            if !sources.iter().any(|s| is_lent(s)) {
                return;
            }
            returned.await;
        }
    };
    tokio::time::timeout(max, wait).await.is_ok()
}

// ── The bus side ────────────────────────────────────────────────────────────

/// What the tags of a lent bus show: the last value, `Uncertain`. A tag that
/// is already `Bad` stays `Bad` (a mapping past its tolerance, a value out of
/// its plausibility limits, a value that does not decode): a lend does not
/// make a bad value look better.
pub(crate) async fn tags_uncertain(db: &TagDb, unita: &[Unita]) {
    for u in unita {
        for m in prepara(db, &u.registri).await {
            for s in &m.slots {
                let bad = db
                    .get(&s.percorso)
                    .await
                    .is_some_and(|t| t.quality == TagQuality::Bad);
                if !bad {
                    db.marca_qualita(&s.percorso, TagQuality::Uncertain).await;
                }
            }
        }
    }
}

/// The bus has closed its port for `lend`: says so (registry, status, tags),
/// tells the borrower, and waits for the port back, at most `max`. The jobs
/// of the IDE that arrive meanwhile get [`BusLent`] at once. A tag write that
/// arrives meanwhile is dropped, with a WARN line: a command sent minutes
/// later, when the port comes back, would surprise the operator. `false` =
/// the bus was cancelled meanwhile.
// The inputs of a bus run, as `sessione` has them.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn serve_lend(
    lend: Lend,
    source: &str,
    endpoint: &str,
    unita: &mut [Unita],
    db: &TagDb,
    stato: &StatoSorgenti,
    writes: &Mutex<mpsc::Receiver<WriteRequest>>,
    jobs: Option<&Mutex<mpsc::Receiver<Job>>>,
    cancel: &CancellationToken,
    max: Duration,
) -> bool {
    let Lend {
        released,
        mut resume,
    } = lend;
    let _mark = mark_lent(source, endpoint);
    stato.in_messa_in_servizio(source, LENT_STATUS.into());
    tags_uncertain(db, unita).await;
    let deadline = tokio::time::Instant::now() + max;
    if released.send(()).is_err() {
        // The borrower went away before the port was free: nothing to wait.
        info!(source = %source, "Modbus RTU: port lending given up by the IDE, the bus opens the port again");
        return true;
    }
    info!(source = %source, endpoint = %endpoint, max_s = max.as_secs(),
        "Modbus RTU: port lent to the commissioning, the bus is suspended");
    let mut jobs = match jobs {
        Some(m) => Some(m.lock().await),
        None => None,
    };
    let refuse = |job: Job| {
        job.fail(anyhow::Error::new(BusLent {
            source: source.to_string(),
        }))
    };
    let mut writes = writes.lock().await;
    let drop_write = |req: WriteRequest| {
        warn!(source = %source, tag = %req.0,
            "Modbus RTU: tag write dropped, the bus has lent its port to a commissioning");
    };
    // Jobs and writes already in the queue: they would wait for the whole
    // lend.
    if let Some(rx) = jobs.as_mut() {
        while let Ok(job) = rx.try_recv() {
            refuse(job);
        }
    }
    while let Ok(req) = writes.try_recv() {
        drop_write(req);
    }
    loop {
        tokio::select! {
            // A bus stopped meanwhile does not open its port again.
            biased;
            _ = cancel.cancelled() => return false,
            _ = &mut resume => {
                info!(source = %source, "Modbus RTU: port given back, the bus opens it again");
                return true;
            }
            _ = tokio::time::sleep_until(deadline) => {
                warn!(source = %source, max_s = max.as_secs(),
                    "Modbus RTU: port not given back in time, the bus takes it back");
                return true;
            }
            Some(job) = async {
                match jobs.as_mut() {
                    Some(r) => r.recv().await,
                    None => std::future::pending().await,
                }
            } => refuse(job),
            Some(req) = writes.recv() => drop_write(req),
        }
    }
}
