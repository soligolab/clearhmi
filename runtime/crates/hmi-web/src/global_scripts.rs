//! Supervisor for global Python scripts defined in `project.yaml`.
//!
//! Each enabled `GlobalScriptDef` gets a dedicated tokio task whose lifecycle
//! is tied to a `CancellationToken`. `GlobalScriptSupervisor::stop()` cancels
//! all tasks (fire-and-forget — tasks will terminate asynchronously).
//!
//! The supervisor is wrapped in `Arc` so it is cheaply cloneable alongside
//! the rest of `AppState`.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::time::{sleep, Duration};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

use hmi_core::{GlobalScriptDef, ScriptTrigger, TagDb, TagValue, TagWriteBus};
use hmi_pyscript::{Engine as PyEngine, FunctionsRegistry};

/// Cheap clone handle for the running script supervisor.
///
/// One token per script (13-12-2026, the hot deploy): [`Self::reconcile`]
/// keeps alive a script that did not change, with its `state`, and restarts
/// only the scripts that changed. Before, there was one token for all, and
/// every change stopped every script.
#[derive(Clone)]
pub struct GlobalScriptSupervisor {
    cancel: CancellationToken,
    running: Arc<std::sync::Mutex<HashMap<String, Running>>>,
    ctx: Arc<Ctx>,
}

/// One script task: the definition it runs, as JSON, and its token.
struct Running {
    fingerprint: String,
    cancel: CancellationToken,
}

/// What every script task gets.
struct Ctx {
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    telegram_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
    functions: FunctionsRegistry,
    functions_engine: PyEngine,
}

/// What [`GlobalScriptSupervisor::reconcile`] did, by script id.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ScriptChanges {
    /// Not changed: the task goes on, with its `state`.
    pub kept: Vec<String>,
    /// Changed: the old task stops, a new one starts.
    pub restarted: Vec<String>,
    /// New or switched on.
    pub started: Vec<String>,
    /// Removed or switched off.
    pub stopped: Vec<String>,
}

/// The key of each enabled script: its id, with `#2`, `#3`… on a repeated id,
/// so two scripts with the same id do not share a task.
pub(crate) fn script_keys(scripts: &[GlobalScriptDef]) -> Vec<(String, &GlobalScriptDef)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for script in scripts.iter().filter(|s| s.enabled) {
        let n = seen.entry(script.id.clone()).or_insert(0);
        *n += 1;
        let key = if *n == 1 {
            script.id.clone()
        } else {
            format!("{}#{n}", script.id)
        };
        out.push((key, script));
    }
    out
}

/// The trigger and the code of a script as JSON: two equal fingerprints mean
/// the same script, so its task can go on. The description is not in it: a
/// new description does not restart a script.
pub(crate) fn script_fingerprint(script: &GlobalScriptDef) -> String {
    serde_json::to_string(&(&script.trigger, &script.code)).unwrap_or_default()
}

impl GlobalScriptSupervisor {
    /// Spawn tasks for all enabled scripts in `scripts`. `telegram_tx`, when
    /// present, backs the `send_telegram(text)` binding inside each script.
    /// `functions` (T-69 fase C) backs `functions.run(name, **kwargs)` — le
    /// funzioni di progetto chiamabili in-process da uno script globale,
    /// senza passare da `POST /api/script/run/:name`.
    ///
    /// `functions_engine` (T-69, corretto in questa sessione) è l'Engine
    /// CANONICO — `AppState.py`, lo stesso che un pulsante o
    /// `POST /api/script/run/:name` usano — su cui `functions.run(...)`
    /// esegue davvero la funzione chiamata. Ogni script qui sotto ha un
    /// Engine PRIVATO tutto suo (per `now_ms()`/`state` propri): senza
    /// puntarlo al canonico, una funzione richiamata da `functions.run`
    /// finiva sullo stato isolato dell'Engine dello script chiamante, mai
    /// condiviso né con un pulsante né con un altro script.
    pub fn start(
        scripts: Vec<GlobalScriptDef>,
        db: Arc<TagDb>,
        bus: Arc<TagWriteBus>,
        telegram_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
        functions: FunctionsRegistry,
        functions_engine: PyEngine,
    ) -> Self {
        let sup = Self {
            cancel: CancellationToken::new(),
            running: Arc::new(std::sync::Mutex::new(HashMap::new())),
            ctx: Arc::new(Ctx {
                db,
                bus,
                telegram_tx,
                functions,
                functions_engine,
            }),
        };
        sup.reconcile(&scripts);
        sup
    }

