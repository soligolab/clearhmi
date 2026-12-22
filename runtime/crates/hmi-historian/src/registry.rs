//! `DatastoreRegistry` — routes tag writes to the correct backend.
//!
//! Loaded once at startup from `Project::datastores`. Each tag with `history =
//! true` is routed to its `datastore_id` (or the first configured datastore).
//! Deadband and minimum-interval filtering are applied per-tag before persisting.
//!
//! The registry is `Arc`-wrapped by the caller; `spawn_recorder` takes an `Arc<Self>`.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use hmi_core::{Project, TagId};
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::backend::{DatastoreBackend, DatastoreStats};
use crate::Sample;

// ── Per-tag filter state ──────────────────────────────────────────────────────

/// An unchanged value is written again after this time, so a trend always has
/// points (maintainer, 28-11-2026: «su cambio + 10 min»).
const HEARTBEAT_MS: u64 = 600_000;

struct TagFilter {
    deadband: Option<f64>,
    min_interval_ms: Option<u64>,
    last_value: Option<f64>,
    last_ts_ms: u64,
    /// Value, quality and time of the last sample written.
    written: Option<(hmi_core::TagValue, hmi_core::TagQuality, u64)>,
    /// The last sample held back because it was the same as `written`. When the
    /// value changes it is written first, so the trend keeps its step shape.
    held: Option<Sample>,
}

impl TagFilter {
    fn new(deadband: Option<f64>, min_interval_ms: Option<u64>) -> Self {
        Self {
            deadband,
            min_interval_ms,
            last_value: None,
            last_ts_ms: 0,
            written: None,
            held: None,
        }
    }

    /// The samples to write for an update: none, the update, or the held
    /// sample and the update (plan docs/archive/2026-11-28-sigkill-allo-stop.md,
    /// decision 3). Deadband and minimum interval come first, as before; then a
    /// sample with the same value and quality as the last one written is held
    /// back, unless `HEARTBEAT_MS` has passed. On the TC620 the serial number,
    /// a text that never changes, made 43,000 rows a day.
    fn decide(&mut self, sample: &Sample) -> Vec<Sample> {
        if !self.should_record(sample) {
            return Vec::new();
        }
        let same = self
            .written
            .as_ref()
            .is_some_and(|(v, q, _)| *v == sample.value && *q == sample.quality);
        if same {
            let recent = self
                .written
                .as_ref()
                .is_some_and(|(_, _, ts)| sample.ts_ms.saturating_sub(*ts) < HEARTBEAT_MS);
            if recent {
                self.held = Some(sample.clone());
                return Vec::new();
            }
            // The heartbeat: the held sample is older than this one.
            self.held = None;
        }
        let mut out = Vec::with_capacity(2);
        if let Some(h) = self.held.take() {
            out.push(h);
        }
        self.written = Some((sample.value.clone(), sample.quality.clone(), sample.ts_ms));
        out.push(sample.clone());
        out
    }

