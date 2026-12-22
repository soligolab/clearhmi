//! Spawns and tears down source plugin tasks (Modbus TCP, MQTT) so that the
//! editor can reconfigure connections at runtime without restarting the process.
//!
//! Each `SourceDef` is mapped to one Tokio task plus a `CancellationToken`.
//! `reload(new_sources)` diffs the supervisor's current map against the new
//! list and:
//!   - stops sources whose id no longer appears,
//!   - stops + respawns sources whose config has changed (compared as JSON),
//!   - starts brand-new sources.
//!
//! Stopping a source unregisters all its tags from `TagWriteBus` so writes
//! to those tags fall back to the direct `TagDb` path (or 503 if the bus
//! was the only path).

use hmi_core::now_ms;
use hmi_core::{SourceDef, TagDb, TagWriteBus};
use serde_json::Value as Json;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::{sync::Mutex, task::JoinHandle};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// How long a `reload` waits for a serial bus that lent its port to a
/// commissioning (17-12-2026, phase 5). A commissioning ends within about
/// 70 s (`LEND_WAIT` plus 60 s of steps); past this the reload goes on, the
/// bus stops, and the new one gets the port with its usual retries.
const ATTESA_PRESTITO: Duration = Duration::from_secs(90);

struct RunningSource {
    handle: JoinHandle<()>,
    cancel: CancellationToken,
    /// JSON-serialised config, used to detect "same id, different config".
    config_json: Json,
    /// Tag ids registered on the write bus for this source — released on stop.
    owned_tags: Vec<String>,
    /// Kept so the watchdog can respawn this source without needing the
    /// caller to supply the definition again.
    def: SourceDef,
    /// Opt-in staleness guard (see `MqttConfig::max_silence_secs`): if none
    /// of `owned_tags` updates within this window, the watchdog restarts
    /// the source even though its task is still running — catches a
    /// connection that reports "alive" but silently stopped producing data.
    max_silence: Option<Duration>,
}

pub struct SourceSupervisor {
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    /// Q49 — impronte TLS dei broker MQTT (TOFU), stesso principio di
    /// `certificati::store_dispositivi` per i dispositivi. Un archivio
    /// diverso (non lo stesso file): un broker e un dispositivo non sono la
    /// stessa fiducia, anche se capitassero sullo stesso host.
    pub mqtt_certificati: Arc<hmi_core::pin_tls::ImprontaStore>,
    /// Base directory under which OPC-UA cert keypairs are persisted.
    /// The plugin appends `<source-id>/` so multiple OPC-UA sources keep
    /// distinct identities. Updated when a project opens/closes via
    /// `set_pki_root`.
    opcua_pki_root: tokio::sync::RwLock<std::path::PathBuf>,
    sources: Mutex<HashMap<String, RunningSource>>,
    /// Lo stato di ogni sorgente e dei suoi dispositivi (04-10-2026), per il
    /// pallino nell'albero della Configurazione: `GET /api/sources/stato`.
    pub stato: Arc<hmi_core::stato_sorgenti::StatoSorgenti>,
    /// Le sorgenti non registrano write-back. Vero sulle **istanze IDE**.
    ///
    /// Un IDE apre il progetto per poterlo modificare, non per governare
    /// l'impianto: un portatile nella LAN giusta comandava ferro vero — nel
    /// caso che l'ha fatto scoprire, quattro tapparelle Shelly — senza che
    /// nessuno l'avesse chiesto e senza che niente lo dicesse. Che non
    /// succedesse era merito del broker irraggiungibile, non del codice.
    sola_lettura: std::sync::atomic::AtomicBool,
    /// Il container di un progetto **nel cloud** (`--auth-delegata`, 25-10-2026,
    /// piano `docs/archive/2026-10-25-impianto-dal-dispositivo.md`): lì le
    /// sorgenti non partono. L'impianto lo tocca il pannello collegato, e dal
    /// VPS un broker di casa non si vede — CasaDemo andava in timeout ogni
    /// 5 s su tutte e quattro le sorgenti MQTT. Vale per ogni tipo, `host`
    /// compreso: nel cloud misurerebbe il VPS.
    nel_cloud: std::sync::atomic::AtomicBool,
    /// Q33: l'acquisizione è **armata**? Falso solo dopo uno Stop esplicito
    /// dell'operatore, e fino al successivo Avvia.
    ///
    /// Prima «fermo» non era uno stato: era l'effetto momentaneo di un
    /// `reload(vec![])`. Chi fermava l'impianto per lavorare in sicurezza e poi
    /// salvava una modifica alle Sorgenti lo **riavviava senza volerlo**, perché
    /// `PUT /api/project/sources` chiama `reload(sources)` e non aveva modo di
    /// sapere che qualcuno aveva fermato tutto. La sola indicazione era il
    /// pallino in testata che tornava verde. Valeva per tutti i percorsi che
    /// ricaricano — deploy, import, upload ZIP, apertura progetto — quindi non
    /// era un caso singolo.
    ///
    /// **Non persistito, di proposito**: al riavvio del processo si riparte
    /// armati, che è il default sicuro per un impianto. Un impianto che resta
    /// fermo dopo un riavvio senza che nessuno l'abbia chiesto è peggio di uno
    /// che riparte.
    ///
    /// Vive qui e non in `AppState` perché il posto dove va rispettato è
    /// `reload`, ed è l'unico modo di coprire anche i chiamanti che non esistono
    /// ancora — la stessa ragione per cui la guardia dei doppi supervisori sta
    /// dentro `start_project_services` e non nei suoi chiamanti.
    armed: std::sync::atomic::AtomicBool,
    /// The ids of the sources the project keeps switched off (`enabled:
    /// false`, 21-11-2026): not started, their `.disponibile` false.
    disabled: std::sync::Mutex<Vec<String>>,
    /// Of those, the ones with an expected absence (17-12-2026): their
    /// `.expected_absence` is false. A source switched off is «off», not «at
    /// rest».
    disabled_with_absence: std::sync::Mutex<Vec<String>>,
}

impl SourceSupervisor {
    pub fn new(
        db: Arc<TagDb>,
        bus: Arc<TagWriteBus>,
        mqtt_certificati: Arc<hmi_core::pin_tls::ImprontaStore>,
    ) -> Arc<Self> {
        let this = Self::without_loops(db, bus, mqtt_certificati);
        let watchdog = this.clone();
        tokio::spawn(async move { watchdog.watchdog_loop().await });
        let disponibilita = this.clone();
        tokio::spawn(async move { disponibilita.disponibilita_loop().await });
        this
    }