    /// Brings the running tasks in line with `scripts`. A script with the
    /// same definition keeps its task; a changed one restarts; a new one
    /// starts; a removed or switched-off one stops. A «Startup» script that
    /// did not change does not run again.
    pub fn reconcile(&self, scripts: &[GlobalScriptDef]) -> ScriptChanges {
        let mut changes = ScriptChanges::default();
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        let keys = script_keys(scripts);
        let wanted: std::collections::HashSet<&str> =
            keys.iter().map(|(k, _)| k.as_str()).collect();
        let gone: Vec<String> = running
            .keys()
            .filter(|k| !wanted.contains(k.as_str()))
            .cloned()
            .collect();
        for key in gone {
            if let Some(r) = running.remove(&key) {
                r.cancel.cancel();
            }
            changes.stopped.push(key);
        }
        for script in scripts.iter().filter(|s| !s.enabled) {
            debug!(id = %script.id, "global script disabled, skipping");
        }
        for (key, script) in keys {
            let fingerprint = script_fingerprint(script);
            match running.get(&key) {
                Some(r) if r.fingerprint == fingerprint && !r.cancel.is_cancelled() => {
                    changes.kept.push(key);
                    continue;
                }
                Some(r) => {
                    r.cancel.cancel();
                    changes.restarted.push(key.clone());
                }
                None => changes.started.push(key.clone()),
            }
            let cancel = self.cancel.child_token();
            self.spawn(script, cancel.clone());
            running.insert(
                key,
                Running {
                    fingerprint,
                    cancel,
                },
            );
        }
        changes
    }

    fn spawn(&self, script: &GlobalScriptDef, cancel: CancellationToken) {
        let ctx = &self.ctx;
        let py = PyEngine::new(ctx.db.clone(), ctx.bus.clone());
        py.set_telegram_sink(ctx.telegram_tx.clone());
        py.set_functions_registry(Some(ctx.functions.clone()));
        py.set_functions_engine(Some(ctx.functions_engine.clone()));
        let db = ctx.db.clone();
        let id = script.id.clone();
        let trigger = script.trigger.clone();
        let code = script.code.clone();
        tokio::spawn(async move {
            info!(id = %id, ?trigger, "global script task starting");
            run_script_task(id, trigger, code, py, db, cancel).await;
        });
    }

