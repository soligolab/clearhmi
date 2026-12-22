//! In-memory ring-buffer historian for the PoC, optionally backed by SQLite
//! for durability across restarts.
//!
//! Each tag gets its own bounded `VecDeque<Sample>`. Older samples are dropped
//! when the cap is hit. Range queries filter by `[from_ms, to_ms]`. A spawned
//! recorder task subscribes to `TagDb`'s broadcast and appends every update.
//!
//! When a `SqliteStore` is attached via `Historian::with_sqlite(...)`:
//! - `record()` resta in RAM: su disco scrive solo `DatastoreRegistry`, per i
//!   tag con `history: true` e con i loro filtri (26-09-2026; prima ogni
//!   aggiornamento di ogni tag finiva anche qui, nello stesso file).
//! - On startup, `Historian::restore_from_sqlite()` reloads up to `max_per_tag`
//!   recent samples per tag from disk into the in-memory ring.
//! - `query()` falls back to SQLite for time ranges older than the in-memory ring.
//! - `prune_older_than_ms()` deletes SQLite rows outside the retention window.
//!
//! Query result decimation: when a query returns more than `DECIMATION_THRESHOLD`
//! samples, the result is thinned to that count using uniform stride sampling.
//! This keeps trend chart rendering fast for wide time windows.
//!
//! Out of scope (later polish):
//! - Deadband / on-change-only filtering — we record every update; plugins
//!   are expected to deduplicate at source if needed.
//! - LTTB (Largest Triangle Three Buckets) decimation — uniform stride is good
//!   enough for the PoC; LTTB preserves extrema better for sparse spiky data.

pub mod backend;
pub mod odbc_backend;
pub mod postgres_backend;
pub mod registry;
pub mod ritenzione;
pub mod sqlite;
pub mod sqlite_backend;

pub use backend::{DatastoreBackend, DatastoreStats};
pub use registry::DatastoreRegistry;

use hmi_core::trend_measures::Measures;
use hmi_core::{TagDb, TagId, TagQuality, TagState, TagValue};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::sqlite::SqliteStore;

/// When a query returns more samples than this, the result is decimated to
/// this count via uniform stride. Keeps the trend chart responsive for wide
/// time windows without losing the overall shape of the data.
const DECIMATION_THRESHOLD: usize = 1_000;

/// Thin `samples` to at most `max` points using uniform stride.
/// Keeps the first and last samples so the chart ends are always accurate.
fn decimate(samples: Vec<Sample>, max: usize) -> Vec<Sample> {
    if samples.len() <= max {
        return samples;
    }
    let n = samples.len();
    // Always include the first and last; distribute the rest uniformly.
    let stride = (n - 1) as f64 / (max - 1) as f64;
    (0..max)
        .map(|i| samples[((i as f64 * stride).round() as usize).min(n - 1)].clone())
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    pub ts_ms: u64,
    pub value: TagValue,
    pub quality: TagQuality,
}

pub struct Historian {
    buffers: RwLock<HashMap<TagId, VecDeque<Sample>>>,
    max_per_tag: usize,
    store: RwLock<Option<SqliteStore>>,
}

impl Historian {
    pub fn new(max_per_tag: usize) -> Self {
        Self {
            buffers: RwLock::new(HashMap::new()),
            max_per_tag,
            store: RwLock::new(None),
        }
    }

    /// Attach a SQLite store and seed the in-memory ring from disk.
    /// Returns the new Historian so the runtime can build it inline.
    pub async fn with_sqlite(max_per_tag: usize, store: SqliteStore) -> anyhow::Result<Self> {
        let h = Self::new(max_per_tag);
        let restored = store.restore_recent(max_per_tag).await?;
        let total: usize = restored.iter().map(|(_, v)| v.len()).sum();
        {
            let mut buf = h.buffers.write().await;
            for (tag, samples) in restored {
                let q: VecDeque<Sample> = samples.into_iter().collect();
                buf.insert(tag, q);
            }
        }
        info!(samples = total, "historian: restored from SQLite");
        *h.store.write().await = Some(store);
        Ok(h)
    }

    /// Access the underlying SQLite store, if attached (returns a clone — cheap, Arc-backed).
    pub async fn sqlite_store(&self) -> Option<SqliteStore> {
        self.store.read().await.clone()
    }

    /// Swap the SQLite backing store to a new project's database and reload
    /// the ring buffer from it. Pass `None` to go RAM-only (between projects).
    ///
    /// Called by `open_project` after the DatastoreRegistry is initialised.
    /// The global recorder task continues running and will write to the new
    /// store from the next tag update onwards.
    pub async fn swap_store(&self, new_store: Option<SqliteStore>) {
        // 1. Clear ring buffer — no cross-project data in the new project.
        self.buffers.write().await.clear();
        // 2. Restore recent samples from the new store if provided.
        if let Some(ref store) = new_store {
            match store.restore_recent(self.max_per_tag).await {
                Ok(restored) => {
                    let total: usize = restored.iter().map(|(_, v)| v.len()).sum();
                    let mut buf = self.buffers.write().await;
                    for (tag, samples) in restored {
                        buf.insert(tag, samples.into_iter().collect());
                    }
                    info!(samples = total, "historian: swapped to project SQLite");
                }
                Err(e) => warn!("historian: swap_store restore failed: {e}"),
            }
        }
        // 3. Swap the store — recorder writes to new store from here on.
        *self.store.write().await = new_store;
    }

    /// Moves the RAM ring of `from` to `to`, after a tag rename that the
    /// history follows. If `to` has samples too, the two rings merge in time
    /// order, and on the same timestamp the sample of `to` stays.
    pub async fn rename_tag(&self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let mut buf = self.buffers.write().await;
        let Some(old) = buf.remove(from) else {
            return;
        };
        let merged: VecDeque<Sample> = match buf.remove(to) {
            None => old,
            Some(cur) => {
                let mut all: Vec<Sample> = cur.into_iter().chain(old).collect();
                // A stable sort keeps the sample of `to` first on the same ts.
                all.sort_by_key(|x| x.ts_ms);
                all.dedup_by_key(|x| x.ts_ms);
                let skip = all.len().saturating_sub(self.max_per_tag);
                all.into_iter().skip(skip).collect()
            }
        };
        buf.insert(to.to_string(), merged);
    }