    /// The supervisor without its two loops: [`Self::new`] starts them; a
    /// test drives the rounds by hand.
    fn without_loops(
        db: Arc<TagDb>,
        bus: Arc<TagWriteBus>,
        mqtt_certificati: Arc<hmi_core::pin_tls::ImprontaStore>,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            bus,
            mqtt_certificati,
            opcua_pki_root: tokio::sync::RwLock::new(default_pki_root()),
            sources: Mutex::new(HashMap::new()),
            stato: Arc::new(hmi_core::stato_sorgenti::StatoSorgenti::new()),
            armed: std::sync::atomic::AtomicBool::new(true),
            sola_lettura: std::sync::atomic::AtomicBool::new(false),
            nel_cloud: std::sync::atomic::AtomicBool::new(false),
            disabled: std::sync::Mutex::new(Vec::new()),
            disabled_with_absence: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Il tag `<sorgente>.disponibile` (28-10-2026, piano «chi sta dall'altra
    /// parte»): vero quando la sorgente dice di avere qualcuno dall'altra
    /// parte. Ogni 2 secondi, e si scrive **solo ai cambi** — lo storico e gli
    /// allarmi vedono una riga per transizione, non una ogni due secondi.
    ///
    /// The same round decides the expected absence of each source
    /// (17-12-2026): see [`Self::availability_round`].
    async fn disponibilita_loop(self: Arc<Self>) {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(2));
        let mut scritti = Scritti::default();
        loop {
            tick.tick().await;
            self.availability_round(&mut scritti, local_minute_of_day())
                .await;
        }
    }

    /// One round of the availability loop, at `minute` of the local day.
    ///
    /// 1. The expected absence of every running source that has one: the
    ///    rest flag the plugins read, and the tag `<source>.expected_absence`.
    ///    It goes first: an alarm on `disponibile` inhibited by it is
    ///    inhibited before `disponibile` falls, and opens no event.
    /// 2. `<source>.disponibile`, from the true state of the source.
    ///
    /// Both tags go through the same «written» check: a tag nobody declares
    /// goes away at every save of the project, and comes back only thanks to
    /// it.
    async fn availability_round(&self, scritti: &mut Scritti, minute: u16) {
        // Un salvataggio del progetto ricostruisce l'archivio dei tag, e
        // questi — che nessuno dichiara — spariscono. «Già scritto» vale
        // solo se il tag c'è ancora: senza questo controllo restavano
        // assenti fino al cambio di stato successivo, e con loro gli
        // allarmi di disponibilità e la disponibilità pubblicata su MQTT
        // (trovato col tutorial del manuale, T07, 03-11-2026).
        // Since 17-12-2026 «still there» also means «still with the value we
        // wrote»: a project opened again seeds a declared tag as uncertain,
        // and a close and an open within 2 s left it so.
        scritti.forget_changed(&self.db).await;

        let (con_assenza, senza): (Vec<(String, hmi_core::ExpectedAbsence)>, Vec<String>) = {
            let map = self.sources.lock().await;
            let con = map
                .iter()
                .filter_map(|(id, r)| r.def.expected_absence().map(|a| (id.clone(), a.clone())))
                .collect();
            let senza = map
                .iter()
                .filter(|(_, r)| r.def.expected_absence().is_none())
                .map(|(id, _)| id.clone())
                .collect();
            (con, senza)
        };
        let mut valori: HashMap<String, Option<bool>> = HashMap::new();
        for (_, a) in &con_assenza {
            if let Some(tag) = a.condition_tag() {
                let v = good_bool(self.db.get(tag).await);
                valori.insert(tag.to_string(), v);
            }
        }
        // Not at rest by choice: the sources switched off with the block, and
        // a running source whose block was taken away while its tag said
        // true (a save from the IDE). Without the second, the tag stayed true
        // and an alarm inhibited by it stayed suppressed. The same for a
        // source switched off and without the block in the same save.
        let mut fuori = self
            .disabled_with_absence
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let spente_senza: Vec<String> = self
            .disabled
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| !fuori.contains(id))
            .collect();
        fuori.extend(senza.into_iter().chain(spente_senza).filter(|id| {
            scritti
                .riposo
                .contains_key(&hmi_core::tag_expected_absence(id))
        }));
        let (a_riposo, adesso) = expected_absence_now(&con_assenza, &valori, &fuori, minute);
        self.stato.set_resting_sources(&a_riposo);
        for (tag, v) in da_scrivere(adesso, &mut scritti.riposo) {
            self.db
                .set(tag, hmi_core::TagValue::Bool(v), hmi_core::TagQuality::Good)
                .await;
        }

        let spente = self.disabled.lock().map(|g| g.clone()).unwrap_or_default();
        for (tag, vivo) in
            disponibilita_da_scrivere(&self.stato.istantanea(), &spente, &mut scritti.disponibile)
        {
            self.db
                .set(
                    tag,
                    hmi_core::TagValue::Bool(vivo),
                    hmi_core::TagQuality::Good,
                )
                .await;
        }
    }

    /// Periodically checks for source tasks that ended on their own (plugin
    /// bug, unhandled error) without an explicit stop/reload from the user,
    /// and respawns them. `reload()` already catches this on the next user
    /// action (project open/close, config save) — this loop is what catches
    /// it in between, so a dead source doesn't sit dead until someone happens
    /// to touch the IDE.
    async fn watchdog_loop(self: Arc<Self>) {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
        loop {
            tick.tick().await;
            self.restart_dead_sources().await;
            self.restart_stale_sources().await;
        }
    }

    async fn restart_dead_sources(self: &Arc<Self>) {
        let dead: Vec<(String, SourceDef)> = {
            let map = self.sources.lock().await;
            map.iter()
                .filter(|(_, r)| r.handle.is_finished())
                .map(|(id, r)| (id.clone(), r.def.clone()))
                .collect()
        };
        for (id, def) in dead {
            warn!(source = %id, "watchdog: source task ended unexpectedly — restarting");
            self.stop_one(&id).await;
            self.start_one(def).await;
        }
    }

    /// Catches a source whose task is still running — no error, nothing for
    /// `restart_dead_sources` to see — but has stopped producing data
    /// entirely. Only sources that opt in via `max_silence` (today: MQTT's
    /// `max_silence_secs`) are checked; everything else is untouched.
    /// A source with no recorded update yet (still connecting) is left
    /// alone rather than treated as stale, so a slow first connection on
    /// startup doesn't get caught in a restart loop.
    async fn restart_stale_sources(self: &Arc<Self>) {
        let candidates: Vec<(String, SourceDef, Vec<String>, Duration)> = {
            let map = self.sources.lock().await;
            map.iter()
                .filter_map(|(id, r)| {
                    let max_silence = r.max_silence?;
                    Some((id.clone(), r.def.clone(), r.owned_tags.clone(), max_silence))
                })
                .collect()
        };
        let now_ms = now_ms();
        for (id, def, owned_tags, max_silence) in candidates {
            let Some(last_update) = self.most_recent_update(&owned_tags).await else {
                continue;
            };
            let silence = Duration::from_millis(now_ms.saturating_sub(last_update));
            if silence > max_silence {
                warn!(source = %id, ?silence, ?max_silence,
                      "watchdog: source stale (nessun dato aggiornato) — restarting");
                self.stop_one(&id).await;
                self.start_one(def).await;
            }
        }
    }

    /// Most recent `timestamp_ms` among `tags`, or `None` if none of them
    /// has ever been set.
    async fn most_recent_update(&self, tags: &[String]) -> Option<u64> {
        let mut latest: Option<u64> = None;
        for tag in tags {
            if let Some(state) = self.db.get(tag).await {
                latest = Some(latest.map_or(state.timestamp_ms, |l| l.max(state.timestamp_ms)));
            }
        }
        latest
    }

    /// Set the PKI root used by the OPC-UA plugin's secure-channel
    /// keypairs. Called on every project open/close so the cert lives
    /// inside the project directory and travels with it.
    pub async fn set_pki_root(&self, root: std::path::PathBuf) {
        *self.opcua_pki_root.write().await = root;
    }