    /// Returns true if the sample should be recorded (passes deadband + interval).
    fn should_record(&mut self, sample: &Sample) -> bool {
        // Minimum interval check.
        if let Some(min_ms) = self.min_interval_ms {
            if sample.ts_ms.saturating_sub(self.last_ts_ms) < min_ms {
                return false;
            }
        }
        // Deadband check (numeric values only).
        if let Some(db) = self.deadband {
            if let Some(last_v) = self.last_value {
                let current = match &sample.value {
                    hmi_core::TagValue::Float(v) => *v,
                    hmi_core::TagValue::Int(v) => *v as f64,
                    hmi_core::TagValue::Bool(v) => {
                        if *v {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    hmi_core::TagValue::Str(_)
                    | hmi_core::TagValue::Array(_)
                    | hmi_core::TagValue::Struct(_) => {
                        // Stringhe e compositi: si registra sempre, non c'è una
                        // banda morta che abbia senso.
                        self.last_ts_ms = sample.ts_ms;
                        return true;
                    }
                };
                if (current - last_v).abs() < db {
                    return false;
                }
                self.last_value = Some(current);
            } else {
                // First sample — always record, seed last_value.
                self.last_value = match &sample.value {
                    hmi_core::TagValue::Float(v) => Some(*v),
                    hmi_core::TagValue::Int(v) => Some(*v as f64),
                    hmi_core::TagValue::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
                    hmi_core::TagValue::Str(_)
                    | hmi_core::TagValue::Array(_)
                    | hmi_core::TagValue::Struct(_) => None,
                };
            }
        }
        self.last_ts_ms = sample.ts_ms;
        true
    }
}

// ── Per-tag routing entry ─────────────────────────────────────────────────────

struct TagRoute {
    datastore_idx: usize,
    filter: TagFilter,
}

/// The route table from the project tag definitions.
fn build_routes(
    project: &Project,
    backends: &[(String, DatastoreBackend)],
) -> HashMap<TagId, TagRoute> {
    // Fase 1e (22-09-2026): un'**istanza** non si registra intera — lo
    // storico tiene scalari, e Postgres ha una colonna numerica. Si
    // registrano le sue **foglie**, con l'id di percorso. L'interruttore
    // `history` sta sulla **radice** (scelta del maintainer): acceso,
    // entrano tutte le foglie; il tipo può escluderne una con
    // `history: false` sul membro, e vale per tutte le istanze. Banda
    // morta e intervallo minimo vengono dal membro, se li dichiara.
    //
    // Phase C2 (02-12-2026): `member_history` on the instance wins over the
    // member, both ways. With `history` off on the root, only the leaves
    // switched on there are recorded.
    let mut routes = HashMap::new();
    for tag in &project.tags {
        let accese_qui = tag
            .member_history
            .as_ref()
            .is_some_and(|m| m.values().any(|v| *v));
        if !tag.history && !accese_qui {
            continue;
        }
        let datastore_idx = if let Some(ref id) = tag.datastore_id {
            backends.iter().position(|(bid, _)| bid == id).unwrap_or(0)
        } else {
            0
        };
        let foglie = match hmi_core::Forma::da_tag(tag, &project.types) {
            Ok(Some(forma)) => forma.foglie(&tag.id, &project.types),
            _ => Vec::new(),
        };
        if foglie.is_empty() {
            if !tag.history {
                continue;
            }
            routes.insert(
                tag.id.clone(),
                TagRoute {
                    datastore_idx,
                    filter: TagFilter::new(tag.history_deadband, tag.history_min_interval_ms),
                },
            );
            continue;
        }
        for f in foglie {
            let (dal_tipo, deadband, intervallo) = match &f.membro {
                Some(m) => (m.history, m.history_deadband, m.history_min_interval_ms),
                None => (true, tag.history_deadband, tag.history_min_interval_ms),
            };
            let registra = registra_foglia(tag, &f.percorso, dal_tipo);
            if !registra {
                continue;
            }
            routes.insert(
                f.percorso,
                TagRoute {
                    datastore_idx,
                    filter: TagFilter::new(deadband, intervallo),
                },
            );
        }
    }
    routes
}

/// Whether a leaf is recorded (phase C2): the instance's `member_history`
/// first, then the root's `history` together with the member's.
pub fn registra_foglia(tag: &hmi_core::TagDef, percorso: &str, dal_tipo: bool) -> bool {
    match tag
        .member_history
        .as_ref()
        .and_then(|m| m.get(tag.percorso_relativo(percorso)))
    {
        Some(v) => *v,
        None => tag.history && dal_tipo,
    }
}

// ── Registry ─────────────────────────────────────────────────────────────────

pub struct DatastoreRegistry {
    backends: Vec<(String, DatastoreBackend)>, // (id, backend)
    routes: RwLock<HashMap<TagId, TagRoute>>,
    /// Il registratore è già partito: `spawn_recorder` non ne avvia un secondo.
    /// Fino al 26-09-2026 all'avvio con `--project` ne partivano due (uno da
    /// `apply_loaded_project`, uno da `main.rs`) sullo stesso registro.
    registratore_avviato: AtomicBool,
    /// Il registro è stato sostituito (progetto chiuso o riaperto): il suo
    /// registratore si ferma al prossimo aggiornamento. Prima restava vivo per
    /// sempre, e aprendo un progetto dopo l'altro i registratori si accumulavano.
    chiuso: AtomicBool,
}

impl DatastoreRegistry {
    /// Build the registry from the project datastores list.
    /// Returns `None` when `project.datastores` is empty (caller falls back to
    /// the legacy `Historian` path).
    pub async fn from_project(
        project: &Project,
        project_dir: &Path,
    ) -> anyhow::Result<Option<Arc<Self>>> {
        if project.datastores.is_empty() {
            return Ok(None);
        }

        let mut backends = Vec::new();
        for ds in &project.datastores {
            match DatastoreBackend::from_config(&ds.backend, project_dir).await {
                Ok(b) => {
                    info!(id = %ds.id, kind = b.kind_str(), "datastore: backend initialized");
                    backends.push((ds.id.clone(), b));
                }
                Err(e) => {
                    warn!(id = %ds.id, "datastore: backend init failed: {e}");
                    return Err(e);
                }
            }
        }

        let routes = build_routes(project, &backends);

        Ok(Some(Arc::new(Self {
            backends,
            routes: RwLock::new(routes),
            registratore_avviato: AtomicBool::new(false),
            chiuso: AtomicBool::new(false),
        })))
    }

    /// Rebuilds the route table from the project tags, after a save of the
    /// tags or of the types. Before 27-11-2026 the routes came only from the
    /// project open: a renamed tag, or a new tag with `history: true`, did not
    /// record until the project opened again. A route that stays with the same
    /// datastore and the same filter keeps its filter state.
    pub async fn update_routes(&self, project: &Project) {
        let mut new_routes = build_routes(project, &self.backends);
        let mut routes = self.routes.write().await;
        for (id, route) in new_routes.iter_mut() {
            if let Some(old) = routes.remove(id) {
                if old.datastore_idx == route.datastore_idx
                    && old.filter.deadband == route.filter.deadband
                    && old.filter.min_interval_ms == route.filter.min_interval_ms
                {
                    *route = old;
                }
            }
        }
        *routes = new_routes;
    }

    /// The tags that have a route (history on), in no given order.
    pub async fn routed_tags(&self) -> Vec<TagId> {
        self.routes.read().await.keys().cloned().collect()
    }

    /// Applies the pending tag renames on each backend (plan
    /// `2026-11-27-cambio-di-nome-del-progetto`, part C). An error on one
    /// backend does not stop the others: the entries stay pending there, and
    /// the next open tries again. Returns the number of entries applied.
    pub async fn apply_tag_renames(&self, renames: &[hmi_core::project::TagRename]) -> usize {
        if renames.is_empty() {
            return 0;
        }
        let mut total = 0;
        for (id, backend) in &self.backends {
            let t0 = std::time::Instant::now();
            match backend.apply_tag_renames(renames).await {
                Ok(o) if o.deferred => {
                    info!(datastore = %id, "tag renames: legacy migration runs, retry at next open");
                }
                Ok(o) => {
                    total += o.applied;
                    if o.applied > 0 {
                        info!(
                            datastore = %id,
                            applied = o.applied,
                            ms = t0.elapsed().as_millis() as u64,
                            "tag renames: applied to the history"
                        );
                    }
                }
                Err(e) => {
                    warn!(datastore = %id, "tag renames: not applied, retry at next open: {e:#}");
                }
            }
        }
        total
    }

    /// Record a sample.  Applies deadband/interval filter and routes to the
    /// correct backend. No-op for tags not in the route table (history disabled).
    pub async fn record(&self, tag_id: &str, sample: &Sample) {
        if never_received(sample) {
            return;
        }
        let mut routes = self.routes.write().await;
        let Some(route) = routes.get_mut(tag_id) else {
            return;
        };
        let samples = route.filter.decide(sample);
        if samples.is_empty() {
            return;
        }
        let idx = route.datastore_idx;
        drop(routes);
        if let Some((_, backend)) = self.backends.get(idx) {
            for s in &samples {
                backend.record(tag_id, s).await;
            }
        }
    }

    /// Query a tag's history from its assigned backend.
    pub async fn query(
        &self,
        tag_id: &str,
        from_ms: Option<u64>,
        to_ms: Option<u64>,
    ) -> Vec<Sample> {
        let routes = self.routes.read().await;
        let idx = routes.get(tag_id).map(|r| r.datastore_idx).unwrap_or(0);
        drop(routes);
        match self.backends.get(idx) {
            Some((_, b)) => b.query(tag_id, from_ms, to_ms).await,
            None => vec![],
        }
    }

    /// Test a backend by id. Returns Ok(description) or error.
    pub async fn test_backend(&self, id: &str) -> anyhow::Result<String> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.test().await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Stats for a single backend.
    pub async fn backend_stats(&self, id: &str) -> Option<DatastoreStats> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => Some(b.stats().await),
            None => None,
        }
    }