    /// Discard all in-memory samples for all tags.
    /// Called on project open/close. The SQLite store is preserved on disk.
    pub async fn clear(&self) {
        self.buffers.write().await.clear();
    }

    /// Append a sample for `tag` to the RAM ring. Drops the oldest if the cap is hit.
    ///
    /// **Solo RAM** dal 26-09-2026. Prima scriveva anche su SQLite ogni
    /// aggiornamento di ogni tag, senza filtri, nello stesso file del registro
    /// dei datastore: lo storico di CasaDemo era per il 93 % ripetizioni
    /// di tag che non avevano nemmeno `history: true`, e banda morta e
    /// intervallo minimo dei tag storicizzati non servivano a niente. Su disco
    /// scrive una strada sola, `DatastoreRegistry`; lo store qui resta per le
    /// **letture** (`restore_recent`, grafici oltre il buffer).
    pub async fn record(&self, tag: &str, state: &TagState) {
        // Mai ricevuto (`TagDb::semina`, 12-11-2026): non è un campione. Prima
        // ogni riavvio scriveva nello storico uno zero incerto per ogni tag.
        if state.timestamp_ms == 0 && state.quality == TagQuality::Uncertain {
            return;
        }
        let sample = Sample {
            ts_ms: state.timestamp_ms,
            value: state.value.clone(),
            quality: state.quality.clone(),
        };
        {
            let mut buf = self.buffers.write().await;
            let q = buf.entry(tag.to_string()).or_insert_with(VecDeque::new);
            if q.len() >= self.max_per_tag {
                q.pop_front();
            }
            q.push_back(sample);
        }
    }

    /// Return samples in `[from, to]` (inclusive). `None` bounds mean unbounded.
    /// Result is in chronological order with decimation applied when > `DECIMATION_THRESHOLD`.
    ///
    /// When a SQLite store is attached and `from_ms` precedes the oldest in-memory
    /// sample, the missing range is fetched from SQLite and prepended — so the
    /// trend widget can scroll back beyond the ring-buffer window.
    pub async fn query(&self, tag: &str, from_ms: Option<u64>, to_ms: Option<u64>) -> Vec<Sample> {
        let samples = self.query_interi(tag, from_ms, to_ms).await;
        if samples.len() > DECIMATION_THRESHOLD {
            return decimate(samples, DECIMATION_THRESHOLD);
        }
        samples
    }

    /// Come `query`, **senza decimazione**: per chi aggrega da sé (i secchi dei
    /// trend, `aggregate_samples`).
    ///
    /// Decimare prima di aggregare era il tratto «che oscilla» dei trend
    /// (seme `2026-10-04-trend-lvgl-come-il-web`, misurato il 18-10-2026): la
    /// risposta unisce la coda in RAM, un campione per aggiornamento (10 al
    /// secondo con un generatore), e la parte vecchia da SQLite, filtrata dal
    /// datastore e rada. La decimazione è **per indice**: sfoltisce quasi solo
    /// la parte densa, e ogni secchio di quella parte faceva la media di pochi
    /// campioni presi a passo fisso. Il confine si vedeva dove comincia l'anello.
    pub async fn query_interi(
        &self,
        tag: &str,
        from_ms: Option<u64>,
        to_ms: Option<u64>,
    ) -> Vec<Sample> {
        let buf = self.buffers.read().await;

        // Collect in-memory samples and note the oldest timestamp in the ring.
        let (mem_samples, oldest_mem_ts): (Vec<Sample>, Option<u64>) = match buf.get(tag) {
            Some(q) => {
                let oldest = q.front().map(|s| s.ts_ms);
                let filtered = q
                    .iter()
                    .filter(|s| from_ms.is_none_or(|f| s.ts_ms >= f))
                    .filter(|s| to_ms.is_none_or(|t| s.ts_ms <= t))
                    .cloned()
                    .collect();
                (filtered, oldest)
            }
            None => (Vec::new(), None),
        };
        drop(buf); // release the read lock before any SQLite I/O

        // SQLite fallback: when from_ms (or its absence, i.e. "no lower bound") is
        // older than the ring's oldest sample, prepend the gap from disk. Skip
        // only when there's no store or no in-memory samples to anchor against.
        let store_snapshot = self.store.read().await.clone();
        let samples = if let (Some(store), Some(oldest)) = (store_snapshot, oldest_mem_ts) {
            let from = from_ms.unwrap_or(0);
            if from < oldest {
                let sqlite_to = oldest.saturating_sub(1);
                let mut older = store.query_range(tag, from, sqlite_to).await;
                older.extend(mem_samples);
                older
            } else {
                mem_samples
            }
        } else {
            mem_samples
        };

        samples
    }

    /// L'ultimo campione di `tag` prima di `ts_ms`: dal buffer in RAM, o dallo
    /// store SQLite se in RAM non ce n'è uno abbastanza vecchio.
    pub async fn ultimo_prima(&self, tag: &str, ts_ms: u64) -> Option<Sample> {
        {
            let buf = self.buffers.read().await;
            if let Some(s) = buf
                .get(tag)
                .and_then(|q| q.iter().rev().find(|s| s.ts_ms < ts_ms))
            {
                return Some(s.clone());
            }
        }
        let store = self.store.read().await.clone()?;
        store.last_before(tag, ts_ms).await
    }

    /// Delete SQLite samples older than `cutoff_ms`.
    /// No-op when no SQLite store is attached.
    pub async fn prune_older_than_ms(&self, cutoff_ms: u64) {
        if let Some(store) = self.store.read().await.as_ref() {
            match store.prune_older_than_ms(cutoff_ms).await {
                Ok(n) if n > 0 => info!(rows = n, "historian: pruned old SQLite samples"),
                Ok(_) => {}
                Err(e) => warn!("historian: prune failed: {e}"),
            }
        }
    }