    /// L'acquisizione è armata? Vedi il campo `armed`.
    pub fn is_armed(&self) -> bool {
        self.armed.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Dichiara che questa istanza non deve poter scrivere verso l'impianto.
    /// Si chiama una volta all'avvio, da chi sa se è un IDE (`main.rs`).
    pub fn imposta_sola_lettura(&self, v: bool) {
        self.sola_lettura
            .store(v, std::sync::atomic::Ordering::Relaxed);
    }

    /// Dichiara che questa istanza è il container di un progetto nel cloud:
    /// le sorgenti non partono (vedi il campo `nel_cloud`). Si chiama una volta
    /// all'avvio da `main.rs`.
    pub fn imposta_nel_cloud(&self, v: bool) {
        self.nel_cloud
            .store(v, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn e_nel_cloud(&self) -> bool {
        self.nel_cloud.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn e_sola_lettura(&self) -> bool {
        self.sola_lettura.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Arma o disarma l'acquisizione. Lo chiamano solo
    /// `POST /api/system/start` e `POST /api/system/stop`: è l'intenzione
    /// dell'operatore, e nessun altro percorso ha il diritto di cambiarla.
    pub fn set_armed(&self, armed: bool) {
        self.armed
            .store(armed, std::sync::atomic::Ordering::Relaxed);
    }

    /// Apply `desired` as the new source list. Returns the number of
    /// (started, stopped, replaced) sources for logging / metrics.
    ///
    /// **Q33: a impianto disarmato non avvia niente.** Un `desired` non vuoto
    /// arrivato mentre l'operatore ha premuto Stop viene trattato come vuoto:
    /// il progetto su disco è già stato salvato da chi ci ha chiamato, e sarà
    /// l'Avvia a rileggerlo. Rifiutare qui invece che nei chiamanti copre in un
    /// punto solo il salvataggio delle Sorgenti, il deploy, l'import, l'upload
    /// ZIP, l'apertura progetto — e quelli che verranno.
    pub async fn reload(self: &Arc<Self>, desired: Vec<SourceDef>) -> (usize, usize, usize) {
        // A source switched off in the project is not started, whoever calls
        // (21-11-2026): the same single place as the guards below.
        let (desired, spente): (Vec<SourceDef>, Vec<SourceDef>) =
            desired.into_iter().partition(SourceDef::enabled);
        if let Ok(mut g) = self.disabled.lock() {
            *g = spente.iter().map(|s| source_id(s).to_string()).collect();
        }
        if let Ok(mut g) = self.disabled_with_absence.lock() {
            *g = spente
                .iter()
                .filter(|s| s.expected_absence().is_some())
                .map(|s| source_id(s).to_string())
                .collect();
        }
        if !spente.is_empty() {
            info!(
                sorgenti = ?spente.iter().map(source_id).collect::<Vec<_>>(),
                "sources switched off in the project: not started"
            );
        }
        let desired = if !self.is_armed() && !desired.is_empty() {
            tracing::info!(
                sorgenti_ignorate = desired.len(),
                "acquisizione ferma dall'operatore: le sorgenti sono state salvate ma NON avviate \
                 (premi Avvia per farle partire)"
            );
            Vec::new()
        } else {
            desired
        };
        // Nel cloud non parte niente: l'impianto lo tocca il pannello collegato.
        let desired = if self.e_nel_cloud() && !desired.is_empty() {
            tracing::info!(
                sorgenti = desired.len(),
                "progetto nel cloud: le sorgenti NON partono qui — le scoperte, i valori vivi e i \
                 comandi passano dal pannello collegato (Device)"
            );
            Vec::new()
        } else {
            desired
        };
        // Su un'istanza IDE le sorgenti partono in sola lettura. Si toglie qui
        // e non negli otto plugin: otto punti sono otto occasioni di
        // dimenticarne uno il giorno che se ne aggiunge un nono.
        let desired = if self.e_sola_lettura() && !desired.is_empty() {
            tracing::info!(
                sorgenti = desired.len(),
                "istanza IDE: le sorgenti partono in SOLA LETTURA — nessun write-back verso \
                 l'impianto (l'IDE serve a modificare il progetto, non a governarlo)"
            );
            desired.into_iter().map(|s| s.sola_lettura()).collect()
        } else {
            desired
        };
        let mut started = 0usize;
        let mut stopped = 0usize;
        let mut replaced = 0usize;

        // Index incoming by id so we can detect duplicates and look up quickly.
        let mut incoming: HashMap<String, SourceDef> = HashMap::new();
        for s in desired {
            let id = source_id(&s).to_string();
            incoming.insert(id, s);
        }

        // First pass: stop sources whose id is gone or whose config changed.
        // Collect ids+actions first to avoid holding the lock across awaits.
        let mut to_stop: Vec<String> = Vec::new();
        {
            let map = self.sources.lock().await;
            for (id, running) in map.iter() {
                match incoming.get(id) {
                    None => to_stop.push(id.clone()),
                    Some(new_def) => {
                        let new_json = serde_json::to_value(new_def).unwrap_or(Json::Null);
                        // Restart if config changed OR if the task has already exited
                        // (error/config-problem) — gives "retry on Save" semantics.
                        if new_json != running.config_json || running.handle.is_finished() {
                            to_stop.push(id.clone());
                        }
                    }
                }
            }
        }

        // A serial bus that lent its port to a commissioning (17-12-2026,
        // phase 5) is not stopped halfway: the commissioning writes and saves
        // a module, and the bus started again would take the port from it.
        // The plugin keeps the set of the lent buses; here the reload waits
        // for them, bounded. Not when the operator stopped the acquisition
        // (disarmed): nothing starts again to take the port, and «Stop» must
        // not wait for a commissioning.
        let lent: Vec<String> = to_stop
            .iter()
            .filter(|id| self.is_armed() && hmi_plugin_modbus::prestito::is_lent(id))
            .cloned()
            .collect();
        if !lent.is_empty() {
            info!(sorgenti = ?lent, max_s = ATTESA_PRESTITO.as_secs(),
                "reload: a bus has lent its port to a commissioning, waiting for it back");
            if !hmi_plugin_modbus::prestito::wait_returned(&lent, ATTESA_PRESTITO).await {
                warn!(sorgenti = ?lent,
                    "reload: the port did not come back in time, the bus is stopped anyway");
            }
        }

        for id in &to_stop {
            self.stop_one(id).await;
            stopped += 1;
        }

        // Second pass: start anything missing.
        let to_start: Vec<SourceDef> = {
            let map = self.sources.lock().await;
            incoming
                .into_iter()
                .filter(|(id, _)| !map.contains_key(id))
                .map(|(_, def)| def)
                .collect()
        };

        for def in to_start {
            // If this was an "id stayed, config changed" case we just stopped
            // a copy with the same id — count it as replaced rather than started.
            let id = source_id(&def).to_string();
            let was_replacement = to_stop.iter().any(|x| x == &id);
            self.start_one(def).await;
            if was_replacement {
                replaced += 1;
            } else {
                started += 1;
            }
        }

        // The tags of a switched-off source keep their last value, marked
        // `Bad`: a value nobody reads any more must not look good. After the
        // stops above, so a source that was running does not write again.
        for def in &spente {
            for tag in tags_of(def) {
                self.db.marca_qualita(&tag, hmi_core::TagQuality::Bad).await;
            }
        }

        info!(
            started,
            stopped = stopped.saturating_sub(replaced),
            replaced,
            "source supervisor reload complete"
        );
        (started, stopped.saturating_sub(replaced), replaced)
    }

    async fn start_one(self: &Arc<Self>, def: SourceDef) {
        let id = source_id(&def).to_string();
        let cancel = CancellationToken::new();
        let config_json = serde_json::to_value(&def).unwrap_or(Json::Null);
        let owned_tags = tags_of(&def);
        let max_silence = max_silence_of(&def);
        let def_for_store = def.clone();

        let db = self.db.clone();
        let bus = self.bus.clone();
        let cancel_for_task = cancel.clone();
        let id_for_log = id.clone();
        let stato = self.stato.clone();
        // Il thread del protocollo (27-10-2026, piano
        // `docs/archive/2026-10-27-thread-con-un-nome-e-una-priorita.md`): tutte
        // le sorgenti dello stesso tipo girano sullo stesso, che porta il suo
        // nome. In `htop` si legge `sws-modbus` invece di `tokio-rt-worker`, e
        // la CPU che si vede lì è davvero quella di Modbus. Priorità normale:
        // una sorgente non è un lavoro di fondo.
        let motore = hmi_core::motori::motore(nome_motore(&def), 0);
        let handle = match def {
            SourceDef::ModbusTcp(cfg) => {
                info!(source = %id_for_log, "starting Modbus TCP task");
                motore.spawn(async move {
                    hmi_plugin_modbus::run(cfg, db, bus, stato, cancel_for_task).await;
                })
            }
            SourceDef::ModbusRtu(cfg) => {
                info!(source = %id_for_log, device = %cfg.device, "starting Modbus RTU task");
                motore.spawn(async move {
                    hmi_plugin_modbus::run_rtu(cfg, db, bus, stato, cancel_for_task).await;
                })
            }
            SourceDef::Mqtt(cfg) => {
                info!(source = %id_for_log, "starting MQTT task");
                let mqtt_certificati = self.mqtt_certificati.clone();
                motore.spawn(async move {
                    hmi_plugin_mqtt::run(cfg, db, bus, cancel_for_task, mqtt_certificati, stato)
                        .await;
                })
            }
            SourceDef::OpcUaServer(cfg) => {
                info!(source = %id_for_log, port = cfg.port, "starting OPC-UA server task");
                let pki = self.opcua_pki_root.read().await.clone();
                motore.spawn(async move {
                    hmi_plugin_opcua::run_server(cfg, db, bus, pki, cancel_for_task).await;
                })
            }
            SourceDef::OpcUaClient(cfg) => {
                info!(source = %id_for_log, "starting OPC-UA client task");
                let pki = self.opcua_pki_root.read().await.clone();
                motore.spawn(async move {
                    hmi_plugin_opcua::run(cfg, db, bus, pki, cancel_for_task, stato).await;
                })
            }
            SourceDef::HomeAssistant(cfg) => {
                info!(source = %id_for_log, url = %cfg.url, "starting HomeAssistant task");
                motore.spawn(async move {
                    hmi_plugin_homeassistant::run(cfg, db, bus, cancel_for_task, stato).await;
                })
            }
            SourceDef::S7(cfg) => {
                info!(source = %id_for_log, ip = %cfg.ip, "starting S7 task");
                motore.spawn(async move {
                    hmi_plugin_s7::run(cfg, db, bus, cancel_for_task, stato).await;
                })
            }
            SourceDef::EnIp(cfg) => {
                info!(source = %id_for_log, ip = %cfg.ip, "starting EtherNet/IP task");
                motore.spawn(async move {
                    hmi_plugin_enip::run(cfg, db, bus, cancel_for_task, stato).await;
                })
            }
            SourceDef::Host(cfg) => {
                info!(source = %id_for_log, "starting Host metrics task");
                motore.spawn(async move {
                    hmi_plugin_host::run(cfg, db, cancel_for_task).await;
                })
            }
            SourceDef::Plx800Io(cfg) => {
                info!(source = %id_for_log, writes = cfg.writes, "starting PLX800 I/O task");
                motore.spawn(async move {
                    hmi_plugin_plx800::run(cfg, db, bus, cancel_for_task, stato).await;
                })
            }
            SourceDef::LogicLab(cfg) => {
                info!(source = %id_for_log, "starting LogicLab task");
                motore.spawn(async move {
                    hmi_plugin_logiclab::run(cfg, db, bus, cancel_for_task).await;
                })
            }
            SourceDef::HttpProbe(cfg) => {
                info!(source = %id_for_log, targets = cfg.targets.len(), "starting HTTP probe task");
                motore.spawn(async move {
                    hmi_plugin_http_probe::run(cfg, db, cancel_for_task).await;
                })
            }
            SourceDef::SshExec(cfg) => {
                info!(source = %id_for_log, targets = cfg.targets.len(), "starting SSH command task");
                motore.spawn(async move {
                    hmi_plugin_ssh_exec::run(cfg, db, bus, cancel_for_task).await;
                })
            }
        };

        let previous = self.sources.lock().await.insert(
            id.clone(),
            RunningSource {
                handle,
                cancel,
                config_json,
                owned_tags,
                def: def_for_store,
                max_silence,
            },
        );
        // Difesa in profondità: se qui c'era già un task registrato con lo
        // stesso id, sovrascriverlo lo renderebbe un fantasma — droppare il
        // token NON cancella e droppare la JoinHandle distacca il task, che
        // resterebbe connesso (es. MQTT con lo stesso client id → takeover
        // infinito col gemello). Fermiamo il vecchio esplicitamente.
        if let Some(old) = previous {
            warn!(source = %id, "start_one: task già registrato con questo id — fermo il precedente");
            old.cancel.cancel();
            old.handle.abort();
        }
    }

    async fn stop_one(&self, id: &str) {
        let running = self.sources.lock().await.remove(id);
        let Some(running) = running else { return };
        info!(source = %id, "stopping source task");
        running.cancel.cancel();
        // Give the task a moment to finish gracefully; abort if it doesn't.
        // NB: droppare la JoinHandle dopo il timeout DISTACCA il task (tokio
        // non lo abortisce da solo) — serve l'abort esplicito, altrimenti il
        // task resta vivo per sempre con la sua connessione aperta.
        let abort = running.handle.abort_handle();
        match tokio::time::timeout(std::time::Duration::from_secs(2), running.handle).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => warn!(source = %id, "source task join error: {e}"),
            Err(_) => {
                abort.abort();
                warn!(source = %id, "source task did not stop within 2 s — aborted");
            }
        }
        self.stato.rimuovi(id);
        // Release the tag routes on the write bus.
        if !running.owned_tags.is_empty() {
            let t = std::time::Instant::now();
            self.bus.unregister_many(&running.owned_tags).await;
            // Plan docs/archive/2026-11-28-sigkill-allo-stop.md: one of the three
            // places where the exit can stop.
            if t.elapsed() > std::time::Duration::from_millis(500) {
                warn!(source = %id, ms = t.elapsed().as_millis() as u64, "write routes released slowly");
            }
        }
        info!(source = %id, "source task stopped");
    }

    /// Stop every running source. Useful at shutdown. All together, not one
    /// after the other (plan docs/archive/2026-11-28-sigkill-allo-stop.md): each
    /// source has 2 s, and four slow sources in a row were 8 s of the 10 s
    /// podman gives before SIGKILL.
    pub async fn stop_all(&self) {
        let ids: Vec<String> = self.sources.lock().await.keys().cloned().collect();
        futures_util::future::join_all(ids.iter().map(|id| self.stop_one(id))).await;
    }

    pub async fn running_count(&self) -> usize {
        self.sources.lock().await.len()
    }
}

pub(crate) fn source_id(s: &SourceDef) -> &str {
    match s {
        SourceDef::ModbusTcp(c) => &c.id,
        SourceDef::ModbusRtu(c) => &c.id,
        SourceDef::OpcUaServer(c) => &c.id,
        SourceDef::Mqtt(c) => &c.id,
        SourceDef::OpcUaClient(c) => &c.id,
        SourceDef::HomeAssistant(c) => &c.id,
        SourceDef::S7(c) => &c.id,
        SourceDef::EnIp(c) => &c.id,
        SourceDef::Host(c) => &c.id,
        SourceDef::Plx800Io(c) => &c.id,
        SourceDef::LogicLab(c) => &c.id,
        SourceDef::HttpProbe(c) => &c.id,
        SourceDef::SshExec(c) => &c.id,
    }
}

/// Opt-in staleness threshold for a source, if it exposes one. Only MQTT
/// does today (see `MqttConfig::max_silence_secs`) — MQTT is push-based
/// with no natural reporting interval, so a "no data in N seconds" guard
/// makes sense there in a way it wouldn't for a fixed-rate poller. Other
/// source types can gain the same field later without touching the
/// watchdog itself, which only needs a duration + `owned_tags`.
fn max_silence_of(s: &SourceDef) -> Option<Duration> {
    match s {
        SourceDef::Mqtt(c) => c.max_silence_secs.map(Duration::from_secs),
        _ => None,
    }
}

fn tags_of(s: &SourceDef) -> Vec<String> {
    match s {
        SourceDef::ModbusTcp(c) => c
            .dispositivi()
            .iter()
            .flat_map(|d| d.registers.iter().map(|r| r.tag.clone()))
            .collect(),
        SourceDef::ModbusRtu(c) => c
            .dispositivi()
            .iter()
            .flat_map(|d| d.registers.iter().map(|r| r.tag.clone()))
            .collect(),
        SourceDef::OpcUaServer(c) => c.nodes.iter().map(|n| n.tag.clone()).collect(),
        SourceDef::Mqtt(c) => c.topics.iter().map(|t| t.tag.clone()).collect(),
        SourceDef::OpcUaClient(c) => c.nodes.iter().map(|n| n.tag.clone()).collect(),
        SourceDef::HomeAssistant(c) => c.entities.iter().map(|e| e.tag.clone()).collect(),
        SourceDef::S7(c) => c.tags.iter().map(|t| t.tag.clone()).collect(),
        SourceDef::EnIp(c) => c.tags.iter().map(|t| t.tag.clone()).collect(),
        SourceDef::Host(c) => c.metrics.iter().map(|m| m.tag.clone()).collect(),
        SourceDef::Plx800Io(c) => c.points.iter().map(|m| m.tag.clone()).collect(),
        SourceDef::LogicLab(c) => c.points.iter().map(|m| m.tag.clone()).collect(),
        SourceDef::HttpProbe(c) => c
            .targets
            .iter()
            .flat_map(|t| t.output_tags().cloned())
            .collect(),
        SourceDef::SshExec(c) => std::iter::once(c.command_tag.clone())
            .filter(|t| !t.is_empty())
            .chain(c.targets.iter().flat_map(|t| t.output_tags().cloned()))
            .collect(),
    }
}

/// Fallback PKI root used until a project is opened. Living under the
/// process's temp dir means the keypair survives the runtime's lifetime
/// (a server's trust list isn't yet curated) but disappears on reboot —
/// fine for unattached/dev runs.
fn default_pki_root() -> std::path::PathBuf {
    std::env::temp_dir().join("sws-opcua-pki")
}

/// What the availability loop wrote, per tag: `disponibile` and
/// `expected_absence` keep two maps, because each list forgets the tags it no
/// longer has.
#[derive(Debug, Default)]
struct Scritti {
    disponibile: HashMap<String, bool>,
    riposo: HashMap<String, bool>,
}

impl Scritti {
    /// Forgets a tag that is gone, or that no longer holds the value written
    /// (Good): the next round writes it again.
    async fn forget_changed(&mut self, db: &TagDb) {
        for map in [&mut self.disponibile, &mut self.riposo] {
            let mut cambiati = Vec::new();
            for (tag, v) in map.iter() {
                let ancora = db.get(tag).await.is_some_and(|st| {
                    st.value == hmi_core::TagValue::Bool(*v)
                        && st.quality == hmi_core::TagQuality::Good
                });
                if !ancora {
                    cambiati.push(tag.clone());
                }
            }
            for tag in cambiati {
                map.remove(&tag);
            }
        }
    }
}

/// The value of a condition tag, only when it is a `Good` bool: a tag that is
/// missing, uncertain, bad or of another type does not put a source at rest.
fn good_bool(st: Option<hmi_core::TagState>) -> Option<bool> {
    match st {
        Some(hmi_core::TagState {
            value: hmi_core::TagValue::Bool(b),
            quality: hmi_core::TagQuality::Good,
            ..
        }) => Some(b),
        _ => None,
    }
}

/// The minute of the local day of the panel (0…1439), as the update window
/// reads the time: `chrono::Local`, the zone of the container.
fn local_minute_of_day() -> u16 {
    use chrono::Timelike;
    let t = chrono::Local::now();
    (t.hour() * 60 + t.minute()) as u16
}

/// The expected absence now (17-12-2026, pure): the ids of the sources at
/// rest, and the value of every `<source>.expected_absence`.
///
/// `sorgenti`: the running sources with an `expected_absence` block.
/// `valori`: the value of each condition tag, `Some` only for a `Good` bool.
/// `fuori`: the sources not at rest by choice (switched off with the block,
/// or a running one whose block was taken away): false, because a
/// switched-off source is «off», not «at rest».
fn expected_absence_now(
    sorgenti: &[(String, hmi_core::ExpectedAbsence)],
    valori: &HashMap<String, Option<bool>>,
    fuori: &[String],
    minute: u16,
) -> (Vec<String>, Vec<(String, bool)>) {
    let mut a_riposo = Vec::new();
    let mut tag = Vec::new();
    for (id, a) in sorgenti {
        let v = a
            .condition_tag()
            .and_then(|t| valori.get(t).copied().flatten());
        let riposo = a.holds(v, minute);
        if riposo {
            a_riposo.push(id.clone());
        }
        tag.push((hmi_core::tag_expected_absence(id), riposo));
    }
    for id in fuori {
        if !sorgenti.iter().any(|(s, _)| s == id) {
            tag.push((hmi_core::tag_expected_absence(id), false));
        }
    }
    (a_riposo, tag)
}

/// The tags of `adesso` whose value differs from what was written last time,
/// and the memory of what is written now. A tag that is no longer in
/// `adesso` is forgotten, so it is written again if it comes back.
fn da_scrivere(
    adesso: Vec<(String, bool)>,
    scritti: &mut HashMap<String, bool>,
) -> Vec<(String, bool)> {
    scritti.retain(|tag, _| adesso.iter().any(|(t, _)| t == tag));
    let mut fuori = Vec::new();
    for (tag, v) in adesso {
        if scritti.get(&tag) != Some(&v) {
            scritti.insert(tag.clone(), v);
            fuori.push((tag, v));
        }
    }
    fuori
}

/// Is there someone on the other side of a source? Its bus answers, and —
/// for a bus with devices that have no tag of their own (the Modbus units) —
/// not every device that said something is silent.
///
/// The second half (17-12-2026): with a live gateway (a Solarman stick, an
/// RTU-over-TCP gateway) and silent devices, each reconnection put the bus
/// `Ok` again and the session fell again after the silent rounds, so
/// `disponibile` swung true/false. Now it is false while no device answers
/// and at least one is said silent. A device never connected does not count
/// (one with no mapping never says anything). The MQTT devices have their own
/// tag: there the source tag stays the broker.
fn source_alive(s: &hmi_core::stato_sorgenti::StatoSorgente) -> bool {
    use hmi_core::stato_sorgenti::Collegamento;
    if s.bus.stato != Collegamento::Ok {
        return false;
    }
    if s.tag_per_dispositivo {
        return true;
    }
    let qualcuno = s.dispositivi.values().any(|d| d.stato == Collegamento::Ok);
    let muti = s
        .dispositivi
        .values()
        .any(|d| d.stato == Collegamento::NonRisponde);
    qualcuno || !muti
}

/// Quali tag di disponibilità scrivere adesso: quelli il cui «risponde» è
/// cambiato da quanto scritto l'ultima volta, per tag. Una sorgente o un
/// dispositivo che non c'è più si dimentica, così se ritorna si riscrive.
///
/// Dall'08-11-2026 anche i dispositivi MQTT: `<sorgente>.<dispositivo>.disponibile`
/// è vero quando rispondono **lui e la sorgente** — col broker caduto nessun
/// dispositivo si può dire vivo.
fn disponibilita_da_scrivere(
    stato: &std::collections::BTreeMap<String, hmi_core::stato_sorgenti::StatoSorgente>,
    // Sources switched off in the project (`enabled: false`): nobody is on
    // the other side, by choice.
    spente: &[String],
    scritti: &mut HashMap<String, bool>,
) -> Vec<(String, bool)> {
    use hmi_core::stato_sorgenti::Collegamento;
    let mut adesso: Vec<(String, bool)> = spente
        .iter()
        .map(|id| (hmi_core::tag_disponibilita(id), false))
        .collect();
    for (id, s) in stato {
        let vivo = s.bus.stato == Collegamento::Ok;
        adesso.push((hmi_core::tag_disponibilita(id), source_alive(s)));
        if s.tag_per_dispositivo {
            for (dev, d) in &s.dispositivi {
                adesso.push((
                    hmi_core::tag_disponibilita_dispositivo(id, dev),
                    vivo && d.stato == Collegamento::Ok,
                ));
            }
        }
    }
    da_scrivere(adesso, scritti)
}

#[cfg(test)]
mod prove_disponibilita {
    use super::*;
    use hmi_core::stato_sorgenti::{Collegamento, StatoSorgenti};

    /// A source switched off is not available, and it is said once.
    #[test]
    fn a_switched_off_source_is_not_available() {
        let st = StatoSorgenti::new();
        let mut scritti = HashMap::new();
        let spente = vec!["inverter".to_string()];
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &spente, &mut scritti),
            vec![("inverter.disponibile".to_string(), false)]
        );
        assert!(disponibilita_da_scrivere(&st.istantanea(), &spente, &mut scritti).is_empty());
    }

    #[test]
    fn si_scrive_solo_ai_cambi() {
        let st = StatoSorgenti::new();
        st.registra("mqtt-garage", []);
        let mut scritti = HashMap::new();
        // Appena registrata non ha mai risposto: falso, una volta.
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("mqtt-garage.disponibile".to_string(), false)]
        );
        assert!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti).is_empty(),
            "niente di nuovo, niente da scrivere"
        );
        st.bus("mqtt-garage", Collegamento::Ok, None);
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("mqtt-garage.disponibile".to_string(), true)]
        );
        st.caduta(
            "mqtt-garage",
            "zigbee2mqtt/bridge/state dice offline".into(),
        );
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("mqtt-garage.disponibile".to_string(), false)]
        );
    }

    #[test]
    fn i_dispositivi_mqtt_hanno_il_loro_tag_e_le_unita_modbus_no() {
        let st = StatoSorgenti::new();
        st.registra("mqtt-casa", ["presa.sandokan".into(), "frigo".into()]);
        st.con_tag_per_dispositivo("mqtt-casa");
        st.registra("bus", ["1".into()]);
        let mut scritti = HashMap::new();
        let primi = disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        let tag: Vec<&str> = primi.iter().map(|(t, _)| t.as_str()).collect();
        assert!(
            tag.contains(&"mqtt-casa.presa_sandokan.disponibile"),
            "{tag:?}"
        );
        assert!(tag.contains(&"mqtt-casa.frigo.disponibile"));
        assert!(!tag.iter().any(|t| t.starts_with("bus.1")), "{tag:?}");
        st.bus("mqtt-casa", Collegamento::Ok, None);
        st.dispositivo("mqtt-casa", "presa.sandokan", Collegamento::Ok, None);
        let mut cambi = disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        cambi.sort();
        assert_eq!(
            cambi,
            vec![
                ("mqtt-casa.disponibile".to_string(), true),
                ("mqtt-casa.presa_sandokan.disponibile".to_string(), true),
            ],
            "il frigo non ha mai risposto: resta falso, e non si riscrive"
        );
        // Il broker cade: la presa non si può più dire viva.
        st.caduta("mqtt-casa", "connessione chiusa".into());
        let mut cambi = disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        cambi.sort();
        assert_eq!(
            cambi,
            vec![
                ("mqtt-casa.disponibile".to_string(), false),
                ("mqtt-casa.presa_sandokan.disponibile".to_string(), false),
            ]
        );
    }

    /// 17-12-2026: with a live gateway and silent devices each reconnection
    /// put the bus `Ok` again, and `disponibile` swung true/false. Now it
    /// stays false while no device answers; one device that answers is
    /// enough to be available, as before.
    #[test]
    fn a_live_gateway_with_silent_devices_is_not_available() {
        let st = StatoSorgenti::new();
        st.registra("inverter", ["1".into(), "2".into()]);
        let mut scritti = HashMap::new();
        disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        st.bus("inverter", Collegamento::Ok, None);
        st.dispositivo("inverter", 1, Collegamento::Ok, None);
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("inverter.disponibile".to_string(), true)]
        );
        st.dispositivo(
            "inverter",
            1,
            Collegamento::NonRisponde,
            Some("muto".into()),
        );
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("inverter.disponibile".to_string(), false)],
            "the stick answers, the inverter does not"
        );
        // The night of a Solarman stick: the session falls after the silent
        // rounds, the reconnection puts the bus Ok again, many times.
        for _ in 0..5 {
            st.caduta("inverter", "nessun dispositivo risponde da 10 giri".into());
            assert!(disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti).is_empty());
            st.bus("inverter", Collegamento::Ok, None);
            assert!(
                disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti).is_empty(),
                "no swing back to true"
            );
        }
        st.dispositivo("inverter", 1, Collegamento::Ok, None);
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti),
            vec![("inverter.disponibile".to_string(), true)],
            "one device answers: available, unit 2 never said anything"
        );
    }

    /// The bus with no device said yet (the first rounds) and the MQTT
    /// source (its devices have their own tag) keep the rule of before.
    #[test]
    fn the_other_cases_do_not_change() {
        let st = StatoSorgenti::new();
        st.registra("bus", ["1".into()]);
        st.bus("bus", Collegamento::Ok, None);
        st.registra("mqtt", ["presa".into()]);
        st.con_tag_per_dispositivo("mqtt");
        st.bus("mqtt", Collegamento::Ok, None);
        st.dispositivo("mqtt", "presa", Collegamento::NonRisponde, None);
        let mut scritti = HashMap::new();
        let mut cambi = disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        cambi.sort();
        assert_eq!(
            cambi,
            vec![
                ("bus.disponibile".to_string(), true),
                ("mqtt.disponibile".to_string(), true),
                ("mqtt.presa.disponibile".to_string(), false),
            ]
        );
    }

    fn assenza(yaml: &str) -> hmi_core::ExpectedAbsence {
        serde_yaml::from_str(yaml).unwrap()
    }

    /// The rule of the expected absence, pure: a `Good` bool tag or a daily
    /// window; a tag that is not a good bool does not put at rest; a source
    /// switched off is not at rest.
    #[test]
    fn the_expected_absence_now() {
        let sorgenti = vec![
            ("inv".to_string(), assenza("tag: notte\n")),
            (
                "banco".to_string(),
                assenza("tag: moduli_attesi\nwhen: false\n"),
            ),
            (
                "fascia".to_string(),
                assenza("from: '17:00'\nto: '07:30'\n"),
            ),
        ];
        let mut valori = HashMap::new();
        valori.insert("notte".to_string(), Some(true));
        valori.insert("moduli_attesi".to_string(), Some(true));
        let spente = vec!["spenta".to_string(), "inv".to_string()];
        let (a_riposo, tag) = expected_absence_now(&sorgenti, &valori, &spente, 12 * 60);
        assert_eq!(a_riposo, vec!["inv".to_string()]);
        assert_eq!(
            tag,
            vec![
                ("inv.expected_absence".to_string(), true),
                ("banco.expected_absence".to_string(), false),
                ("fascia.expected_absence".to_string(), false),
                ("spenta.expected_absence".to_string(), false),
            ],
            "a running source is never also said off"
        );
        valori.insert("notte".to_string(), None);
        valori.insert("moduli_attesi".to_string(), Some(false));
        let (a_riposo, _) = expected_absence_now(&sorgenti, &valori, &[], 18 * 60);
        assert_eq!(
            a_riposo,
            vec!["banco".to_string(), "fascia".to_string()],
            "an uncertain tag does not put at rest"
        );
    }

    #[test]
    fn una_sorgente_tolta_si_dimentica() {
        let st = StatoSorgenti::new();
        st.registra("s7", []);
        st.bus("s7", Collegamento::Ok, None);
        let mut scritti = HashMap::new();
        disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti);
        st.rimuovi("s7");
        assert!(disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti).is_empty());
        assert!(scritti.is_empty());
        st.registra("s7", []);
        st.bus("s7", Collegamento::Ok, None);
        assert_eq!(
            disponibilita_da_scrivere(&st.istantanea(), &[], &mut scritti).len(),
            1,
            "tornata, si riscrive"
        );
    }
}