    /// Cancel all script tasks (non-blocking; tasks stop asynchronously).
    pub fn stop(&self) {
        self.cancel.cancel();
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

async fn run_script_task(
    id: String,
    trigger: ScriptTrigger,
    code: String,
    py: PyEngine,
    db: Arc<TagDb>,
    cancel: CancellationToken,
) {
    // Vive quanto il task, cioè quanto lo script: è lì che si accumulano i
    // fallimenti consecutivi da strozzare.
    let mut throttle = FailureThrottle::default();
    match trigger {
        ScriptTrigger::Startup => {
            exec_once(&id, &code, &py, &mut throttle).await;
        }

        ScriptTrigger::Interval {
            interval_s,
            interval_ms,
        } => {
            // T-69 fase B: `interval_ms`, quando presente, vince su
            // `interval_s` — additivo, non una migrazione. Pavimento a 50ms:
            // sotto quella soglia l'overhead di spawn_blocking+GIL rende la
            // cadenza comunque inaffidabile, non è un limite arbitrario.
            let dur = match interval_ms {
                Some(ms) => Duration::from_millis(ms.max(50)),
                None => Duration::from_secs(interval_s.max(1)),
            };
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = sleep(dur) => {
                        exec_once(&id, &code, &py, &mut throttle).await;
                    }
                }
            }
        }

        ScriptTrigger::Cron { schedule } => {
            // Q34: l'espressione si legge **una volta**, prima del ciclo, e se
            // non si capisce il task finisce qui con un errore a log. Prima il
            // parser scartava in silenzio ciò che non sapeva leggere: il campo
            // diventava un insieme vuoto, nessun istante combaciava, e il task
            // restava in piedi a ricontrollare ogni ora per sempre — script
            // schedulato, task vivo, e mai una riga che dicesse perché non
            // partiva.
            let (cron, problemi) = crate::cron::analizza(&schedule);
            for p in &problemi {
                match p.gravita {
                    crate::cron::Gravita::Errore => error!(
                        script = %id, schedule = %schedule, campo = p.campo,
                        "cron non valido: {} — {}", p.messaggio, p.suggerimento
                    ),
                    crate::cron::Gravita::Avviso => warn!(
                        script = %id, schedule = %schedule, campo = p.campo,
                        "cron sospetto: {} — {}", p.messaggio, p.suggerimento
                    ),
                }
            }
            let Some(cron) = cron else {
                error!(script = %id, schedule = %schedule,
                    "lo script NON viene schedulato: l'espressione cron non è utilizzabile");
                return;
            };

            // L'ora è quella del pannello (10-11-2026): il cron si legge sul
            // quadrante di `chrono::Local`, cambio d'ora compreso (vedi
            // `cron.rs`). Fino alla 2.26.0-rc.11 era UTC.
            let mut obiettivo = cron.prossimo(&chrono::Local::now());
            if obiettivo.is_none() {
                warn!(script = %id, schedule = %schedule,
                    "l'espressione cron non ha nessuna esecuzione: lo script non partirà");
            }
            loop {
                let adesso = chrono::Utc::now();
                let attesa = match obiettivo {
                    Some(t) if t <= adesso => {
                        let ritardo = (adesso - t).num_seconds();
                        if ritardo <= RITARDO_MASSIMO_S {
                            exec_once(&id, &code, &py, &mut throttle).await;
                        } else {
                            warn!(script = %id, schedule = %schedule, ritardo_s = ritardo,
                                "esecuzione saltata: l'orologio è andato avanti oltre l'ora prevista");
                        }
                        // Dopo `t`, non dopo adesso: se `exec_once` è durato a
                        // lungo, la prossima la si cerca comunque da lì, e quelle
                        // già passate cadono nel ramo qui sopra (e si saltano se
                        // troppo vecchie).
                        obiettivo = cron.prossimo(&t.with_timezone(&chrono::Local));
                        continue;
                    }
                    Some(t) => (t - adesso).to_std().unwrap_or_default().min(SONNO_MASSIMO),
                    None => SONNO_MASSIMO,
                };
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = sleep(attesa) => {
                        // L'orologio può essere tornato indietro mentre si
                        // dormiva: ci si rifà da adesso, e se l'obiettivo è
                        // ancora quello niente cambia.
                        let ora = chrono::Local::now();
                        if obiettivo.is_none_or(|t| t > ora.with_timezone(&chrono::Utc)) {
                            obiettivo = cron.prossimo(&ora);
                        }
                    }
                }
            }
        }