    /// Spawn a recorder task that subscribes to `tag_db` and records every update.
    /// Returns the JoinHandle in case the runtime wants to abort on shutdown.
    pub fn spawn_recorder(self: Arc<Self>, tag_db: Arc<TagDb>) -> tokio::task::JoinHandle<()> {
        let mut rx = tag_db.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    // Fase 1e: le foglie, non la radice — il buffer in RAM
                    // serve ai grafici, e un grafico si lega a una foglia.
                    Ok(update) => {
                        let t0 = std::time::Instant::now();
                        for (id, st) in tag_db.espandi_foglie(&update).await {
                            self.record(&id, &st).await;
                        }
                        hmi_core::prestazioni::registra("storico.anello", t0.elapsed());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("historian recorder lagged by {n}");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        })
    }
}

/// Il trend di un valore **fermo** (1-10-2026). Lo storico registra un
/// campione quando la variabile si aggiorna: se è ferma da più della finestra,
/// nella finestra non c'è niente e il grafico resta «in attesa», sul web e sul
/// pannello — il secondo difetto segnalato il 30-09-2026.
///
/// Il valore però **vale ancora**: l'ultimo registrato prima della finestra
/// (`prima`) si ripete all'inizio (`da`), e l'ultimo noto si prolunga fino alla
/// fine (`a`, già limitata ad adesso da chi chiama). Un campione già esattamente
/// sui bordi non si duplica.
///
/// A `prima` with timestamp 0 is «never received», not a value: it is not
/// repeated (29-11-2026: a 0 of 1970 drew a ramp from 0 across the window).
pub fn ancora(mut campioni: Vec<Sample>, prima: Option<Sample>, da: u64, a: u64) -> Vec<Sample> {
    if let Some(p) = prima.filter(|p| p.ts_ms > 0) {
        if campioni.first().is_none_or(|s| s.ts_ms > da) {
            campioni.insert(0, Sample { ts_ms: da, ..p });
        }
    }
    if let Some(ultimo) = campioni.last().cloned() {
        if ultimo.ts_ms < a {
            campioni.push(Sample { ts_ms: a, ..ultimo });
        }
    }
    campioni
}

#[cfg(test)]
mod test_ancora {
    use super::*;

    fn s(ts: u64, v: f64) -> Sample {
        Sample {
            ts_ms: ts,
            value: TagValue::Float(v),
            quality: TagQuality::Good,
        }
    }

    #[test]
    fn a_never_received_sample_is_not_repeated() {
        let mai = Sample {
            ts_ms: 0,
            value: TagValue::Float(0.0),
            quality: TagQuality::Uncertain,
        };
        let r = ancora(vec![s(1500, 7.0)], Some(mai), 1000, 2000);
        assert_eq!(
            r.iter().map(|x| x.ts_ms).collect::<Vec<_>>(),
            vec![1500, 2000]
        );
    }

    #[test]
    fn un_valore_fermo_da_ore_si_disegna_su_tutta_la_finestra() {
        let r = ancora(vec![], Some(s(10, 5.0)), 1000, 2000);
        assert_eq!(
            r.iter().map(|x| x.ts_ms).collect::<Vec<_>>(),
            vec![1000, 2000]
        );
        assert!(r.iter().all(|x| x.value == TagValue::Float(5.0)));
    }

    #[test]
    fn coi_campioni_nella_finestra_si_aggiungono_solo_i_bordi() {
        let r = ancora(vec![s(1500, 7.0)], Some(s(900, 5.0)), 1000, 2000);
        assert_eq!(
            r.iter()
                .map(|x| (x.ts_ms, x.value.clone()))
                .collect::<Vec<_>>(),
            vec![
                (1000, TagValue::Float(5.0)),
                (1500, TagValue::Float(7.0)),
                (2000, TagValue::Float(7.0))
            ]
        );
    }