/// Store di prova per i test: mai letto né scritto davvero (nessun test qui
/// avvia una sessione MQTT), un percorso qualunque in temp basta.
#[cfg(test)]
pub(crate) fn store_di_prova() -> Arc<hmi_core::pin_tls::ImprontaStore> {
    Arc::new(hmi_core::pin_tls::ImprontaStore::new(
        std::env::temp_dir().join("sws-test-mqtt-certificati-inutilizzato.yaml"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmi_core::{TagQuality, TagValue};

    fn supervisor() -> Arc<SourceSupervisor> {
        SourceSupervisor::new(
            Arc::new(TagDb::new(16)),
            Arc::new(TagWriteBus::new()),
            store_di_prova(),
        )
    }

    #[tokio::test]
    async fn most_recent_update_prende_il_timestamp_piu_recente() {
        let sup = supervisor();
        sup.db
            .set("a".into(), TagValue::Int(1), TagQuality::Good)
            .await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        sup.db
            .set("b".into(), TagValue::Int(2), TagQuality::Good)
            .await;

        let a = sup.db.get("a").await.unwrap().timestamp_ms;
        let b = sup.db.get("b").await.unwrap().timestamp_ms;
        assert!(b >= a, "il secondo set deve avere un timestamp >= al primo");

        let latest = sup
            .most_recent_update(&["a".to_string(), "b".to_string()])
            .await;
        assert_eq!(latest, Some(b));
    }

    #[tokio::test]
    async fn most_recent_update_none_se_nessuna_tag_ha_mai_un_valore() {
        let sup = supervisor();
        let latest = sup.most_recent_update(&["mai-impostata".to_string()]).await;
        assert_eq!(latest, None);
    }

    #[tokio::test]
    async fn most_recent_update_ignora_le_tag_sconosciute_fra_quelle_note() {
        let sup = supervisor();
        sup.db
            .set("nota".into(), TagValue::Bool(true), TagQuality::Good)
            .await;
        let known = sup.db.get("nota").await.unwrap().timestamp_ms;

        let latest = sup
            .most_recent_update(&["nota".to_string(), "ignota".to_string()])
            .await;
        assert_eq!(latest, Some(known));
    }
}

/// Q33: uno Stop dell'operatore non lo annulla un salvataggio.
#[cfg(test)]
mod tests_q33 {
    use super::*;

    fn supervisore() -> Arc<SourceSupervisor> {
        SourceSupervisor::new(
            Arc::new(TagDb::new(16)),
            Arc::new(TagWriteBus::new()),
            super::store_di_prova(),
        )
    }

    /// Una sorgente che non si connette a niente: basta a far contare il
    /// supervisore, e non tocca la rete.
    fn sorgente(id: &str) -> SourceDef {
        serde_yaml::from_str(&format!(
            "kind: modbus_tcp\nid: {id}\nhost: 127.0.0.1\nport: 15020\nunit_id: 1\npolling_ms: 60000\nregisters: []\n"
        ))
        .expect("la sorgente di prova deve essere valida")
    }

    /// 21-11-2026: a source switched off in the project is not started, a
    /// running one stops when it is switched off, and switching it back on
    /// starts it again.
    #[tokio::test]
    async fn a_switched_off_source_does_not_start() {
        let s = supervisore();
        let mut spenta = sorgente("b");
        if let SourceDef::ModbusTcp(c) = &mut spenta {
            c.enabled = false;
        }
        let (started, _, _) = s.reload(vec![sorgente("a"), spenta.clone()]).await;
        assert_eq!(started, 1);
        assert_eq!(s.running_count().await, 1);
        assert_eq!(*s.disabled.lock().unwrap(), vec!["b".to_string()]);

        let mut a_spenta = sorgente("a");
        if let SourceDef::ModbusTcp(c) = &mut a_spenta {
            c.enabled = false;
        }
        s.reload(vec![a_spenta, spenta]).await;
        assert_eq!(s.running_count().await, 0, "switched off, it stops");

        s.reload(vec![sorgente("a"), sorgente("b")]).await;
        assert_eq!(s.running_count().await, 2, "switched on again, both run");
        assert!(s.disabled.lock().unwrap().is_empty());
        s.reload(vec![]).await;
    }

    /// 17-12-2026, phase 5: a reload waits for a bus that lent its port to a
    /// commissioning, and stops it once the port is back.
    #[tokio::test]
    async fn a_reload_waits_for_a_lent_bus() {
        let s = supervisore();
        s.reload(vec![sorgente("prestato")]).await;
        assert_eq!(s.running_count().await, 1);
        let mark = hmi_plugin_modbus::prestito::mark_lent("prestato", "rtu:/dev/sws-test-lent");
        let reload = {
            let s = s.clone();
            tokio::spawn(async move { s.reload(vec![]).await })
        };
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!reload.is_finished(), "the reload waits for the port");
        assert_eq!(s.running_count().await, 1);
        drop(mark);
        let (_, stopped, _) = tokio::time::timeout(Duration::from_secs(5), reload)
            .await
            .expect("the reload ends once the port is back")
            .unwrap();
        assert_eq!(stopped, 1);
        assert_eq!(s.running_count().await, 0);
    }

    /// 17-12-2026, phase 5: «Stop» of the operator (disarmed) does not wait
    /// for a lent bus: nothing starts again to take the port.
    #[tokio::test]
    async fn a_stop_does_not_wait_for_a_lent_bus() {
        let s = supervisore();
        s.reload(vec![sorgente("prestato_stop")]).await;
        let _mark =
            hmi_plugin_modbus::prestito::mark_lent("prestato_stop", "rtu:/dev/sws-test-lent-stop");
        s.set_armed(false);
        let (_, stopped, _) = tokio::time::timeout(Duration::from_secs(5), s.reload(vec![]))
            .await
            .expect("the stop does not wait for the port");
        assert_eq!(stopped, 1);
        assert_eq!(s.running_count().await, 0);
    }

    /// A Modbus TCP source towards a closed port (127.0.0.1:1: the bus falls
    /// at once), at rest while the tag `cond` is true.
    fn sorgente_a_riposo(id: &str) -> SourceDef {
        serde_yaml::from_str(&format!(
            "kind: modbus_tcp\nid: {id}\nhost: 127.0.0.1\nport: 1\nunit_id: 1\npolling_ms: 60000\nregisters: []\nexpected_absence:\n  tag: cond\n"
        ))
        .expect("la sorgente di prova deve essere valida")
    }

    fn supervisore_senza_giri() -> Arc<SourceSupervisor> {
        SourceSupervisor::without_loops(
            Arc::new(TagDb::new(64)),
            Arc::new(TagWriteBus::new()),
            super::store_di_prova(),
        )
    }

    async fn bool_di(s: &SourceSupervisor, tag: &str) -> Option<(bool, hmi_core::TagQuality)> {
        s.db.get(tag).await.map(|st| match st.value {
            hmi_core::TagValue::Bool(b) => (b, st.quality),
            v => panic!("{tag}: {v:?}"),
        })
    }

    /// Waits until the plugin says the bus of `id` does not answer.
    async fn bus_caduto(s: &SourceSupervisor, id: &str) {
        for _ in 0..100 {
            if s.stato
                .istantanea()
                .get(id)
                .is_some_and(|x| x.bus.stato == hmi_core::stato_sorgenti::Collegamento::NonRisponde)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the bus of {id} never fell");
    }

    /// 17-12-2026: a source at rest that does not answer writes
    /// `expected_absence` true and `disponibile` false, each once; the IDE
    /// sees «at rest»; the plugin reads the rest flag. When the tag of the
    /// condition falls, the rest ends.
    #[tokio::test]
    async fn a_source_at_rest_writes_its_tags_once() {
        let s = supervisore_senza_giri();
        s.db.set(
            "cond".into(),
            hmi_core::TagValue::Bool(true),
            hmi_core::TagQuality::Good,
        )
        .await;
        s.reload(vec![sorgente_a_riposo("inv")]).await;
        bus_caduto(&s, "inv").await;
        let mut rx = s.db.subscribe();
        let mut scritti = Scritti::default();
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((true, hmi_core::TagQuality::Good))
        );
        assert_eq!(
            bool_di(&s, "inv.disponibile").await,
            Some((false, hmi_core::TagQuality::Good))
        );
        assert!(s.stato.is_resting("inv"));
        assert_eq!(
            s.stato.snapshot_for_ide()["inv"].bus.stato,
            hmi_core::stato_sorgenti::Collegamento::ExpectedAbsence
        );
        assert_eq!(
            s.stato.istantanea()["inv"].bus.stato,
            hmi_core::stato_sorgenti::Collegamento::NonRisponde,
            "the truth stays"
        );
        s.availability_round(&mut scritti, 0).await;
        s.availability_round(&mut scritti, 0).await;
        let mut scritte = Vec::new();
        while let Ok(u) = rx.try_recv() {
            scritte.push(u.id);
        }
        scritte.sort();
        assert_eq!(
            scritte,
            vec![
                "inv.disponibile".to_string(),
                "inv.expected_absence".to_string()
            ]
        );

        // The condition tag uncertain: no rest (one warning too many is
        // better than a fault kept silent).
        s.db.marca_qualita("cond", hmi_core::TagQuality::Uncertain)
            .await;
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((false, hmi_core::TagQuality::Good))
        );
        assert!(!s.stato.is_resting("inv"));
        assert_eq!(
            s.stato.snapshot_for_ide()["inv"].bus.stato,
            hmi_core::stato_sorgenti::Collegamento::NonRisponde
        );
        s.reload(vec![]).await;
        s.availability_round(&mut scritti, 0).await;
        assert!(
            !s.stato.is_resting("inv"),
            "a stopped source is not at rest"
        );
    }

    /// The tag nobody declares goes away at each save of the project (the
    /// archive of the tags is built again), and comes back at the next round;
    /// a project opened again seeds a declared tag as uncertain, and the
    /// round writes it again too.
    #[tokio::test]
    async fn the_expected_absence_survives_a_save() {
        let s = supervisore_senza_giri();
        s.db.set(
            "cond".into(),
            hmi_core::TagValue::Bool(true),
            hmi_core::TagQuality::Good,
        )
        .await;
        s.reload(vec![sorgente_a_riposo("inv")]).await;
        bus_caduto(&s, "inv").await;
        let mut scritti = Scritti::default();
        s.availability_round(&mut scritti, 0).await;
        assert!(s.db.remove("inv.expected_absence").await);
        assert!(s.db.remove("inv.disponibile").await);
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((true, hmi_core::TagQuality::Good))
        );
        assert_eq!(
            bool_di(&s, "inv.disponibile").await,
            Some((false, hmi_core::TagQuality::Good))
        );

        s.db.semina(
            "inv.expected_absence".into(),
            hmi_core::TagValue::Bool(false),
        )
        .await;
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((true, hmi_core::TagQuality::Good))
        );
        s.reload(vec![]).await;
    }

    /// The block taken away while the source is at rest (a save from the
    /// IDE): the tag goes false, it does not stay true for ever.
    #[tokio::test]
    async fn the_block_taken_away_ends_the_rest() {
        let s = supervisore_senza_giri();
        s.db.set(
            "cond".into(),
            hmi_core::TagValue::Bool(true),
            hmi_core::TagQuality::Good,
        )
        .await;
        s.reload(vec![sorgente_a_riposo("inv")]).await;
        let mut scritti = Scritti::default();
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((true, hmi_core::TagQuality::Good))
        );
        let mut senza = sorgente_a_riposo("inv");
        if let SourceDef::ModbusTcp(c) = &mut senza {
            c.expected_absence = None;
        }
        s.reload(vec![senza]).await;
        s.availability_round(&mut scritti, 0).await;
        assert!(!s.stato.is_resting("inv"));
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((false, hmi_core::TagQuality::Good))
        );
        // A source that never had the block gets no tag.
        s.reload(vec![sorgente("altra")]).await;
        s.availability_round(&mut scritti, 0).await;
        assert!(s.db.get("altra.expected_absence").await.is_none());
        s.reload(vec![]).await;
    }

    /// The block taken away and the source switched off in the same save,
    /// while the source is at rest: the tag goes false too. Before the
    /// review the source was neither running nor «off with the block», and
    /// the tag stayed true.
    #[tokio::test]
    async fn the_block_taken_away_and_switched_off_ends_the_rest() {
        let s = supervisore_senza_giri();
        s.db.set(
            "cond".into(),
            hmi_core::TagValue::Bool(true),
            hmi_core::TagQuality::Good,
        )
        .await;
        s.reload(vec![sorgente_a_riposo("inv")]).await;
        let mut scritti = Scritti::default();
        s.availability_round(&mut scritti, 0).await;
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((true, hmi_core::TagQuality::Good))
        );
        let mut spenta = sorgente_a_riposo("inv");
        if let SourceDef::ModbusTcp(c) = &mut spenta {
            c.expected_absence = None;
            c.enabled = false;
        }
        s.reload(vec![spenta]).await;
        s.availability_round(&mut scritti, 0).await;
        assert!(!s.stato.is_resting("inv"));
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((false, hmi_core::TagQuality::Good))
        );
        let mut rx = s.db.subscribe();
        s.availability_round(&mut scritti, 0).await;
        assert!(rx.try_recv().is_err(), "written once");
    }

    /// `enabled: false` wins over the rest: the source is off, its
    /// `expected_absence` false and its `disponibile` false.
    #[tokio::test]
    async fn a_switched_off_source_is_not_at_rest() {
        let s = supervisore_senza_giri();
        s.db.set(
            "cond".into(),
            hmi_core::TagValue::Bool(true),
            hmi_core::TagQuality::Good,
        )
        .await;
        let mut spenta = sorgente_a_riposo("inv");
        if let SourceDef::ModbusTcp(c) = &mut spenta {
            c.enabled = false;
        }
        s.reload(vec![spenta]).await;
        let mut scritti = Scritti::default();
        s.availability_round(&mut scritti, 0).await;
        assert!(!s.stato.is_resting("inv"));
        assert_eq!(
            bool_di(&s, "inv.expected_absence").await,
            Some((false, hmi_core::TagQuality::Good))
        );
        assert_eq!(
            bool_di(&s, "inv.disponibile").await,
            Some((false, hmi_core::TagQuality::Good))
        );
    }

    /// The field is written only when false: a project saved again does not
    /// grow `enabled: true` on every source.
    #[test]
    fn enabled_is_written_only_when_false() {
        let on = serde_yaml::to_string(&sorgente("a")).unwrap();
        assert!(!on.contains("enabled"), "{on}");
        let mut off = sorgente("a");
        if let SourceDef::ModbusTcp(c) = &mut off {
            c.enabled = false;
        }
        let testo = serde_yaml::to_string(&off).unwrap();
        assert!(testo.contains("enabled: false"), "{testo}");
        let back: SourceDef = serde_yaml::from_str(&testo).unwrap();
        assert!(!back.enabled());
    }

    #[tokio::test]
    async fn armato_di_default() {
        // Il default sicuro per un impianto: al riavvio si riparte accesi.
        assert!(supervisore().is_armed());
    }

    /// **Il test di Q33.** Disarmato, un `reload` con sorgenti non ne avvia
    /// nessuna — che è il percorso di `PUT /api/project/sources`, del deploy,
    /// dell'import e dell'apertura progetto, tutti insieme.
    #[tokio::test]
    async fn disarmato_un_reload_non_avvia_niente() {
        let s = supervisore();
        s.set_armed(false);
        let (started, _, _) = s.reload(vec![sorgente("a"), sorgente("b")]).await;
        assert_eq!(
            started, 0,
            "a impianto fermo non deve partire nessuna sorgente"
        );
        assert_eq!(s.running_count().await, 0);
    }

    /// E il verso opposto, che è la metà che si dimentica: riarmando, le
    /// sorgenti partono. Un flag che blocca e non si sblocca è peggio del
    /// difetto.
    #[tokio::test]
    async fn riarmato_le_sorgenti_ripartono() {
        let s = supervisore();
        s.set_armed(false);
        s.reload(vec![sorgente("a")]).await;
        assert_eq!(s.running_count().await, 0);

        s.set_armed(true);
        let (started, _, _) = s.reload(vec![sorgente("a")]).await;
        assert_eq!(started, 1, "riarmato, la sorgente deve partire");
        assert_eq!(s.running_count().await, 1);
        s.reload(vec![]).await;
    }

    /// Nel cloud (25-10-2026) nessuna sorgente parte, ma quelle già vive si
    /// fermano: un `reload` vuoto deve poter spegnere.
    #[tokio::test]
    async fn nel_cloud_le_sorgenti_non_partono() {
        let s = supervisore();
        s.reload(vec![sorgente("a")]).await;
        assert_eq!(s.running_count().await, 1);
        s.imposta_nel_cloud(true);
        let (started, stopped, _) = s.reload(vec![sorgente("a"), sorgente("b")]).await;
        assert_eq!(started, 0, "nel cloud non parte niente");
        assert_eq!(stopped, 1, "e quella che c'era si ferma");
        assert_eq!(s.running_count().await, 0);
    }

    /// E l'ordine in `main.rs`: il flag va impostato **prima** che il progetto
    /// si apra al boot. Il primo collaudo nel cloud (25-10-2026) l'aveva dopo:
    /// il test qui sopra passava e le sorgenti partivano lo stesso.
    #[test]
    fn nel_cloud_il_flag_precede_l_apertura_del_progetto() {
        let main = include_str!("../../hmi-runtime/src/main.rs");
        let flag = main
            .find("supervisor.imposta_nel_cloud(")
            .expect("imposta_nel_cloud sparita da main.rs");
        let apertura = main
            .find("Project::load(&project_path)")
            .expect("apertura al boot sparita: aggiornare il test");
        assert!(
            flag < apertura,
            "in main.rs il progetto si apre prima di dire al supervisore che è nel cloud"
        );
    }

    /// Fermare resta possibile da fermi: `reload(vec![])` a impianto disarmato
    /// non deve inciampare nel controllo. Sembra ovvio, ma il controllo è
    /// scritto su `!desired.is_empty()` proprio per questo, e senza quella
    /// condizione un secondo Stop non spegnerebbe ciò che era rimasto vivo.
    #[tokio::test]
    async fn disarmato_si_puo_ancora_fermare() {
        let s = supervisore();
        s.reload(vec![sorgente("a")]).await;
        assert_eq!(s.running_count().await, 1);

        s.set_armed(false);
        let (_, stopped, _) = s.reload(vec![]).await;
        assert_eq!(
            stopped, 1,
            "lo Stop deve spegnere anche a flag già abbassato"
        );
        assert_eq!(s.running_count().await, 0);
    }
}