    /// Stats for all backends. Returns `(id, stats)` pairs.
    pub async fn all_stats(&self) -> Vec<(String, DatastoreStats)> {
        let mut out = Vec::new();
        for (id, b) in &self.backends {
            out.push((id.clone(), b.stats().await));
        }
        out
    }

    /// Purge a specific backend. Returns rows deleted.
    pub async fn purge_backend(
        &self,
        id: &str,
        retention_rows: Option<u64>,
        retention_days: Option<u64>,
    ) -> anyhow::Result<u64> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.purge(retention_rows, retention_days).await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Ciò che `purge_backend` cancellerebbe, senza cancellare niente.
    pub async fn anteprima_backend(
        &self,
        id: &str,
        retention_rows: Option<u64>,
        retention_days: Option<u64>,
    ) -> anyhow::Result<crate::ritenzione::Anteprima> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.anteprima(retention_rows, retention_days).await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Export raw samples from a specific backend.
    pub async fn export_backend(
        &self,
        id: &str,
        tags: &[String],
        from_ms: Option<u64>,
        to_ms: Option<u64>,
    ) -> anyhow::Result<Vec<(String, Vec<Sample>)>> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => Ok(b.export(tags, from_ms, to_ms).await),
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Tag con campioni nel backend indicato.
    pub async fn list_backend_tags(&self, id: &str) -> anyhow::Result<Vec<String>> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.tags().await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Cancella lo storico di un tag nel backend indicato.
    pub async fn delete_backend_tag(&self, id: &str, tag: &str) -> anyhow::Result<u64> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.delete_tag(tag).await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// `VACUUM` sul backend indicato. Ritorna (byte prima, byte dopo).
    pub async fn vacuum_backend(&self, id: &str) -> anyhow::Result<(u64, u64)> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.vacuum().await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// `SqliteStore::pulisci_storico` sul backend indicato, con i tag
    /// storicizzati di questo progetto (le rotte: foglie comprese). Solo SQLite.
    pub async fn pulisci_storico_backend(
        &self,
        id: &str,
        anteprima: bool,
    ) -> anyhow::Result<crate::sqlite::EsitoPulizia> {
        let tenere: Vec<String> = self.routes.read().await.keys().cloned().collect();
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, crate::backend::DatastoreBackend::Sqlite(b))) => {
                b.store().pulisci_storico(tenere, anteprima).await
            }
            Some(_) => anyhow::bail!("la pulizia dello storico vale solo per SQLite"),
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Return a list of all configured backend ids.
    pub fn backend_ids(&self) -> Vec<String> {
        self.backends.iter().map(|(id, _)| id.clone()).collect()
    }

    /// Path del file database del backend indicato (solo SQLite).
    pub fn backend_db_path(&self, id: &str) -> Option<std::path::PathBuf> {
        self.backends
            .iter()
            .find(|(bid, _)| bid == id)
            .and_then(|(_, b)| b.db_path().ok())
    }

    /// Copia consistente (point-in-time, via `VACUUM INTO`) del database del
    /// backend indicato in `dest`. Solo SQLite.
    pub async fn download_backend(&self, id: &str, dest: &Path) -> anyhow::Result<()> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.download_to(dest).await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Sostituisce il file database del backend indicato con `bytes` (backup
    /// automatico del precedente, nessun hot-swap della connessione live —
    /// serve un riavvio). Ritorna il path del backup creato.
    pub async fn replace_backend_file(
        &self,
        id: &str,
        bytes: Vec<u8>,
    ) -> anyhow::Result<std::path::PathBuf> {
        match self.backends.iter().find(|(bid, _)| bid == id) {
            Some((_, b)) => b.replace_file(bytes).await,
            None => anyhow::bail!("datastore '{id}' not found"),
        }
    }

    /// Return the SqliteStore of the first SQLite backend (clone is cheap — Arc-backed).
    /// Used by open_project to give the global Historian the per-project store.
    pub fn primary_sqlite_store(&self) -> Option<crate::sqlite::SqliteStore> {
        for (_, backend) in &self.backends {
            if let crate::backend::DatastoreBackend::Sqlite(b) = backend {
                return Some(b.store().clone());
            }
        }
        None
    }

    /// Ferma il registratore di questo registro (al prossimo aggiornamento).
    /// Da chiamare quando il registro viene sostituito o tolto.
    pub fn chiudi(&self) {
        self.chiuso.store(true, Ordering::SeqCst);
    }

    /// Scrive subito i campioni in coda su tutti i datastore che ne tengono
    /// una, e torna quanti ne ha scritti (27-10-2026). Va chiamata **prima**
    /// di `chiudi` quando il progetto cambia, e allo spegnimento ordinato: la
    /// coda vive nello store, e nessuno la svuota al posto nostro.
    pub async fn svuota(&self) -> usize {
        let mut quanti = 0;
        for (_, b) in &self.backends {
            quanti += b.svuota().await;
        }
        quanti
    }

    /// Spawn a recorder task that subscribes to `tag_db` and routes every update.
    ///
    /// Una volta sola per registro: una seconda chiamata non avvia niente. Il
    /// task finisce quando il registro è `chiudi`-uso o il `TagDb` si chiude.
    pub fn spawn_recorder(
        self: Arc<Self>,
        tag_db: Arc<hmi_core::TagDb>,
    ) -> tokio::task::JoinHandle<()> {
        if self.registratore_avviato.swap(true, Ordering::SeqCst) {
            return tokio::spawn(async {});
        }
        let mut rx = tag_db.subscribe();
        tokio::spawn(async move {
            loop {
                if self.chiuso.load(Ordering::SeqCst) {
                    break;
                }
                match rx.recv().await {
                    Ok(_) if self.chiuso.load(Ordering::SeqCst) => break,
                    Ok(update) => {
                        // Fase 1e: l'aggiornamento di una radice composita si
                        // espande nelle sue foglie, che sono scalari e hanno
                        // ognuna la sua qualità. Per un tag piatto
                        // `espandi_foglie` ritorna l'aggiornamento stesso.
                        let t0 = std::time::Instant::now();
                        for (id, st) in tag_db.espandi_foglie(&update).await {
                            let sample = Sample {
                                ts_ms: st.timestamp_ms,
                                value: st.value,
                                quality: st.quality,
                            };
                            self.record(&id, &sample).await;
                        }
                        hmi_core::prestazioni::registra("storico.coda", t0.elapsed());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("datastore recorder lagged by {n}");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        })
    }
}
/// A sample with timestamp 0 is «never received» (`TagDb::semina` seeds every
/// tag so at project open), not a reading: it does not go to disk
/// (29-11-2026). `Historian::record` drops it from the RAM ring since
/// 12-11-2026, but this path wrote it to SQLite, and the trend anchored a 0
/// of 1970 at the start of the window (collaudo of the dev.9 on the TC620).
pub(crate) fn never_received(sample: &Sample) -> bool {
    sample.ts_ms == 0
}

#[cfg(test)]
mod su_cambio_tests {
    use super::*;
    use hmi_core::{TagQuality, TagValue};

    fn s(ts_ms: u64, v: f64, q: TagQuality) -> Sample {
        Sample {
            ts_ms,
            value: TagValue::Float(v),
            quality: q,
        }
    }

    fn ts(out: &[Sample]) -> Vec<u64> {
        out.iter().map(|x| x.ts_ms).collect()
    }

    #[test]
    fn a_never_received_sample_is_not_a_reading() {
        assert!(never_received(&s(0, 0.0, TagQuality::Uncertain)));
        assert!(never_received(&s(0, 5.0, TagQuality::Good)));
        assert!(!never_received(&s(1, 0.0, TagQuality::Uncertain)));
    }

    #[test]
    fn the_same_value_is_held_and_written_before_a_change() {
        let mut f = TagFilter::new(None, None);
        assert_eq!(ts(&f.decide(&s(0, 1.0, TagQuality::Good))), vec![0]);
        assert!(f.decide(&s(2_000, 1.0, TagQuality::Good)).is_empty());
        assert!(f.decide(&s(4_000, 1.0, TagQuality::Good)).is_empty());
        // A change: the last held sample first, then the new one (a step).
        assert_eq!(
            ts(&f.decide(&s(6_000, 2.0, TagQuality::Good))),
            vec![4_000, 6_000]
        );
        // A change with nothing held: only the new one.
        assert_eq!(ts(&f.decide(&s(8_000, 3.0, TagQuality::Good))), vec![8_000]);
    }

    #[test]
    fn a_quality_change_is_a_change() {
        let mut f = TagFilter::new(None, None);
        f.decide(&s(0, 1.0, TagQuality::Good));
        assert_eq!(ts(&f.decide(&s(2_000, 1.0, TagQuality::Bad))), vec![2_000]);
    }

    #[test]
    fn an_unchanged_value_is_written_again_after_ten_minutes() {
        let mut f = TagFilter::new(None, None);
        f.decide(&s(0, 1.0, TagQuality::Good));
        assert!(f
            .decide(&s(HEARTBEAT_MS - 1, 1.0, TagQuality::Good))
            .is_empty());
        // The heartbeat writes only itself, not the held sample before it.
        assert_eq!(
            ts(&f.decide(&s(HEARTBEAT_MS, 1.0, TagQuality::Good))),
            vec![HEARTBEAT_MS]
        );
        assert!(f
            .decide(&s(HEARTBEAT_MS + 2_000, 1.0, TagQuality::Good))
            .is_empty());
    }

    #[test]
    fn text_values_too() {
        let mut f = TagFilter::new(None, None);
        let t = |ts_ms: u64, v: &str| Sample {
            ts_ms,
            value: TagValue::Str(v.into()),
            quality: TagQuality::Good,
        };
        assert_eq!(f.decide(&t(0, "SN123")).len(), 1);
        assert!(f.decide(&t(2_000, "SN123")).is_empty());
    }

    #[test]
    fn the_deadband_still_comes_first() {
        let mut f = TagFilter::new(Some(1.0), None);
        f.decide(&s(0, 10.0, TagQuality::Good));
        // Inside the deadband: not written, and not held either.
        assert!(f.decide(&s(2_000, 10.5, TagQuality::Good)).is_empty());
        assert_eq!(
            ts(&f.decide(&s(4_000, 12.0, TagQuality::Good))),
            vec![4_000]
        );
    }
}

#[cfg(test)]
mod foglie_tests {
    use super::*;
    use hmi_core::Project;

    fn progetto() -> Project {
        serde_yaml::from_str(
            r#"
meta: { name: p, version: "1" }
types:
  - id: Motore
    members:
      - { name: velocita, data_type: f32, history_deadband: 0.5 }
      - { name: marcia, data_type: bool }
      - { name: nome, data_type: string(8), history: false }
tags:
  - { id: motore1, type_ref: Motore, history: true }
  - { id: motore2, type_ref: Motore, history: false }
  - { id: piatto, data_type: f64, history: true, history_deadband: 2.0 }
sources: []
alarms: []
datastores:
  - { id: default, label: d, backend: { kind: sqlite, path: "h.db" } }
"#,
        )
        .unwrap()
    }

    /// Fase 1e: si registrano le FOGLIE, con l'interruttore sulla radice e i
    /// parametri dal membro. Una radice composita non entra intera: lo storico
    /// tiene scalari, e Postgres ha una colonna numerica.
    #[tokio::test]
    async fn le_rotte_dello_storico_sono_per_foglia() {
        let dir = tempfile::tempdir().unwrap();
        let reg = DatastoreRegistry::from_project(&progetto(), dir.path())
            .await
            .unwrap()
            .expect("registro");
        let mut ids: Vec<String> = reg.routes.read().await.keys().cloned().collect();
        ids.sort();
        assert_eq!(
            ids,
            [
                "motore1.marcia".to_string(),
                "motore1.velocita".to_string(),
                "piatto".to_string(),
            ],
            "motore2 ha lo storico spento; `nome` è escluso dal tipo; la radice non c'è"
        );
        // la banda morta viene dal membro, non dalla radice
        let routes = reg.routes.read().await;
        assert_eq!(routes["motore1.velocita"].filter.deadband, Some(0.5));
        assert_eq!(routes["motore1.marcia"].filter.deadband, None);
        assert_eq!(routes["piatto"].filter.deadband, Some(2.0));
    }

    /// Un registratore solo per registro, e si ferma alla chiusura (26-09-2026:
    /// prima all'avvio con `--project` ne partivano due, e aprendo un progetto
    /// dopo l'altro quelli vecchi restavano vivi).
    #[tokio::test]
    async fn un_registratore_solo_e_si_ferma_alla_chiusura() {
        let dir = tempfile::tempdir().unwrap();
        let reg = DatastoreRegistry::from_project(&progetto(), dir.path())
            .await
            .unwrap()
            .expect("registro");
        let db = Arc::new(hmi_core::TagDb::new(64));
        let _uno = reg.clone().spawn_recorder(db.clone());
        let secondo = reg.clone().spawn_recorder(db.clone());
        secondo.await.unwrap(); // il secondo finisce subito: non ha avviato niente
        let store = reg.primary_sqlite_store().unwrap();
        // Dal 27-10-2026 i campioni aspettano in coda: qui li si vuole contare
        // subito, quindi ogni conteggio chiede prima la scrittura.
        let conta = || async {
            store.svuota().await;
            store.total_samples().await.unwrap()
        };

        db.set(
            "piatto".into(),
            hmi_core::TagValue::Float(1.0),
            hmi_core::TagQuality::Good,
        )
        .await;
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert_eq!(conta().await, 1, "un campione, non due");

        reg.chiudi();
        db.set(
            "piatto".into(),
            hmi_core::TagValue::Float(50.0),
            hmi_core::TagQuality::Good,
        )
        .await;
        db.set(
            "piatto".into(),
            hmi_core::TagValue::Float(90.0),
            hmi_core::TagQuality::Good,
        )
        .await;
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert_eq!(conta().await, 1, "chiuso: non registra più");
    }

    /// A tags save rebuilds the routes: a renamed tag records at once with
    /// its new name, without a new open of the project. A route that does
    /// not change keeps its filter state.
    #[tokio::test]
    async fn update_routes_follows_a_tag_rename() {
        let dir = tempfile::tempdir().unwrap();
        let reg = DatastoreRegistry::from_project(&progetto(), dir.path())
            .await
            .unwrap()
            .expect("registry");
        reg.routes
            .write()
            .await
            .get_mut("motore1.velocita")
            .unwrap()
            .filter
            .last_ts_ms = 77;
        let mut p = progetto();
        p.tags.iter_mut().find(|t| t.id == "piatto").unwrap().id = "piatto2".into();
        reg.update_routes(&p).await;
        let mut ids = reg.routed_tags().await;
        ids.sort();
        assert_eq!(ids, ["motore1.marcia", "motore1.velocita", "piatto2"]);
        assert_eq!(
            reg.routes.read().await["motore1.velocita"]
                .filter
                .last_ts_ms,
            77,
            "an unchanged route keeps its state"
        );
        let store = reg.primary_sqlite_store().unwrap();
        reg.record(
            "piatto2",
            &Sample {
                ts_ms: 1,
                value: hmi_core::TagValue::Float(1.0),
                quality: hmi_core::TagQuality::Good,
            },
        )
        .await;
        store.svuota().await;
        assert_eq!(store.distinct_tags().await.unwrap(), ["piatto2"]);
    }
}

#[cfg(test)]
mod member_history_tests {
    use super::registra_foglia;

    fn tag(yaml: &str) -> hmi_core::TagDef {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn the_instance_map_wins_over_the_member_both_ways() {
        // Phase C2 (02-12-2026).
        let t = tag("{ id: m1, data_type: float, history: true, member_history: { ingressi.ai1: false, ingressi.ai2: true } }");
        assert!(
            !registra_foglia(&t, "m1.ingressi.ai1", true),
            "off here, on in the type"
        );
        assert!(
            registra_foglia(&t, "m1.ingressi.ai2", false),
            "on here, off in the type"
        );
        assert!(
            registra_foglia(&t, "m1.ingressi.ai3", true),
            "not in the map: the rule of before"
        );
        assert!(!registra_foglia(&t, "m1.ingressi.ai3", false));
    }

    #[test]
    fn with_the_root_off_only_the_leaves_on_in_the_map() {
        let t = tag(
            "{ id: m1, data_type: float, history: false, member_history: { ingressi.ai1: true } }",
        );
        assert!(registra_foglia(&t, "m1.ingressi.ai1", false));
        assert!(!registra_foglia(&t, "m1.ingressi.ai2", true));
        let a = tag("{ id: v, data_type: float, member_history: { '[2]': true } }");
        assert!(registra_foglia(&a, "v[2]", true));
    }
}