    #[test]
    fn niente_storia_niente_invenzioni_e_niente_doppioni() {
        assert!(ancora(vec![], None, 1000, 2000).is_empty());
        let r = ancora(
            vec![s(1000, 1.0), s(2000, 2.0)],
            Some(s(500, 0.0)),
            1000,
            2000,
        );
        assert_eq!(r.len(), 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(ts: u64, v: f64) -> TagState {
        TagState {
            value: TagValue::Float(v),
            quality: TagQuality::Good,
            timestamp_ms: ts,
        }
    }

    /// The RAM ring follows a tag rename: alone it moves, with samples of the
    /// new name it merges in time order, and the new name wins on the same ts.
    #[tokio::test]
    async fn rename_tag_moves_and_merges_the_ring() {
        let h = Historian::new(100);
        h.record("a", &st(10, 1.0)).await;
        h.record("a", &st(20, 2.0)).await;
        h.rename_tag("a", "b").await;
        assert!(h.query("a", None, None).await.is_empty());
        assert_eq!(h.query("b", None, None).await.len(), 2);
        h.record("c", &st(15, 9.0)).await;
        h.record("c", &st(20, 8.0)).await;
        h.rename_tag("b", "c").await;
        let got: Vec<(u64, TagValue)> = h
            .query("c", None, None)
            .await
            .into_iter()
            .map(|x| (x.ts_ms, x.value))
            .collect();
        assert_eq!(
            got,
            [
                (10, TagValue::Float(1.0)),
                (15, TagValue::Float(9.0)),
                (20, TagValue::Float(8.0)),
            ]
        );
    }

    /// `record` resta in RAM: con uno store attaccato non scrive su disco
    /// (26-09-2026 — su disco scrive solo il registro dei datastore).
    #[tokio::test]
    async fn record_non_scrive_su_disco() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::sqlite::SqliteStore::open(dir.path().join("h.db"))
            .await
            .unwrap();
        let h = Historian::new(100);
        h.swap_store(Some(store.clone())).await;
        h.record("t", &st(10, 1.0)).await;
        h.record("t", &st(20, 1.0)).await;
        assert_eq!(h.query("t", None, None).await.len(), 2, "in RAM ci sono");
        assert_eq!(store.total_samples().await.unwrap(), 0, "su disco no");
    }

    #[tokio::test]
    async fn record_and_query() {
        let h = Historian::new(100);
        h.record("t", &st(10, 1.0)).await;
        h.record("t", &st(20, 2.0)).await;
        h.record("t", &st(30, 3.0)).await;
        let all = h.query("t", None, None).await;
        assert_eq!(all.len(), 3);
        let mid = h.query("t", Some(15), Some(25)).await;
        assert_eq!(mid.len(), 1);
        assert_eq!(mid[0].ts_ms, 20);
    }

    /// Il tratto «che oscilla» dei trend (18-10-2026): un segnale denso che alterna
    /// 0 e 100 ha media 50 in ogni secchio. Aggregato dopo la decimazione per
    /// indice, i secchi prendevano pochi campioni a passo fisso e la media saltava.
    /// Un valore mai ricevuto (la semina) non è un campione (12-11-2026).
    #[tokio::test]
    async fn la_semina_non_entra_nello_storico() {
        let h = Historian::new(100);
        let semina = TagState {
            value: TagValue::Float(0.0),
            quality: TagQuality::Uncertain,
            timestamp_ms: 0,
        };
        h.record("t", &semina).await;
        assert!(h.query("t", None, None).await.is_empty());
        h.record("t", &st(30, 3.0)).await;
        assert_eq!(h.query("t", None, None).await.len(), 1);
    }

    #[tokio::test]
    async fn i_secchi_si_calcolano_sui_campioni_interi() {
        let h = Historian::new(10_000);
        for i in 0..3_000u64 {
            h.record("t", &st(i * 100, if i % 2 == 0 { 0.0 } else { 100.0 }))
                .await;
        }
        let interi = h.query_interi("t", None, None).await;
        assert_eq!(interi.len(), 3_000);
        let secchi = aggregate_samples(&interi, 10_000);
        // Weighted by time (28-11-2026): the last sample of the series has no
        // time after it, so the last bucket is a little off 50.
        let (ultimo, prima) = secchi.split_last().expect("buckets");
        assert!((ultimo.avg - 50.0).abs() < 1.0, "{}", ultimo.avg);
        assert!(
            prima.iter().all(|b| (b.avg - 50.0).abs() < 1e-9),
            "{:?}",
            secchi.iter().map(|b| b.avg).collect::<Vec<_>>()
        );
        // La query normale resta decimata, come prima.
        assert_eq!(h.query("t", None, None).await.len(), DECIMATION_THRESHOLD);
    }

    #[tokio::test]
    async fn ring_drops_oldest() {
        let h = Historian::new(2);
        h.record("t", &st(10, 1.0)).await;
        h.record("t", &st(20, 2.0)).await;
        h.record("t", &st(30, 3.0)).await;
        let all = h.query("t", None, None).await;
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].ts_ms, 20);
        assert_eq!(all[1].ts_ms, 30);
    }

    #[tokio::test]
    async fn unknown_tag_returns_empty() {
        let h = Historian::new(10);
        assert!(h.query("nope", None, None).await.is_empty());
    }

    #[tokio::test]
    async fn unbounded_query_reaches_sqlite_past_the_ring() {
        // Ring cap of 3 wraps well before all 6 samples are written, mirroring
        // a runtime left running long enough for `max_per_tag` to roll over —
        // the reported bug: an unbounded query ("Tutto") must still see the
        // full SQLite history, not just what survives in the RAM ring.
        let store = crate::sqlite::SqliteStore::open(":memory:").await.unwrap();
        let h = Historian::with_sqlite(3, store.clone()).await.unwrap();
        // Dal 26-09-2026 su disco scrive il registro dei datastore, non
        // `record`: qui lo fa lo store a mano, e il buffer in RAM riceve gli
        // stessi campioni come dal registratore.
        for i in 0..6u64 {
            let s = st(i * 10, i as f64);
            store
                .append(
                    "t",
                    &Sample {
                        ts_ms: s.timestamp_ms,
                        value: s.value.clone(),
                        quality: s.quality.clone(),
                    },
                )
                .await;
            h.record("t", &s).await;
        }
        store.svuota().await;
        let all = h.query("t", None, None).await;
        assert_eq!(all.len(), 6);
        assert_eq!(all[0].ts_ms, 0);
        assert_eq!(all.last().unwrap().ts_ms, 50);
    }

    #[test]
    fn decimate_keeps_first_and_last() {
        let samples: Vec<Sample> = (0..100u64)
            .map(|i| Sample {
                ts_ms: i,
                value: TagValue::Float(i as f64),
                quality: TagQuality::Good,
            })
            .collect();
        let out = decimate(samples, 10);
        assert_eq!(out.len(), 10);
        assert_eq!(out[0].ts_ms, 0);
        assert_eq!(out[9].ts_ms, 99);
    }

    #[test]
    fn decimate_noop_when_under_threshold() {
        let samples: Vec<Sample> = (0..5u64)
            .map(|i| Sample {
                ts_ms: i,
                value: TagValue::Float(i as f64),
                quality: TagQuality::Good,
            })
            .collect();
        let out = decimate(samples, 10);
        assert_eq!(out.len(), 5);
    }

    #[tokio::test]
    async fn query_decimates_large_result() {
        let h = Historian::new(2_000);
        for i in 0..1_200u64 {
            h.record(
                "t",
                &TagState {
                    value: TagValue::Float(i as f64),
                    quality: TagQuality::Good,
                    timestamp_ms: i,
                },
            )
            .await;
        }
        let all = h.query("t", None, None).await;
        assert!(
            all.len() <= DECIMATION_THRESHOLD,
            "expected decimation, got {}",
            all.len()
        );
        // First and last should be preserved
        assert_eq!(all[0].ts_ms, 0);
        assert_eq!(all.last().unwrap().ts_ms, 1_199);
    }
}

// ── Aggregazione a bucket (F5.1, piano SCADA-widgets) ───────────────────────
//
// Un trend su 30 giorni scaricava TUTTI i campioni al browser (il vecchio
// `limit` troncava la coda, non decimava). L'aggregazione riduce qualunque
// finestra a ~un bucket per pixel: il client chiede `bucket_ms` e riceve per
// ogni bucket min/max/avg/first/last — la banda min/max preserva i picchi
// che una media da sola nasconderebbe.