/// Il nome del thread su cui gira un protocollo (27-10-2026). Dice il **tipo**
/// e non la sorgente: su Linux un nome di thread sta in quindici caratteri, e
/// infilarci anche l'id renderebbe indistinguibili due sorgenti con lo stesso
/// prefisso. Quale sorgente consumi cosa lo dice la pagina Prestazioni, che le
/// misura una per una (`sorgente.<id>`).
///
/// Le due varianti di Modbus condividono il thread perché condividono il
/// plugin; lo stesso per client e server OPC-UA.
fn nome_motore(def: &SourceDef) -> &'static str {
    match def {
        SourceDef::ModbusTcp(_) | SourceDef::ModbusRtu(_) => "hmi-modbus",
        SourceDef::Mqtt(_) => "hmi-mqtt",
        SourceDef::OpcUaServer(_) | SourceDef::OpcUaClient(_) => "hmi-opcua",
        SourceDef::HomeAssistant(_) => "hmi-ha",
        SourceDef::S7(_) => "hmi-s7",
        SourceDef::EnIp(_) => "hmi-enip",
        SourceDef::Host(_) => "hmi-host",
        SourceDef::Plx800Io(_) => "hmi-plx800",
        SourceDef::LogicLab(_) => "hmi-logiclab",
        SourceDef::HttpProbe(_) => "hmi-httpprobe",
        SourceDef::SshExec(_) => "hmi-sshexec",
    }
}