        ScriptTrigger::TagChange { tag, edge } => {
            let mut rx = db.subscribe();
            let mut last_val: Option<TagValue> = db.get(&tag).await.map(|s| s.value);

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    result = rx.recv() => {
                        match result {
                            Ok(update) if update.id == tag => {
                                let new_val = update.state.value.clone();
                                let fire = should_fire_on_edge(&edge, &last_val, &new_val);
                                last_val = Some(new_val);
                                if fire {
                                    exec_once(&id, &code, &py, &mut throttle).await;
                                }
                            }
                            Ok(_) => {}
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                                warn!(id = %id, lagged = n, "global script missed tag updates");
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                error!(id = %id, "tag broadcast channel closed; stopping script");
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    info!(id = %id, "global script task stopped");
}

/// Quante volte di fila uno script ha fallito, e con quale errore.
///
/// Serve perché uno script rotto su un intervallo di 1 s produce **172.800
/// righe al giorno** — due per tick, un WARN dal motore Python e un ERROR da
/// qui — tutte identiche. È successo davvero: un progetto con un `import` che
/// la sandbox del dispositivo blocca riempiva il pannello di log dell'IDE al
/// punto da nascondere tutto il resto (2026-08-28).
///
/// Un errore ripetuto all'infinito non è più informazione del primo: dice la
/// stessa cosa, e sommergendo le altre righe ne toglie.
#[derive(Default)]
pub(crate) struct FailureThrottle {
    consecutivi: u64,
    ultimo: String,
}

impl FailureThrottle {
    /// `Some(n)` se questo fallimento va registrato, col numero d'ordine.
    ///
    /// Un errore **diverso** si stampa sempre: è una notizia nuova, e tacerla
    /// perché il conteggio è "in mezzo" a una progressione nasconderebbe
    /// proprio il cambiamento che interessa.
    fn da_registrare(&mut self, errore: &str) -> Option<u64> {
        if errore != self.ultimo {
            self.ultimo = errore.to_string();
            self.consecutivi = 1;
            return Some(1);
        }
        self.consecutivi += 1;
        // Potenze di due: 10.000 fallimenti costano 14 righe invece di 10.000,
        // e ognuna dice a che punto siamo. Stessa regola di `lvgl_log.rs`.
        self.consecutivi
            .is_power_of_two()
            .then_some(self.consecutivi)
    }

    /// Quanti fallimenti si erano accumulati prima che tornasse a funzionare.
    fn azzera(&mut self) -> u64 {
        let n = std::mem::take(&mut self.consecutivi);
        self.ultimo.clear();
        n
    }
}

async fn exec_once(id: &str, code: &str, py: &PyEngine, throttle: &mut FailureThrottle) {
    let t0 = std::time::Instant::now();
    exec_once_(id, code, py, throttle).await;
    hmi_core::prestazioni::registra(&format!("script.{id}"), t0.elapsed());
}

async fn exec_once_(id: &str, code: &str, py: &PyEngine, throttle: &mut FailureThrottle) {
    // T-69: `id` è l'identità che tiene `uptime_ms()`/`delta_ms()`/`state`
    // per QUESTO script — stabile perché ogni script globale abilitato ha un
    // proprio `PyEngine` (vedi `GlobalScriptSupervisor::start`), quindi la
    // mappa interna dell'engine ha comunque una sola voce qui.
    match py.execute(code.to_owned(), id).await {
        Ok(out) => {
            // La guarigione va detta: con i fallimenti strozzati, senza questa
            // riga non ci sarebbe modo di sapere che lo script è tornato a
            // funzionare — si vedrebbe solo il log smettere di lamentarsi, che
            // somiglia troppo a "ho smesso di guardare".
            let falliti = throttle.azzera();
            if falliti > 0 {
                info!(id = %id, falliti, "lo script è tornato a funzionare");
            }
            // Il testo dei `print` lo scrive già il motore, col nome dello
            // script (`execute_with_args`): una seconda riga qui lo raddoppiava.
            if !out.stderr.is_empty() {
                warn!(id = %id, stderr = %out.stderr.trim_end(), "global script stderr");
            }
        }
        Err(e) => {
            if let Some(n) = throttle.da_registrare(&e) {
                if n == 1 {
                    error!(id = %id, error = %e, "global script execution failed");
                } else {
                    error!(id = %id, error = %e, consecutivi = n,
                           "global script execution failed (le occorrenze intermedie non sono registrate)");
                }
            }
        }
    }
}

/// Returns true when an edge condition is met.
fn should_fire_on_edge(edge: &str, prev: &Option<TagValue>, curr: &TagValue) -> bool {
    match edge {
        "any" => true,
        "rising" => {
            let was_false = prev.as_ref().map(is_falsy).unwrap_or(true);
            was_false && !is_falsy(curr)
        }
        "falling" => {
            let was_true = prev.as_ref().map(|v| !is_falsy(v)).unwrap_or(false);
            was_true && is_falsy(curr)
        }
        other => {
            warn!(edge = %other, "unknown edge type for global script; defaulting to 'any'");
            true
        }
    }
}

fn is_falsy(v: &TagValue) -> bool {
    match v {
        TagValue::Bool(b) => !b,
        TagValue::Int(i) => *i == 0,
        TagValue::Float(f) => *f == 0.0,
        TagValue::Str(s) => s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false"),
        // Fase 1b: un array vuoto e una struttura senza campi sono «falsi»,
        // come in Python — è lì che questo valore finisce.
        TagValue::Array(a) => a.is_empty(),
        TagValue::Struct(m) => m.is_empty(),
    }
}

// ── Il cron sta in `crate::cron` ──────────────────────────────────────────────
//
// Qui c'erano `parse_field`, `parse_cron`, `matches_cron`, `seconds_until_next`
// e `days_to_ymd`. Sono andati in `cron.rs` perché le stesse regole erano
// scritte **anche** in `validate.rs` (`cron_rilievi`), e due elenchi che devono
// andare d'accordo prima o poi non ci vanno: fino al 2026-09-03 il validatore
// diceva «questo cron non capisce `*/n`», vero allora e falso appena il parser
// li ha imparati. Ora la sintassi è definita in un posto solo.

/// Il ciclo non dorme più di così, anche se la prossima esecuzione è lontana:
/// l'orologio del pannello può cambiare sotto (NTP all'avvio, l'ora rimessa a
/// mano), e un sonno lungo calcolato sull'orologio di prima partirebbe all'ora
/// sbagliata. Un ricalcolo al minuto costa niente.
const SONNO_MASSIMO: Duration = Duration::from_secs(60);

/// Un'esecuzione mancata da più di così non si recupera: succede quando
/// l'orologio salta avanti (il pannello si accende col 1970 e NTP lo porta a
/// oggi), e far partire «alle 7» un comando alle 11 è peggio che saltarlo.
const RITARDO_MASSIMO_S: i64 = 120;

// ─────────────────────────────────────────────────────────────────────────────

impl std::fmt::Debug for GlobalScriptSupervisor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GlobalScriptSupervisor")
    }
}

#[cfg(test)]
mod reconcile_tests {
    use super::*;