/// Un bucket aggregato. `ts_ms` è l'inizio del bucket.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BucketSample {
    pub ts_ms: u64,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub first: f64,
    pub last: f64,
    pub count: u64,
}

fn numeric(v: &TagValue) -> Option<f64> {
    match v {
        TagValue::Float(f) => Some(*f),
        TagValue::Int(i) => Some(*i as f64),
        TagValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        TagValue::Str(_) => None,
        // Fase 1b: un array o una struttura non è un numero. Nei bucket si
        // ignora, come una stringa: il client disegna il buco invece di un
        // valore inventato. Lo storico registra le FOGLIE (Fase 1d).
        TagValue::Array(_) | TagValue::Struct(_) => None,
    }
}

/// How long a recorded value holds, waiting for the next sample: the 10
/// minutes of the history heartbeat (`registry::HEARTBEAT_MS`) plus one of
/// margin. With the history on change (28-11-2026) an unchanged value has no
/// rows until it changes or the heartbeat comes: within this time the value is
/// the one in force; past it, the data is missing (the runtime was off, or the
/// source said nothing), and the value counts only at its own instant.
pub const VALIDITA_MS: u64 = 660_000;

/// The numeric points of `samples`, in time order.
fn punti(samples: &[Sample]) -> Vec<(u64, f64)> {
    samples
        .iter()
        .filter_map(|s| numeric(&s.value).map(|v| (s.ts_ms, v)))
        .collect()
}

/// Each point with the end of the time it holds (`VALIDITA_MS`). The last
/// one holds until `fine_ultimo`, if given and within the same time.
fn tratti(
    p: &[(u64, f64)],
    fine_ultimo: Option<u64>,
) -> impl Iterator<Item = (u64, f64, u64)> + '_ {
    p.iter().enumerate().map(move |(i, &(t, v))| {
        let dopo = p.get(i + 1).map(|&(dopo, _)| dopo).or(fine_ultimo);
        let fine = match dopo {
            Some(dopo) if dopo > t && dopo - t <= VALIDITA_MS => dopo,
            _ => t,
        };
        (t, v, fine)
    })
}

/// The values of a tag in `[from, to)`, each with the time it holds: start,
/// value, end, cut to the window. `samples` is in time order and can start
/// before `from`: the last sample before the window gives the value in force
/// at its start. A point that holds no time (the next sample is farther than
/// `VALIDITA_MS`) has `end == start`. The reports compute their measures on
/// these (plan docs/archive/2026-12-15-report-a-sezioni.md).
pub fn segments_in(samples: &[Sample], from: u64, to: u64) -> Vec<(u64, f64, u64)> {
    let p = punti(samples);
    tratti(&p, Some(to))
        .filter_map(|(t, v, end)| {
            let inside = t >= from && t < to;
            let (start, stop) = (t.max(from), end.min(to));
            if !inside && stop <= start {
                return None;
            }
            Some((start, v, stop.max(start)))
        })
        .collect()
}

/// Min, max, mean, deviation and number of samples of a tag in `[da, a)`,
/// **weighted by time** (plan docs/archive/2026-11-28-sigkill-allo-stop.md,
/// decision of the maintainer of 28-11-2026). Each value counts for the time it
/// held. `samples` is in time order and can start before `da`: the last sample
/// before the window gives the value in force at its start. Without any time
/// held (only isolated points) the mean is the plain mean of the points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatTempo {
    pub min: f64,
    pub max: f64,
    pub media: f64,
    pub deviazione: f64,
    /// Samples recorded inside the window.
    pub campioni: u64,
    /// Time of the window covered by a value in force.
    pub coperto_ms: u64,
}

pub fn statistiche_nel_tempo(samples: &[Sample], da: u64, a: u64) -> Option<StatTempo> {
    let p = punti(samples);
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut w, mut wv, mut wv2) = (0f64, 0f64, 0f64);
    let (mut n, mut sv, mut sv2) = (0u64, 0f64, 0f64);
    for (t, v, fine) in tratti(&p, Some(a)) {
        let dentro = t >= da && t < a;
        let (inizio, termine) = (t.max(da), fine.min(a));
        let dura = termine.saturating_sub(inizio);
        if !dentro && dura == 0 {
            continue;
        }
        min = min.min(v);
        max = max.max(v);
        if dentro {
            n += 1;
            sv += v;
            sv2 += v * v;
        }
        let d = dura as f64;
        w += d;
        wv += v * d;
        wv2 += v * v * d;
    }
    if !min.is_finite() {
        return None;
    }
    let (media, quad) = if w > 0.0 {
        (wv / w, wv2 / w)
    } else {
        (sv / n as f64, sv2 / n as f64)
    };
    Some(StatTempo {
        min,
        max,
        media,
        deviazione: (quad - media * media).max(0.0).sqrt(),
        campioni: n,
        coperto_ms: w as u64,
    })
}

/// The measures of one trace between two markers of the trend, `[from, to]`
/// (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T3). The
/// cases are in `tests/fixtures/trend-measures.json`, section `compute`.
///
/// `samples` is in time order and can start before `from`: the last sample
/// before the interval gives the value in force at `from`. The rules:
/// - a value holds until the next sample, within `VALIDITA_MS`; the last one
///   until `to`, within the same time;
/// - a Bad sample closes the value before it and holds nothing (a gap);
///   Uncertain counts as good (the maintainer, 11-12-2026);
/// - a sample that is not a number (a string) is not there;
/// - the mean and the integral are weighted by time; with only isolated
///   points the mean is their plain mean, and there is no integral;
/// - an on/off trace (all the good samples are `Bool`) has the time on and
///   the switches, and no delta, integral or slope.
///
/// The `tag` of the result is empty: the caller writes it.
pub fn measures_between(samples: &[Sample], from: u64, to: u64) -> Measures {
    // Each usable sample: its time and its value, `None` for a Bad one.
    let points: Vec<(u64, Option<f64>)> = samples
        .iter()
        .filter_map(|s| {
            let v = numeric(&s.value);
            if s.quality == TagQuality::Bad {
                Some((s.ts_ms, None))
            } else {
                v.map(|v| (s.ts_ms, Some(v)))
            }
        })
        .collect();
    let mut good = samples
        .iter()
        .filter(|s| s.quality != TagQuality::Bad && numeric(&s.value).is_some())
        .peekable();
    let boolean = good.peek().is_some() && good.all(|s| matches!(s.value, TagValue::Bool(_)));
    // Where the value of point `i` stops holding.
    let end_of = |i: usize| {
        let t = points[i].0;
        let next = points.get(i + 1).map(|p| p.0).unwrap_or(to);
        if next > t && next - t <= VALIDITA_MS {
            next
        } else {
            t
        }
    };
    let value_at = |at: u64| {
        let i = points.iter().rposition(|p| p.0 <= at)?;
        let v = points[i].1?;
        (points[i].0 == at || end_of(i) >= at).then_some(v)
    };

    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut w, mut wv) = (0f64, 0f64);
    let (mut n, mut sum) = (0u64, 0f64);
    let mut on_ms = 0u64;
    for (i, &(t, v)) in points.iter().enumerate() {
        let Some(v) = v else { continue };
        let inside = t >= from && t <= to;
        let held = end_of(i).min(to).saturating_sub(t.max(from));
        if !inside && held == 0 {
            continue;
        }
        min = min.min(v);
        max = max.max(v);
        if inside {
            n += 1;
            sum += v;
        }
        w += held as f64;
        wv += v * held as f64;
        if v != 0.0 {
            on_ms += held;
        }
    }
    let mut switches = 0u64;
    let mut before: Option<f64> = None;
    for &(t, v) in &points {
        let Some(v) = v else { continue };
        if t > from && t <= to && before.is_some_and(|b| b != v) {
            switches += 1;
        }
        before = Some(v);
    }

    let found = min.is_finite();
    let (value_from, value_to) = (value_at(from), value_at(to));
    let delta = match (value_from, value_to) {
        (Some(a), Some(b)) if !boolean => Some(b - a),
        _ => None,
    };
    let hours = to.saturating_sub(from) as f64 / 3_600_000.0;
    Measures {
        tag: String::new(),
        boolean,
        samples: samples
            .iter()
            .filter(|s| s.ts_ms >= from && s.ts_ms <= to)
            .count() as u64,
        covered_ms: w as u64,
        value_from,
        value_to,
        delta,
        min: found.then_some(min),
        max: found.then_some(max),
        mean: if w > 0.0 {
            Some(wv / w)
        } else {
            (n > 0).then(|| sum / n as f64)
        },
        integral_h: (!boolean && w > 0.0).then(|| wv / 3_600_000.0),
        slope_per_h: delta.filter(|_| hours > 0.0).map(|d| d / hours),
        on_ms: boolean.then_some(on_ms),
        switches: boolean.then_some(switches),
    }
}

/// Aggrega `samples` (ordinati per ts crescente) in bucket di `bucket_ms`.
/// I campioni non numerici (stringhe) vengono ignorati.
///
/// From 28-11-2026 the mean is **weighted by time**, and a bucket with no
/// samples inside, but under a value still in force (`VALIDITA_MS`), takes that
/// value with `count` 0: with the history on change an unchanged value has no
/// rows. A bucket with no value in force does not appear (the client draws the
/// gap instead of inventing data).
pub fn aggregate_samples(samples: &[Sample], bucket_ms: u64) -> Vec<BucketSample> {
    if bucket_ms == 0 {
        return Vec::new();
    }
    // Per bucket: the sample, plus the time-weighted sums.
    struct Acc {
        b: BucketSample,
        w: f64,
        wv: f64,
        sv: f64,
    }
    let mut out: Vec<Acc> = Vec::new();
    let tocca = |out: &mut Vec<Acc>, inizio: u64, v: f64, dura: u64, punto: bool| {
        if !matches!(out.last(), Some(a) if a.b.ts_ms == inizio) {
            out.push(Acc {
                b: BucketSample {
                    ts_ms: inizio,
                    min: v,
                    max: v,
                    avg: v,
                    first: v,
                    last: v,
                    count: 0,
                },
                w: 0.0,
                wv: 0.0,
                sv: 0.0,
            });
        }
        let a = out.last_mut().expect("just pushed");
        a.b.min = a.b.min.min(v);
        a.b.max = a.b.max.max(v);
        a.b.last = v;
        a.w += dura as f64;
        a.wv += v * dura as f64;
        if punto {
            a.b.count += 1;
            a.sv += v;
        }
    };
    let p = punti(samples);
    for (t, v, fine) in tratti(&p, None) {
        let mut inizio = t;
        let mut punto = true;
        loop {
            let secchio = inizio - inizio % bucket_ms;
            let limite = (secchio + bucket_ms).min(fine.max(inizio));
            tocca(&mut out, secchio, v, limite - inizio, punto);
            punto = false;
            if limite >= fine {
                break;
            }
            inizio = limite;
        }
    }
    out.into_iter()
        .map(|mut a| {
            a.b.avg = if a.w > 0.0 {
                a.wv / a.w
            } else if a.b.count > 0 {
                a.sv / a.b.count as f64
            } else {
                a.b.first
            };
            a.b
        })
        .collect()
}

#[cfg(test)]
mod aggregate_tests {
    use super::*;
    use hmi_core::TagQuality;

    fn s(ts_ms: u64, v: f64) -> Sample {
        Sample {
            ts_ms,
            value: TagValue::Float(v),
            quality: TagQuality::Good,
        }
    }

    #[test]
    fn bucket_min_max_avg() {
        let samples = vec![
            s(0, 10.0),
            s(400, 20.0),
            s(900, 30.0),
            s(1000, 5.0),
            s(1500, 15.0),
        ];
        let b = aggregate_samples(&samples, 1000);
        assert_eq!(b.len(), 2);
        assert_eq!(
            (b[0].ts_ms, b[0].min, b[0].max, b[0].count),
            (0, 10.0, 30.0, 3)
        );
        // Weighted by time (28-11-2026): 10 for 400 ms, 20 for 500, 30 for 100.
        assert!((b[0].avg - 17.0).abs() < 1e-9, "{}", b[0].avg);
        assert_eq!((b[0].first, b[0].last), (10.0, 30.0));
        assert_eq!(
            (b[1].ts_ms, b[1].min, b[1].max, b[1].count),
            (1000, 5.0, 15.0, 2)
        );
    }