    fn script(id: &str, code: &str) -> GlobalScriptDef {
        GlobalScriptDef {
            id: id.into(),
            trigger: ScriptTrigger::Interval {
                interval_s: 3600,
                interval_ms: None,
            },
            code: code.into(),
            description: None,
            enabled: true,
        }
    }

    fn supervisor(scripts: &[GlobalScriptDef]) -> GlobalScriptSupervisor {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        GlobalScriptSupervisor::start(
            scripts.to_vec(),
            db.clone(),
            bus.clone(),
            None,
            Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            PyEngine::new(db, bus),
        )
    }

    /// The hot deploy (13-12-2026): an unchanged script keeps its task, a
    /// changed one restarts, a new one starts, a removed one stops.
    #[tokio::test]
    async fn only_the_changed_scripts_restart() {
        let sup = supervisor(&[
            script("a", "x = 1"),
            script("b", "y = 1"),
            script("c", "z = 1"),
        ]);
        let token_a = sup.running.lock().unwrap()["a"].cancel.clone();
        let mut a_new_description = script("a", "x = 1");
        a_new_description.description = Some("new text".into());
        let changes = sup.reconcile(&[
            a_new_description,
            script("b", "y = 2"),
            script("d", "w = 1"),
        ]);
        assert_eq!(changes.kept, ["a"]);
        assert_eq!(changes.restarted, ["b"]);
        assert_eq!(changes.started, ["d"]);
        assert_eq!(changes.stopped, ["c"]);
        assert!(!token_a.is_cancelled(), "the task of «a» goes on");
        sup.stop();
        assert!(token_a.is_cancelled());
    }

    #[tokio::test]
    async fn a_switched_off_script_stops_and_a_repeated_id_gets_its_own_task() {
        let sup = supervisor(&[script("a", "x = 1"), script("a", "x = 2")]);
        assert_eq!(sup.running.lock().unwrap().len(), 2);
        let mut off = script("a", "x = 1");
        off.enabled = false;
        let changes = sup.reconcile(&[off, script("a", "x = 2")]);
        // The second «a» is now the first enabled one: its key is «a».
        assert_eq!(changes.restarted, ["a"]);
        assert_eq!(changes.stopped, ["a#2"]);
        sup.stop();
    }
}