    #[test]
    fn un_valore_in_vigore_riempie_i_bucket_senza_campioni() {
        // With the history on change: 1.0 holds from 0 to 10 s.
        let mut samples = vec![s(0, 1.0), s(10_000, 2.0)];
        samples.push(Sample {
            ts_ms: 10_100,
            value: TagValue::Str("x".into()),
            quality: TagQuality::Good,
        });
        let b = aggregate_samples(&samples, 1000);
        assert_eq!(
            b.len(),
            11,
            "the buckets in between take the value in force"
        );
        assert_eq!((b[5].ts_ms, b[5].avg, b[5].count), (5_000, 1.0, 0));
        assert_eq!(b[10].count, 1, "la stringa non conta");
        assert_eq!(b[10].avg, 2.0);
    }

    #[test]
    fn oltre_la_validita_il_buco_resta() {
        // More than `VALIDITA_MS` without samples: the data is missing.
        let samples = vec![s(0, 1.0), s(VALIDITA_MS + 1, 2.0)];
        let b = aggregate_samples(&samples, 60_000);
        assert_eq!(b.len(), 2, "no bucket in between");
    }

    #[test]
    fn statistiche_pesate_sul_tempo() {
        // 10 from before the window holds until 1000, then 20 until 4000.
        let samples = vec![s(0, 10.0), s(1_000, 20.0)];
        let st = statistiche_nel_tempo(&samples, 500, 4_000).expect("values in force");
        assert_eq!(
            (st.min, st.max, st.campioni, st.coperto_ms),
            (10.0, 20.0, 1, 3_500)
        );
        // 10 for 500 ms, 20 for 3000 ms.
        assert!((st.media - (10.0 * 500.0 + 20.0 * 3_000.0) / 3_500.0).abs() < 1e-9);
        // A window with no samples, under a value in force: the value.
        let ferma = statistiche_nel_tempo(&[s(0, 7.0), s(600_000, 7.0)], 100_000, 200_000)
            .expect("in force");
        assert_eq!(
            (ferma.media, ferma.campioni, ferma.coperto_ms),
            (7.0, 0, 100_000)
        );
        // The last value holds until the end of the window, within VALIDITA_MS.
        let ultimo = statistiche_nel_tempo(&[s(0, 1.0)], 10, 20).expect("in force");
        assert_eq!((ultimo.media, ultimo.coperto_ms), (1.0, 10));
        // Past VALIDITA_MS nothing is in force: no statistics.
        assert!(statistiche_nel_tempo(&[s(0, 1.0)], VALIDITA_MS + 10, VALIDITA_MS + 20).is_none());
    }

    #[test]
    fn bucket_zero_non_panica() {
        assert!(aggregate_samples(&[s(0, 1.0)], 0).is_empty());
    }
}

// ── Merge XY a riempimento (F5.3x/T-70, piano SCADA-widgets) ────────────────
//
// Un `xy_plot` accoppia due tag storicizzati indipendentemente — cadenze
// diverse, nessun timestamp in comune garantito. Non è un join: è un merge a
// riempimento (forward-fill), lo stesso comportamento che il live ha già
// implicitamente (si legge sempre "l'ultimo valore noto" di entrambi i tag),
// esteso allo storico.

/// Un punto XY accoppiato per riempimento. `ts_ms` è l'istante dell'evento che
/// lo ha generato (un campione di X o di Y, non necessariamente di entrambi).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct XyPoint {
    pub ts_ms: u64,
    pub x: f64,
    pub y: f64,
}

/// Unisce `x_samples` e `y_samples` (ciascuna ordinata per `ts_ms` crescente,
/// come restituito da `Historian::query`) in punti XY a riempimento: a ogni
/// evento di una delle due serie, il punto usa l'ultimo valore noto
/// dell'altra. Campioni non numerici (stringhe) sono ignorati, come in
/// `aggregate_samples`. **Nessun punto prima che entrambe le serie abbiano
/// almeno un campione** — riempire prima significherebbe inventare un valore
/// che il tag non ha mai avuto.
pub fn merge_xy(x_samples: &[Sample], y_samples: &[Sample]) -> Vec<XyPoint> {
    let mut out = Vec::new();
    let (mut ix, mut iy) = (0usize, 0usize);
    let (mut last_x, mut last_y): (Option<f64>, Option<f64>) = (None, None);

    while ix < x_samples.len() || iy < y_samples.len() {
        let next_x_ts = x_samples.get(ix).map(|s| s.ts_ms);
        let next_y_ts = y_samples.get(iy).map(|s| s.ts_ms);

        // Evento più vecchio fra i due prossimi campioni; a parità di
        // timestamp si avanzano entrambi insieme, così un punto solo porta
        // già i due valori aggiornati invece di due punti identici in x/y.
        let take_x = match (next_x_ts, next_y_ts) {
            (Some(tx), Some(ty)) => tx <= ty,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => unreachable!("il ciclo si ferma quando entrambe sono esaurite"),
        };
        let take_y = match (next_x_ts, next_y_ts) {
            (Some(tx), Some(ty)) => ty <= tx,
            (None, Some(_)) => true,
            _ => false,
        };

        let ts_ms = if take_x { next_x_ts } else { next_y_ts }.unwrap();
        let mut updated = false;

        if take_x {
            if let Some(v) = numeric(&x_samples[ix].value) {
                last_x = Some(v);
                updated = true;
            }
            ix += 1;
        }
        if take_y {
            if let Some(v) = numeric(&y_samples[iy].value) {
                last_y = Some(v);
                updated = true;
            }
            iy += 1;
        }

        // Un campione non numerico (stringa) non produce un punto proprio:
        // non è successo niente di rappresentabile, come in `aggregate_samples`.
        if updated {
            if let (Some(x), Some(y)) = (last_x, last_y) {
                out.push(XyPoint { ts_ms, x, y });
            }
        }
    }

    out
}

#[cfg(test)]
mod merge_xy_tests {
    use super::*;
    use hmi_core::TagQuality;

    fn s(ts_ms: u64, v: f64) -> Sample {
        Sample {
            ts_ms,
            value: TagValue::Float(v),
            quality: TagQuality::Good,
        }
    }

    #[test]
    fn cadenze_diverse_riempie_col_valore_noto() {
        // X si muove spesso, Y quasi ferma: ogni evento di X deve portare
        // l'ultimo Y noto, non un valore interpolato o inventato.
        let x = vec![s(0, 1.0), s(10, 2.0), s(20, 3.0)];
        let y = vec![s(5, 100.0)];
        let out = merge_xy(&x, &y);
        // Il campione di x a ts=0 precede il primo campione di y: nessun
        // punto finché anche y non ha un valore.
        assert_eq!(out.len(), 3, "solo dopo il primo campione di y");
        assert_eq!(
            out[0],
            XyPoint {
                ts_ms: 5,
                x: 1.0,
                y: 100.0
            }
        );
        assert_eq!(
            out[1],
            XyPoint {
                ts_ms: 10,
                x: 2.0,
                y: 100.0
            }
        );
        assert_eq!(
            out[2],
            XyPoint {
                ts_ms: 20,
                x: 3.0,
                y: 100.0
            }
        );
    }

    #[test]
    fn nessun_punto_prima_che_entrambe_abbiano_un_campione() {
        let x = vec![s(0, 1.0), s(10, 2.0)];
        let y = vec![s(50, 9.0)];
        let out = merge_xy(&x, &y);
        assert_eq!(
            out.len(),
            1,
            "i due campioni di x prima di y non producono punti fantasma"
        );
        assert_eq!(out[0].ts_ms, 50);
    }

    #[test]
    fn timestamp_uguali_producono_un_solo_punto() {
        let x = vec![s(0, 1.0), s(10, 2.0)];
        let y = vec![s(0, 5.0), s(10, 6.0)];
        let out = merge_xy(&x, &y);
        assert_eq!(
            out.len(),
            2,
            "un evento simultaneo di x e y è un punto solo, non due"
        );
        assert_eq!(
            out[0],
            XyPoint {
                ts_ms: 0,
                x: 1.0,
                y: 5.0
            }
        );
        assert_eq!(
            out[1],
            XyPoint {
                ts_ms: 10,
                x: 2.0,
                y: 6.0
            }
        );
    }

    #[test]
    fn stringhe_ignorate_come_in_aggregate_samples() {
        let x = vec![
            s(0, 1.0),
            Sample {
                ts_ms: 5,
                value: TagValue::Str("boh".into()),
                quality: TagQuality::Good,
            },
            s(10, 2.0),
        ];
        let y = vec![s(0, 9.0)];
        let out = merge_xy(&x, &y);
        assert_eq!(
            out.len(),
            2,
            "il campione stringa non genera un punto proprio"
        );
        assert_eq!(
            out[1],
            XyPoint {
                ts_ms: 10,
                x: 2.0,
                y: 9.0
            }
        );
    }

    #[test]
    fn serie_vuote_non_producono_niente() {
        assert!(merge_xy(&[], &[]).is_empty());
        assert!(merge_xy(&[s(0, 1.0)], &[]).is_empty());
    }
}

#[cfg(test)]
mod measures_tests {
    use super::*;

    #[derive(Deserialize)]
    struct Fixture {
        compute: Vec<ComputeCase>,
    }

    #[derive(Deserialize)]
    struct ComputeCase {
        name: String,
        from_ms: u64,
        to_ms: u64,
        /// `[ts_ms, value, quality]`; the value is a number or a bool.
        samples: Vec<(u64, serde_json::Value, String)>,
        measures: Measures,
    }

    fn sample((ts_ms, v, q): &(u64, serde_json::Value, String)) -> Sample {
        Sample {
            ts_ms: *ts_ms,
            value: match v {
                serde_json::Value::Bool(b) => TagValue::Bool(*b),
                serde_json::Value::String(s) => TagValue::Str(s.clone()),
                n => TagValue::Float(n.as_f64().expect("a number")),
            },
            quality: match q.as_str() {
                "Good" => TagQuality::Good,
                "Bad" => TagQuality::Bad,
                "Uncertain" => TagQuality::Uncertain,
                other => panic!("unknown quality {other}"),
            },
        }
    }

    fn close(a: Option<f64>, b: Option<f64>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
            (None, None) => true,
            _ => false,
        }
    }

    #[test]
    fn the_compute_cases_of_the_fixture() {
        let fx: Fixture = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/trend-measures.json"
        ))
        .unwrap();
        assert!(!fx.compute.is_empty());
        for k in fx.compute {
            let samples: Vec<Sample> = k.samples.iter().map(sample).collect();
            let got = measures_between(&samples, k.from_ms, k.to_ms);
            let want = &k.measures;
            let name = &k.name;
            assert_eq!(got.boolean, want.boolean, "{name}: boolean");
            assert_eq!(got.samples, want.samples, "{name}: samples");
            assert_eq!(got.covered_ms, want.covered_ms, "{name}: covered_ms");
            assert_eq!(got.on_ms, want.on_ms, "{name}: on_ms");
            assert_eq!(got.switches, want.switches, "{name}: switches");
            for (field, g, w) in [
                ("value_from", got.value_from, want.value_from),
                ("value_to", got.value_to, want.value_to),
                ("delta", got.delta, want.delta),
                ("min", got.min, want.min),
                ("max", got.max, want.max),
                ("mean", got.mean, want.mean),
                ("integral_h", got.integral_h, want.integral_h),
                ("slope_per_h", got.slope_per_h, want.slope_per_h),
            ] {
                assert!(close(g, w), "{name}: {field} is {g:?}, expected {w:?}");
            }
        }
    }
}
