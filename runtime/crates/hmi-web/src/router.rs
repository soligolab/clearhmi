use crate::global_scripts::GlobalScriptSupervisor;
use crate::notifications::NotificationSupervisor;
use crate::recipe::{RecipeApplyEvent, RecipeDef};
use crate::source_supervisor::SourceSupervisor;
use crate::synoptic::{safe_filename, FaceplateDef, SynopticPage};
use axum::{
    body::{Body, Bytes},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Extension, Path, Query, Request, State,
    },
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, delete, get, post, put},
    Json, Router,
};
use hmi_auth::{AuthState, Credentials, LoginError, Role};
use hmi_core::{
    AlarmDb, AlarmDef, AlarmEvent, AlarmState, CustomSymbol, FunctionDef, GlobalScriptDef,
    LanguageTable, LogBus, LogEvent, Membro, NotificationConfig, PageLayoutConfig, Project,
    ProjectMeta, SourceDef, TagDb, TagDef, TagId, TagQuality, TagState, TagUpdate, TagValue,
    TagWriteBus, TypeDef, WriteError, MAX_FUNCTION_CODE_BYTES,
};
use hmi_historian::{DatastoreRegistry, Historian, Sample};
use hmi_pyscript::{Engine as PyEngine, ExecOutput};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{Cursor, Write},
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;
use tracing::{info, warn};

/// Resolved function registry keyed by name. Hot-swapped on every
/// `PUT /api/project/functions` so the run endpoint always sees the
/// latest body without a restart.
pub type FunctionsRegistry = Arc<RwLock<HashMap<String, FunctionDef>>>;

/// Hot-swappable datastore registry. Replaced on every `open_project` so
/// the historian connects to the new project's backends without a restart.
pub type RegistryCell = Arc<RwLock<Option<Arc<DatastoreRegistry>>>>;

/// List of `(tag_id, expression)` pairs for derived/calculated tags.
/// Updated whenever the project's tag list changes; read by the derived-tag
/// evaluator task that runs in the runtime.
pub type DerivedTagsRegistry = Arc<RwLock<Vec<(String, String)>>>;

/// List of `(tag_id, GeneratorSpec)` pairs for native waveform tags (T-69
/// Fase D). Updated whenever the project's tag list changes; read by the
/// fixed-tick generator supervisor that runs in the runtime — sibling of
/// `DerivedTagsRegistry` but time-driven instead of event-driven.
pub type GeneratorTagsRegistry = Arc<RwLock<Vec<(String, hmi_core::GeneratorSpec)>>>;

/// Mutable handle on the currently-active project directory. `None` means
/// "no project open" — handlers that need a project dir gate on this and
/// return 503. Wrapped in RwLock so `open`/`close` can swap it in-place
/// without rebuilding the whole AppState.
pub type ActiveProjectDir = Arc<RwLock<Option<PathBuf>>>;

/// Swappable handle for the global-script supervisor. `None` = no project open
/// or project has no global_scripts.
pub type ScriptSupervisorCell = Arc<RwLock<Option<GlobalScriptSupervisor>>>;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<TagDb>,
    pub bus: Arc<TagWriteBus>,
    pub alarms: Arc<AlarmDb>,
    pub historian: Arc<Historian>,
    /// Multi-backend datastore registry. Hot-swapped on every `open_project`.
    /// `None` when no project is open or the project has no `datastores`.
    pub registry: RegistryCell,
    pub py: PyEngine,
    pub auth: Arc<AuthState>,
    /// L'**Admin del dispositivo** (11-10-2026): nasce con l'abbinamento e vive
    /// in `<config>/utenti_dispositivo.yaml`, fuori dal progetto, così un
    /// deploy non lo porta via. Vale accanto agli utenti del progetto.
    pub auth_dispositivo: Arc<AuthState>,
    /// Il codice di abbinamento di questo pannello (`abbinamento.rs`).
    pub abbinamento: Arc<crate::abbinamento::Abbinamento>,
    pub supervisor: Arc<SourceSupervisor>,
    pub script_supervisor: ScriptSupervisorCell,
    /// Contatore che avanza a ogni modifica del PROGETTO (non dei tag): import,
    /// apertura, ripristino di un backup, salvataggio di un sinottico.
    ///
    /// Serve al viewer LVGL, che scarica la pagina una volta sola e non si
    /// accorgerebbe mai di una modifica — si finiva a guardare una pagina
    /// vecchia credendola nuova, e una volta è costato una diagnosi sbagliata
    /// (OPEN_QUESTIONS Q20). `/ws/tags` inoltra un messaggio
    /// `{"type":"project_changed"}` a ogni avanzamento e il viewer si ridisegna.
    ///
    /// `watch` e non `broadcast`: qui interessa solo "è cambiato qualcosa da
    /// quando guardavo", non ricevere ogni singolo evento. Un `watch` non può
    /// restare indietro, e perdere eventi intermedi è esattamente ciò che si
    /// vuole quando la reazione è "ricarica tutto".
    /// Questa istanza è un IDE senza viewer (`--viewer-port` non passato,
    /// cioè `start_editor.sh`). Serve a **negare l'esistenza** di funzioni che
    /// hanno senso solo sul PC di sviluppo: la configurazione dell'assistente
    /// IA vive qui, e su un runtime che serve un impianto non deve esserci.
    /// La decisione la prende `main.rs`, che è l'unico posto a sapere se il
    /// listener del viewer è stato aperto.
    pub ide_only: bool,
    /// La cartella della SPA (`--www`), quando c'è. Serve alla console per
    /// elencare i marchi disponibili, che sono file statici lì dentro: il Rust
    /// non ha mai saputo nulla dei marchi, e l'unico modo di conoscerli è
    /// guardare la cartella che li serve.
    pub www_dir: Option<Arc<PathBuf>>,
    /// Gli utenti **dell'installazione**: chi apre l'IDE. Presente solo sulle
    /// istanze IDE — su un dispositivo gli utenti sono quelli del progetto, e
    /// mescolare i due elenchi è il guasto del 14-09-2026 (vedi `hmi-identita`).
    pub identita: Option<hmi_identita::Identita>,
    /// `--senza-autenticazione`: a **declared** shortcut for local
    /// development. `main.rs` refuses to start when the machine's outbound
    /// address is public (a private LAN is accepted). It does not catch a
    /// server behind NAT or a port forward: it is a shortcut, not a guard.
    pub senza_auth_sviluppo: bool,
    /// Codice monouso del **primo accesso**, stampato all'avvio quando
    /// l'installazione non ha ancora nessun utente. Dimostra accesso alla
    /// macchina invece di fidarsi di chi arriva per primo alla pagina
    /// (decisione 42; è lo stesso meccanismo del codice di abbinamento dei
    /// pannelli, decisione CRA 4). Smette di valere da sé appena un utente
    /// esiste: la rotta che lo usa rifiuta se `ha_utenti`.
    pub token_primo_accesso: Option<Arc<String>>,
    /// Il segreto che il gateway rimanda a ogni richiesta, quando questo
    /// processo gira con `--auth-delegata`.
    ///
    /// `Some` vuol dire «chi sono lo dice il gateway»: l'archivio delle
    /// identita qui non c'e' (si monta solo la cartella del progetto,
    /// decisione 25). `main.rs` rifiuta di partire se la bandiera c'e' e il
    /// segreto no.
    pub segreto_gateway: Option<Arc<String>>,
    /// La regia dei container, quando questo processo **è** il gateway
    /// (`--gateway`).
    ///
    /// `Some` e `segreto_gateway: Some` sono i due lati opposti della stessa
    /// cosa e non stanno mai insieme: qui si comanda podman e si sa chi sono
    /// gli utenti, là si è comandati e l'identità arriva in un'intestazione.
    pub regia: Option<Arc<crate::gateway::progetti::Regia>>,
    /// Come questo container di progetto si fa riconoscere dal gateway quando
    /// lo chiama (`gateway/ritorno.rs`). Vuoto fuori dal gateway.
    pub ritorno: Arc<crate::gateway::ritorno::Ritorno>,
    /// I secchi di gettoni per indirizzo (C6, 17-10-2026). Vedi `limiti.rs`.
    pub limiti: Arc<crate::limiti::Limiti>,
    /// I pannelli collegati col tunnel, quando questo processo è il gateway.
    pub tunnel: Option<Arc<crate::tunnel::multiplex::Registro>>,
    /// Chi può entrare nel tunnel. Vedi `tunnel::gateway::Ammessi`.
    pub pannelli_ammessi: Option<Arc<crate::tunnel::gateway::Ammessi>>,
    /// I pannelli abbinati col codice (`tunnel/abbinati.rs`), quando questo
    /// processo è il gateway.
    pub pannelli_abbinati: Option<Arc<crate::tunnel::abbinati::Abbinati>>,
    /// I pannelli collegati in attesa di abbinamento, per codice.
    pub pannelli_in_attesa: Option<Arc<crate::tunnel::abbinati::InAttesa>>,
    pub project_epoch: Arc<tokio::sync::watch::Sender<u64>>,
    pub functions: FunctionsRegistry,
    pub derived_tags: DerivedTagsRegistry,
    pub generator_tags: GeneratorTagsRegistry,
    pub project_dir: ActiveProjectDir,
    /// Chi ha aperto il progetto attivo (l'utente di `open_project`), `None`
    /// a progetto chiuso. Serve solo a `entra`: chi **rientra** dal modale
    /// «Sessione scaduta» ritrova il progetto che aveva aperto lui, invece di
    /// vederselo chiudere sotto le mani (30-10-2026).
    pub aperto_da: Arc<std::sync::Mutex<Option<String>>>,
    pub projects_root: Arc<PathBuf>,
    pub templates_root: Arc<PathBuf>,
    /// Il catalogo dei dispositivi del prodotto (`--catalog-root`); quello
    /// dell'utente sta in `config_dir`. Vedi `catalogo.rs`.
    pub catalog_root: Arc<PathBuf>,
    pub logs: Arc<LogBus>,
    pub logs_dir: Arc<PathBuf>,
    pub started_at: std::time::Instant,
    /// Parsed CIDR entries from `HMI_IP_ALLOWLIST`. Empty = no restriction.
    pub ip_allowlist: Arc<Vec<(std::net::IpAddr, u8)>>,
    /// In-memory log of recipe apply events. Cleared on project open/close.
    pub recipe_log: Arc<RwLock<Vec<RecipeApplyEvent>>>,
    /// Active notification supervisor (email + escalation). Replaced on project open.
    pub notification_supervisor: Arc<RwLock<Option<NotificationSupervisor>>>,
    /// Active Telegram sender (drains the shared message channel). `None` when
    /// no Telegram channel is configured. Its `sender()` is shared by the alarm
    /// supervisor and the script `send_telegram` binding. Replaced on project open.
    pub telegram_sender: Arc<RwLock<Option<crate::telegram::TelegramSender>>>,
    /// Runtime config directory (where tls.crt/tls.key live). Used by TLS management endpoints.
    pub config_dir: Arc<PathBuf>,
    /// Q49: le impronte dei certificati dei dispositivi già visti (`known_hosts` per TLS).
    pub certificati: Arc<crate::certificati::ImprontaStore>,
    /// Path to the TLS certificate PEM for `GET /cert` (browser import).
    /// `None` when running in plain HTTP mode (no TLS configured).
    pub cert_path: Option<Arc<PathBuf>>,
    /// True while scripts/package.sh is running. Prevents concurrent builds.
    pub build_running: crate::packaging::BuildLock,
    /// Repository root (where scripts/package.sh lives). None on deployed instances.
    pub repo_root: crate::packaging::RepoRoot,
    /// Currently-connected remote runtime target (set by POST /api/remote/connect).
    /// `None` when no remote is connected. Used by the WS relay handlers.
    pub remote_target: Arc<RwLock<Option<crate::remote::RemoteTarget>>>,
    /// Append-only, hash-chained audit log (OPEN_QUESTIONS Q8). One process-wide
    /// log spanning project open/close — not reset on project switch, so the
    /// trail of "who did what" survives across projects.
    pub audit: Arc<hmi_audit::AuditLog>,
    /// Known-projects registry (name -> path + last_opened_ms), touched on every
    /// create/open. Backs the "recent projects" list and lets projects live
    /// outside `projects_root` (custom parent path chosen at creation).
    pub known_projects: Arc<crate::project_registry::ProjectRegistry>,
    /// Short id unique to this runtime instance, persisted in
    /// `config_dir/instance_id`. Used to derive collision-free MQTT client
    /// ids when a source has `random_client_id` enabled (see
    /// `resolve_mqtt_client_ids` in `projects.rs`).
    pub instance_id: Arc<String>,
    /// Serializza open/close/delete/upload di progetto. Due `open_project`
    /// concorrenti (deploy arrivato doppio, 2026-08-21) passavano entrambi
    /// da `reload(vec![])` a mappa vuota e avviavano 4 task MQTT per 2
    /// sorgenti: il secondo `insert` orfanava i primi due, che restavano
    /// connessi al broker con gli stessi client id — takeover infinito.
    pub project_switch_lock: Arc<tokio::sync::Mutex<()>>,
    /// Un solo deploy remoto alla volta: il 2026-08-21 la sequenza
    /// delete+upload+open è arrivata DUE volte a 1 ms di distanza sul target
    /// (vedi `project_switch_lock`). `try_lock` → 409 se già in corso.
    pub deploy_lock: Arc<tokio::sync::Mutex<()>>,
    /// Serializza ogni **leggi-modifica-scrivi** su `project.yaml` (Q30).
    ///
    /// Tutte le scritture su quel file rileggono, deserializzano, modificano e
    /// riscrivono. Senza lock due scritture in volo insieme partono dallo
    /// stesso file e l'ultima cancella la modifica dell'altra — senza errore,
    /// senza avviso, col salvataggio che riesce. Misurato in un browser il
    /// 2026-08-31: una proposta dell'assistente che creava un tag **e** una
    /// sorgente; dopo Salva sul disco c'era la sorgente e non il tag.
    ///
    /// **È sempre il lock più interno.** Due percorsi lo prendono tenendo già
    /// `project_switch_lock` (`open_project` → `migrate_legacy_project_dirs`,
    /// `upload_project_zip`); nessuno fa il contrario, e nessuno deve farlo.
    ///
    /// `tokio::sync::Mutex` **non è rientrante**: chi lo tiene non può chiamare
    /// `patch_project`, che se lo prende da sé. È la trappola in cui cade il
    /// prossimo che aggiunge un percorso di scrittura — si manifesta come un
    /// handler che non risponde più, non come un errore.
    ///
    /// Uno solo per tutte le directory di progetto, deliberatamente: nel PoC un
    /// processo serve un progetto alla volta, e serializzare due progetti
    /// diversi non costa niente di percepibile.
    pub project_write_lock: Arc<tokio::sync::Mutex<()>>,
    /// Which IDE tab may write each project (21-11-2026): see `project_lock.rs`.
    pub project_lock: Arc<crate::project_lock::ProjectLock>,
}

impl AppState {
    /// Part of the cloud: a project container behind the gateway, or the
    /// gateway itself. Both sit on the platform's network, so an address the
    /// customer chose (the local model) must be a public one. The gateway
    /// counts too: it has no `segreto_gateway`, and asking only for that left
    /// it free to reach the containers of every company.
    pub fn in_cloud(&self) -> bool {
        self.segreto_gateway.is_some() || self.regia.is_some()
    }

    /// This instance commands a device: neither an IDE instance (no viewer),
    /// nor the cloud gateway, nor a project container behind it.
    pub fn is_device(&self) -> bool {
        !self.ide_only && self.regia.is_none() && self.segreto_gateway.is_none()
    }
}

/// F3.1: la scrittura di `tag` è consentita a `role`? La mappa per-tag vive
/// in TagDb (riempita con lo scaling a open/import/PUT-tags); un tag senza
/// `write_min_role` segue la regola storica (Operator+).
pub(crate) async fn tag_write_allowed(
    db: &hmi_core::TagDb,
    tag: &str,
    role: hmi_auth::Role,
) -> bool {
    let min = match db.write_role_of(tag).await.as_deref() {
        Some("Viewer") => hmi_auth::Role::Viewer,
        Some("Supervisor") => hmi_auth::Role::Supervisor,
        Some("Admin") => hmi_auth::Role::Admin,
        Some(_) | None => hmi_auth::Role::Operator,
    };
    role >= min
}

/// "Viewer" | "Operator" | "Supervisor" | "Admin" as a role; anything else is
/// Operator, the historic threshold.
pub(crate) fn role_from_name(name: &str) -> hmi_auth::Role {
    match name {
        "Viewer" => hmi_auth::Role::Viewer,
        "Supervisor" => hmi_auth::Role::Supervisor,
        "Admin" => hmi_auth::Role::Admin,
        _ => hmi_auth::Role::Operator,
    }
}

/// Resolve the active project directory or return 503. Used at the top
/// of every handler that needs a project dir (most of them).
pub async fn active_dir(state: &AppState) -> Result<PathBuf, StatusCode> {
    state
        .project_dir
        .read()
        .await
        .clone()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

// 26 argomenti: e' il vero odore di questo file, da rifare con una struct di configurazione (referto 2026-09-09).
#[allow(clippy::too_many_arguments)]
/// Il ripiego della SPA: una rotta del client **non è** una risorsa mancante.
///
/// `ServeDir::not_found_service` forza il 404 — in tower-http è letteralmente
/// `fallback(SetStatus::new(…, NOT_FOUND))` — quindi fino al 28-10-2026 **ogni**
/// indirizzo gestito dal router del browser usciva con `404` e la pagina
/// dentro, radice compresa. Il browser la disegna lo stesso, ed è per questo
/// che non se n'era accorto nessuno in sedici mesi; ma per chiunque non sia un
/// browser — una sonda di disponibilità, un controllo di salute, un proxy che
/// decide se mettere in cache, un motore di ricerca — quel sito è rotto.
/// Misurato su `https://sws.soligo.net/` il 28-10-2026: `HTTP/2 404` con 5 838
/// byte di HTML buono.
///
/// **Rispondere 200 a tutto però sarebbe peggio.** `/assets/manca.js` deve
/// restare un 404: col 200 il browser riceve HTML dove si aspetta uno script,
/// con lo stato che dice «è andato bene», e l'errore che ne esce non nomina il
/// file mancante. Quindi si distingue, con tre segnali in ordine di precisione.
fn e_navigazione(h: &axum::http::HeaderMap, percorso: &str) -> bool {
    // 1. `Sec-Fetch-Mode: navigate` — lo mandano tutti i browser correnti, ed è
    //    il browser stesso che dichiara «sto aprendo una pagina».
    let chiede_html = h
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|a| a.contains("text/html"));
    if let Some(m) = h.get("sec-fetch-mode").and_then(|v| v.to_str().ok()) {
        // Anche una `fetch` che chiede **esplicitamente** HTML vuole la pagina
        // (29-10-2026): il `buildWatcher` dell'IDE rilegge la pagina d'ingresso
        // per accorgersi di un frontend nuovo, e col 404 la barra «nuova
        // versione» non compariva più dal 28-10. Le richieste incorporate
        // (`no-cors`: script, immagini) restano fuori: non sono una pagina.
        return m.eq_ignore_ascii_case("navigate")
            || ((m.eq_ignore_ascii_case("cors") || m.eq_ignore_ascii_case("same-origin"))
                && chiede_html);
    }
    // 2. `Accept: text/html` — il ripiego per i browser vecchi.
    if chiede_html {
        return true;
    }
    // 3. L'ultimo pezzo del percorso non ha un'estensione. Serve a `curl /`
    //    e a qualunque sonda che non mandi nessuna delle due intestazioni:
    //    senza questo, un controllo di salute sulla radice continuerebbe a
    //    leggere 404 ed è esattamente il caso che ha fatto nascere la
    //    correzione.
    !percorso.rsplit('/').next().is_some_and(|f| f.contains('.'))
}

/// Serve la pagina d'ingresso con **200**, o un 404 onesto se non è una
/// navigazione (o se la pagina non c'è davvero).
async fn ripiego_spa(
    axum::extract::State(indice): axum::extract::State<std::sync::Arc<std::path::PathBuf>>,
    req: axum::extract::Request,
) -> Response {
    if !e_navigazione(req.headers(), req.uri().path()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(indice.as_path()).await {
        Ok(byte) => (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            byte,
        )
            .into_response(),
        // La pagina d'ingresso non c'è davvero: qui il 404 è la risposta giusta.
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    alarms: Arc<AlarmDb>,
    historian: Arc<Historian>,
    registry: RegistryCell,
    py: PyEngine,
    auth: Arc<AuthState>,
    supervisor: Arc<SourceSupervisor>,
    script_supervisor: ScriptSupervisorCell,
    functions: FunctionsRegistry,
    derived_tags: DerivedTagsRegistry,
    generator_tags: GeneratorTagsRegistry,
    project_dir: ActiveProjectDir,
    projects_root: Arc<PathBuf>,
    templates_root: Arc<PathBuf>,
    catalog_root: Arc<PathBuf>,
    logs: Arc<LogBus>,
    logs_dir: Arc<PathBuf>,
    started_at: std::time::Instant,
    ip_allowlist: Arc<Vec<(std::net::IpAddr, u8)>>,
    config_dir: Arc<PathBuf>,
    cert_path: Option<Arc<PathBuf>>,
    www_dir: Option<PathBuf>,
    // Operator-only hardening (--no-admin): la porta admin porta solo la gestione
    // remota e il viewer non serve la SPA dell'IDE. Vedi `deploy_only_app`.
    lockdown: bool,
    // Istanza IDE-only (nessun `--viewer-port`): vedi `AppState::ide_only`.
    ide_only: bool,
    audit: Arc<hmi_audit::AuditLog>,
    known_projects: Arc<crate::project_registry::ProjectRegistry>,
    instance_id: Arc<String>,
    // Utenti dell'installazione (solo IDE) e scorciatoia di sviluppo: vedi i
    // campi omonimi di `AppState`.
    identita: Option<hmi_identita::Identita>,
    senza_auth_sviluppo: bool,
    token_primo_accesso: Option<Arc<String>>,
    segreto_gateway: Option<String>,
    regia: Option<Arc<crate::gateway::progetti::Regia>>,
    pannelli_ammessi: Option<Arc<crate::tunnel::gateway::Ammessi>>,
    // Lo `AppState` torna al chiamante insieme ai due router: `main.rs` deve
    // avviare i servizi del progetto auto-aperto al boot (notifiche, script
    // globali) e quei supervisori vivono qui dentro.
) -> (Router, Router, AppState) {
    // Canale di notifica "il progetto è cambiato" (Q20). Creato qui e non
    // passato dall'esterno: nessun chiamante di `build()` ha motivo di
    // conoscerlo, e chi deve segnalare usa `signal_project_changed(&state, …)`.
    let (project_epoch, _) = tokio::sync::watch::channel(0u64);
    let project_epoch = Arc::new(project_epoch);

    // Q49: l'archivio delle impronte vive accanto alla configurazione, come known_hosts.
    let certificati = Arc::new(crate::certificati::store_dispositivi(&config_dir));
    let state = AppState {
        www_dir: www_dir.clone().map(Arc::new),
        identita,
        senza_auth_sviluppo,
        token_primo_accesso,
        ritorno: Arc::new(crate::gateway::ritorno::Ritorno::dall_ambiente(
            segreto_gateway.is_some(),
        )),
        limiti: Arc::new(crate::limiti::Limiti::dall_ambiente()),
        // Un pannello è ciò che non è né IDE, né gateway, né container dietro
        // il gateway: solo lì esistono abbinamento e Admin del dispositivo.
        abbinamento: Arc::new(crate::abbinamento::Abbinamento::apri(
            &config_dir,
            !ide_only && regia.is_none() && segreto_gateway.is_none(),
        )),
        auth_dispositivo: utenti_dispositivo(
            &config_dir,
            !ide_only && regia.is_none() && segreto_gateway.is_none(),
        ),
        segreto_gateway: segreto_gateway.map(Arc::new),
        tunnel: regia.is_some().then(crate::tunnel::gateway::registro_nuovo),
        pannelli_abbinati: regia
            .is_some()
            .then(|| Arc::new(crate::tunnel::abbinati::Abbinati::apri(&config_dir))),
        pannelli_in_attesa: regia
            .is_some()
            .then(|| Arc::new(crate::tunnel::abbinati::InAttesa::default())),
        pannelli_ammessi,
        regia,
        db,
        bus,
        alarms,
        historian,
        registry,
        py,
        auth,
        supervisor,
        script_supervisor,
        ide_only,
        project_epoch,
        functions,
        derived_tags,
        generator_tags,
        project_dir,
        aperto_da: Arc::new(std::sync::Mutex::new(None)),
        projects_root,
        templates_root,
        catalog_root,
        logs,
        logs_dir,
        started_at,
        ip_allowlist,
        recipe_log: Arc::new(RwLock::new(Vec::new())),
        notification_supervisor: Arc::new(RwLock::new(None)),
        telegram_sender: Arc::new(RwLock::new(None)),
        config_dir,
        cert_path,
        build_running: crate::packaging::new_build_lock(),
        repo_root: crate::packaging::new_repo_root(),
        remote_target: Arc::new(RwLock::new(None)),
        certificati,
        audit,
        known_projects,
        instance_id,
        project_switch_lock: Arc::new(tokio::sync::Mutex::new(())),
        deploy_lock: Arc::new(tokio::sync::Mutex::new(())),
        project_write_lock: Arc::new(tokio::sync::Mutex::new(())),
        project_lock: Arc::new(crate::project_lock::ProjectLock::new()),
    };
    // Build the runtime router (7443) before consuming state for admin.
    let runtime_app = build_runtime_inner(state.clone(), www_dir.clone());

    // Routes that need Admin privileges (PUT /api/project/* — schema edits,
    // plus the multi-user CRUD).
    let admin_routes = Router::new()
        .route("/api/project/tags", put(update_project_tags))
        .route("/api/project/tag-renames", post(add_tag_rename))
        .route("/api/project/types", put(update_project_types))
        .route("/api/project/tags/import-csv", post(import_tags_csv))
        .route("/api/project/languages", put(update_project_languages))
        // Traduzione automatica della tabella lingue. **Solo IDE**: tradurre è
        // progettazione, il dispositivo in campo è spesso senza Internet (Q43,
        // punto 5), e il gate sta dentro l'handler come per `/api/ai/config`.
        .route(
            "/api/project/languages/translate",
            post(crate::traduttore::traduci_progetto),
        )
        .route("/api/project/sources", put(update_project_sources))
        .route("/api/project/alarms", put(update_project_alarms))
        .route("/api/project/functions", put(update_project_functions))
        .route(
            "/api/project/custom-symbols",
            put(update_project_custom_symbols),
        )
        // I simboli disegnati nel progetto (piano 2026-11-03-assistente-genera-simboli-e-sinottici).
        .route("/api/project/simboli", put(crate::simboli_progetto::salva))
        .route(
            "/api/simboli/compila",
            post(crate::simboli_progetto::compila),
        )
        // The symbol editor: a library symbol as a description to start from
        // (plan 2026-11-18-editor-dei-simboli).
        .route(
            "/api/symbols/library/:family/:slug",
            get(crate::simboli_progetto::library_description),
        )
        .route(
            "/api/symbols/catalog",
            get(crate::simboli_progetto::catalog),
        )
        .route(
            "/api/symbols/explicit-ports",
            post(crate::simboli_progetto::explicit_ports),
        )
        // The AI on one IDE field (plan of 20-11-2026).
        .route("/api/ai/field", post(crate::simboli_progetto::ai_field))
        .route("/api/project/datastores", put(update_project_datastores))
        .route(
            "/api/project/global-scripts",
            put(update_project_global_scripts),
        )
        .route("/api/project/reports", put(update_project_reports))
        // The energy section (05-12-2026, plan 2026-11-01-gestione-energia).
        .route("/api/project/energy", put(update_project_energy))
        .route(
            "/api/project/notifications",
            put(update_project_notifications),
        )
        // The panel's users from LDAP (plan 2026-11-21-p6-2fa-e-ldap).
        .route("/api/project/ldap", put(crate::ldap_auth::save))
        .route("/api/auth/ldap/test", post(crate::ldap_auth::test_route))
        .route("/api/project/page-layout", put(update_project_page_layout))
        // Lo stile dei simboli del progetto (Fase 4 del piano dei simboli di libreria).
        .route(
            "/api/project/symbol-style",
            put(update_project_symbol_style),
        )
        // The object style of the project (plan 2026-10-30-stile-grafico-di-progetto).
        .route(
            "/api/project/object-style",
            put(update_project_object_style),
        )
        // Le regole IA del progetto (04-11-2026, piano un-modello-per-ogni-scopo).
        .route("/api/project/ai", put(update_project_ai))
        .route("/api/project/pannello", put(update_project_pannello))
        .route(
            "/api/project/control-panel",
            put(update_project_control_panel),
        )
        // The panel the project remembers (plan of 20-11-2026, device per project).
        .route("/api/project/last-device", put(update_project_last_device))
        // The project lock (21-11-2026): Admin like every project write, since
        // it is the right to write that it hands out.
        .route("/api/project/lock", post(project_lock_claim))
        .route("/api/project/lock/release", post(project_lock_release))
        // T-58 — il motore di rendering del progetto. Fino all'11-09-2026 si
        // sceglieva solo alla creazione e poi si cambiava editando
        // `project.yaml` a mano, con una trappola: il runtime riscrive il file
        // **dalla memoria** al primo salvataggio, quindi la modifica fatta a
        // progetto aperto spariva. Passando di qui il progetto in memoria si
        // aggiorna, e `display_target::publish` riscrive `display-target` da sé.
        .route("/api/project/target", put(update_project_target))
        .route(
            "/api/project/impostazione-iniziale",
            delete(fine_impostazione_iniziale),
        )
        .route(
            "/api/project/backup-config",
            put(update_project_backup_config),
        )
        // L'ora del giro notturno di ritenzione (20-10-2026), come le impostazioni
        // dei backup automatici: nel progetto, Admin.
        .route("/api/project/retention-time", put(update_ritenzione_ora))
        .route("/api/notifications/test-telegram", post(test_telegram))
        .route("/api/notifications/test-email", post(test_email))
        .route("/api/telefono/prova", post(crate::telefono::prova))
        .route(
            "/api/notifications/telegram-bot",
            post(telegram_bot_identity),
        )
        .route(
            "/api/notifications/telegram-chats",
            post(detect_telegram_chats),
        )
        .route("/api/project/rollback", post(trigger_rollback))
        // GitOps: `git pull --ff-only` e ricarica del progetto. Stava fra le
        // rotte da Operator fino al 20-10-2026, mentre Rollback, prova e fork
        // volevano l'Admin — ma tirare dentro una versione nuova del progetto
        // cambia l'impianto quanto tornare indietro. Svista, non scelta
        // (decisione del maintainer).
        .route("/api/project/deploy", post(trigger_deploy))
        // Prova di un commit vecchio (piano 2026-09-26-gestore-repository-
        // progetto, Fase 2): stessa classe di rischio del Rollback.
        .route("/api/project/git/prova", post(git_entra_in_prova))
        .route("/api/project/git/prova/esci", post(git_esci_dalla_prova))
        .route("/api/project/git/prova/riparti", post(git_riparti_da_qui))
        // Fork: un progetto nuovo da un commit (Fase 3) — crea una cartella di
        // progetto come «Duplica», stessa classe di rischio.
        .route("/api/project/git/fork", post(git_fork))
        // Bulk project export/import (single ZIP carrying project.yaml +
        // every synoptic). Destructive on the import side — Admin only.
        .route("/api/project/export", get(export_project_zip))
        .route(
            "/api/project/import",
            put(import_project_zip).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        // Backup management (admin-only; restore is destructive).
        .route(
            "/api/backups",
            get(crate::backups::list_backups_handler).post(crate::backups::create_backup_handler),
        )
        .route(
            "/api/backups/:name",
            delete(crate::backups::delete_backup_handler),
        )
        .route(
            "/api/backups/:name/restore",
            post(crate::backups::restore_backup_handler),
        )
        .route(
            "/api/backups/:name/download",
            get(crate::backups::download_backup_handler),
        )
        // I report programmati (P3, 26-10-2026): l'elenco coi file, lo
        // scaricamento, «Genera ora».
        .route("/api/reports", get(crate::report::elenco_handler))
        .route(
            "/api/reports/:id/:file",
            get(crate::report::scarica_handler),
        )
        .route("/api/reports/preview", post(crate::report::preview_handler))
        .route(
            "/api/reports/:id/genera",
            post(crate::report::genera_handler),
        )
        .route("/api/auth/users", get(list_users).post(create_user))
        // Lato ricevente di "Aggiorna utenti sul dispositivo".
        .route(
            "/api/auth/users-file",
            put(crate::projects::replace_users_file),
        )
        // The comparison before the users go (19-12-2026): what would change,
        // never a password hash.
        .route(
            "/api/auth/users-file/compare",
            post(crate::projects::compare_users_file),
        )
        // Lato ricevente di "Invia Client ID al dispositivo connesso" —
        // override per-device del client_id MQTT, esterno a project.yaml.
        .route(
            "/api/mqtt/source/:id/client-id-override",
            put(crate::projects::set_mqtt_client_id_override),
        )
        .route(
            "/api/auth/users/:username",
            axum::routing::put(update_user).delete(delete_user),
        )
        // Git push: push to default remote/branch. Admin-only (risk of exposing credentials).
        .route("/api/project/git/push", post(git_push))
        // Aggancia il progetto a un repository (init + set/replace origin) — stessa
        // classe di rischio del push (configura dove finiscono commit/tag).
        .route("/api/project/git/init", post(git_init))
        // Chiave SSH del repository del progetto: elenco da `~/.ssh` e scelta
        // (`core.sshCommand`). Stessa classe di rischio del push: decide con
        // quale identità si parla col remote.
        .route("/api/project/git/ssh-keys", get(list_git_ssh_keys))
        .route("/api/project/git/ssh-key", put(set_git_ssh_key))
        // La chiave del progetto (15-10-2026, git nel cloud): leggerne la
        // pubblica, generarla. La privata non esce mai dal runtime.
        .route(
            "/api/project/git/ssh-key/progetto",
            get(get_chiave_progetto).post(genera_chiave_progetto),
        )
        // Chi firma i commit del progetto (user.name/user.email locali).
        .route("/api/project/git/identity", put(set_git_identity))
        // Push/elimina un tag — stessa classe di rischio di push/rollback.
        .route("/api/project/git/tags/:name/push", post(push_git_tag))
        .route("/api/project/git/tags/:name", delete(delete_git_tag))
        // T-28: local package build + SSH device deploy.
        .route("/api/build/package", post(crate::packaging::build_package))
        .route("/api/build/packages", get(crate::packaging::list_packages))
        // Q51: dice all'editor se gira da un checkout (`repo_root`). Con `false`
        // l'editor nasconde build e deploy binario, che senza repo falliscono
        // sempre. Non sta in `deploy_only_app`: un dispositivo non ha repo.
        .route("/api/build/stato", get(crate::packaging::stato_build))
        .route("/api/deploy/device", post(crate::packaging::deploy_device))
        // Container install via SSH — stesso deploy del binario nudo sopra,
        // ma installa il runtime come container Podman rootless (nessun sudo).
        .route(
            "/api/build/container-packages",
            get(crate::packaging::list_container_packages),
        )
        .route(
            "/api/deploy/device-container",
            post(crate::packaging::deploy_device_container),
        )
        // Toglie dal known_hosts di questo PC le chiavi di un dispositivo che
        // ha cambiato identità (factory reset). Mai automatico: ci si arriva
        // solo dal pulsante che compare quando il deploy si ferma per questo.
        .route(
            "/api/device/hostkey/forget",
            post(crate::packaging::dimentica_chiave_host),
        )
        // Q49: gemello per il certificato TLS del dispositivo.
        .route(
            "/api/device/cert/forget",
            post(crate::remote::dimentica_certificato),
        )
        // Q52: sonda il dispositivo via ssh PRIMA di installare (podman, subuid,
        // linger, spazio, architettura → variante immagine). La password è solo
        // in transito: mai salvata, mai nell'audit.
        .route("/api/device/probe", post(crate::sonda::sonda_dispositivo))
        // Q52: tabella dei dispositivi in rete (ssh/sftp/workstation/sws), non
        // solo runtime SWS. Admin perché serve a installare; `/api/discover`
        // (supervisor, solo runtime SWS) resta com'è per «Connetti».
        .route(
            "/api/discover/dispositivi",
            get(crate::discover::discover_dispositivi),
        )
        // Q50: la lista dei dispositivi registrati (Device → Dispositivi),
        // sul server in <progetti>/.ambiente/dispositivi.yaml invece che nel
        // browser. Etichetta, URL, utente: mai la password.
        .route(
            "/api/devices",
            get(crate::dispositivi::elenca_dispositivi).put(crate::dispositivi::salva_dispositivi),
        )
        // Lifecycle on an already-installed container (status/start/stop/
        // restart/enable/disable/restart-policy/uninstall) — locally on this
        // host or over SSH, independent of any prior deploy's remote_dir.
        .route(
            "/api/deploy/device-container/manage",
            post(crate::packaging::manage_device_container),
        )
        // Audit log (OPEN_QUESTIONS Q8): who-did-what trail, tamper-evident.
        .route("/api/audit", get(get_audit_tail))
        .route("/api/audit/verify", get(get_audit_verify))
        // T-50 — lo schema del progetto e il giudizio su una modifica proposta.
        //
        // `POST /api/project/validate` riceve un progetto e **non lo salva**:
        // è l'unico endpoint che sembra scrivere e non scrive. È deliberato —
        // serve a sapere se una modifica sta in piedi *prima* di applicarla,
        // che è il ciclo con cui un assistente si corregge da solo invece di
        // lasciare il difetto al pannello. Vale anche senza IA: prima non
        // c'era modo di chiedere «questo progetto è valido?» senza rovinarlo.
        .route(
            "/api/project/validate",
            post(crate::schema_api::validate_project),
        )
        .route(
            "/api/schema/synoptic",
            get(crate::schema_api::schema_synoptic),
        )
        .route("/api/schema/source", get(crate::schema_api::schema_source))
        // La chat dell'assistente. Admin come tutto ciò che riguarda il
        // progetto: chi non può modificarlo non ha motivo di farsi proporre
        // modifiche. Non scrive niente — manda proposte al browser.
        .route("/ws/ai", get(crate::ai::ws_ai_handler))
        .route_layer(middleware::from_fn(require_admin));

    // Routes that need Operator+ (tag writes, alarm ACK, script exec,
    // alarm-actionable observability). Viewers can read everything but
    // can't change state. Synoptic writes moved to supervisor_routes
    // below — Operators are runtime users, not project editors.
    let operator_routes = Router::new()
        .route("/api/alarms/:id/ack", post(ack_alarm))
        // The list of the shelved alarms stays Operator: an Operator sees
        // the shelved state. The shelve itself is Supervisor (below).
        .route("/api/alarms/shelved", get(list_shelved_alarms))
        // Recipe apply — writes multiple tags atomically
        .route("/api/recipes/:id/apply", post(apply_recipe))
        // Compila e non esegue: strumento di progettazione, nessun effetto.
        .route("/api/script/check", post(check_script))
        .route("/api/script/nomi", get(nomi_script))
        .route("/api/script/run/:name", post(run_function))
        // Logs — read-only but Operator+ so the audit surface stays
        // narrow (logs may include schema/secret hints).
        .route("/api/logs", get(get_logs))
        .route("/api/logs/files", get(list_log_files))
        .route("/api/logs/file", get(get_log_file))
        .route("/ws/logs", get(ws_logs_handler))
        // MQTT broker browse: temporary connection, subscribe #, return topics.
        .route("/api/sources/mqtt/browse", post(mqtt_browse_handler))
        // The test read of a Modbus device, before its tags exist (05-12-2026).
        .route(
            "/api/sources/modbus/read",
            post(crate::modbus_test_read::handler),
        )
        // OPC-UA server browse: one level under a NodeId (default Objects).
        .route("/api/sources/opcua/browse", post(opcua_browse_handler))
        // OPC-UA Euromap 77/83 companion-spec auto-detect.
        .route(
            "/api/sources/opcua/detect-euromap",
            post(opcua_detect_euromap_handler),
        )
        // OPC-UA historical read — fetches raw data directly from the server's historian.
        .route("/api/sources/opcua/history", post(opcua_history_handler))
        // HomeAssistant entity browse: proxy GET /api/states to HA and return entities.
        .route("/api/sources/ha/browse", post(ha_browse_handler))
        // Stato delle sorgenti e dei loro dispositivi (04-10-2026).
        .route("/api/sources/stato", get(stato_sorgenti_handler))
        .route("/api/simboli-lib", get(simboli_lib_noti))
        .route("/api/system", get(crate::system::get_system_status_route))
        .route_layer(middleware::from_fn(require_operator));

    let system_ctrl_routes = Router::new()
        .route("/api/project/migrate", post(crate::system::migrate_project))
        // Ripristino dell'immagine di fabbrica del pannello (27-09-2026): un
        // comando sul dispositivo, non sul progetto, quindi Admin.
        .route("/api/boot-image/reset", post(boot_image_reset))
        .route(
            "/api/remote/boot-image/reset",
            post(crate::remote::remote_boot_image_reset),
        )
        // Aggiornamento del runtime (27-09-2026): lo stato del canale e
        // «Aggiorna ora». Admin: riavvia il servizio.
        .route("/api/update/status", get(aggiornamento_stato))
        .route("/api/update/apply", post(aggiornamento_avvia))
        .route("/api/update/channel", post(aggiornamento_canale))
        .route("/api/update/versions", get(aggiornamento_versioni))
        .route("/api/quadlet/aggiorna", post(quadlet_aggiorna))
        // OpenPLC dall'IDE (30-10-2026): Admin, come i quadlet.
        .route("/api/openplc/installa", post(openplc_installa))
        .route("/api/aggiornamento/conferma", post(conferma_aggiornamento))
        .route(
            "/api/aggiornamento/istantanea",
            post(istantanea_dati_prendi),
        )
        .route(
            "/api/update/schedule",
            get(finestra_leggi).put(finestra_scrivi),
        )
        // Le origini che possono mostrare SWS in un iframe (C6, 17-10-2026).
        .route(
            "/api/security/frame-origins",
            get(sicurezza_leggi).put(sicurezza_scrivi),
        )
        .route(
            "/api/remote/security/frame-origins",
            get(crate::remote::remote_sicurezza_leggi).put(crate::remote::remote_sicurezza_scrivi),
        )
        // The device firewall (26-11-2026): Admin, like the frame origins.
        .route("/api/firewall", get(firewall_get))
        .route("/api/firewall/apply", post(firewall_apply))
        .route("/api/firewall/confirm", post(firewall_confirm))
        .route("/api/firewall/rollback", post(firewall_rollback))
        .route(
            "/api/remote/firewall",
            get(crate::remote::remote_firewall_get),
        )
        .route(
            "/api/remote/firewall/:action",
            post(crate::remote::remote_firewall_action),
        )
        .route(
            "/api/remote/update/schedule",
            get(crate::remote::remote_finestra_leggi).put(crate::remote::remote_finestra_scrivi),
        )
        // Lo storico del dispositivo collegato, in CSV (18-10-2026).
        .route(
            "/api/remote/history/export",
            get(crate::remote::remote_history_export),
        )
        .route(
            "/api/remote/update/status",
            get(crate::remote::remote_update_status),
        )
        .route(
            "/api/remote/update/apply",
            post(crate::remote::remote_update_apply),
        )
        .route(
            "/api/remote/update/channel",
            post(crate::remote::remote_update_channel),
        )
        .route(
            "/api/remote/update/versions",
            get(crate::remote::remote_update_versions),
        )
        .route(
            "/api/remote/quadlet/aggiorna",
            post(crate::remote::remote_quadlet_aggiorna),
        )
        .route(
            "/api/remote/openplc/installa",
            post(crate::remote::remote_openplc_installa),
        )
        .route(
            "/api/remote/aggiornamento/conferma",
            post(crate::remote::remote_conferma_aggiornamento),
        )
        .route(
            "/api/remote/aggiornamento/istantanea",
            post(crate::remote::remote_istantanea_dati),
        )
        .route("/api/system/stop", post(crate::system::system_stop))
        .route("/api/system/start", post(crate::system::system_start))
        .route("/api/system/reboot", post(crate::system::system_reboot))
        // La configurazione dell'assistente IA. Esistono **solo** su un'istanza
        // IDE-only (il gate è dentro gli handler, `ai/config_api.rs`): su un
        // runtime che serve un impianto rispondono 404. Stanno qui perché sono
        // configurazione del runtime, come il TLS, e non del progetto.
        .route(
            "/api/ai/config",
            get(crate::ai::config_api::get_ai_config).put(crate::ai::config_api::put_ai_config),
        )
        .route(
            "/api/ai/chiavi",
            put(crate::ai::config_api::put_chiave).delete(crate::ai::config_api::delete_chiave),
        )
        .route(
            "/api/ai/chiavi/prova",
            post(crate::ai::config_api::prova_chiave),
        )
        // The local model: an address, not only a key (F3 of plan
        // `2026-11-17-ia-a-scelta-del-cliente`).
        .route("/api/ai/local", put(crate::ai::config_api::put_local))
        // The AI spending history of the installation (G5, 16-11-2026).
        .route("/api/ai/spending", get(crate::ai::config_api::get_spending))
        // Stesso principio, per il fornitore di traduzione automatica (F5 del
        // piano multilingua-chiusura, 18/19-09-2026): il gate è dentro
        // `traduttore::solo_ide`, non qui.
        .route(
            "/api/traduzione/config",
            get(crate::traduttore::get_config_traduzione)
                .put(crate::traduttore::put_config_traduzione)
                .delete(crate::traduttore::delete_config_traduzione),
        )
        .route("/api/host/catalog", get(crate::system::get_host_catalog))
        // The PLX800 I/O segment of this machine (23-11-2026).
        .route("/api/plx800/status", get(crate::system::get_plx800_status))
        // The variables of the LogicLab PLC of this machine, or of a
        // PLC.sym.xml the IDE sends (phase 2a, 01-12-2026).
        .route(
            "/api/logiclab/symbols",
            post(crate::logiclab_api::post_symbols),
        )
        // Le porte seriali che questo runtime vede e può aprire (04-10-2026).
        .route("/api/host/seriali", get(crate::system::get_porte_seriali))
        .route("/api/system/tls", get(crate::system::get_tls_status))
        .route(
            "/api/system/tls/generate",
            post(crate::system::generate_tls_cert),
        )
        .route("/api/system/tls", put(crate::system::upload_tls_cert))
        .route("/api/system/tls", delete(crate::system::remove_tls_cert))
        // La vista dei certificati (25-10-2026, decisioni 3 e 8 del piano dei
        // certificati): tutti gli archivi di questa istanza, e il «dimentica»
        // delle impronte — anche delle righe morte delle porte vecchie.
        .route("/api/certificati", get(certificati_elenco))
        .route("/api/certificati/dimentica", post(certificati_dimentica))
        .route(
            "/api/remote/certificati",
            get(crate::remote::remote_certificati),
        )
        .route(
            "/api/remote/certificati/dimentica",
            post(crate::remote::remote_certificati_dimentica),
        )
        // Le stesse quattro **sul dispositivo connesso** (decisione 2 del piano
        // dei certificati, 23-10-2026). Senza di loro la card «Certificato TLS»
        // della scheda Device leggeva e scriveva il PC dell'editor mentre tutto
        // il resto della scheda parlava col pannello. Il piano le chiama «il
        // presupposto di C4»: accendere il TLS di default sul pannello vuol
        // dire poterlo governare da qui.
        .route(
            "/api/remote/system/tls",
            get(crate::remote::remote_tls_stato),
        )
        .route(
            "/api/remote/system/tls/generate",
            post(crate::remote::remote_tls_genera),
        )
        .route(
            "/api/remote/system/tls",
            put(crate::remote::remote_tls_carica),
        )
        .route(
            "/api/remote/system/tls",
            delete(crate::remote::remote_tls_rimuovi),
        )
        // Remote runtime bridge: connect/disconnect/status + WS relay
        .route(
            "/api/remote/connect",
            post(crate::remote::connect_remote).delete(crate::remote::disconnect_remote),
        )
        // L'abbinamento col codice dal cloud (11-10-2026, fetta D).
        .route("/api/remote/cloud", get(crate::remote::cloud))
        .route(
            "/api/remote/abbina-cloud",
            post(crate::remote::abbina_cloud),
        )
        .route(
            "/api/remote/pannello-cloud/:nome",
            get(crate::remote::pannello_cloud),
        )
        .route(
            "/api/remote/pannello-cloud/:nome/rinomina",
            post(crate::remote::rinomina_cloud),
        )
        .route("/api/remote/status", get(crate::remote::remote_status))
        .route(
            "/api/remote/users-pending",
            get(crate::remote::remote_users_pending),
        )
        // Il catalogo Host (zone termiche, mount, interfacce) del dispositivo
        // connesso: è lì che il progetto girerà, non su questa macchina.
        .route(
            "/api/remote/host/catalog",
            get(crate::remote::remote_host_catalog),
        )
        // The PLX800 I/O segment of the connected device (23-11-2026).
        .route(
            "/api/remote/plx800/status",
            get(crate::remote::remote_plx800_status),
        )
        // The LogicLab discovery of the connected device (01-12-2026).
        .route(
            "/api/remote/logiclab/symbols",
            post(crate::remote::remote_logiclab_symbols),
        )
        // Le prossime esecuzioni di un cron nel fuso del dispositivo connesso:
        // gli script partono lì, non su questa macchina (10-11-2026).
        .route(
            "/api/remote/cron/prossime",
            get(crate::remote::remote_cron_prossime),
        )
        .route(
            "/api/remote/host/seriali",
            get(crate::remote::remote_porte_seriali),
        )
        // L'impianto lo tocca il dispositivo (25-10-2026): le scoperte e le
        // prove di collegamento sul pannello collegato.
        .route(
            "/api/remote/sources/mqtt/browse",
            post(crate::remote::remote_mqtt_browse),
        )
        .route(
            "/api/remote/sources/modbus/read",
            post(crate::remote::remote_modbus_read),
        )
        // «Applica ora» (17-12-2026): the setup of a module, written now.
        // Admin: it writes to a real module. The local route serves the IDE
        // with no panel linked (it writes from this machine).
        .route(
            "/api/sources/modbus/setup",
            post(crate::modbus_test_read::setup_handler),
        )
        .route(
            "/api/remote/sources/modbus/setup",
            post(crate::remote::remote_modbus_setup),
        )
        // The commissioning of a module (17-12-2026): a new address, baud and
        // parity written and saved. Admin, as the setup.
        .route(
            "/api/sources/modbus/messa-in-servizio",
            post(crate::modbus_test_read::commissioning_handler),
        )
        .route(
            "/api/remote/sources/modbus/messa-in-servizio",
            post(crate::remote::remote_modbus_commissioning),
        )
        .route(
            "/api/remote/energy/series",
            get(crate::remote::remote_energy_series),
        )
        .route(
            "/api/remote/energy/breakdown",
            get(crate::remote::remote_energy_breakdown),
        )
        .route(
            "/api/remote/energy/status",
            get(crate::remote::remote_energy_status),
        )
        .route(
            "/api/remote/energy/summary",
            get(crate::remote::remote_energy_summary),
        )
        .route(
            "/api/remote/sources/opcua/browse",
            post(crate::remote::remote_opcua_browse),
        )
        .route(
            "/api/remote/sources/opcua/detect-euromap",
            post(crate::remote::remote_opcua_euromap),
        )
        .route(
            "/api/remote/sources/ha/browse",
            post(crate::remote::remote_ha_browse),
        )
        .route(
            "/api/remote/sources/:id/opcua/certs",
            get(crate::remote::remote_opcua_certs),
        )
        .route(
            "/api/remote/sources/:id/opcua/certs/:filename/trust",
            post(crate::remote::remote_opcua_trust),
        )
        .route(
            "/api/remote/sources/:id/opcua/certs/:filename",
            delete(crate::remote::remote_opcua_delete_cert),
        )
        .route(
            "/api/remote/datastores/:id/test",
            post(crate::remote::remote_datastore_test),
        )
        .route(
            "/api/remote/sources/stato",
            get(crate::remote::remote_stato_sorgenti),
        )
        .route("/api/remote/deploy", post(crate::remote::remote_deploy))
        // What a hot deploy would do (13-12-2026): the panel compares, nothing changes.
        .route(
            "/api/remote/deploy/preview",
            post(crate::remote::remote_deploy_preview),
        )
        .route(
            "/api/remote/project/delete",
            post(crate::remote::delete_remote_project),
        )
        .route(
            "/api/remote/project/export",
            get(crate::remote::remote_export_project),
        )
        // Allineamento esplicito degli account, senza ridistribuire il
        // progetto. Dall'11-09-2026 anche il deploy li porta.
        .route("/api/remote/users", post(crate::remote::remote_push_users))
        .route(
            "/api/remote/users/compare",
            post(crate::remote::remote_compare_users),
        )
        // "Invia Client ID al dispositivo connesso" — override per-device del
        // client_id MQTT, esterno a project.yaml.
        .route(
            "/api/remote/mqtt-client-id",
            post(crate::remote::remote_push_mqtt_client_id),
        )
        // Stato RUNTIME/SISTEMA del dispositivo connesso — non del backend locale.
        .route(
            "/api/remote/system",
            get(crate::remote::remote_system_status),
        )
        // Database del datastore sul dispositivo connesso — non quello locale.
        .route(
            "/api/remote/database/:id/download",
            get(crate::remote::remote_download_database),
        )
        .route(
            "/api/remote/database/:id/upload",
            post(crate::remote::remote_upload_database),
        )
        .route(
            "/api/remote/database/:id/clean-history",
            post(crate::remote::remote_pulisci_storico),
        )
        .route(
            "/api/remote/datastores/retention",
            get(crate::remote::remote_ritenzione),
        )
        .route(
            "/api/remote/datastores/:id/retention/confirm",
            post(crate::remote::remote_conferma_ritenzione),
        )
        // Backup del dispositivo connesso — non quelli del progetto locale.
        .route(
            "/api/remote/backups",
            get(crate::remote::remote_list_backups).post(crate::remote::remote_create_backup),
        )
        .route(
            "/api/remote/backups/:name/download",
            get(crate::remote::remote_download_backup),
        )
        .route("/api/remote/reports", get(crate::remote::remote_reports))
        .route(
            "/api/remote/reports/:id/:file",
            get(crate::remote::remote_scarica_report),
        )
        .route(
            "/api/remote/reports/preview",
            post(crate::remote::remote_preview_report),
        )
        .route(
            "/api/remote/reports/:id/genera",
            post(crate::remote::remote_genera_report),
        )
        .route(
            "/api/remote/backups/:name/restore",
            post(crate::remote::remote_restore_backup),
        )
        .route(
            "/api/remote/backups/:name",
            delete(crate::remote::remote_delete_backup),
        )
        .route(
            "/ws/remote/:sub",
            get(crate::remote_relay::ws_relay_handler),
        )
        .route_layer(middleware::from_fn(require_admin));

    // Routes that need Supervisor+ — project editing surface that
    // Operators must not touch (synoptic page write + per-page YAML
    // import). PUT /api/project/* schema-level routes live in
    // admin_routes above; this group only covers what the frontend
    // editor saves.
    let supervisor_routes = Router::new()
        .route(
            "/api/synoptics/:name",
            put(save_synoptic).delete(delete_synoptic),
        )
        // Shelving an alarm is Supervisor, as the manual says (chapters 09
        // and 13; decision 17 of 18-12-2026). Until then it was Operator.
        .route(
            "/api/alarms/:id/shelve",
            post(shelve_alarm).delete(unshelve_alarm),
        )
        .route("/api/synoptics/import", post(import_synoptic_yaml))
        // La logica PLC (23-10-2026): si scarica e si rimanda su come cartella
        // a sé. Serve quando l'IDE è nel cloud e l'Editor di OpenPLC — che è
        // un'applicazione desktop — non raggiunge i file sul VPS.
        .route(
            "/api/project/logica-plc",
            get(crate::logica_plc::scarica)
                .put(crate::logica_plc::carica)
                // Il tetto della cartella, non i 2 MB di axum: senza, `carica`
                // non vedeva mai uno zip oltre i 2 MB per dire quanto è troppo.
                .layer(DefaultBodyLimit::max(
                    crate::logica_plc::TETTO_BYTE as usize,
                )),
        )
        // Pagine di boot (T-72): documenti a sé in `boot/`, mai visti dai viewer.
        .route(
            "/api/boot-pages/:name",
            put(crate::boot::save_boot_page).delete(crate::boot::delete_boot_page),
        )
        .route(
            "/api/boot-pages/:name/png",
            put(crate::boot::put_boot_png).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        .route(
            "/api/boot-pages/import",
            post(crate::boot::import_boot_page),
        )
        // La miniatura della pagina iniziale (29-10-2026): la scrive l'IDE al
        // salvataggio, come il PNG delle pagine di boot.
        .route(
            "/api/project/anteprima",
            put(crate::anteprima::scrivi).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        // mDNS discovery: scan LAN for _sws._tcp.local. services (~2 s).
        // Supervisor+ only — used from the RuntimeConnectionTab deploy panel.
        .route("/api/discover", get(crate::discover::discover_runtimes))
        // Cert TLS di un runtime remoto scaricato via backend (il browser non
        // può: bloccherebbe proprio la richiesta finché il cert non è accettato).
        .route("/api/remote/cert", get(crate::remote::remote_cert))
        // Dove se ne va il tempo (26-10-2026): i lavori di questa istanza e del
        // suo viewer, e gli stessi del pannello collegato.
        .route("/api/prestazioni", get(crate::prestazioni::leggi))
        .route(
            "/api/remote/prestazioni",
            get(crate::remote::remote_prestazioni),
        )
        // Upload/rimozione immagini di progetto (le letture stanno nei tier
        // read-only di entrambe le porte).
        .route(
            "/api/project/images/:name",
            post(upload_project_image)
                .layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD))
                .delete(delete_project_image),
        )
        .route(
            "/api/project/images/:name/rename",
            post(rename_project_image),
        )
        // Git commit: stage all changes and create a commit.
        .route("/api/project/git/commit", post(git_commit))
        // The last commit, while it is not published: a new message, or undone
        // with its changes kept. Same risk class as the commit.
        .route("/api/project/git/amend", post(git_amend))
        .route("/api/project/git/undo-commit", post(git_undo_commit))
        // Crea un tag — stessa classe di rischio del commit (scrittura locale).
        .route("/api/project/git/tags", post(create_git_tag))
        .route_layer(middleware::from_fn(require_supervisor));

    // Routes any authenticated user (incl. Viewer) can hit.
    let read_routes = Router::new()
        // I rilievi semantici del progetto su disco, per l'editor dopo un
        // salvataggio (Fase 0d): avvisi, mai un blocco.
        .route(
            "/api/project/findings",
            get(crate::schema_api::project_findings),
        )
        // Le prossime esecuzioni di un cron nel fuso di questa macchina
        // (10-11-2026): l'editor della Logica le mostra sotto il trigger.
        .route("/api/cron/prossime", get(crate::cron::prossime_handler))
        // Tag REST (reads)
        .route("/api/tags", get(get_all_tags))
        // La scrittura di un tag sta con le letture (25-10-2026): il ruolo lo decide
        // `write_tag` con la soglia del tag (`tag_write_allowed`, default Operator).
        // Sotto `require_operator` un tag aperto a «Chiunque» (Viewer) non era
        // scrivibile da nessun anonimo — la luce della stanza chiedeva il login.
        .route("/api/tags/:id", get(get_tag).put(write_tag))
        // Alarm REST (reads)
        .route("/api/alarms", get(get_alarms))
        .route("/api/alarms/history", get(get_alarm_history))
        // Historian
        .route("/api/history/export", get(export_history_csv)) // literal before :tag
        .route("/api/history/xy", get(get_history_xy)) // literal before :tag
        .route("/api/history/measures", get(history_measures)) // literal before :tag
        .route("/api/history/:tag/stats", get(tag_history_stats))
        .route("/api/history/:tag", get(get_history))
        // The energy of the plant (05-12-2026, plan 2026-11-01-gestione-energia).
        .route("/api/energy/series", get(crate::energy::api::series))
        .route("/api/energy/breakdown", get(crate::energy::api::breakdown))
        .route("/api/energy/status", get(crate::energy::api::status))
        .route("/api/energy/summary", get(crate::energy::api::summary))
        // (Datastore routes are in a dedicated router below — see datastore_routes)
        // Synoptic REST (reads)
        .route("/api/synoptics", get(list_synoptics))
        .route("/api/pages/nav", get(pages_nav))
        .route("/api/synoptics/:name", get(get_synoptic))
        .route("/api/boot-pages", get(crate::boot::list_boot_pages))
        .route("/api/boot-pages/:name", get(crate::boot::get_boot_page))
        .route("/api/boot-pages/:name/png", get(crate::boot::get_boot_png))
        // Immagini di progetto (letture — servite anche al viewer, vedi sotto)
        .route("/api/project/images", get(list_project_images))
        .route("/api/project/images/:name", get(get_project_image))
        // I simboli del progetto: manifesto e disegni, come le immagini anche al viewer.
        .route(
            "/api/project/simboli/:file",
            get(crate::simboli_progetto::file),
        )
        // Per-page export — raw YAML download. Same shape as the file on disk,
        // small enough to skip the ZIP wrapper used by the bulk export.
        .route("/api/synoptics/:name/export", get(export_synoptic_yaml))
        // Faceplate REST (read + write — Operator+ can read, Configurator+ can write)
        .route("/api/faceplates", get(list_faceplates))
        .route(
            "/api/faceplates/:id",
            get(get_faceplate)
                .put(save_faceplate)
                .delete(delete_faceplate),
        )
        // Cornici di pagina (15-10-2026, `cornici.rs`): come i faceplate.
        .route("/api/cornici", get(list_cornici))
        .route(
            "/api/cornici/:id",
            get(get_cornice).put(save_cornice).delete(delete_cornice),
        )
        // Planimetrie (29-10-2026, `planimetrie.rs`): come le cornici, ma il
        // server le archivia soltanto — le disegna e le rende l'IDE.
        .route("/api/planimetrie", get(crate::planimetrie::elenco))
        .route(
            "/api/planimetrie/:id",
            get(crate::planimetrie::leggi)
                .put(crate::planimetrie::scrivi)
                .delete(crate::planimetrie::elimina),
        )
        // Recipe REST (read)
        .route("/api/recipes", get(list_recipes))
        .route("/api/recipes/history", get(get_recipe_history))
        .route(
            "/api/recipes/:id",
            get(get_recipe).put(save_recipe).delete(delete_recipe),
        )
        // GitOps status (read-only — any authenticated user)
        .route("/api/project/git-status", get(get_git_status))
        .route("/api/project/git/tags", get(list_git_tags))
        // Storia e diff del repository del progetto (piano
        // 2026-09-26-gestore-repository-progetto, Fase 1): sola lettura.
        .route("/api/project/git/log", get(get_git_log))
        .route("/api/project/git/changes", get(get_git_changes))
        .route("/api/project/git/diff", get(get_git_diff))
        // Project fingerprint: SHA256 of project.yaml + all synoptics.
        // Clients compare local vs. remote fingerprint to verify deployment sync.
        .route("/api/project/fingerprint", get(get_project_fingerprint))
        // WebSocket streams
        .route("/ws/tags", get(ws_tags_handler))
        .route("/ws/alarms", get(ws_alarms_handler));

    // Datastore routes — all in ONE router to avoid Axum v0.7 matchit
    // conflicts when routers with overlapping `:id` prefixes are merged.
    // Admin-only operations use per-route middleware instead of a
    // shared route_layer so they coexist with the read routes.
    let require_admin_layer = middleware::from_fn(require_admin);
    let datastore_routes = Router::new()
        .route("/api/datastores", get(list_datastores))
        // Ritenzione automatica (20-10-2026): stato e conferma del primo giro, solo
        // Admin — è chi può confermare (decisione del maintainer).
        .route(
            "/api/datastores/retention",
            get(crate::ritenzione::get_ritenzione).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/datastores/:id/retention/confirm",
            post(crate::ritenzione::conferma_ritenzione).route_layer(require_admin_layer.clone()),
        )
        .route("/api/datastores/:id/stats", get(datastore_stats))
        .route(
            "/api/datastores/:id/test",
            post(datastore_test).route_layer(require_admin_layer.clone()),
        )
        .route("/api/datastores/:id/tags", get(datastore_tags))
        .route("/api/datastores/:id/delete-tag", post(datastore_delete_tag))
        .route("/api/datastores/:id/vacuum", post(datastore_vacuum))
        // Pulizia dello storico gonfiato (26-09-2026): cancella dati, quindi
        // solo admin come `purge`.
        .route(
            "/api/datastores/:id/clean-history",
            post(datastore_pulisci_storico).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/datastores/:id/purge",
            post(datastore_purge).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/datastores/:id/export",
            get(datastore_export).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/datastores/:id/download",
            get(datastore_download).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/datastores/:id/upload",
            post(datastore_upload).route_layer(require_admin_layer.clone()),
        );

    // OPC-UA cert trust management — separate router to avoid matchit
    // conflicts with /api/sources/opcua/browse (literal) vs :id (param).
    //
    // **Tutte e tre Admin** dal 23-10-2026 (decisione 7 del piano dei
    // certificati). L'elenco era Supervisor mentre le due scritture erano
    // Admin, e quella mezza misura non reggeva: chi vede l'elenco vede le
    // impronte dei server a cui il progetto si collega, cioè la mappa di chi
    // parla con chi. È un cambio di comportamento, e sta in `NOVITA.yaml`.
    let opcua_cert_routes = Router::new()
        .route(
            "/api/sources/:id/opcua/certs",
            get(opcua_list_certs).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/sources/:id/opcua/certs/:filename/trust",
            post(opcua_trust_cert).route_layer(require_admin_layer.clone()),
        )
        .route(
            "/api/sources/:id/opcua/certs/:filename",
            delete(opcua_delete_cert).route_layer(require_admin_layer),
        );

    // The "blocking" set — all routes above plus all the operator/admin
    // routes — is gated by the must_change_password flag in addition to
    // the role checks. A user flagged for password change can still hit
    // the self-service endpoints below.
    let blocking = read_routes
        .merge(operator_routes)
        .merge(supervisor_routes)
        .merge(admin_routes)
        .merge(system_ctrl_routes)
        .merge(datastore_routes)
        .merge(opcua_cert_routes)
        .route_layer(middleware::from_fn(require_password_changed));

    // Self-service endpoints: any authenticated user, including one with
    // must_change_password=true, can hit these.
    let self_service = Router::new()
        .route("/api/auth/whoami", get(whoami))
        .route("/api/auth/logout", post(logout))
        .route("/api/registro/schermo", post(riga_dallo_schermo))
        .route(
            "/api/identita/account",
            get(crate::ciclo_account::stato_account),
        )
        .route(
            "/api/identita/chiudi-account",
            post(crate::ciclo_account::chiudi_account),
        )
        .route("/api/auth/change-password", post(change_password))
        .route(
            "/api/auth/rimanda-cambio-password",
            post(rimanda_cambio_password),
        )
        .route("/api/auth/verify-password", post(verify_password_handler))
        .route("/api/auth/refresh", post(refresh_session))
        // Le proprie aziende: serve a decidere se mostrare una scelta, quindi
        // sta col gruppo self-service e non con la console.
        .route("/api/identita/mie-aziende", get(mie_aziende))
        // The account's own two-factor authentication.
        .route("/api/identity/2fa", get(crate::two_factor_routes::status))
        .route(
            "/api/identity/2fa/start",
            post(crate::two_factor_routes::start),
        )
        .route(
            "/api/identity/2fa/confirm",
            post(crate::two_factor_routes::confirm),
        )
        .route(
            "/api/identity/2fa/disable",
            post(crate::two_factor_routes::disable),
        )
        .route(
            "/api/identity/2fa/recovery-codes",
            post(crate::two_factor_routes::new_codes),
        )
        // The company's symbol library (plan 2026-11-21-simboli-fase-7-libreria-
        // aziendale): any user, the membership is checked by the handlers.
        .route(
            "/api/library/:company/symbols",
            get(crate::symbol_library::get_list),
        )
        .route(
            "/api/library/:company/symbols/:slug",
            get(crate::symbol_library::get_one)
                .put(crate::symbol_library::put_one)
                .delete(crate::symbol_library::delete_one)
                .layer(DefaultBodyLimit::max(crate::symbol_library::MAX_BODY_BYTES)),
        )
        .route(
            "/api/library/:company/symbols/:slug/images/:name",
            get(crate::symbol_library::get_image),
        )
        // The user's AI keys (15-11-2026): the person's, with their session.
        .route("/api/identity/ai-keys", get(crate::ai_keys::list))
        .route(
            "/api/identity/ai-keys/:provider",
            put(crate::ai_keys::put).delete(crate::ai_keys::remove),
        )
        .route(
            "/api/identity/ai-keys/:provider/model",
            put(crate::ai_keys::put_model),
        )
        .route(
            "/api/identity/ai-keys/:provider/test",
            post(crate::ai_keys::test),
        )
        // The provider the person prefers for text and images (17-11-2026).
        .route(
            "/api/identity/ai-preferences",
            get(crate::ai_keys::get_preferences).put(crate::ai_keys::put_preferences),
        )
        // The IDE preferences of the account (04-12-2026).
        .route(
            "/api/identity/ide-preferences",
            get(crate::ai_keys::get_ide_preferences).put(crate::ai_keys::put_ide_preferences),
        )
        .route("/api/identita/marchio", get(marchio_mio))
        .route("/api/identita/marchio/privato", get(marchio_privato))
        .route("/api/identita/spazio", get(spazio_mio));

    let protected = blocking
        .merge(self_service)
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    // ── Ciclo di vita del progetto: dietro l'autenticazione dal 06-10-2026 ──
    //
    // Era **pre-auth** per una ragione vera: la WelcomeScreen chiamava queste
    // rotte prima che un token potesse esistere, perché su un IDE non c'era
    // nessun login da superare. Il prezzo era grosso e scritto nel codice —
    // creare, aprire, rinominare, cancellare e caricare un progetto, più
    // `/api/fs/browse-dirs` e `/api/fs/mkdir` che navigano il filesystem,
    // **senza alcuna credenziale**.
    //
    // Quel vincolo è caduto con l'archivio delle identità: ora un IDE ha un
    // login *prima* della WelcomeScreen, quindi quando queste rotte vengono
    // chiamate un token c'è. Su un dispositivo senza utenti la fonte è
    // `Nessuna` e `require_auth` inietta l'Admin sintetico: per lui non cambia
    // niente.
    //
    // Segnalato dal maintainer il 06-10-2026, appena creato il primo
    // amministratore: «la lista dei progetti dovrebbe essere mostrata dopo il
    // login, ora si vede subito».
    let project_lifecycle = Router::new()
        .route("/api/project", get(get_project))
        .route(
            "/api/projects",
            get(crate::projects::list_projects).post(crate::projects::create_project),
        )
        .route(
            "/api/projects/:azienda/:nome/open",
            post(crate::projects::open_project),
        )
        // La forma a un segmento, per i dispositivi non ancora aggiornati:
        // vale «azienda implicita» e passa dallo stesso risolutore.
        .route(
            "/api/projects/:nome/open",
            post(crate::projects::open_project_implicito),
        )
        .route(
            "/api/projects/:azienda/:nome/rename",
            post(crate::projects::rename_project),
        )
        .route(
            "/api/projects/:nome/rename",
            post(crate::projects::rename_project_implicito),
        )
        .route(
            "/api/projects/:azienda/:nome/duplicate",
            post(crate::projects::duplicate_project),
        )
        .route(
            "/api/projects/:nome/duplicate",
            post(crate::projects::duplicate_project_implicito),
        )
        .route(
            "/api/projects/:azienda/:nome",
            delete(crate::projects::delete_project),
        )
        // Archiviare un progetto (18-10-2026): resta al suo posto, nascosto e
        // non apribile, ma conta nella quota di spazio. **Gli stessi permessi di
        // eliminare** (decisione del maintainer): è meno distruttivo, non deve
        // chiedere di più. Vedi `archivio.rs`.
        .route(
            "/api/projects/:azienda/:nome/archive",
            post(crate::archivio::archivia),
        )
        // La miniatura nell'elenco dei progetti (29-10-2026).
        .route(
            "/api/projects/:azienda/:nome/anteprima",
            get(crate::anteprima::leggi),
        )
        .route(
            "/api/projects/:azienda/:nome/unarchive",
            post(crate::archivio::ripristina),
        )
        // The trash (13-11-2026): same permissions as deleting; the purge
        // after 30 days is `trash::start`. «Delete now» is the plain DELETE.
        .route(
            "/api/projects/:azienda/:nome/trash",
            post(crate::trash::trash),
        )
        .route(
            "/api/projects/:azienda/:nome/untrash",
            post(crate::trash::untrash),
        )
        .route(
            "/api/projects/:nome",
            delete(crate::projects::delete_project_implicito),
        )
        .route("/api/projects/close", post(crate::projects::close_project))
        .route(
            "/api/projects/upload",
            post(crate::projects::upload_project_zip)
                .layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        // The hot deploy (13-12-2026): the differences only, without the
        // close and the open. See `hot_deploy.rs`.
        .route(
            "/api/projects/:nome/hot-deploy/preview",
            post(crate::hot_deploy::preview).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        .route(
            "/api/projects/:nome/hot-deploy",
            post(crate::hot_deploy::apply).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        .route("/api/templates", get(crate::templates::list_templates))
        // Il catalogo dei dispositivi noti (04-10-2026): dati di prodotto come i
        // template, e pre-auth per lo stesso motivo — più uno: le icone si
        // caricano con un <img>, che non può portare il token.
        .route(
            "/api/catalogo/dispositivi",
            get(crate::catalogo::elenco_handler),
        )
        .route(
            "/api/catalogo/dispositivi/:marca/:nome",
            get(crate::catalogo::voce_handler),
        )
        // Mini directory browser backing the "choose a destination folder"
        // picker in the New Project dialog. Pre-auth like the rest of this
        // group — no session exists yet when creating the first project.
        .route("/api/fs/browse-dirs", get(crate::projects::browse_dirs))
        // "New folder" inside that picker. Same pre-auth posture — see the
        // handler doc comment for why this adds no new capability.
        .route("/api/fs/mkdir", post(crate::projects::create_dir));

    // Install the Prometheus recorder once. Calling this multiple times in
    // the same process (e.g. tests that build several routers) is safe.
    crate::metrics::install_recorder();

    // Serve a self-unregistering service-worker script on the admin port.
    // The runtime SPA previously registered a SW at this origin; this stub
    // immediately unregisters it so browsers stop receiving the cached runtime
    // SPA and load index-admin.html instead.
    let sw_unregister = get(|| async {
        (
            [
                (axum::http::header::CONTENT_TYPE, "application/javascript"),
                (axum::http::header::CACHE_CONTROL, "no-store"),
            ],
            "self.addEventListener('install',()=>self.skipWaiting());\
             self.addEventListener('activate',e=>e.waitUntil(self.registration.unregister()));",
        )
    });

    // Always-open routes: liveness probes + login + cert download + project lifecycle.
    // Il gruppo prende il livello di autenticazione qui, accanto alla propria
    // definizione: il «chi può chiamarle» sta dove si legge cosa sono.
    let project_lifecycle =
        project_lifecycle.route_layer(middleware::from_fn_with_state(state.clone(), require_auth));
    let protected = protected.merge(project_lifecycle);

    // ── La console di amministrazione ───────────────────────────────────────
    //
    // Due livelli, e l'ordine conta: prima si dice CHI sei (`require_auth`),
    // poi se puoi stare qui — che legge l'`AuthUser` che il primo ha messo
    // nelle estensioni.
    //
    // **Due gruppi dal 08-10-2026 (Fase 3c).** Finché la console era aperta
    // alla sola piattaforma bastava una guardia e una risposta: «vedi tutto»
    // oppure «non entri». Ora ci entra anche chi amministra **un'azienda**, e
    // le rotte si dividono per chi le può chiamare:
    //
    // - `rotte_di_piattaforma`: la posta dell'installazione, il catalogo dei
    //   marchi, la creazione di un'azienda. Non sono di nessuna azienda.
    // - `rotte_di_azienda`: aziende e persone, che ogni handler **confina**
    //   a ciò che chi guarda amministra. Il filtro sta nell'handler perché a
    //   essere filtrato è il contenuto, non il diritto di chiamare. Dal
    //   10-11-2026 anche la posta dell'azienda, che è sua (nel PATCH
    //   dell'azienda, con la sua prova).
    //
    // `scripts/check_amministrazione.sh` verifica che ogni rotta dichiarata in
    // `amministrazione.rs` arrivi in uno dei due: la protezione non dipende
    // dal ricordarsene.
    let amministrazione = crate::amministrazione::rotte_di_piattaforma()
        .route_layer(middleware::from_fn(require_amministratore_piattaforma))
        .merge(crate::amministrazione::rotte_di_azienda().route_layer(
            middleware::from_fn_with_state(state.clone(), require_console),
        ))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));
    let protected = protected.merge(amministrazione);

    let open = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/.well-known/security.txt",
            get(crate::security_txt::get_security_txt),
        )
        .route("/cert", get(get_cert))
        .route("/sw.js", sw_unregister)
        // La conferma dal telefono (P4, 26-10-2026): la chiama Twilio, che non
        // ha una sessione — la protegge la sua firma (`X-Twilio-Signature`), che
        // l'handler verifica col token del progetto, e un gettone monouso.
        .route("/api/telefono/voce", post(crate::telefono::voce))
        .route("/api/telefono/sms", post(crate::telefono::sms))
        .route("/api/auth/login", post(login))
        // Il codice di abbinamento (11-10-2026): pre-auth per costruzione — un
        // pannello in attesa non ha nessuna credenziale da chiedere.
        .merge(control_panel_where_there_is_a_device(
            &state,
            crate::control_panel::Listener::Management,
        ))
        .route("/api/abbinamento", get(crate::abbinamento::stato))
        .route(
            "/api/abbinamento/rivendica",
            post(crate::abbinamento::rivendica),
        )
        // La Rinomina dal cloud (fetta E): fuori da `require_auth` perché la
        // protegge la firma del gateway, che solo lui e il pannello conoscono.
        .route("/api/abbinamento/nome", post(crate::abbinamento::rinomina))
        // The version cap of the platform (26-11-2026): outside `require_auth`
        // like the rename, protected by the gateway's signature (404 without).
        .route("/api/update/cap", post(crate::update_cap::from_gateway))
        // Primo accesso dell'installazione: pre-auth per necessità — servono a
        // decidere QUALE schermata mostrare, e a quel punto nessun token può
        // esistere. La creazione è protetta dal codice stampato all'avvio e si
        // chiude da sé appena un utente esiste.
        .route("/api/identita/stato", get(identita_stato))
        // Registrazione e PIN (30-10-2026): pre-auth per costruzione — chi le
        // chiama non ha ancora un account, o non ha la password. Le protegge
        // un codice monouso per posta, 10 minuti, 5 tentativi per indirizzo
        // contati insieme alla password; e rispondono uguale per chi e
        // iscritto e chi no. Vedi `registrazione.rs`.
        .route(
            "/api/identita/registrazione",
            post(crate::registrazione::registra),
        )
        .route(
            "/api/identita/registrazione/conferma",
            post(crate::registrazione::conferma),
        )
        // The second factor (plan 2026-11-21-p6-2fa-e-ldap): pre-auth like the
        // login, protected by the challenge it gave and by the same limit.
        .route(
            "/api/auth/second-factor",
            post(crate::two_factor_routes::second_factor),
        )
        .route(
            "/api/auth/second-factor/setup",
            post(crate::two_factor_routes::setup),
        )
        .route(
            "/api/auth/second-factor/setup/confirm",
            post(crate::two_factor_routes::setup_confirm),
        )
        .route("/api/auth/pin", post(crate::registrazione::chiedi_pin))
        .route(
            "/api/auth/pin/accesso",
            post(crate::registrazione::accedi_con_pin),
        )
        .route("/condizioni", get(crate::registrazione::condizioni))
        .route("/privacy", get(crate::registrazione::privacy))
        // I file dei marchi: logo, favicon, brand.json. **Pre-auth perché la
        // schermata di accesso mostra il logo** prima che un token esista.
        // Non passa da `ServeDir` di proposito: guarda in due radici (l'utente
        // vince sul prodotto) e manda le intestazioni che rendono inerte uno
        // script dentro un SVG caricato dalla console — vedi `marchi.rs`.
        .route("/branding/:marchio/:file", get(crate::marchi::file_marchio))
        .route(
            "/api/identita/primo-amministratore",
            post(identita_primo_amministratore),
        );

    // ── Il gateway: i progetti sotto `/p/<azienda>/<progetto>/` ─────────────
    //
    // **Due gruppi, e la riga di taglio non è un dettaglio.** La radice del
    // prefisso è il documento HTML dell'IDE, e una navigazione del browser non
    // porta nessun token: quello lo aggiunge il codice della pagina, che non è
    // ancora stato caricato. Se fosse protetta, ogni ricarica darebbe 401 e
    // l'unico modo di entrare sarebbe passare dalla console — anche con una
    // sessione valida. Il guscio non è privato: è la stessa SPA che la console
    // serve a chiunque.
    //
    // Lo stesso vale per le due finestre staccate, la chat e il registro: si
    // aprono con una navigazione sotto il prefisso (`percorsoFinestra`), e
    // dietro `require_auth` rispondevano 401 (collaudo della 2.25.1).
    //
    // Tutto il resto — `/api/…`, `/ws/…` — è il progetto, e lì il token c'è.
    let (gateway_aperto, gateway_protetto) = if state.regia.is_some() {
        let al_progetto = crate::gateway::rotte::inoltra_al_progetto;
        (
            Router::new()
                // The presentation page at `/`, the IDE and its login at
                // `/login` (07-12-2026, `/accedi` until decision 16 of
                // 18-12-2026): public, like the shell below.
                .route(
                    "/",
                    axum::routing::get(crate::gateway::rotte::presentazione),
                )
                .route("/login", axum::routing::get(crate::gateway::rotte::login))
                .route("/login/", axum::routing::get(crate::gateway::rotte::login))
                // The old address (phase D9): only a 308 to `/login`, with the
                // query. Bookmarks and e-mails already sent keep working.
                .route(
                    "/accedi",
                    axum::routing::get(crate::gateway::rotte::login_vecchio),
                )
                .route(
                    "/accedi/",
                    axum::routing::get(crate::gateway::rotte::login_vecchio),
                )
                // The link of a panel's screen (phase L3 of the remote link,
                // 18-12-2026): the same IDE document, which asks for the login
                // and then for the ticket. No data in it. `/open` since
                // decision 15 (phase D8); `/apri` answers with a 308 to it.
                .route(
                    "/open/:pannello",
                    axum::routing::get(crate::gateway::rotte::login),
                )
                .route(
                    "/open/:pannello/",
                    axum::routing::get(crate::gateway::rotte::login),
                )
                .route(
                    "/apri/:pannello",
                    axum::routing::get(crate::schermo::link_vecchio),
                )
                .route(
                    "/apri/:pannello/",
                    axum::routing::get(crate::schermo::link_vecchio),
                )
                .route("/p/:azienda/:progetto", any(al_progetto))
                .route("/p/:azienda/:progetto/", any(al_progetto))
                .route("/p/:azienda/:progetto/index-chat.html", any(al_progetto))
                .route("/p/:azienda/:progetto/index-log.html", any(al_progetto))
                // The symbol editor in a window of its own (22-11-2026).
                .route("/p/:azienda/:progetto/index-symbols.html", any(al_progetto)),
            Router::new()
                .route("/p/:azienda/:progetto/*resto", any(al_progetto))
                .route_layer(middleware::from_fn_with_state(state.clone(), require_auth)),
        )
    } else {
        (Router::new(), Router::new())
    };
    let open = open.merge(gateway_aperto);
    let protected = protected.merge(gateway_protetto);

    // ── Il tunnel dei pannelli ──────────────────────────────────────────────
    //
    // `/tunnel/v1` è **pre-auth di necessità**, e si regge su una guardia sua:
    // chi chiama è un pannello, non una persona, e non ha nessuna sessione da
    // presentare. Si riconosce col token in `Authorization`, confrontato a
    // tempo costante — vedi `tunnel::gateway::Ammessi`.
    //
    // `/dev/<pannello>/…` invece è l'IDE che parla col pannello, quindi sta
    // dietro `require_auth` come ogni altra cosa che un utente chiama. Chi
    // può parlare con quale pannello — cioè il legame con l'azienda — è la
    // fetta dopo: oggi un pannello nel registro lo raggiunge chiunque sia
    // entrato, e finché i pannelli si dichiarano in un file del gateway non
    // c'è un'azienda a cui chiederlo.
    let (tunnel_aperto, tunnel_protetto) = if state.tunnel.is_some() {
        (
            Router::new()
                .route("/tunnel/v1", get(crate::tunnel::gateway::accetta))
                // Twilio che richiama un pannello (P4, 26-10-2026): pre-auth, e
                // solo verso `/api/telefono/…`; la firma la verifica il pannello.
                .route(
                    "/telefono/:pannello/:tipo",
                    post(crate::tunnel::gateway::inoltra_telefono),
                )
                // Lo schermo del pannello (29-10-2026, `schermo.rs`): senza
                // `require_auth` perché una scheda nuova e un websocket non
                // portano il gettone. Lo protegge il cookie che il biglietto
                // posa, ristretto a quel pannello; il biglietto lo dà
                // `/api/pannelli/:nome/schermo`, che invece è protetta.
                // `/screen` since decision 15 (phase D8); the old `/schermo`
                // answers with a 308 to it, or serves the screen of a panel
                // whose page knows only that path (`schermo_vecchio`).
                .route("/screen/:pannello", any(crate::schermo::schermo))
                .route("/screen/:pannello/", any(crate::schermo::schermo))
                .route("/screen/:pannello/*resto", any(crate::schermo::schermo))
                .route("/schermo/:pannello", any(crate::schermo::schermo_vecchio))
                .route("/schermo/:pannello/", any(crate::schermo::schermo_vecchio))
                .route(
                    "/schermo/:pannello/*resto",
                    any(crate::schermo::schermo_vecchio),
                )
                // «Sign in with a user of the panel» from the link (phase L3):
                // a panel user has no cloud session. The panel checks the
                // password and «Remote access»; the gateway limits the
                // attempts per address.
                .route(
                    "/api/pannelli/:nome/schermo/accesso",
                    post(crate::schermo::accesso),
                ),
            Router::new()
                .route(
                    "/dev/:pannello/*resto",
                    any(crate::tunnel::gateway::inoltra),
                )
                // The assistant of a project asks for the key of whoever writes
                // in its chat (15-11-2026): only with the container's key.
                .route(
                    "/api/internal/ai-key/:provider",
                    get(crate::ai_keys::for_container),
                )
                // And which provider that person prefers (17-11-2026).
                .route(
                    "/api/internal/ai-preferences",
                    get(crate::ai_keys::preferences_for_container),
                )
                .route("/api/pannelli", get(crate::tunnel::gateway::collegati))
                // L'abbinamento col codice (11-10-2026): dall'IDE di un progetto
                // (chiave di ritorno → l'azienda del progetto) o dalla piattaforma.
                .route("/api/pannelli/abbina", post(crate::tunnel::gateway::abbina))
                .route(
                    "/api/pannelli/in-attesa/:codice",
                    get(crate::tunnel::gateway::waiting_panel),
                )
                .route(
                    "/api/pannelli/:nome/rinomina",
                    post(crate::tunnel::gateway::rinomina),
                )
                .route(
                    "/api/pannelli/:nome/schermo",
                    post(crate::schermo::biglietto),
                )
                .route_layer(middleware::from_fn_with_state(
                    state.clone(),
                    auth_utente_o_figlio,
                ))
                // Elenco e ban: solo chi amministra la piattaforma.
                .merge(
                    Router::new()
                        .route(
                            "/api/amministrazione/pannelli",
                            get(crate::tunnel::gateway::elenco_amministrazione),
                        )
                        .route(
                            "/api/amministrazione/pannelli/:nome/stato",
                            post(crate::tunnel::gateway::imposta_stato),
                        )
                        // Spostare un pannello a un'altra azienda (21-10-2026):
                        // l'unica strada, da quando sospenderlo non lo lascia
                        // più rivendicare a chiunque.
                        .route(
                            "/api/amministrazione/pannelli/:nome/azienda",
                            post(crate::tunnel::gateway::sposta_azienda),
                        )
                        // Lo schermo remoto, acceso o spento per pannello (29-10-2026).
                        .route(
                            "/api/amministrazione/pannelli/:nome/schermo",
                            post(crate::tunnel::gateway::imposta_schermo),
                        )
                        // The version cap of a panel (26-11-2026): the platform
                        // limits how high a panel goes, it never updates one.
                        .route(
                            "/api/amministrazione/pannelli/:nome/blocco",
                            post(crate::tunnel::gateway::imposta_blocco),
                        )
                        .route(
                            "/api/amministrazione/versioni",
                            get(crate::tunnel::gateway::versioni_pubblicate),
                        )
                        .route_layer(middleware::from_fn(require_amministratore_piattaforma))
                        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth)),
                ),
        )
    } else {
        (Router::new(), Router::new())
    };
    let open = open.merge(tunnel_aperto);
    let protected = protected.merge(tunnel_protetto);

    // Lo schermo **sul pannello** (29-10-2026, `schermo.rs`): la pagina
    // operatore girata a chi arriva dal tunnel. Non su un gateway, che ha le
    // sue rotte `/screen/:pannello/…` (e le vecchie `/schermo/:pannello/…`).
    // This path inside the tunnel stays `/schermo` (decision 15, phase D8):
    // panel and gateway of different versions still meet. Senza credenziali di proposito — chi
    // apre lo schermo è come chi sta davanti al pannello — ma solo con la firma
    // del gateway, che l'handler verifica.
    let open = if state.tunnel.is_none() {
        open.merge(schermo_dal_gateway())
    } else {
        open
    };

    // ── La porta stretta di `--no-admin` ─────────────────────────────────────
    //
    // Decisione del maintainer (2026-09-02): sul dispositivo l'IDE non è il
    // default, è un caso particolare. `--no-admin` prima non legava **affatto**
    // la porta admin — e si portava via il Deploy con sé, perché
    // `remote_deploy` va proprio lì: `project_lifecycle` vive solo su questo
    // router (vedi il commento nel router del viewer). Un dispositivo così non
    // si poteva più aggiornare dall'editor.
    //
    // Quindi con `--no-admin` la porta resta, ma porta **solo la gestione
    // remota**: quello che l'editor chiama sul dispositivo, e nient'altro.
    // Cade tutto ciò che è «IDE servito dal dispositivo» — nessuna SPA admin,
    // nessuna rotta di editing dei sinottici, nessuna build dei pacchetti,
    // nessun `/api/fs/*`.
    //
    // E una cosa **più stretta** di prima: qui il ciclo di vita del progetto è
    // dietro `require_admin`, mentre sul router completo è pre-auth per
    // necessità (la WelcomeScreen deve creare il primo progetto quando nessuna
    // sessione esiste). Su un dispositivo senza IDE nessuna WelcomeScreen
    // esiste, quindi quella necessità non c'è — e `/api/fs/browse-dirs` e
    // `/api/fs/mkdir`, che in quel gruppo navigano il filesystem **senza
    // autenticazione**, non ci sono affatto.
    // Non un `return` anticipato: il tratto comune qui sotto applica il contatore
    // HTTP e il CORS, e saltarli renderebbe la porta stretta muta alle metriche.
    let mut app = if lockdown {
        deploy_only_app(state.clone())
    } else {
        open.merge(protected).merge(metriche(&state))
    };

    // Serve the Vite-built SPA from disk when --www is provided. Any path that
    // doesn't match an API/WS route falls through to ServeDir; 404s inside
    // ServeDir fall back to admin.html (admin SPA) so the SPA can handle
    // client-side routing on a refresh. Falls back to index.html when the
    // admin bundle hasn't been built yet (dev mode).
    //
    // In `--no-admin` **non si serve nessuna SPA**: la porta stretta è un'API di
    // gestione, non un'interfaccia. Servire l'IDE lì lo renderebbe raggiungibile
    // col browser e poi rotto a metà — ogni pulsante su una rotta che non c'è.
    if let (Some(dir), false) = (www_dir, lockdown) {
        // "index-admin.html" is the Vite output for the admin entry point.
        // Falls back to index.html when the admin bundle hasn't been built.
        let admin_html = dir.join("index-admin.html");
        let fallback_html = if admin_html.exists() {
            admin_html
        } else {
            dir.join("index.html")
        };
        // Disable ServeDir's automatic directory-index (which would serve
        // index.html for "/"), so that "/" also falls into the fallback and
        // gets served index-admin.html instead.
        //
        // `fallback` e non `not_found_service`: il secondo forza il 404 anche
        // quando la pagina c'è (28-10-2026, vedi `ripiego_spa`).
        let fallback = ServeDir::new(&dir)
            .append_index_html_on_directories(false)
            .fallback(axum::handler::Handler::with_state(
                ripiego_spa,
                std::sync::Arc::new(fallback_html),
            ));
        app = app.fallback_service(fallback);
    }

    // Una prova git in corso blocca ogni salvataggio del progetto, qualunque
    // handler lo faccia: un punto solo, davanti a tutte le rotte.
    app = app.layer(middleware::from_fn_with_state(
        state.clone(),
        blocca_in_prova,
    ));
    // The project lock (21-11-2026): a project write from an IDE tab that
    // does not hold it stops here, in one place like the trial above.
    app = app.layer(middleware::from_fn_with_state(
        state.clone(),
        guard_project_lock,
    ));

    // HTTP request counter — applied to every route, identifies the matched
    // route template (not the raw URI) so cardinality stays bounded.
    app = app.layer(middleware::from_fn(crate::metrics::track_http_metrics));

    // Che cosa il browser può tenersi. Senza, la pagina d'ingresso finisce in
    // cache con la sola euristica del browser — e quella pagina nomina i
    // bundle con l'hash, quindi trattiene indietro tutto il resto. Vedi
    // `cache.rs`: è la causa di una classe intera di «serve un riavvio?».
    app = app.layer(middleware::from_fn(crate::cache::intestazioni_cache));
    // The panel screens on a host of their own (phase L5 of the remote link,
    // `--gateway-schermo-host`): `/screen/*` only there, and nothing else
    // there. Inside the limits and the security headers, so a redirect gets
    // them too. Inert without the option. See `schermo::per_host`.
    app = app.layer(middleware::from_fn_with_state(
        state.clone(),
        crate::schermo::per_host,
    ));
    // Le intestazioni di sicurezza (C6, 17-10-2026): CSP, nosniff, referrer,
    // HSTS solo in HTTPS. Vedi `sicurezza_http.rs`.
    // I limiti per indirizzo (C6, seconda metà): dentro le intestazioni di
    // sicurezza, così anche un 429 le porta. Vedi `limiti.rs`.
    app = app.layer(middleware::from_fn_with_state(
        state.clone(),
        crate::limiti::limita,
    ));
    crate::sicurezza_http::carica(&state.config_dir);
    app = app.layer(middleware::from_fn(crate::sicurezza_http::intestazioni));

    // Permissive CORS for the "editor on laptop → runtime on PX30" deployment
    // shape (ARCH-004). The editor sets the runtime URL via localStorage and
    // talks to a different origin; without this layer the browser blocks
    // every cross-origin fetch at the preflight stage.
    //
    // Bearer-token auth is unaffected: `Allow-Credentials` stays at the
    // default (false), so no cookies cross origins. The `*` wildcard is
    // CRA-non-compliant — when the PoC graduates to product, narrow this to
    // a configured allowlist (see follow-ups in STATUS.md).
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    // `state` serve anche al chiamante, quindi si clona per il router admin.
    let admin_app = app.layer(cors).with_state(state.clone());
    (runtime_app, admin_app, state)
}

/// Build the runtime router served on port 7443 (synoptic view only).
///
/// All routes are wrapped with `optional_auth` — unauthenticated requests get
/// `Role::Viewer` (anonymous read-only). Write routes (`put`, `post` that mutate
/// state) still require `Operator+` via `require_operator`.
///
/// Routes NOT included here: project editing (`PUT /api/project/*`), synoptic
/// editing (`PUT /api/synoptics/*`), backups, users, system control, project
/// lifecycle, log viewer, source browse, datastore admin.
/// La porta di `--no-admin`: **gestione remota, non IDE**.
///
/// # Come è stato scelto cosa ci sta
///
/// Non a intuito: sono gli endpoint che `remote.rs` chiama davvero sul
/// dispositivo, elencati dal codice dell'editor. Nient'altro entra qui, e
/// aggiungere una rotta significa aver deciso che il dispositivo la deve
/// esporre per default — che è la domanda che questo modo esiste per porre.
///
/// | Cosa | Rotte |
/// |---|---|
/// | login | `POST /api/auth/login` |
/// | deploy | `GET /api/projects`, `POST /api/projects/upload`, `POST /api/projects/:azienda/:nome/open`, `POST /api/projects/close`, `DELETE /api/projects/:azienda/:nome`, `POST /api/projects/:azienda/:nome/rename` |
/// | pull | `GET /api/project/export` |
/// | stato | `GET /api/system`, `GET /api/project` |
/// | utenti | `GET/POST /api/auth/users`, `PUT /api/auth/users-file`, `POST /api/auth/users-file/compare` (19-12-2026) |
/// | backup | `GET/POST /api/backups`, `GET /api/backups/:name/download`, `POST /api/backups/:name/restore`, `DELETE /api/backups/:name` |
/// | datastore | `GET /api/datastores/:id/download`, `POST /api/datastores/:id/upload` |
/// | override MQTT | `POST /api/mqtt/source/:id/client-id-override` |
/// | setup dei moduli Modbus | `POST /api/sources/modbus/setup` («Applica ora», 17-12-2026) |
/// | messa in servizio dei moduli Modbus | `POST /api/sources/modbus/messa-in-servizio` (17-12-2026) |
///
/// # Cosa NON c'è, ed è il punto
///
/// Nessuna SPA admin. Nessuna `PUT /api/project/*` e nessuna
/// `PUT /api/synoptics/*`: il progetto non si modifica **sul** dispositivo, si
/// deploya. Nessuna build dei pacchetti. Nessun
/// `/api/fs/*` — che sul router completo naviga il filesystem **senza
/// autenticazione**, per una necessità (la WelcomeScreen al primo avvio) che su
/// un dispositivo senza IDE non esiste. Nessun `/ws/ai`. `/ws/logs` c'è dal
/// 18-10-2026, solo Admin e da INFO in su (vedi `ws_logs_dispositivo`).
/// `/ws/tags` e `/ws/alarms` invece **ci sono** dal 2026-09-08 —
/// l'editor collegato li apre su questa porta, ed erano l'unica cosa mancante
/// che nessuno aveva dichiarato.
///
/// # Tutto autenticato, che è più stretto di prima
///
/// Sul router completo `project_lifecycle` è **pre-auth** per necessità. Qui è
/// dietro `require_admin`: in modalità senza utenti l'admin sintetico passa
/// comunque, quindi il flusso di sviluppo non cambia, ma su un dispositivo con
/// utenti configurati caricare un progetto richiede una sessione.
fn deploy_only_app(state: AppState) -> Router<AppState> {
    use crate::projects as pj;

    let gestione = Router::new()
        // ── Deploy: la ragione per cui questa porta esiste ──────────────────
        .route("/api/projects", get(pj::list_projects))
        .route(
            "/api/projects/upload",
            post(pj::upload_project_zip).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        // The hot deploy (13-12-2026): see `hot_deploy.rs`.
        .route(
            "/api/projects/:nome/hot-deploy/preview",
            post(crate::hot_deploy::preview).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        .route(
            "/api/projects/:nome/hot-deploy",
            post(crate::hot_deploy::apply).layer(DefaultBodyLimit::max(LIMITE_CORPO_UPLOAD)),
        )
        .route("/api/projects/:azienda/:nome/open", post(pj::open_project))
        .route("/api/projects/:nome/open", post(pj::open_project_implicito))
        .route("/api/projects/close", post(pj::close_project))
        .route("/api/projects/:azienda/:nome", delete(pj::delete_project))
        .route("/api/projects/:nome", delete(pj::delete_project_implicito))
        // The deploy of a copy of the same plant renames the project on the
        // panel, so history, users and backups stay (27-11-2026, plan
        // `2026-11-27-cambio-di-nome-del-progetto`). Admin like the delete.
        .route(
            "/api/projects/:azienda/:nome/rename",
            post(pj::rename_project),
        )
        .route(
            "/api/projects/:nome/rename",
            post(pj::rename_project_implicito),
        )
        // ── Pull: il verso opposto ─────────────────────────────────────────
        .route("/api/project/export", get(export_project_zip))
        // ── Stato, che l'IDE legge per dire com'è il dispositivo ───────────
        .route("/api/project", get(get_project))
        .route("/api/system", get(crate::system::get_system_status_route))
        // I simboli di libreria che questa immagine sa disegnare (02-11-2026):
        // il deploy li confronta con quelli del progetto. Lo leggeva come file
        // statico, che questa porta non serve — e ogni deploy diceva «il pannello
        // non ha la libreria dei simboli».
        .route("/api/simboli-lib", get(simboli_lib_noti))
        // I simboli disegnati nel progetto: il deploy chiede il manifesto per sapere
        // se il pannello li sa servire (un runtime più vecchio risponde 404).
        .route(
            "/api/project/simboli/manifest.json",
            get(crate::simboli_progetto::solo_manifesto),
        )
        // Cosa c'è su QUESTA macchina — zone termiche, mount, interfacce — per
        // il campo «parametro» della sorgente Host. L'editor lo chiede al
        // dispositivo connesso (`/api/remote/host/catalog`), perché le zone
        // del PC di chi disegna non dicono niente su quelle del pannello:
        // il 21-09-2026 due metriche `temp` sono state salvate senza zona e
        // sono rimaste Bad in silenzio. Sola lettura, nessun segreto.
        .route("/api/host/catalog", get(crate::system::get_host_catalog))
        // The PLX800 I/O segment, for the source card of the connected
        // editor (23-11-2026). Read only, no secrets.
        .route("/api/plx800/status", get(crate::system::get_plx800_status))
        // The variables of the LogicLab PLC, for the discovery of the
        // connected editor (01-12-2026). Read only.
        .route(
            "/api/logiclab/symbols",
            post(crate::logiclab_api::post_symbols),
        )
        // Le porte seriali che questo runtime vede e può aprire (04-10-2026).
        .route("/api/host/seriali", get(crate::system::get_porte_seriali))
        // Lo stato delle sorgenti e dei dispositivi (04-10-2026): l'IDE connesso
        // colora i pallini dell'albero con quello del pannello, non del PC.
        .route("/api/sources/stato", get(stato_sorgenti_handler))
        // Le prossime esecuzioni di un cron nel fuso del pannello (10-11-2026).
        .route("/api/cron/prossime", get(crate::cron::prossime_handler))
        // ── L'impianto lo tocca il dispositivo (25-10-2026) ────────────────
        // Le scoperte dei protocolli e le prove di collegamento girano QUI,
        // sul pannello che vede l'impianto, non sulla macchina dell'IDE: dal
        // cloud lo sfoglia del broker di casa trovava 0 topic. L'IDE le chiama
        // attraverso `/api/remote/…` (remote.rs) già con i segreti risolti dal
        // progetto che fa fede, il suo. Piano
        // `docs/archive/2026-10-25-impianto-dal-dispositivo.md`.
        .route("/api/sources/mqtt/browse", post(mqtt_browse_handler))
        // The test read of a Modbus device, before its tags exist (05-12-2026).
        .route(
            "/api/sources/modbus/read",
            post(crate::modbus_test_read::handler),
        )
        // «Applica ora» (17-12-2026): the setup of a module, written now.
        .route(
            "/api/sources/modbus/setup",
            post(crate::modbus_test_read::setup_handler),
        )
        // The commissioning of a module (17-12-2026).
        .route(
            "/api/sources/modbus/messa-in-servizio",
            post(crate::modbus_test_read::commissioning_handler),
        )
        // The energy of the plant, read by the IDE in the cloud (05-12-2026).
        .route("/api/energy/series", get(crate::energy::api::series))
        .route("/api/energy/breakdown", get(crate::energy::api::breakdown))
        .route("/api/energy/status", get(crate::energy::api::status))
        .route("/api/energy/summary", get(crate::energy::api::summary))
        .route("/api/sources/opcua/browse", post(opcua_browse_handler))
        .route(
            "/api/sources/opcua/detect-euromap",
            post(opcua_detect_euromap_handler),
        )
        .route("/api/sources/ha/browse", post(ha_browse_handler))
        // I certificati OPC-UA del pannello: è lui che li rifiuta e li usa.
        .route("/api/sources/:id/opcua/certs", get(opcua_list_certs))
        .route(
            "/api/sources/:id/opcua/certs/:filename/trust",
            post(opcua_trust_cert),
        )
        .route(
            "/api/sources/:id/opcua/certs/:filename",
            delete(opcua_delete_cert),
        )
        // La prova del datastore distribuito: quello che lavora davvero.
        .route("/api/datastores/:id/test", post(datastore_test))
        // Il log del dispositivo nell'IDE collegato (18-10-2026, decisione del
        // maintainer: dal vivo, da INFO in su, solo Admin). Era fuori di
        // proposito perché i log possono contenere segreti; la decisione è
        // presa, e a valle restano le guardie di `check_segreti` (nessuna macro
        // di log interpola token o password) e il livello minimo.
        .route("/ws/logs", get(ws_logs_dispositivo))
        // Lo storico in CSV (18-10-2026): l'IDE collegato scarica i dati di un
        // trend del pannello, che sul pannello non ha dove salvarli.
        .route("/api/history/export", get(export_history_csv))
        // ── Utenti: azione deliberata, separata dal deploy ─────────────────
        //
        // I verbi sono quelli che `remote.rs` usa davvero (`PUT`, non `POST`):
        // sbagliarli farebbe 405 dove l'editor si aspetta 204, e il messaggio
        // d'errore non direbbe perché.
        .route("/api/auth/users", get(list_users).post(create_user))
        .route("/api/auth/users-file", put(pj::replace_users_file))
        .route("/api/auth/users-file/compare", post(pj::compare_users_file))
        // ── Backup ─────────────────────────────────────────────────────────
        .route(
            "/api/backups",
            get(crate::backups::list_backups_handler).post(crate::backups::create_backup_handler),
        )
        .route(
            "/api/backups/:name/download",
            get(crate::backups::download_backup_handler),
        )
        // I report del pannello, letti e generati dall'IDE collegato (26-10-2026).
        .route("/api/reports", get(crate::report::elenco_handler))
        .route(
            "/api/reports/:id/:file",
            get(crate::report::scarica_handler),
        )
        .route("/api/reports/preview", post(crate::report::preview_handler))
        .route(
            "/api/reports/:id/genera",
            post(crate::report::genera_handler),
        )
        .route(
            "/api/backups/:name/restore",
            post(crate::backups::restore_backup_handler),
        )
        .route(
            "/api/backups/:name",
            delete(crate::backups::delete_backup_handler),
        )
        // ── Datastore ──────────────────────────────────────────────────────
        .route("/api/datastores/:id/download", get(datastore_download))
        .route("/api/datastores/:id/upload", post(datastore_upload))
        // «🧹 Pulisci storico» sul dispositivo collegato (26-09-2026). Mancava:
        // provata solo sullo stack di sviluppo, dove la porta admin serve il
        // router completo, sul TC620 rispondeva 404 (27-09). Il test
        // `ogni_chiamata_dell_ide_ha_la_sua_rotta_sul_dispositivo` ora lo vede.
        .route(
            "/api/datastores/:id/clean-history",
            post(datastore_pulisci_storico),
        )
        // La ritenzione del pannello la conferma l'IDE collegato, coi numeri del
        // pannello e non con quelli del PC (20-10-2026).
        .route(
            "/api/datastores/retention",
            get(crate::ritenzione::get_ritenzione),
        )
        .route(
            "/api/datastores/:id/retention/confirm",
            post(crate::ritenzione::conferma_ritenzione),
        )
        .route("/api/boot-image/reset", post(boot_image_reset))
        // Aggiornamento del runtime (27-09-2026): chiamato dall'IDE collegato.
        .route("/api/update/status", get(aggiornamento_stato))
        .route("/api/update/apply", post(aggiornamento_avvia))
        .route("/api/update/channel", post(aggiornamento_canale))
        .route("/api/update/versions", get(aggiornamento_versioni))
        .route("/api/quadlet/aggiorna", post(quadlet_aggiorna))
        // OpenPLC dall'IDE (30-10-2026): Admin, come i quadlet.
        .route("/api/openplc/installa", post(openplc_installa))
        .route("/api/aggiornamento/conferma", post(conferma_aggiornamento))
        .route(
            "/api/aggiornamento/istantanea",
            post(istantanea_dati_prendi),
        )
        .route(
            "/api/update/schedule",
            get(finestra_leggi).put(finestra_scrivi),
        )
        .route(
            "/api/security/frame-origins",
            get(sicurezza_leggi).put(sicurezza_scrivi),
        )
        // The device's firewall, from the connected IDE (26-11-2026).
        .route("/api/firewall", get(firewall_get))
        .route("/api/firewall/apply", post(firewall_apply))
        .route("/api/firewall/confirm", post(firewall_confirm))
        .route("/api/firewall/rollback", post(firewall_rollback))
        // ── Il certificato TLS del dispositivo ─────────────────────────────
        //
        // Non c'erano (23-10-2026): la porta di gestione il TLS non lo nominava
        // affatto, quindi la card dell'IDE poteva solo governare la macchina su
        // cui l'IDE gira. Admin come il resto di questo gruppo, e con la stessa
        // postura di `/api/boot-image/reset` e `/api/update/apply`, che sono
        // operazioni più grosse di questa.
        .route("/api/system/tls", get(crate::system::get_tls_status))
        .route(
            "/api/system/tls/generate",
            post(crate::system::generate_tls_cert),
        )
        .route("/api/system/tls", put(crate::system::upload_tls_cert))
        .route("/api/system/tls", delete(crate::system::remove_tls_cert))
        // La vista dei certificati del pannello, letta dall'IDE collegato (25-10-2026).
        .route("/api/certificati", get(certificati_elenco))
        // Le prestazioni del pannello, lette dall'IDE collegato (26-10-2026).
        .route("/api/prestazioni", get(crate::prestazioni::leggi))
        .route("/api/certificati/dimentica", post(certificati_dimentica))
        // ── Override per-dispositivo del client id MQTT ────────────────────
        .route(
            "/api/mqtt/source/:id/client-id-override",
            put(pj::set_mqtt_client_id_override),
        )
        .route_layer(middleware::from_fn(require_admin))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    // ── Flussi in sola lettura (2026-09-08) ────────────────────────────────
    //
    // L'editor collegato a un pannello apre `/ws/tags` e `/ws/alarms` **su
    // questa porta**, perché è quella che gli hai dato in «Connetti». Non
    // c'erano: `remote_relay` prendeva 404 su ogni tentativo e ritentava per
    // sempre, due volte al secondo, senza che niente mostrasse valori vivi.
    // Il difetto non si vedeva sullo stack di sviluppo, dove la porta admin
    // serve il router completo e le rotte ci sono.
    //
    // Autenticati come tutto il resto di questa porta, ma **non** admin-only:
    // sono gli stessi dati in sola lettura che la porta viewer espone già, e
    // pretendere l'admin rimetterebbe un editor collegato come operatore
    // esattamente nel loop che questo blocco chiude. `require_auth` accetta il
    // token anche in query (`?token=`), che è come un WebSocket lo manda.
    //
    // `/ws/logs` non sta qui, fra i flussi di chiunque sia autenticato: dal
    // 18-10-2026 c'è, ma nel gruppo Admin della gestione (`ws_logs_dispositivo`).
    let flussi = Router::new()
        .route("/ws/tags", get(ws_tags_handler))
        .route("/ws/alarms", get(ws_alarms_handler))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    let aperte = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/.well-known/security.txt",
            get(crate::security_txt::get_security_txt),
        )
        .route("/cert", get(get_cert))
        .route("/api/auth/login", post(login))
        .merge(control_panel_where_there_is_a_device(
            &state,
            crate::control_panel::Listener::Management,
        ))
        .route("/api/abbinamento", get(crate::abbinamento::stato))
        .route(
            "/api/abbinamento/rivendica",
            post(crate::abbinamento::rivendica),
        )
        // La Rinomina dal cloud arriva qui sui pannelli con `--no-admin`: il
        // tunnel gira gli stream sulla porta di gestione (fetta E).
        .route("/api/abbinamento/nome", post(crate::abbinamento::rinomina))
        // The version cap of the platform (26-11-2026): the gateway's signature.
        .route("/api/update/cap", post(crate::update_cap::from_gateway))
        // La conferma dal telefono (P4, 26-10-2026): la chiama Twilio, che non
        // ha una sessione — la protegge la sua firma (`X-Twilio-Signature`), che
        // l'handler verifica col token del progetto, e un gettone monouso.
        .route("/api/telefono/voce", post(crate::telefono::voce))
        .route("/api/telefono/sms", post(crate::telefono::sms));

    // Lo stato **non** si applica qui: lo fa il chiamante alla fine, insieme al
    // CORS e al contatore HTTP. Applicarlo due volte non compila, e applicarlo
    // qui salterebbe quel tratto comune.
    aperte
        .merge(gestione)
        .merge(flussi)
        .merge(metriche(&state))
        .merge(schermo_dal_gateway())
}

/// Le rotte dello schermo remoto sul pannello (29-10-2026): la pagina operatore
/// a chi arriva dal tunnel con la firma del gateway. Vedi `schermo.rs`. The
/// path is the one inside the tunnel (`schermo::PREFISSO_NEL_TUNNEL`), not the
/// public `/screen/` of the gateway: it does not change with decision 15.
fn schermo_dal_gateway() -> Router<AppState> {
    Router::new()
        .route("/schermo", any(crate::schermo::dal_gateway))
        .route("/schermo/", any(crate::schermo::dal_gateway))
        .route("/schermo/*resto", any(crate::schermo::dal_gateway))
}

fn build_runtime_inner(state: AppState, www_dir: Option<PathBuf>) -> Router {
    // Operator-required routes: alarm ops, recipe apply, scripts (tag writes: read_routes, 25-10-2026).
    let operator_routes = Router::new()
        .route("/api/alarms/:id/ack", post(ack_alarm))
        // An Operator sees the shelved alarms, but does not shelve them.
        .route("/api/alarms/shelved", get(list_shelved_alarms))
        .route("/api/recipes/:id/apply", post(apply_recipe));
    // Q47 (2026-09-09): `/api/script/exec` — esecuzione di Python arbitrario —
    // non c'è più, da nessuna parte: nessuna interfaccia lo chiamava e gli
    // script di progetto non passano da HTTP. Resta `/api/script/run/:name`,
    // che esegue solo funzioni con un nome, dichiarate nel progetto.
    // A user who must change the password commands nothing from here either
    // (18-11-2026, decision D17 of the CRA sessions): the screens show the
    // change page, «Later» lifts it for the session.
    let operator_routes = operator_routes
        .route_layer(middleware::from_fn(require_password_changed))
        .route_layer(middleware::from_fn(require_operator));

    // Supervisor-required routes: the shelve and the unshelve of an alarm
    // (decision 17 of 18-12-2026: the manual, chapters 09 and 13, says
    // Supervisor; until then the code gave it to Operator). The same
    // `require_supervisor` of the management port.
    let supervisor_routes = Router::new()
        .route(
            "/api/alarms/:id/shelve",
            post(shelve_alarm).delete(unshelve_alarm),
        )
        .route_layer(middleware::from_fn(require_password_changed))
        .route_layer(middleware::from_fn(require_supervisor));

    // Anonymous-readable routes: synoptic, tags, alarms, history, WS streams.
    let read_routes = Router::new()
        .route("/api/tags", get(get_all_tags))
        // La scrittura di un tag sta con le letture (25-10-2026): il ruolo lo decide
        // `write_tag` con la soglia del tag (`tag_write_allowed`, default Operator).
        // Sotto `require_operator` un tag aperto a «Chiunque» (Viewer) non era
        // scrivibile da nessun anonimo — la luce della stanza chiedeva il login.
        .route("/api/tags/:id", get(get_tag).put(write_tag))
        .route("/api/alarms", get(get_alarms))
        .route("/api/alarms/history", get(get_alarm_history))
        .route("/api/history/export", get(export_history_csv))
        .route("/api/history/xy", get(get_history_xy)) // literal before :tag
        .route("/api/history/measures", get(history_measures)) // literal before :tag
        .route("/api/history/:tag/stats", get(tag_history_stats))
        .route("/api/history/:tag", get(get_history))
        // The energy of the plant (05-12-2026, plan 2026-11-01-gestione-energia).
        .route("/api/energy/series", get(crate::energy::api::series))
        .route("/api/energy/breakdown", get(crate::energy::api::breakdown))
        .route("/api/energy/status", get(crate::energy::api::status))
        .route("/api/energy/summary", get(crate::energy::api::summary))
        .route("/api/synoptics", get(list_synoptics))
        .route("/api/pages/nav", get(pages_nav))
        .route("/api/synoptics/:name", get(get_synoptic))
        .route("/api/project/images", get(list_project_images))
        .route("/api/project/images/:name", get(get_project_image))
        // I simboli del progetto: manifesto e disegni, come le immagini anche al viewer.
        .route(
            "/api/project/simboli/:file",
            get(crate::simboli_progetto::file),
        )
        .route("/api/faceplates", get(list_faceplates))
        .route("/api/faceplates/:id", get(get_faceplate))
        .route("/api/cornici", get(list_cornici))
        .route("/api/cornici/:id", get(get_cornice))
        .route("/api/recipes", get(list_recipes))
        .route("/api/recipes/history", get(get_recipe_history))
        .route("/api/recipes/:id", get(get_recipe))
        .route("/api/datastores", get(list_datastores))
        .route("/api/datastores/:id/stats", get(datastore_stats))
        .route("/api/project/fingerprint", get(get_project_fingerprint))
        // L'avviso d'aggiornamento sullo schermo del pannello (20-10-2026, ramo 6 della
        // chiusura dei residui): deve comparire anche su un pannello abbinato, dove chi
        // sta davanti è anonimo. Le **letture** quindi si aprono — `/api/system` in forma
        // ridotta per chi non è Operator, lo stato dell'aggiornamento intero —; le
        // credenziali di Admin si chiedono al momento di applicare (le scritture qui sotto).
        .route("/api/system", get(crate::system::get_system_status_viewer))
        .route("/api/update/status", get(aggiornamento_stato))
        // «Chiudi» sull'esito dell'ultimo aggiornamento (24-10-2026): lo ricorda il
        // runtime, perché il kiosk in incognito dimentica il `localStorage` a ogni
        // avvio. Aperta come le letture: chiude un messaggio, non cambia l'impianto.
        .route(
            "/api/update/esito/:id/visto",
            post(aggiornamento_esito_visto),
        )
        .route("/ws/tags", get(ws_tags_handler))
        .route("/ws/alarms", get(ws_alarms_handler))
        // A function decides who may run it (`min_role`, 22-11-2026), as a tag
        // decides who may write it: the check is in `run_function`.
        .route("/api/script/run/:name", post(run_function))
        .route_layer(middleware::from_fn(require_password_changed_to_write));

    // Self-service: token must be valid but not blocked by password-change flag.
    let self_service = Router::new()
        .route("/api/auth/whoami", get(whoami))
        .route("/api/auth/logout", post(logout))
        .route("/api/registro/schermo", post(riga_dallo_schermo))
        .route("/api/auth/change-password", post(change_password))
        .route(
            "/api/auth/rimanda-cambio-password",
            post(rimanda_cambio_password),
        )
        .route("/api/auth/verify-password", post(verify_password_handler))
        .route("/api/auth/refresh", post(refresh_session));

    // L'avviso di versione nuova sullo schermo del pannello (decisioni 41 e 44,
    // 28-09-2026) chiama queste rotte **da qui**, dalla porta del viewer.
    // Mancavano: la Fase 1b le aveva messe solo sulla porta admin e su quella
    // di gestione, e l'avviso non poteva comparire mai (404, trovato il 28-09
    // sul TC620). Le **scritture** restano Admin: chi sta davanti al pannello le
    // fa dopo aver dato le credenziali, che l'avviso chiede al momento (20-10-2026).
    // Il test `le_scritture_dell_aggiornamento_restano_admin_sul_viewer` lo fissa.
    let aggiornamento_routes = Router::new()
        .route("/api/update/apply", post(aggiornamento_avvia))
        .route("/api/update/channel", post(aggiornamento_canale))
        .route("/api/update/versions", get(aggiornamento_versioni))
        // «Ignora questa versione» dallo schermo (24-10-2026): è una scelta, quindi Admin.
        .route("/api/update/ignora", post(aggiornamento_ignora))
        .route("/api/quadlet/aggiorna", post(quadlet_aggiorna))
        .route("/api/aggiornamento/conferma", post(conferma_aggiornamento))
        .route(
            "/api/aggiornamento/istantanea",
            post(istantanea_dati_prendi),
        )
        .route_layer(middleware::from_fn(require_password_changed))
        .route_layer(middleware::from_fn(require_admin));

    // Wrap all gated routes with optional_auth so every request has AuthUser.
    let gated = read_routes
        .merge(operator_routes)
        .merge(supervisor_routes)
        .merge(aggiornamento_routes)
        .merge(self_service)
        .route_layer(middleware::from_fn_with_state(state.clone(), optional_auth));

    // Open: no auth needed. Only /api/project (current active project status)
    // is exposed on the runtime port — project management routes live on 7444 only.
    let open = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/.well-known/security.txt",
            get(crate::security_txt::get_security_txt),
        )
        .route("/cert", get(get_cert))
        .route("/api/auth/login", post(login))
        .merge(control_panel_where_there_is_a_device(
            &state,
            crate::control_panel::Listener::Viewer,
        ))
        .route("/api/abbinamento", get(crate::abbinamento::stato))
        .route(
            "/api/abbinamento/rivendica",
            post(crate::abbinamento::rivendica),
        )
        // Le due del viewer LVGL (piano «dove se ne va il tempo»), sulla porta
        // con cui il viewer parla: senza sessione, innocue per costruzione —
        // vedi `prestazioni.rs`.
        .route(
            "/api/prestazioni/richiesta",
            get(crate::prestazioni::richiesta),
        )
        .route(
            "/api/prestazioni/viewer",
            post(crate::prestazioni::dal_viewer).layer(DefaultBodyLimit::max(16 * 1024)),
        )
        // Da fuori la rete del pannello vuole il login (fase L1 del link remoto).
        .route(
            "/api/project",
            get(get_project).route_layer(middleware::from_fn_with_state(
                state.clone(),
                login_da_fuori,
            )),
        );

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let limiti = middleware::from_fn_with_state(state.clone(), crate::limiti::limita);
    let mut router = open.merge(metriche(&state)).merge(gated).with_state(state);

    if let Some(dir) = www_dir {
        // Stessa ragione del router di amministrazione: una rotta del client
        // non è una risorsa mancante (28-10-2026, vedi `ripiego_spa`).
        let index_html = dir.join("index.html");
        let fallback = ServeDir::new(&dir).fallback(axum::handler::Handler::with_state(
            ripiego_spa,
            std::sync::Arc::new(index_html),
        ));
        router = router.fallback_service(fallback);
    }

    // Gli strati **dopo** il fallback della SPA (17-10-2026): prima stavano sopra,
    // e `fallback_service` aggiunto dopo un `.layer` non ne passa — la pagina del
    // viewer usciva senza `no-cache` e senza CSP. Il router di amministrazione fa
    // già così.
    router
        .layer(middleware::from_fn(crate::metrics::track_http_metrics))
        // Stessa regola del router di amministrazione: anche il viewer serve
        // una SPA, e la sua pagina d'ingresso nomina gli stessi bundle.
        .layer(middleware::from_fn(crate::cache::intestazioni_cache))
        .layer(limiti)
        .layer(middleware::from_fn(crate::sicurezza_http::intestazioni))
        .layer(cors)
        // Every request here knows it came to the operator page's port: only
        // there can it be the device's screen (CRA D13 and D16).
        .layer(axum::Extension(crate::control_panel::Listener::Viewer))
        // The first layer (phase L2 of the remote link): the remote screen's
        // headers are believed only with the internal secret and from the
        // loopback; everything under it sees only what was believed.
        .layer(middleware::from_fn(crate::schermo::fiducia_interna))
}

// ── Auth middleware ──────────────────────────────────────────────────────────

/// Look up a bearer token in either the `Authorization: Bearer ...` header
/// or the `?token=...` query string (the latter is for browser WebSocket
/// upgrades, which cannot set custom headers). Inserts the resolved
/// username into request extensions for downstream handlers.
/// Da dove vengono gli utenti per questa richiesta.
///
/// Sostituisce il booleano `senza_autenticazione(ide_only, ha_utenti)`, che
/// confondeva due domande diverse — *esiste un elenco di utenti?* e *quale
/// elenco?* — e rispondeva «nessuna autenticazione» a tutt'e due.
///
/// Il guasto che quel booleano curava era vero: il 14-09-2026, definire il
/// primo utente di un progetto (un Operator, pensato per il pannello) chiudeva
/// fuori dall'editor chi lo stava definendo, perché `users.yaml` governava
/// **anche** il runtime che serviva l'IDE. La cura però spegneva
/// l'autenticazione sull'IDE *del tutto*, e il prezzo era dichiarato in Q56:
/// «un IDE raggiungibile in rete non ha più password». Su `localhost` non si
/// nota; su `sws.soligo.net` è inaccettabile.
///
/// La risposta non è scegliere fra i due elenchi: è **tenerli separati**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FonteAutenticazione {
    /// Synthetic Admin, no credentials asked. One case only by now:
    /// `--senza-autenticazione`, the declared shortcut for local development,
    /// which `main.rs` refuses on a machine with a public address.
    Nessuna,
    /// Un **dispositivo** senza nessun utente (11-10-2026, decisione CRA 4).
    /// Fino al 10-10 qui c'era «aperto a tutti, da Admin»; ora non entra
    /// nessuno, nemmeno in lettura, e il pannello mostra il codice di
    /// abbinamento: chi lo usa fissa la prima credenziale (`abbinamento.rs`).
    InAttesa,
    /// Gli utenti del dispositivo: quelli di `users.yaml` del progetto, che
    /// viaggiano col deploy, e l'Admin del dispositivo nato all'abbinamento.
    Progetto,
    /// `identita.db` dell'installazione: chi apre l'IDE.
    Installazione,
    /// **Lo dice il gateway.** Un progetto aperto nel cloud gira in un
    /// container suo, con montata solo la cartella del progetto (decisione
    /// 25): `identita.db` qui non c'e', e chi sta lavorando glielo dice chi
    /// sta davanti, in un'intestazione firmata con un segreto condiviso.
    Delegata,
}

/// Decide la fonte. Funzione pura, così si prova senza alzare un server.
pub fn fonte_autenticazione(
    ide_only: bool,
    ha_utenti_progetto: bool,
    ha_identita: bool,
    senza_auth_sviluppo: bool,
    auth_delegata: bool,
) -> FonteAutenticazione {
    // **Prima di tutto**, e prima anche della scorciatoia di sviluppo: dietro
    // un gateway non esiste nessun altro modo di sapere chi sei, e lasciare
    // che un'altra regola vinca qui vorrebbe dire aprire il container a
    // chiunque lo raggiunga.
    if auth_delegata {
        return FonteAutenticazione::Delegata;
    }
    if senza_auth_sviluppo {
        return FonteAutenticazione::Nessuna;
    }
    if ide_only {
        // Un IDE senza archivio delle identità non esiste: `main.rs` lo apre
        // sempre. Se mancasse, `Installazione` è già chiusa: senza archivio
        // nessun token si valida (`s.identita` è `None` → nessun utente),
        // quindi «meglio chiudere che aprire» non vuole un ramo suo. Fino al
        // 04-11-2026 ce n'era uno, identico all'altro (clippy, `if_same_then_else`).
        let _ = ha_identita;
        return FonteAutenticazione::Installazione;
    }
    if ha_utenti_progetto {
        FonteAutenticazione::Progetto
    } else {
        FonteAutenticazione::InAttesa
    }
}

/// `GET /api/identita/mie-aziende` — le aziende di chi è collegato.
///
/// Non è l'elenco della console: quello lo vede solo l'amministratore di
/// piattaforma e contiene tutte le aziende. Questo contiene **le proprie**, ed
/// è quello che serve all'IDE per sapere se mostrare una scelta: chi sta in
/// un'azienda sola non deve incontrare nessun selettore (decisione del
/// maintainer, 07-10-2026).
async fn mie_aziende(State(s): State<AppState>, req: Request) -> Response {
    let Some(id) = s.identita.as_ref() else {
        return Json(Vec::<serde_json::Value>::new()).into_response();
    };
    let Some(utente) = req.extensions().get::<AuthUser>().cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // L'`AuthUser` porta l'email, non l'id: si risale di lì.
    let Ok(utenti) = id.elenca().await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(u) = utenti.iter().find(|u| u.email == utente.username) else {
        // Admin sintetico (`--senza-autenticazione`) o utente di progetto:
        // nessuna appartenenza, quindi nessun selettore. Non è un errore.
        return Json(Vec::<serde_json::Value>::new()).into_response();
    };
    let appartenenze = id.aziende_di(u.id).await.unwrap_or_default();
    let tutte = id.elenca_aziende().await.unwrap_or_default();
    let mie: Vec<_> = appartenenze
        .iter()
        .filter_map(|(aid, ruolo)| {
            tutte.iter().find(|a| a.id == *aid).map(|a| {
                serde_json::json!({
                    "id": a.id,
                    "nome": a.nome,
                    "implicita": a.implicita,
                    "ruolo": ruolo.come_testo(),
                    // The gateway's company key (`-` = the root), what
                    // pairing a panel sends as `azienda`.
                    "cartella": if a.cartella.is_empty() {
                        crate::project_registry::AZIENDA_IMPLICITA
                    } else {
                        a.cartella.as_str()
                    },
                })
            })
        })
        .collect();
    Json(mie).into_response()
}

/// `GET /api/identita/spazio` — lo spazio delle aziende di chi è collegato.
///
/// Distinta da `/api/amministrazione/risorse`, che è della **console** e
/// chiede di amministrare qualcosa. Qui ci passa chiunque, perché l'avviso
/// «lo spazio sta finendo» va in cima alla schermata dei progetti, e quella
/// la vede anche uno sviluppatore — che è poi la persona a cui il prossimo
/// progetto verrà rifiutato (decisione del maintainer: avvisa prima,
/// rifiuta al limite).
///
/// Porta solo le aziende **con un tetto**: senza, non c'è niente da avvisare
/// e si eviterebbe comunque di pesare le cartelle per nulla.
async fn spazio_mio(State(s): State<AppState>, req: Request) -> Response {
    let vuoto = || Json(Vec::<serde_json::Value>::new()).into_response();
    let Some(id) = s.identita.as_ref() else {
        return vuoto();
    };
    let Some(utente) = req.extensions().get::<AuthUser>().cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(utenti) = id.elenca().await else {
        return vuoto();
    };
    let Some(io) = utenti.iter().find(|u| u.email == utente.username) else {
        return vuoto();
    };
    let tutte = id.elenca_aziende().await.unwrap_or_default();
    let mie: Vec<_> = id
        .aziende_di(io.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(aid, _)| tutte.iter().find(|a| a.id == aid).cloned())
        // Un tetto c'e' anche se e' zero: quello e' il piu' stretto di tutti,
        // e l'azienda deve vederlo.
        .filter(|a| a.max_byte.is_some())
        .collect();
    let mut fuori = Vec::new();
    for a in mie {
        let Some(stato) = crate::projects::quota_spazio(&s, Some(a.id)).await else {
            continue;
        };
        fuori.push(serde_json::json!({
            "nome": if a.implicita { serde_json::Value::Null } else { a.nome.clone().into() },
            "usato_byte": stato.usato,
            "max_byte": stato.massimo,
            "vicina": stato.vicina(),
            "piena": stato.piena(),
            // `false` on a gateway with the quota off (18-12-2026): the IDE
            // shows the size, and does not say «nothing can be saved».
            "applicata": crate::quota::applicata(&s),
        }));
    }
    Json(fuori).into_response()
}

/// `GET /api/identita/marchio` — il marchio di chi è collegato.
///
/// **Perché serve.** Il marchio lo risolve il frontend leggendo
/// `/branding/active.json`, che è **uno per installazione** e viene letto
/// prima del login: a quel punto non si sa ancora di chi sarà la sessione.
/// Finché l'IDE era di una ditta sola andava bene; con le aziende no — il
/// maintainer, entrato come utente di `pixsys`, non trovava i preset dei
/// dispositivi Pixsys, che stanno nel `brand.json` di quel marchio.
///
/// Qui il marchio è quello della **sua** azienda, e il frontend ricarica il
/// tema dopo l'accesso. `null` = il marchio standard, cioè `active.json`
/// com'era.
///
/// **Chi sta in più aziende con marchi diversi**: si prende la prima per id
/// che ne ha uno. Il caso esiste e non ha una risposta giusta a priori — un
/// IDE mostra un marchio solo — ma sceglierne uno in modo stabile è meglio
/// che mostrarne uno a caso a ogni accesso.
async fn marchio_mio(State(s): State<AppState>, req: Request) -> Response {
    let Some(utente) = req.extensions().get::<AuthUser>().cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let marchio = marchio_dell_utente(&s, &utente).await;
    Json(serde_json::json!({ "marchio": marchio })).into_response()
}

/// Il marchio della prima azienda (per id) di chi è entrato, se ne ha uno.
async fn marchio_dell_utente(s: &AppState, utente: &AuthUser) -> Option<String> {
    let id = s.identita.as_ref()?;
    let utenti = id.elenca().await.ok()?;
    let io = utenti.iter().find(|u| u.email == utente.username)?;
    let tutte = id.elenca_aziende().await.unwrap_or_default();
    let mut mie: Vec<_> = id
        .aziende_di(io.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(aid, _)| tutte.iter().find(|a| a.id == aid))
        .collect();
    mie.sort_by_key(|a| a.id);
    mie.iter().find_map(|a| a.marchio.clone())
}

/// `GET /api/identita/marchio/privato` — i campi del `brand.json` che non si
/// servono prima dell'accesso (25-10-2026, ramo 2 dei residui): i preset dei
/// pannelli, il percorso dei dati, e tutto ciò che la console ha salvato oltre
/// alla lista bianca di `marchi::CAMPI_PUBBLICI`. Del marchio dell'azienda di
/// chi è entrato, o dell'installazione (`active.json`) — l'IDE locale non ha
/// aziende, e i preset Pixsys di `start_editor.sh` vengono da lì.
async fn marchio_privato(State(s): State<AppState>, req: Request) -> Response {
    let Some(utente) = req.extensions().get::<AuthUser>().cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let marchio = match marchio_dell_utente(&s, &utente).await {
        Some(m) => m,
        None => crate::marchi::marchio_installazione(&s).await,
    };
    let campi = crate::marchi::leggi_brand(&s, &marchio)
        .await
        .map(|v| crate::marchi::solo_privati(&v))
        .unwrap_or_else(|| serde_json::json!({}));
    Json(serde_json::json!({ "marchio": marchio, "campi": campi })).into_response()
}

/// Stato del primo accesso di un'installazione, per la schermata iniziale.
///
/// È **pre-auth** per necessità: serve a decidere *quale* schermata mostrare,
/// e a quel punto nessun token può esistere. Non rivela nulla di utile a chi
/// non è già davanti alla macchina — dice soltanto se un amministratore esiste.
async fn identita_stato(State(s): State<AppState>) -> Response {
    // `gateway` sta qui e non in una rotta sua perche' il frontend chiede
    // gia' questo stato prima di decidere cosa mostrare, e la risposta cambia
    // proprio quella decisione: aprire un progetto vuol dire andare su
    // `/p/<azienda>/<nome>/` invece di cambiare il progetto attivo di questo
    // processo. Una rotta in piu' sarebbe un secondo viaggio per un booleano.
    let gateway = s.regia.is_some();
    // The login screen links `/privacy` and `/condizioni` only where they
    // exist (17-12-2026).
    let testi_legali = crate::registrazione::testi_legali_accesi(&s);
    let Some(id) = s.identita.as_ref() else {
        return Json(serde_json::json!({
            "gestita": false,
            "gateway": gateway,
            "testi_legali": testi_legali,
        }))
        .into_response();
    };
    let ha = id.ha_utenti().await.unwrap_or(true);
    Json(serde_json::json!({
        "gestita": true,
        "gateway": gateway,
        "testi_legali": testi_legali,
        "serve_primo_amministratore": !ha,
        // Quali porte mostra la schermata d'accesso (30-10-2026).
        "registrazione": ha && crate::registrazione::registrazione_aperta(&s).await,
        "pin": ha && crate::registrazione::pin_disponibile(&s).await,
    }))
    .into_response()
}

#[derive(serde::Deserialize)]
struct PrimoAmministratore {
    codice: String,
    email: String,
    #[serde(default)]
    nome: String,
    password: String,
}

/// Crea il **primo** amministratore dell'installazione.
///
/// Due condizioni, e servono tutt'e due:
///
/// - **non esiste ancora nessun utente.** Appena ne esiste uno questa rotta
///   smette di funzionare per sempre, quindi non è una porta di servizio;
/// - **il codice monouso combacia** con quello stampato all'avvio nei log. È
///   la prova che chi sta creando l'account ha accesso alla *macchina*, non
///   solo alla pagina: chiude il buco classico di chi arriva per primo alla
///   schermata iniziale di uno strumento appena installato. Stessa idea del
///   codice di abbinamento dei pannelli (decisione CRA 4), e la stessa cosa
///   che Portainer ha preteso da noi installandolo sul VPS il 06-10-2026.
async fn identita_primo_amministratore(
    State(s): State<AppState>,
    Json(req): Json<PrimoAmministratore>,
) -> Response {
    let Some(id) = s.identita.as_ref() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "nessun archivio delle identità",
        )
            .into_response();
    };
    match id.ha_utenti().await {
        Ok(true) => {
            return (
                StatusCode::CONFLICT,
                "esiste già un utente: il primo accesso è chiuso",
            )
                .into_response()
        }
        Ok(false) => {}
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
    let atteso = match s.token_primo_accesso.as_ref() {
        Some(t) => t.as_str().to_string(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "nessun codice di primo accesso: riavvia il servizio per generarne uno",
            )
                .into_response()
        }
    };
    // Confronto a tempo costante: un confronto che esce al primo carattere
    // diverso dice, con il tempo che impiega, quanti caratteri erano giusti.
    let combacia = atteso.len() == req.codice.len()
        && atteso
            .bytes()
            .zip(req.codice.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0;
    if !combacia {
        warn!("primo accesso: codice errato");
        s.audit.log(
            "identita.primo_accesso_rifiutato",
            None,
            serde_json::json!({"motivo": "codice errato"}),
        );
        return (StatusCode::FORBIDDEN, "codice errato").into_response();
    }
    match id
        .crea_utente(
            &req.email,
            &req.nome,
            &req.password,
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
    {
        Ok(u) => {
            info!(email = %u.email, "primo amministratore creato");
            // E subito la sua azienda implicita, con lui dentro.
            //
            // Nasceva solo all'apertura dell'archivio, cioe al riavvio
            // successivo: fra la creazione del primo amministratore e quel
            // riavvio l'installazione non aveva nessuna azienda, i progetti
            // creati in radice non erano di nessuno, e chi li aveva appena
            // fatti se li vedeva arrivare nella sezione «altre aziende» —
            // oppure non li vedeva affatto, se non amministrava la
            // piattaforma. Proprio al primo avvio, che e l'unico momento in
            // cui nessuno sa ancora come dovrebbe andare.
            if let Err(e) = id.assicura_azienda_implicita().await {
                warn!("azienda implicita dopo il primo amministratore: {e}");
            }
            s.audit.log(
                "identita.primo_amministratore",
                Some(u.email.clone()),
                serde_json::json!({}),
            );
            Json(serde_json::json!({"email": u.email})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// La fonte in vigore per questa istanza, adesso.
pub async fn fonte_auth_corrente(s: &AppState) -> FonteAutenticazione {
    fonte_autenticazione(
        s.ide_only,
        s.auth.has_users().await || s.auth_dispositivo.has_users().await,
        s.identita.is_some(),
        s.senza_auth_sviluppo,
        s.segreto_gateway.is_some(),
    )
}

/// Chi sta lavorando, secondo il gateway.
///
/// Si crede all'intestazione `X-SWS-Utente` **solo** se arriva insieme al
/// segreto concordato. Senza segreto giusto non si e anonimi: non si e
/// nessuno, e la richiesta viene rifiutata dal chiamante.
///
/// Il confronto del segreto e a tempo costante: su un'intestazione che decide
/// chi sei, un confronto che esce al primo byte diverso si puo misurare.
fn utente_dal_gateway(req: &Request, atteso: &str) -> Option<AuthUser> {
    let dato = req.headers().get("x-sws-gateway")?.to_str().ok()?;
    if !confronto_costante(dato.as_bytes(), atteso.as_bytes()) {
        return None;
    }
    let email = req
        .headers()
        .get("x-sws-utente")?
        .to_str()
        .ok()?
        .trim()
        .to_string();
    if email.is_empty() {
        return None;
    }
    Some(AuthUser {
        username: email,
        // Dietro il gateway si lavora sul **proprio** progetto, gia filtrato
        // da chi sta davanti: il ruolo fine lo decidera la Fase 5, qui serve
        // poter lavorare. Stessa scelta, e stesso motivo, di
        // `auth_user_da_identita`.
        role: Role::Admin,
        must_change_password: false,
        allowed_zones: vec![],
        // L'amministrazione della piattaforma non vive qui: la console sta
        // sul gateway, non nel container di un progetto.
        amministratore_piattaforma: false,
    })
}

/// The device control panel (network, Wi-Fi, time, reboot, power-off,
/// reset, diagnostics) exists only on an instance that is a device. An IDE
/// instance, the cloud gateway and a project container have no device to
/// command, and on the gateway the routes faced the Internet behind a PIN
/// derived from the container's MAC (18-11-2026, CRA session 2, decision D9).
fn control_panel_where_there_is_a_device(
    state: &AppState,
    listener: crate::control_panel::Listener,
) -> Router<AppState> {
    if state.is_device() {
        crate::control_panel::routes(listener)
    } else {
        Router::new()
    }
}

pub(crate) fn confronto_costante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Traduce un utente dell'installazione nel `Role` che il resto del router già
/// conosce.
///
/// **Oggi tutti e due i ruoli diventano `Admin`**, e va detto perché invece di
/// lasciarlo scoprire: chi apre l'IDE deve poter lavorare, e `permissions.ts`
/// nell'editor non ammette meno di Admin — è l'altra metà del guasto del
/// 14-09. La distinzione fra amministratore e sviluppatore (decisione 18)
/// diventa reale in Fase 3, quando esisteranno le aziende e il ruolo dirà chi
/// gestisce le persone e chi i progetti. Mapparla adesso su `Role` vorrebbe
/// dire inventare permessi che nessuno ha deciso.
fn auth_user_da_identita(u: hmi_identita::Utente) -> AuthUser {
    AuthUser {
        username: u.email,
        role: Role::Admin,
        must_change_password: u.deve_cambiare_password,
        allowed_zones: vec![],
        amministratore_piattaforma: u.amministratore_piattaforma,
    }
}

/// Il token della richiesta: intestazione `Authorization`, oppure `?token=`
/// per i WebSocket, che non possono mandare intestazioni.
pub(crate) fn token_della_richiesta(req: &Request) -> Option<String> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.to_string())
        .or_else(|| {
            let q = req.uri().query().unwrap_or("");
            url_form_decode(q)
                .into_iter()
                .find(|(k, _)| k == "token")
                .map(|(_, v)| v)
        })
}

/// The user behind an installation token — nobody while the account waits for
/// approval, so an open session ends when the approval is taken back.
async fn installation_user(id: &hmi_identita::Identita, token: &str) -> Option<AuthUser> {
    let user = id.valida(token).await?;
    // A store that cannot answer must not open the door.
    matches!(id.approval_hold(user.id).await, Ok(None)).then(|| auth_user_da_identita(user))
}

/// Chi è il padrone di un gettone, con la fonte di autenticazione data. Solo
/// le due fonti che hanno gettoni: le altre si decidono prima di cercarne uno.
/// La usa anche lo schermo remoto (29-10-2026), che lega il suo cookie alla
/// sessione cloud di chi l'ha aperto.
pub(crate) async fn utente_del_gettone(
    s: &AppState,
    fonte: FonteAutenticazione,
    token: &str,
) -> Option<AuthUser> {
    match fonte {
        FonteAutenticazione::Progetto => valida_utente_dispositivo(s, token).await,
        FonteAutenticazione::Installazione => match s.identita.as_ref() {
            Some(id) => installation_user(id, token).await,
            None => None,
        },
        FonteAutenticazione::Nessuna
        | FonteAutenticazione::Delegata
        | FonteAutenticazione::InAttesa => None,
    }
}

/// Il token appartiene a un utente del dispositivo: del progetto o l'Admin
/// nato all'abbinamento.
async fn valida_utente_dispositivo(s: &AppState, token: &str) -> Option<AuthUser> {
    valida_utente_dispositivo_con_accesso(s, token)
        .await
        .map(|(u, _)| u)
}

/// Come [`valida_utente_dispositivo`], più la risposta a «può entrare da
/// fuori?» (fase L1 del link remoto, 18-12-2026): per un utente del progetto
/// è la sua spunta «Accesso remoto», letta adesso; per l'Admin nato
/// all'abbinamento è sempre sì (decisione del maintainer: chi ha abbinato il
/// pannello entra anche da fuori, e il manuale lo dice).
async fn valida_utente_dispositivo_con_accesso(
    s: &AppState,
    token: &str,
) -> Option<(AuthUser, bool)> {
    let (info, remoto) = match s.auth.validate(token).await {
        Some(i) => {
            let remoto = i.remote_access;
            (i, remoto)
        }
        None => (s.auth_dispositivo.validate(token).await?, true),
    };
    Some((
        AuthUser {
            username: info.username,
            role: info.role,
            must_change_password: info.must_change_password,
            allowed_zones: info.allowed_zones,
            // Gli utenti del dispositivo non amministrano la piattaforma: quel
            // concetto nel loro elenco non esiste.
            amministratore_piattaforma: false,
        },
        remoto,
    ))
}

// ── «Da fuori»: il login che il pannello chiede fuori dalle sue reti ─────────
//
// Fase L1 del piano `2026-12-17-link-remoto-al-sinottico` (decisioni 1, 2, 4,
// 5 del maintainer, 17-12-2026). Una richiesta che non viene dal loopback né
// dalle sottoreti delle schede del pannello (`netif::da_fuori`) non entra più
// come anonimo Viewer: senza un token valido prende 401, con il token di un
// utente senza «Accesso remoto» prende 403. Vale solo con gli utenti del
// dispositivo (`FonteAutenticazione::Progetto`): un pannello in attesa di
// abbinamento, un IDE e un container del cloud hanno già le loro regole.
//
// Il viewer LVGL e il kiosk parlano col runtime via loopback: sono dentro,
// come prima. La pagina dello schermo remoto arriva dal tunnel via loopback,
// ma dalla fase L2 (18-12-2026) conta **sempre** «da fuori»: o l'utente cloud
// firmato dal gateway (`cloud:<nome>`, col ruolo dell'azienda), o un utente
// del pannello con «Accesso remoto». Lo dice `schermo::SchermoRemoto`, che il
// primo strato della porta del viewer mette solo col segreto interno.

/// L'indirizzo di chi chiama: lo mette `main` su ogni connessione
/// (`Extension<SocketAddr>`), oppure `axum::serve` con
/// `into_make_service_with_connect_info` (le prove).
pub(crate) fn peer_della_richiesta(req: &Request) -> Option<std::net::SocketAddr> {
    req.extensions()
        .get::<std::net::SocketAddr>()
        .copied()
        .or_else(|| {
            req.extensions()
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|c| c.0)
        })
}

/// Il codice dell'errore di un utente senza «Accesso remoto»: il viewer e la
/// schermata di accesso lo riconoscono e mostrano il motivo.
pub(crate) const ACCESSO_REMOTO_NEGATO: &str = "accesso_remoto_negato";

fn login_richiesto_da_fuori() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({
            "error": "login_richiesto",
            "detail": "fuori dalla rete del pannello serve il login",
        })),
    )
        .into_response()
}

fn accesso_remoto_negato() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": ACCESSO_REMOTO_NEGATO,
            "detail": "questo utente non ha l'accesso remoto: entra solo dalla rete del pannello",
        })),
    )
        .into_response()
}

/// Cosa decide la regola «da fuori» per una richiesta.
enum DaFuori {
    /// Dentro, o una fonte a cui la regola non si applica: decide il resto.
    NonSiApplica,
    /// Da fuori, con il token di un utente che può entrare.
    Ammesso(AuthUser),
    /// Dallo schermo remoto, l'utente cloud firmato dal gateway (fase L2):
    /// `cloud:<nome>` col ruolo dell'azienda.
    DalCloud(AuthUser),
    /// Da fuori, e non entra: la risposta è già scritta.
    Rifiutato(Response),
}

/// What follows the rule «from outside», once the user is on the request.
enum Passo {
    /// The rule does not apply: the rest decides.
    Avanti,
    /// The user is on the request: it goes on.
    Entra,
    /// Refused: the answer is written.
    Fermo(Response),
}

impl DaFuori {
    /// Puts the admitted user on the request.
    fn metti(self, req: &mut Request) -> Passo {
        match self {
            DaFuori::NonSiApplica => Passo::Avanti,
            DaFuori::Ammesso(u) => {
                req.extensions_mut().insert(u);
                Passo::Entra
            }
            DaFuori::DalCloud(u) => {
                req.extensions_mut().insert(u);
                req.extensions_mut().insert(UtenteDalCloud);
                Passo::Entra
            }
            DaFuori::Rifiutato(r) => Passo::Fermo(r),
        }
    }
}

/// On a request whose user is the cloud user of the remote screen (phase L2):
/// it has no panel session, so the live sockets take the user of the
/// handshake, and no token is re-read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UtenteDalCloud;

/// The remote screen of a request, if the first layer of the viewer port
/// believed it ([`crate::schermo::fiducia_interna`]).
pub(crate) fn schermo_della_richiesta(req: &Request) -> Option<crate::schermo::SchermoRemoto> {
    req.extensions()
        .get::<crate::schermo::SchermoRemoto>()
        .cloned()
}

/// `peer` e `token` si leggono dalla richiesta prima di chiamarla: un
/// `&Request` tenuto attraverso un `await` renderebbe il futuro non `Send`.
///
/// The remote screen (phase L2) is always «from outside». There the token of a
/// panel user with «Remote access» decides first (the login of a panel user
/// inside the screen follows the rule of L1); otherwise the cloud user the
/// gateway signed; without that either, the login (401) or, for a token
/// without the flag, 403.
///
/// A valid token without the flag does not hide the cloud user: the browser
/// of the remote screen can keep one from before phase L2, when the screen
/// counted as inside (a «remember me» login lasts 30 days). The cloud user is
/// signed by the gateway on its own, so this gives that token nothing; with a
/// 403 instead the screen showed a login its cloud user did not need.
async fn regola_da_fuori(
    s: &AppState,
    fonte: FonteAutenticazione,
    peer: Option<std::net::SocketAddr>,
    schermo: Option<crate::schermo::SchermoRemoto>,
    token: Option<String>,
) -> DaFuori {
    if fonte != FonteAutenticazione::Progetto
        || (schermo.is_none() && !crate::netif::da_fuori(peer))
    {
        return DaFuori::NonSiApplica;
    }
    let cloud = schermo
        .as_ref()
        .and_then(crate::schermo::SchermoRemoto::utente);
    let mut senza_spunta = false;
    if let Some(token) = token {
        match valida_utente_dispositivo_con_accesso(s, &token).await {
            Some((utente, true)) => return DaFuori::Ammesso(utente),
            Some((_, false)) => senza_spunta = true,
            // A token that is no session: on the remote screen the cloud user
            // still counts (a panel login kept in the browser and expired).
            None => {}
        }
    }
    match cloud {
        Some(u) => DaFuori::DalCloud(u),
        None if senza_spunta => DaFuori::Rifiutato(accesso_remoto_negato()),
        None => DaFuori::Rifiutato(login_richiesto_da_fuori()),
    }
}

/// Davanti a `GET /api/project` sulla porta del viewer: è pre-auth per il
/// viewer anonimo della rete locale, ma da fuori vuole il login come il resto
/// delle API (il progetto porta la topologia dell'impianto e i reperibili,
/// vedi il seme `2026-10-26-progetto-letto-da-un-anonimo.md`).
async fn login_da_fuori(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let fonte = fonte_auth_corrente(&s).await;
    let esito = regola_da_fuori(
        &s,
        fonte,
        peer_della_richiesta(&req),
        schermo_della_richiesta(&req),
        token_della_richiesta(&req),
    )
    .await;
    if let Passo::Fermo(r) = esito.metti(&mut req) {
        return r;
    }
    next.run(req).await
}

/// Il gateway di un pannello abbinato al cloud e ancora senza utenti (fetta E,
/// 11-10-2026): la richiesta arriva dal tunnel con la firma del gateway, e vale
/// da Admin finché il primo progetto non porta i suoi utenti. Con utenti questa
/// funzione non viene nemmeno chiamata: si passa dalle credenziali.
fn utente_dal_cloud(s: &AppState, req: &Request) -> Option<AuthUser> {
    if !s.abbinamento.firma_valida(req.headers()) {
        return None;
    }
    Some(AuthUser {
        username: "cloud".to_string(),
        role: Role::Admin,
        must_change_password: false,
        allowed_zones: vec![],
        amministratore_piattaforma: false,
    })
}

/// 401 con il motivo: il frontend, l'IDE che fa «Connetti» e il viewer LVGL
/// lo riconoscono e mostrano il codice invece di un login.
fn abbinamento_richiesto() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({
            "error": "abbinamento_richiesto",
            "abbinamento_richiesto": true,
            "detail": "questo pannello non ha ancora utenti: si abbina col codice mostrato sullo schermo",
        })),
    )
        .into_response()
}

/// L'archivio dell'Admin del dispositivo. Fuori da un pannello è vuoto e in
/// memoria: lì non esiste.
fn utenti_dispositivo(config_dir: &std::path::Path, pannello: bool) -> Arc<AuthState> {
    let ttl = std::time::Duration::from_secs(8 * 3600);
    let finestra = std::time::Duration::from_secs(300);
    if pannello {
        match AuthState::new_persistent(
            config_dir.join("utenti_dispositivo.yaml"),
            vec![],
            ttl,
            5,
            finestra,
        ) {
            Ok(a) => return a,
            Err(e) => tracing::error!("utenti del dispositivo illeggibili: {e}"),
        }
    }
    AuthState::empty(ttl, 5, finestra)
}

pub(crate) fn admin_sintetico() -> AuthUser {
    AuthUser {
        username: "admin".to_string(),
        role: Role::Admin,
        must_change_password: false,
        allowed_zones: vec![],
        // Con `--senza-autenticazione` si è tutto: una scorciatoia che lasciasse
        // fuori la console la renderebbe inutilizzabile proprio in sviluppo.
        amministratore_piattaforma: true,
    }
}

/// Va rifiutata questa creazione perché lascerebbe l'istanza senza nessuno che
/// possa amministrarla?
///
/// Solo sui **dispositivi**: il primo account di un pannello dev'essere un
/// Admin, altrimenti il pannello nasce con un'autenticazione accesa e nessuno
/// in grado di cambiarla (`applica_seed_di_recupero` non rientra — entra solo
/// se il risultato sarebbe *zero* utenti). È la simmetrica del rifiuto che
/// esiste già dall'altro lato, in `replace_users_file`, che non accetta una
/// lista vuota per non lasciare il dispositivo senza account.
///
/// Su un IDE la guardia **non** scatta: lì quegli utenti non governano niente
/// (vedi `senza_autenticazione`), e obbligare a creare un Admin prima di un
/// operatore sarebbe una regola senza scopo.
pub fn primo_utente_non_amministratore(ide_only: bool, ha_utenti: bool, ruolo: Role) -> bool {
    !ide_only && !ha_utenti && ruolo != Role::Admin
}

/// Davanti a `/dev/<pannello>` e `/api/pannelli` sul gateway: o una persona
/// (`require_auth`), o un **container di progetto** che si presenta con la sua
/// chiave di ritorno (`gateway/ritorno.rs`, 10-10-2026). Il container chiama
/// dal server e non ha una sessione; la chiave vale come «questa azienda».
/// L'intestazione si toglie qui: oltre il gateway non serve a nessuno, e il
/// pannello non deve vederla.
async fn auth_utente_o_figlio(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let dato = req
        .headers()
        .get(crate::gateway::ritorno::INTESTAZIONE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(dato) = dato {
        let segreto = s
            .regia
            .as_ref()
            .map(|r| r.container_key().to_string())
            .unwrap_or_default();
        let Some(chiamante) = crate::gateway::ritorno::verifica(&segreto, &dato) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        req.headers_mut()
            .remove(crate::gateway::ritorno::INTESTAZIONE);
        req.extensions_mut().insert(chiamante);
        return next.run(req).await;
    }
    require_auth(State(s), req, next).await
}

/// `/metrics` (CRA, onda 1, 15-10-2026): prima era pre-auth e mostrava a
/// chiunque in rete CPU, memoria, numero di tag e di allarmi. Ora vuole una
/// sessione, oppure il token statico `HMI_METRICS_TOKEN` (`Authorization:
/// Bearer …`), pensato per Prometheus, a cui una sessione che scade non serve.
fn metriche(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/metrics", get(crate::metrics::get_metrics))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            accesso_metriche,
        ))
}

async fn accesso_metriche(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let atteso = std::env::var("HMI_METRICS_TOKEN").unwrap_or_default();
    if token_metriche_valido(req.headers(), &atteso) {
        return next.run(req).await;
    }
    require_auth(State(s), req, next).await
}

/// Il token statico delle metriche: vuoto = non configurato, mai valido.
/// Confronto a tempo costante, come per le altre credenziali.
pub(crate) fn token_metriche_valido(h: &axum::http::HeaderMap, atteso: &str) -> bool {
    if atteso.is_empty() {
        return false;
    }
    let Some(dato) = h
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    else {
        return false;
    };
    let (a, b) = (dato.as_bytes(), atteso.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn require_auth(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    let fonte = fonte_auth_corrente(&s).await;

    if fonte == FonteAutenticazione::Nessuna {
        req.extensions_mut().insert(admin_sintetico());
        return next.run(req).await;
    }
    // In attesa: entra solo il gateway di un pannello già abbinato al cloud
    // (fetta E), con la sua firma.
    if fonte == FonteAutenticazione::InAttesa {
        match utente_dal_cloud(&s, &req) {
            Some(u) => {
                req.extensions_mut().insert(u);
                return next.run(req).await;
            }
            None => return abbinamento_richiesto(),
        }
    }

    // Dietro il gateway non c'e nessun token da validare: l'identita arriva
    // nell'intestazione, e il segreto e cio che la rende credibile. Si decide
    // prima di cercare il token, perche un token qui non esiste proprio.
    if fonte == FonteAutenticazione::Delegata {
        let atteso = s.segreto_gateway.as_deref().cloned().unwrap_or_default();
        let Some(utente) = utente_dal_gateway(&req, &atteso) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        // Il segreto è giusto, quindi anche l'origine viene dal gateway.
        if let Some(o) = req
            .headers()
            .get("x-sws-origine")
            .and_then(|v| v.to_str().ok())
        {
            s.ritorno.ricorda_origine(o);
        }
        req.extensions_mut().insert(utente);
        return next.run(req).await;
    }

    // La stessa regola della porta del viewer (fase L1 del link remoto): da
    // fuori la rete del pannello, il token deve essere di un utente con
    // «Accesso remoto». Il login lo chiede già; qui si ferma un token preso in
    // rete locale e portato fuori.
    let esito = regola_da_fuori(
        &s,
        fonte,
        peer_della_richiesta(&req),
        schermo_della_richiesta(&req),
        token_della_richiesta(&req),
    )
    .await;
    match esito.metti(&mut req) {
        Passo::Entra => return next.run(req).await,
        Passo::Avanti => {}
        Passo::Fermo(r) => return r,
    }

    let Some(token) = token_della_richiesta(&req) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let Some(utente) = utente_del_gettone(&s, fonte, &token).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    req.extensions_mut().insert(utente);
    next.run(req).await
}

#[derive(Clone, Debug)]
pub struct AuthUser {
    pub username: String,
    pub role: Role,
    pub must_change_password: bool,
    /// Empty = all zones allowed.
    pub allowed_zones: Vec<String>,
    /// Chi approva le aziende (decisione 17). **Asse diverso** da `role`, non
    /// un grado più alto: un Admin di progetto non amministra la piattaforma,
    /// e un amministratore d'azienda non deve poter approvare sé stesso.
    /// Sempre falso per gli utenti del progetto: quel concetto lì non esiste.
    pub amministratore_piattaforma: bool,
}

/// When the user is flagged "must change password", any API call other
/// than the self-service trio (`/api/auth/change-password`, `whoami`,
/// `logout`) is rejected with 403 + a sentinel error code so the
/// frontend can route to the dedicated screen. This middleware must run
/// AFTER `require_auth`.
async fn require_password_changed(req: Request, next: Next) -> Response {
    if let Some(user) = req.extensions().get::<AuthUser>() {
        if user.must_change_password {
            return (
                StatusCode::FORBIDDEN,
                axum::Json(serde_json::json!({
                    "error":  "password_change_required",
                    "detail": "you must change your password before using the API",
                })),
            )
                .into_response();
        }
    }
    next.run(req).await
}

/// The viewer port's reads are open to anyone, so a user who must change the
/// password still reads; what changes the plant (a tag written, an update
/// outcome closed) waits for the change (decision D17 of the CRA sessions,
/// 18-11-2026). Before, only the management port asked for it, and the
/// operator page let that user write.
async fn require_password_changed_to_write(req: Request, next: Next) -> Response {
    if req.method() == axum::http::Method::GET || req.method() == axum::http::Method::HEAD {
        return next.run(req).await;
    }
    require_password_changed(req, next).await
}

/// Reject the request if the caller's role is below `min`. Must run
/// AFTER `require_auth` so the `AuthUser` extension is populated.
fn check_role(req: &Request, min: Role) -> Option<StatusCode> {
    let Some(user) = req.extensions().get::<AuthUser>() else {
        return Some(StatusCode::UNAUTHORIZED);
    };
    if user.role < min {
        Some(StatusCode::FORBIDDEN)
    } else {
        None
    }
}

async fn require_operator(req: Request, next: Next) -> Response {
    if let Some(code) = check_role(&req, Role::Operator) {
        return code.into_response();
    }
    next.run(req).await
}

async fn require_supervisor(req: Request, next: Next) -> Response {
    if let Some(code) = check_role(&req, Role::Supervisor) {
        return code.into_response();
    }
    next.run(req).await
}

/// Solo l'amministratore di piattaforma.
///
/// Un 403, non un 404: la console esiste e lo sa anche chi non può usarla —
/// nasconderla non protegge nulla e rende illeggibile il guasto a chi si
/// aspettava di entrare.
pub(crate) async fn require_amministratore_piattaforma(req: Request, next: Next) -> Response {
    let ok = req
        .extensions()
        .get::<AuthUser>()
        .map(|u| u.amministratore_piattaforma)
        .unwrap_or(false);
    if !ok {
        return (
            StatusCode::FORBIDDEN,
            "serve un amministratore di piattaforma",
        )
            .into_response();
    }
    next.run(req).await
}

/// Chi può entrare nella console: la piattaforma, **oppure** chi amministra
/// almeno un'azienda.
///
/// Non basta appartenere a un'azienda: essere sviluppatore non dà nessun
/// titolo ad amministrarla, e chi è solo sviluppatore resta fuori come prima.
///
/// **403 e non 404**, al contrario dell'indirizzo di un progetto: che la
/// console esista non è un segreto — ci si arriva da un menu — e dire «serve
/// un amministratore» è un'informazione utile, non una conferma di qualcosa
/// che non si doveva sapere.
async fn require_console(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let chi = req.extensions().get::<AuthUser>().cloned();
    if chi.as_ref().is_some_and(|u| u.amministratore_piattaforma) {
        return next.run(req).await;
    }
    let app = crate::projects::appartenenze_di(&s, chi.as_ref()).await;
    // Su un dispositivo non c'è `identita` e la console non ha senso: lì
    // `fuori_dal_modello` è vero e non si entra.
    if app.fuori_dal_modello || app.amministrate.is_empty() {
        return (
            StatusCode::FORBIDDEN,
            "serve un amministratore di piattaforma o di un'azienda",
        )
            .into_response();
    }
    next.run(req).await
}

async fn require_admin(req: Request, next: Next) -> Response {
    if let Some(code) = check_role(&req, Role::Admin) {
        return code.into_response();
    }
    next.run(req).await
}

/// Optional auth: tries to authenticate from the bearer token / `?token=` query
/// parameter. If the token is missing or invalid, inserts an anonymous
/// `AuthUser` with `Role::Viewer` so all downstream handlers still have an
/// `AuthUser` in extensions. Routes that need more than read access still apply
/// `require_operator` / `require_admin` on top of this.
///
/// Used by the runtime router (port 7443) to allow anonymous read-only access
/// to the synoptic SPA without removing the role-check guards on write routes.
async fn optional_auth(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    // La decisione è una sola per tutto il router: `fonte_auth_corrente`.
    let fonte = fonte_auth_corrente(&s).await;
    if fonte == FonteAutenticazione::Nessuna {
        req.extensions_mut().insert(admin_sintetico());
        return next.run(req).await;
    }
    // In attesa di abbinamento non si entra nemmeno in lettura: è il punto.
    // In attesa: entra solo il gateway di un pannello già abbinato al cloud
    // (fetta E), con la sua firma.
    if fonte == FonteAutenticazione::InAttesa {
        match utente_dal_cloud(&s, &req) {
            Some(u) => {
                req.extensions_mut().insert(u);
                return next.run(req).await;
            }
            None => return abbinamento_richiesto(),
        }
    }

    // Dietro il gateway l'identita arriva nell'intestazione, non in un token.
    // Qui, a differenza di `require_auth`, un'intestazione mancante non e un
    // rifiuto: questa e la porta del viewer, dove si entra anche anonimi in
    // sola lettura. Senza segreto giusto si resta anonimi, e le rotte che
    // scrivono continuano a chiedere un ruolo.
    if fonte == FonteAutenticazione::Delegata {
        let atteso = s.segreto_gateway.as_deref().cloned().unwrap_or_default();
        let utente = utente_dal_gateway(&req, &atteso).unwrap_or_else(|| AuthUser {
            username: String::new(),
            role: Role::Viewer,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        });
        req.extensions_mut().insert(utente);
        return next.run(req).await;
    }

    // Da fuori la rete del pannello non c'è l'anonimo Viewer (fase L1 del
    // link remoto): o un utente con «Accesso remoto», o 401/403. Dallo schermo
    // remoto anche l'utente cloud firmato dal gateway (fase L2).
    let esito = regola_da_fuori(
        &s,
        fonte,
        peer_della_richiesta(&req),
        schermo_della_richiesta(&req),
        token_della_richiesta(&req),
    )
    .await;
    match esito.metti(&mut req) {
        Passo::Entra => return next.run(req).await,
        Passo::Avanti => {}
        Passo::Fermo(r) => return r,
    }

    let token = token_della_richiesta(&req);

    let auth_user = if let Some(tok) = token {
        let trovato = match fonte {
            FonteAutenticazione::Nessuna
            | FonteAutenticazione::Delegata
            | FonteAutenticazione::InAttesa => {
                unreachable!("gestite sopra")
            }
            FonteAutenticazione::Progetto => valida_utente_dispositivo(&s, &tok).await,
            FonteAutenticazione::Installazione => match s.identita.as_ref() {
                Some(id) => installation_user(id, &tok).await,
                None => None,
            },
        };
        if let Some(info) = trovato {
            info
        } else {
            // Expired / unknown token → anonymous
            AuthUser {
                username: String::new(),
                role: Role::Viewer,
                must_change_password: false,
                allowed_zones: vec![],
                amministratore_piattaforma: false,
            }
        }
    } else {
        // No token → anonymous read-only
        AuthUser {
            username: String::new(),
            role: Role::Viewer,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        }
    };
    req.extensions_mut().insert(auth_user);
    next.run(req).await
}

/// Minimal application/x-www-form-urlencoded parser — only handles the
/// shape we need (`k=v&k2=v2`) without pulling in a dep.
fn url_form_decode(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let mut it = p.splitn(2, '=');
            let k = it.next()?.to_string();
            let v = it.next().unwrap_or("").to_string();
            Some((k, v))
        })
        .collect()
}

// ── Cert download ─────────────────────────────────────────────────────────────

/// Serve the TLS certificate PEM so users can import it into their browser.
/// Open endpoint (no auth) — the cert is the public key only, no secret.
async fn get_cert(State(s): State<AppState>) -> Response {
    let Some(ref path) = s.cert_path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(path.as_ref()).await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/x-pem-file")
            .header(
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sws.crt\"",
            )
            .body(axum::body::Body::from(bytes))
            .unwrap(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

// ── Auth endpoints ───────────────────────────────────────────────────────────

/// Il corpo di `POST /api/auth/login`: le credenziali di sempre, più la
/// casella «ricordami su questo browser» (30-10-2026), che vale solo per gli
/// utenti dell'installazione — quelli del progetto hanno sessioni in RAM.
#[derive(serde::Deserialize)]
struct CredenzialiLogin {
    username: String,
    password: String,
    #[serde(default)]
    ricordami: bool,
    /// Lo manda solo il modale «Sessione scaduta»: vedi `entra`.
    #[serde(default)]
    riautentica: bool,
}

/// **Si entra**, comunque si sia dimostrato chi si è: password, PIN, codice
/// della registrazione. Estratto dal login il 30-10-2026, quando le strade
/// sono diventate tre: la chiusura del progetto aperto e la forma della
/// risposta devono essere le stesse per tutte, o la prima che diverge apre
/// un buco (il progetto ereditato di un'altra azienda, sotto).
pub(crate) async fn entra(
    s: &AppState,
    a: hmi_identita::Accesso,
    via: &str,
    riautentica: bool,
) -> Response {
    entra_with(s, a, via, riautentica, None).await
}

/// [`entra`], with more fields in the answer (the recovery codes of a 2FA
/// set up at login).
pub(crate) async fn entra_with(
    s: &AppState,
    a: hmi_identita::Accesso,
    via: &str,
    riautentica: bool,
    extra: Option<serde_json::Value>,
) -> Response {
    // A sign-up comes in only after the approval (maintainer, 07-12-2026).
    // Checked here because every way of logging in ends here.
    if let Some(id) = s.identita.as_ref() {
        let held = match id.approval_hold(a.utente.id).await {
            Ok(None) => None,
            Ok(Some(hmi_identita::StatoAzienda::Sospesa)) => Some("account_suspended"),
            Ok(Some(_)) | Err(_) => Some("account_pending_approval"),
        };
        if let Some(code) = held {
            let _ = id.esci(&a.token).await;
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": code })),
            )
                .into_response();
        }
    }
    // **Entrare chiude il progetto aperto.**
    //
    // Il progetto attivo e uno stato globale dell'istanza, non di
    // chi e collegato: senza questo, chi entra eredita il progetto
    // di chi c'era prima. Due conseguenze, e la seconda e seria:
    //
    // - si finisce dentro l'editor invece che sull'elenco, e per
    //   cambiare progetto bisogna chiuderlo a mano. Segnalato dal
    //   maintainer il 07-10-2026 facendo log-out da un progetto;
    // - il progetto ereditato puo essere di un'azienda che il
    //   nuovo arrivato non puo vedere. Le rotte `/api/project/*`
    //   lavorano sull'**attivo** e non hanno nessun indirizzo da
    //   verificare: la separazione per azienda, che `risolvi_progetto`
    //   difende all'apertura, qui verrebbe scavalcata da chi non ha
    //   aperto niente.
    //
    // Solo su un'istanza IDE: su un **pannello** la fonte e il
    // progetto, e chiudere l'impianto perche qualcuno fa il login
    // sarebbe esattamente il contrario di cio che serve.
    //
    // **Tranne chi rientra nel progetto che ha aperto lui** (30-10-2026): il
    // modale «Sessione scaduta» rinnova la sessione di chi sta lavorando, e
    // chiudergli il progetto lo lasciava in un editor senza progetto. Servono
    // tutt'e due le condizioni: il modale che lo chiede, e la stessa persona
    // che il progetto l'ha aperto. Chiunque altro lo trova chiuso, come prima.
    let tieni = riautentica
        && s.aperto_da
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|chi| chi.eq_ignore_ascii_case(&a.utente.email));
    if !tieni {
        let _ = crate::projects::close_project(State(s.clone())).await;
    }
    s.audit.log(
        "auth.login",
        Some(a.utente.email.clone()),
        serde_json::json!({"ruolo": a.utente.ruolo.come_testo(), "fonte": "installazione", "via": via}),
    );
    // Il modale lo guarda per sapere dove rimandare chi rientra: nell'editor
    // o all'elenco. Si legge lo stato, non `tieni`: dietro il gateway un
    // progetto non si chiude, e resta aperto anche quando `tieni` e falso.
    let progetto_aperto = s.project_dir.read().await.is_some();
    // La forma della risposta è quella che il frontend già conosce
    // (`LoginOk`): email al posto di username, e il ruolo tradotto.
    let mut body = serde_json::json!({
        "token": a.token,
        "username": a.utente.email,
        "role": "Admin",
        "expires_at_ms": a.scade_ms,
        "must_change_password": a.utente.deve_cambiare_password,
        "amministratore_piattaforma": a.utente.amministratore_piattaforma,
        "progetto_aperto": progetto_aperto,
    });
    if let (Some(o), Some(serde_json::Value::Object(more))) = (body.as_object_mut(), extra) {
        o.extend(more);
    }
    Json(body).into_response()
}

/// The login before this one (plan rc.29, block B): read from the device's
/// list and replaced with now, kept on the session for `whoami`, and given back
/// with the login itself.
async fn with_previous_login(s: &AppState, mut ok: hmi_auth::LoginOk) -> hmi_auth::LoginOk {
    let dir = s.config_dir.as_ref().clone();
    let user = ok.username.clone();
    let previous = tokio::task::spawn_blocking(move || {
        crate::last_logins::record(&dir, &user, crate::last_logins::now_ms())
    })
    .await
    .ok()
    .flatten();
    s.auth.set_previous_login(&ok.token, previous).await;
    s.auth_dispositivo
        .set_previous_login(&ok.token, previous)
        .await;
    ok.previous_login_ms = previous;
    ok
}

/// `HMI_IP_ALLOWLIST`: only the address of the connection counts. A request header
/// such as `X-Forwarded-For` is written by the client, so it is not used. An empty
/// list allows everyone; a request with no connection address is refused.
fn login_address_allowed(
    allowlist: &[(std::net::IpAddr, u8)],
    peer: Option<std::net::IpAddr>,
) -> bool {
    allowlist.is_empty()
        || peer.is_some_and(|ip| {
            allowlist
                .iter()
                .any(|(net, prefix)| ip_in_cidr(ip, *net, *prefix))
        })
}

async fn login(
    State(s): State<AppState>,
    peer: Option<axum::extract::Extension<std::net::SocketAddr>>,
    connessione: Option<axum::extract::ConnectInfo<std::net::SocketAddr>>,
    // The remote screen counts as «from outside» (phase L2 of the remote link).
    schermo: Option<axum::extract::Extension<crate::schermo::SchermoRemoto>>,
    Json(richiesta): Json<CredenzialiLogin>,
) -> Response {
    let ricordami = richiesta.ricordami;
    let riautentica = richiesta.riautentica;
    let creds = Credentials {
        username: richiesta.username,
        password: richiesta.password,
    };
    // IP allowlist check — only enforced when HMI_IP_ALLOWLIST is set.
    let peer_ip = peer.as_ref().map(|axum::extract::Extension(sa)| sa.ip());
    if !login_address_allowed(&s.ip_allowlist, peer_ip) {
        warn!(peer = ?peer_ip, "login blocked by IP allowlist");
        return StatusCode::FORBIDDEN.into_response();
    }
    let fonte = fonte_auth_corrente(&s).await;
    // Fuori dalla rete del pannello entra solo chi ha «Accesso remoto» (fase
    // L1 del link remoto). Si decide **dopo** la password: rifiutare prima
    // direbbe a chiunque quali nomi esistono e non hanno la spunta.
    // L'indirizzo come lo legge `peer_della_richiesta`: quello che mette
    // `main`, o quello di `axum::serve` con le informazioni di connessione.
    let indirizzo = peer
        .as_ref()
        .map(|axum::extract::Extension(sa)| *sa)
        .or(connessione.map(|axum::extract::ConnectInfo(sa)| sa));
    let da_fuori = fonte == FonteAutenticazione::Progetto
        && (schermo.is_some() || crate::netif::da_fuori(indirizzo));
    // Su un'istanza IDE le credenziali sono quelle dell'installazione, non
    // quelle del progetto: `users.yaml` governa il pannello, non l'editor.
    if fonte == FonteAutenticazione::Installazione {
        let Some(id) = s.identita.as_ref() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let durata = ricordami.then_some(hmi_identita::DURATA_RICORDAMI);
        return match id
            .accedi_per(&creds.username, &creds.password, durata)
            .await
        {
            Ok(a) => entra(&s, a, "password", riautentica).await,
            // Two-factor authentication (plan 2026-11-21-p6-2fa-e-ldap): the
            // password was right, the code is next.
            Err(hmi_identita::Rifiuto::SecondFactor { challenge, kind }) => {
                crate::two_factor_routes::challenge_response(&s, &creds.username, &challenge, kind)
            }
            // La password era giusta: dirlo non rivela niente a chi non la sa,
            // e a chi la sa serve sapere che manca solo il codice per posta.
            Err(hmi_identita::Rifiuto::DaConfermare) => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"motivo": "da_confermare"})),
            )
                .into_response(),
            Err(hmi_identita::Rifiuto::Bloccato { riprova_fra }) => {
                // A blocked login goes in the register too (22-11-2026): it
                // was the gap the P6 plan named.
                s.audit.log(
                    "auth.login_blocked",
                    Some(creds.username.clone()),
                    serde_json::json!({"fonte": "installazione", "riprova_fra_s": riprova_fra.as_secs()}),
                );
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(
                        axum::http::header::RETRY_AFTER,
                        riprova_fra.as_secs().to_string(),
                    )],
                )
                    .into_response()
            }
            Err(motivo) => {
                s.audit.log(
                    "auth.login_failed",
                    Some(creds.username.clone()),
                    serde_json::json!({"fonte": "installazione", "motivo": motivo.to_string()}),
                );
                StatusCode::UNAUTHORIZED.into_response()
            }
        };
    }

    // Prima gli utenti del progetto, poi l'Admin del dispositivo. Un nome che
    // c'è in tutti e due vince il progetto: è quello che il deploy ha portato.
    let esito = match s.auth.login(&creds).await {
        Err(LoginError::BadCredentials) if s.auth_dispositivo.has_users().await => {
            s.auth_dispositivo.login(&creds).await
        }
        altro => altro,
    };
    // Then the company directory (plan 2026-11-21-p6-2fa-e-ldap), for a name
    // neither store has: an operator with the domain account.
    let esito = match esito {
        Err(LoginError::BadCredentials) => {
            match crate::ldap_auth::login_via_ldap(&s, &creds.username, &creds.password).await {
                Some(ok) => {
                    if da_fuori {
                        if let Some(r) = rifiuto_da_fuori(&s, &ok).await {
                            return r;
                        }
                    }
                    return segna_accesso_remoto(
                        Json(with_previous_login(&s, ok).await).into_response(),
                        da_fuori,
                    );
                }
                None => Err(LoginError::BadCredentials),
            }
        }
        altro => altro,
    };
    match esito {
        Ok(ok) => {
            if da_fuori {
                if let Some(r) = rifiuto_da_fuori(&s, &ok).await {
                    return r;
                }
            }
            s.audit.log(
                "auth.login",
                Some(creds.username.clone()),
                serde_json::json!({"role": ok.role}),
            );
            segna_accesso_remoto(
                Json(with_previous_login(&s, ok).await).into_response(),
                da_fuori,
            )
        }
        Err(LoginError::BadCredentials) => {
            s.audit.log(
                "auth.login_failed",
                Some(creds.username.clone()),
                serde_json::json!({}),
            );
            StatusCode::UNAUTHORIZED.into_response()
        }
        Err(LoginError::RateLimited { retry_after_secs }) => (
            StatusCode::TOO_MANY_REQUESTS,
            [(
                axum::http::header::RETRY_AFTER,
                retry_after_secs.to_string(),
            )],
        )
            .into_response(),
    }
}

/// A login from outside that got in: the answer says so to the gateway
/// (phase L3 of the remote link), which opens the screen of the link only on
/// a panel that applies the rule «from outside».
fn segna_accesso_remoto(mut r: Response, da_fuori: bool) -> Response {
    if da_fuori {
        r.headers_mut().insert(
            crate::schermo::INTESTAZIONE_ACCESSO_REMOTO,
            axum::http::HeaderValue::from_static("1"),
        );
    }
    r
}

/// Un login riuscito da fuori la rete del pannello, per un utente senza
/// «Accesso remoto»: la sessione appena nata si chiude, e la risposta dice il
/// motivo. Non conta come tentativo sbagliato: la password era giusta.
async fn rifiuto_da_fuori(s: &AppState, ok: &hmi_auth::LoginOk) -> Option<Response> {
    let ammesso = matches!(
        valida_utente_dispositivo_con_accesso(s, &ok.token).await,
        Some((_, true))
    );
    if ammesso {
        return None;
    }
    s.auth.logout(&ok.token).await;
    s.auth_dispositivo.logout(&ok.token).await;
    s.audit.log(
        "auth.login_remote_refused",
        Some(ok.username.clone()),
        serde_json::json!({"motivo": ACCESSO_REMOTO_NEGATO}),
    );
    warn!(user = %ok.username, "login from outside the panel's networks refused: no remote access");
    Some(accesso_remoto_negato())
}

/// Returns true when `ip` falls within the CIDR block `network/prefix_len`.
fn ip_in_cidr(ip: std::net::IpAddr, network: std::net::IpAddr, prefix_len: u8) -> bool {
    use std::net::IpAddr;
    match (ip, network) {
        (IpAddr::V4(ip4), IpAddr::V4(net4)) => {
            if prefix_len == 0 {
                return true;
            }
            let shift = 32u32.saturating_sub(prefix_len as u32);
            u32::from(ip4) >> shift == u32::from(net4) >> shift
        }
        (IpAddr::V6(ip6), IpAddr::V6(net6)) => {
            if prefix_len == 0 {
                return true;
            }
            let shift = 128u128.saturating_sub(prefix_len as u128);
            u128::from(ip6) >> shift == u128::from(net6) >> shift
        }
        _ => false, // IPv4 vs IPv6 mismatch
    }
}

async fn logout(State(s): State<AppState>, req: Request) -> StatusCode {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "));
    if let Some(t) = token {
        // Chi sta uscendo. Si cercava **solo** in `hmi-auth`, cioe fra gli
        // utenti del progetto: su un'istanza IDE la sessione vive in
        // `identita`, quindi l'attore era sempre `None` e nel registro di
        // audit ogni `auth.logout` risultava anonimo — accanto a un
        // `auth.login` che il nome ce l'aveva. Una regola applicata a una
        // strada e non all'altra, come il cambio password del 07-10-2026.
        let mut actor = s.auth.validate(t).await.map(|si| si.username);
        if actor.is_none() {
            actor = s.auth_dispositivo.validate(t).await.map(|si| si.username);
        }
        s.auth_dispositivo.logout(t).await;
        if actor.is_none() {
            if let Some(id) = s.identita.as_ref() {
                actor = id.valida(t).await.map(|u| u.email);
            }
        }
        s.auth.logout(t).await;
        // E anche nell'archivio dell'installazione: senza, uscire lasciava la
        // sessione viva e il token nel browser continuava a funzionare.
        if let Some(id) = s.identita.as_ref() {
            let _ = id.esci(t).await;
        }
        s.audit.log("auth.logout", actor, serde_json::json!({}));
    }
    StatusCode::NO_CONTENT
}

/// Slide the session TTL and return the refreshed expiry timestamp.
/// The client uses this to reschedule its proactive refresh timer.
/// Returns 401 when the token is already expired (client should re-login).
async fn refresh_session(State(s): State<AppState>, req: Request) -> Response {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "));
    let Some(token) = token else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // Negli stessi tre archivi di `logout`, e per lo stesso motivo: si
    // guardava solo `hmi-auth`, cioe gli utenti del progetto. Un token
    // dell'IDE (archivio `identita`) prendeva sempre 401, e il frontend
    // mostrava «Sessione scaduta» a chi stava lavorando — dopo 7 h 55 con la
    // password, subito con «ricordami» (30-10-2026). Un token sta in un
    // archivio solo, quindi l'ordine non decide niente.
    let mut scade = s.auth.touch(token).await;
    if scade.is_none() {
        scade = s.auth_dispositivo.touch(token).await;
    }
    if scade.is_none() {
        if let Some(id) = s.identita.as_ref() {
            scade = id.valida_con_scadenza(token).await.map(|(_, ms)| Some(ms));
        }
    }
    match scade {
        Some(expires_at_ms) => {
            Json(serde_json::json!({ "expires_at_ms": expires_at_ms })).into_response()
        }
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

#[derive(serde::Serialize)]
struct Whoami {
    username: String,
    role: Role,
    must_change_password: bool,
    /// Serve alla schermata iniziale per decidere se offrire la console di
    /// amministrazione, che altrimenti si raggiunge solo digitandone
    /// l'indirizzo. Falso per gli utenti di progetto: li quel concetto non
    /// esiste.
    #[serde(default)]
    amministratore_piattaforma: bool,
    /// Signed in with a PIN in the last ten minutes (22-11-2026): the
    /// change-password screen doesn't ask for the current password then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recent_pin_login: bool,
    /// The name pages show for this user (`{{user.name}}`), when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    /// The login before this one on this device (`{{user.last_login}}`).
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_login_ms: Option<u64>,
    /// The cloud user of the remote screen (phase L2 of the remote link): no
    /// panel session. A token the browser kept is not this user's, and the
    /// viewer stops sending it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    dal_cloud: bool,
}

/// Would closing the project leave the caller of this request without access?
/// (rc.30, collaudo on the PLX800.) A deploy closes the project first, then
/// deletes, uploads and opens with the same session: if the session is a
/// project user's it ends with the close, and the deploy stopped half way.
///
/// Not when something else carries the requests after the close:
/// - the development shortcut (`--senza-autenticazione`): open to all;
/// - no device Admin **and** the gateway's signature on the request: the panel
///   goes back to waiting, and there the signature lets the gateway in. This is
///   the cloud deploy, the way back for a panel paired from the cloud.
///
/// With a device Admin the source stays the device's users after the close,
/// and a project user's token is worth nothing there.
pub async fn close_locks_out(s: &AppState, headers: &axum::http::HeaderMap) -> bool {
    let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    else {
        return false;
    };
    if s.senza_auth_sviluppo || s.auth.session_profile(token).await.is_none() {
        return false;
    }
    s.auth_dispositivo.has_users().await || !s.abbinamento.firma_valida(headers)
}

async fn whoami(State(s): State<AppState>, req: Request) -> Json<Whoami> {
    let token = token_della_richiesta(&req);
    let profile = match token.as_deref() {
        Some(t) => match s.auth.session_profile(t).await {
            Some(p) => Some(p),
            None => s.auth_dispositivo.session_profile(t).await,
        },
        None => None,
    };
    let (display_name, previous_login_ms) = profile.unwrap_or_default();
    // require_auth has already inserted AuthUser; missing here would be a bug.
    let user = req
        .extensions()
        .get::<AuthUser>()
        .cloned()
        .unwrap_or(AuthUser {
            username: String::new(),
            role: Role::Viewer,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        });
    let recent_pin_login = match s.identita.as_ref() {
        Some(id) if user.must_change_password && !user.username.is_empty() => {
            id.pin_proof_fresh_for(&user.username).await
        }
        _ => false,
    };
    let dal_cloud = req.extensions().get::<UtenteDalCloud>().is_some();
    Json(Whoami {
        username: user.username,
        role: user.role,
        must_change_password: user.must_change_password,
        amministratore_piattaforma: user.amministratore_piattaforma,
        recent_pin_login,
        display_name,
        previous_login_ms,
        dal_cloud,
    })
}

// ── User CRUD (admin) ────────────────────────────────────────────────────────

async fn list_users(State(s): State<AppState>) -> Json<Vec<hmi_auth::UserSummary>> {
    Json(s.auth.list_users().await)
}

async fn create_user(
    State(s): State<AppState>,
    Json(body): Json<hmi_auth::CreateUser>,
) -> Response {
    // Il primo account di un **dispositivo** dev'essere un Admin, o il pannello
    // nasce con l'autenticazione accesa e nessuno che possa amministrarlo.
    if primo_utente_non_amministratore(
        s.ide_only,
        s.auth.has_users().await || s.auth_dispositivo.has_users().await,
        body.role,
    ) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "primo_utente_non_admin",
                "detail": "Il primo utente di un dispositivo deve avere ruolo Admin: \
                           altrimenti l'autenticazione si accende e nessuno può più \
                           amministrare il pannello. Crea prima un Admin, poi gli altri ruoli.",
            })),
        )
            .into_response();
    }
    match s.auth.create_user(body).await {
        Ok(u) => (StatusCode::CREATED, Json(u)).into_response(),
        Err(e) => user_error_to_response(e),
    }
}

async fn update_user(
    State(s): State<AppState>,
    Path(username): Path<String>,
    Json(patch): Json<hmi_auth::UserPatch>,
) -> Response {
    match s.auth.update_user(&username, patch).await {
        Ok(u) => Json(u).into_response(),
        Err(e) => user_error_to_response(e),
    }
}

async fn delete_user(
    State(s): State<AppState>,
    Path(username): Path<String>,
    req: Request,
) -> Response {
    // Forbid an admin from deleting their own currently-logged-in account —
    // this would lock the operator out of their own session immediately.
    if let Some(caller) = req.extensions().get::<AuthUser>() {
        if caller.username == username {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"error": "cannot_delete_self"})),
            )
                .into_response();
        }
    }
    match s.auth.delete_user(&username).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => user_error_to_response(e),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9
struct VerifyPasswordBody {
    password: String,
}

/// `POST /api/auth/verify-password` — re-autenticazione per i comandi
/// critici (F3.3): conferma che chi sta al terminale è ancora il titolare
/// della sessione, senza emettere token nuovi. Condivide il lockout del
/// login. In no-auth mode risponde 204 (nessuna password esiste).
async fn verify_password_handler(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(body): Json<VerifyPasswordBody>,
) -> StatusCode {
    if fonte_auth_corrente(&s).await == FonteAutenticazione::Nessuna {
        return StatusCode::NO_CONTENT;
    }
    if s.auth
        .verify_user_password(&user.username, &body.password)
        .await
        || s.auth_dispositivo
            .verify_user_password(&user.username, &body.password)
            .await
    {
        s.audit.log(
            "auth.reverify",
            Some(user.username),
            serde_json::json!({"ok": true}),
        );
        StatusCode::NO_CONTENT
    } else {
        s.audit.log(
            "auth.reverify",
            Some(user.username),
            serde_json::json!({"ok": false}),
        );
        StatusCode::FORBIDDEN
    }
}

async fn change_password(State(s): State<AppState>, req: Request) -> Response {
    let user = match req.extensions().get::<AuthUser>().cloned() {
        Some(u) => u,
        None => return StatusCode::UNAUTHORIZED.into_response(),
    };
    // Prima di consumare la richiesta: serve piu sotto per **non** chiudere la
    // sessione di chi sta cambiando la password. Vedi
    // `Identita::cambia_password_tenendo`.
    let sessione_corrente = token_della_richiesta(&req);
    // Re-read the JSON body manually since we already consumed `req` for
    // extensions. axum 0.7 doesn't let us pass both req and Json by value
    // without re-architecting the handler — extract the body manually.
    let bytes = match axum::body::to_bytes(req.into_body(), 64 * 1024).await {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("body: {e}")).into_response(),
    };
    let body: hmi_auth::ChangePassword = match serde_json::from_slice(&bytes) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("json: {e}")).into_response(),
    };
    // Su un'istanza IDE la password sta nell'archivio dell'installazione, non
    // in `users.yaml`. Mancava, e il risultato era un 404 «not_found» che il
    // frontend mostrava come «errore» e basta: chi entrava con una password
    // reimpostata era obbligato a cambiarla e **non poteva farlo**. Segnalato
    // dal maintainer il 07-10-2026.
    if fonte_auth_corrente(&s).await == FonteAutenticazione::Installazione {
        let Some(id) = s.identita.as_ref() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        return match id
            .cambia_password_propria(
                &user.username,
                &body.old_password,
                &body.new_password,
                sessione_corrente.as_deref(),
            )
            .await
        {
            Ok(()) => {
                s.audit.log(
                    "auth.password_cambiata",
                    Some(user.username.clone()),
                    serde_json::json!({"fonte": "installazione"}),
                );
                StatusCode::NO_CONTENT.into_response()
            }
            // Il motivo vero, non un codice: «la password attuale non è
            // corretta» e «è uguale a quella di prima» sono cose diverse, e
            // chi le legge sa cosa fare. Un «errore» generico no.
            Err(e) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error": "invalid_password", "detail": e.to_string()})),
            )
                .into_response(),
        };
    }

    // L'Admin del dispositivo non sta nel progetto: la stessa regola dell'IDE
    // qui sopra, applicata anche a lui.
    let archivio = if s
        .auth
        .list_users()
        .await
        .iter()
        .any(|u| u.username == user.username)
    {
        &s.auth
    } else {
        &s.auth_dispositivo
    };
    match archivio.change_password(&user.username, body).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => user_error_to_response(e),
    }
}

/// Un messaggio comparso a video, come lo manda il browser.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RigaSchermo {
    /// `errore` → WARN; qualunque altro → INFO.
    #[serde(default)]
    livello: String,
    testo: String,
    /// Dove è comparso: «finestra», «toast», il nome di una funzione…
    #[serde(default)]
    dove: String,
}

/// Quante righe dallo schermo si accettano al minuto, per tutto il processo:
/// un client che si incanta in un ciclo d'errore non deve riempire il registro.
const RIGHE_SCHERMO_AL_MINUTO: u32 = 60;
/// La lunghezza massima di un testo, in caratteri.
const RIGA_SCHERMO_MAX: usize = 500;

static FINESTRA_SCHERMO: std::sync::Mutex<(Option<std::time::Instant>, u32)> =
    std::sync::Mutex::new((None, 0));

/// Il limite di `RIGHE_SCHERMO_AL_MINUTO`, a finestre fisse di 60 s.
fn riga_schermo_ammessa(adesso: std::time::Instant) -> bool {
    let mut f = FINESTRA_SCHERMO.lock().unwrap_or_else(|e| e.into_inner());
    match f.0 {
        Some(inizio) if adesso.duration_since(inizio) < std::time::Duration::from_secs(60) => {
            f.1 += 1;
            f.1 <= RIGHE_SCHERMO_AL_MINUTO
        }
        _ => {
            *f = (Some(adesso), 1);
            true
        }
    }
}

/// `POST /api/registro/schermo` (07-11-2026): un messaggio comparso a video
/// finisce anche nel registro. Prima gli avvisi e i toast nascevano e morivano
/// nel browser — il collaudo sul TC620 vedeva un errore sul touch e nel log
/// dell'IDE non ce n'era traccia. Target `schermo`, con chi era davanti
/// (vuoto = anonimo). Aperta anche agli anonimi, come il viewer: per questo il
/// testo si tronca e le righe hanno un tetto al minuto.
async fn riga_dallo_schermo(req: Request) -> Response {
    let utente = req
        .extensions()
        .get::<AuthUser>()
        .map(|u| u.username.clone())
        .unwrap_or_default();
    let bytes = match axum::body::to_bytes(req.into_body(), 8 * 1024).await {
        Ok(b) => b,
        Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };
    let riga: RigaSchermo = match serde_json::from_slice(&bytes) {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("json: {e}")).into_response(),
    };
    if !riga_schermo_ammessa(std::time::Instant::now()) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let testo: String = riga.testo.chars().take(RIGA_SCHERMO_MAX).collect();
    let dove: String = riga.dove.chars().take(60).collect();
    if riga.livello == "errore" {
        warn!(target: "schermo", utente = %utente, dove = %dove, "{testo}");
    } else {
        info!(target: "schermo", utente = %utente, dove = %dove, "{testo}");
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RimandaCambio {
    /// `true` = «Non chiedere più»: solo un Admin, per sé.
    #[serde(default)]
    per_sempre: bool,
}

/// `POST /api/auth/rimanda-cambio-password` (07-11-2026). Il cambio password
/// obbligatorio si può rimandare: «Più tardi» vale per questa sessione e la
/// domanda torna al prossimo accesso; «Non chiedere più» toglie il segno senza
/// cambiare la password, ed è solo dell'Admin. Nato dal collaudo sul TC620: un
/// deploy aveva portato un `admin` col cambio obbligatorio, e per aggiornare il
/// pannello bisognava prima inventarsi una password nuova. Tutti e due finiscono
/// nell'audit. Il seme `docs/archive/2026-11-07-credenziali-cra.md` tiene la
/// domanda sul CRA.
async fn rimanda_cambio_password(State(s): State<AppState>, req: Request) -> Response {
    let user = match req.extensions().get::<AuthUser>().cloned() {
        Some(u) => u,
        None => return StatusCode::UNAUTHORIZED.into_response(),
    };
    let Some(token) = token_della_richiesta(&req) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let bytes = match axum::body::to_bytes(req.into_body(), 4 * 1024).await {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("body: {e}")).into_response(),
    };
    let body: RimandaCambio = if bytes.is_empty() {
        RimandaCambio::default()
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(b) => b,
            Err(e) => return (StatusCode::BAD_REQUEST, format!("json: {e}")).into_response(),
        }
    };
    // L'archivio dell'installazione (l'IDE) ha le sue regole: qui no.
    if fonte_auth_corrente(&s).await == FonteAutenticazione::Installazione {
        return (
            StatusCode::CONFLICT,
            "su questa installazione la password va cambiata",
        )
            .into_response();
    }
    let archivio = if s
        .auth
        .list_users()
        .await
        .iter()
        .any(|u| u.username == user.username)
    {
        &s.auth
    } else {
        &s.auth_dispositivo
    };
    // `admin`/`admin` is not postponed (D18 of the CRA sessions): whoever
    // tries it would otherwise be Admin until the next restart.
    if archivio.has_factory_password(&user.username).await {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "factory_password",
                "detail": "the factory password admin/admin must be changed now",
            })),
        )
            .into_response();
    }
    if body.per_sempre {
        if user.role < Role::Admin {
            return (
                StatusCode::FORBIDDEN,
                "solo un Admin può smettere di farsi chiedere il cambio password",
            )
                .into_response();
        }
        if let Err(e) = archivio.togli_cambio_password(&user.username).await {
            return user_error_to_response(e);
        }
        s.audit.log(
            "auth.cambio_password_tolto",
            Some(user.username),
            serde_json::json!({}),
        );
        return StatusCode::NO_CONTENT.into_response();
    }
    if !archivio.rimanda_cambio_password(&token).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    s.audit.log(
        "auth.cambio_password_rimandato",
        Some(user.username),
        serde_json::json!({}),
    );
    StatusCode::NO_CONTENT.into_response()
}

fn user_error_to_response(e: hmi_auth::UserError) -> Response {
    use hmi_auth::UserError::*;
    let (code, msg) = match &e {
        NotFound => (StatusCode::NOT_FOUND, "not_found"),
        AlreadyExists => (StatusCode::CONFLICT, "already_exists"),
        LastAdmin => (StatusCode::CONFLICT, "last_admin"),
        InvalidPassword => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_password"),
        StorageError(_) => (StatusCode::INTERNAL_SERVER_ERROR, "storage_error"),
    };
    (
        code,
        Json(serde_json::json!({
            "error":  msg,
            "detail": e.to_string(),
        })),
    )
        .into_response()
}

// ── Tag endpoints ────────────────────────────────────────────────────────────

/// `GET /api/tags` — tutti i valori. **Espansi in foglie** di default
/// (Fase 1d): `motore1` diventa `motore1.velocita`, `motore1.marcia`… con la
/// qualità di ognuna. `?composito=1` restituisce invece le radici intere, per
/// chi sa leggerle (un widget tabella legato a un array).
#[derive(serde::Deserialize)]
struct QueryTag {
    /// Stringa e non `bool`: `?composito=1` è la forma che viene da digitare,
    /// e con un `bool` serde risponde 400 «provided string was not true or
    /// false» — un rifiuto che non aiuta nessuno.
    #[serde(default)]
    composito: Option<String>,
}

impl QueryTag {
    fn vuole_radici(&self) -> bool {
        matches!(
            self.composito.as_deref().map(str::trim),
            Some("1" | "true" | "yes" | "si" | "sì" | "")
        )
    }
}

async fn get_all_tags(
    State(s): State<AppState>,
    Query(q): Query<QueryTag>,
) -> Json<HashMap<TagId, TagState>> {
    Json(if q.vuole_radici() {
        s.db.snapshot().await
    } else {
        s.db.snapshot_foglie().await
    })
}

async fn get_tag(State(s): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match s.db.get(&id).await {
        Some(state) => Json(state).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9
struct WriteTagBody {
    value: TagValue,
    /// F3.3: motivo del comando (comandi critici) — finisce nell'audit.
    #[serde(default)]
    reason: Option<String>,
}

async fn write_tag(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(body): Json<WriteTagBody>,
) -> axum::response::Response {
    // F3.1: ruolo minimo di scrittura per-tag. Dal 25-10-2026 è **l'unico**
    // controllo: la rotta non sta più sotto `require_operator`, e un tag senza
    // soglia resta Operator+ qui dentro. Una soglia «Viewer» apre il tag anche
    // all'anonimo (che è Viewer).
    if !tag_write_allowed(&s.db, &id, user.role).await {
        s.audit.log(
            "tag.write_denied",
            Some(user.username),
            serde_json::json!({"tag": id.clone(), "role": user.role.as_str()}),
        );
        return StatusCode::FORBIDDEN.into_response();
    }
    // T-69: un tag CALCOLATO (espressione derivata o generatore attivo) non
    // accetta scritture utente — prima d'ora questo era solo un vincolo del
    // validatore statico (`validate.rs`), non applicato qui: una PUT diretta
    // su un tag derivato passava. Bug pre-esistente, corretto insieme alla
    // Fase D perché il nuovo `generator` doveva avere la stessa guardia.
    if s.db.is_computed(&id).await {
        s.audit.log(
            "tag.write_rejected_computed",
            Some(user.username),
            serde_json::json!({"tag": id}),
        );
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!("il tag «{id}» è calcolato (espressione o generatore): non è scrivibile")
            })),
        )
            .into_response();
    }
    // Q27: il `data_type` dichiarato è un contratto sui percorsi di scrittura
    // utente — coercizione senza perdita, rifiuto motivato del resto.
    let value = match s.db.coerce_for_write(&id, body.value).await {
        Ok(v) => v,
        Err(msg) => {
            s.audit.log(
                "tag.write_rejected_type",
                Some(user.username),
                serde_json::json!({"tag": id, "error": msg.clone()}),
            );
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": msg})),
            )
                .into_response();
        }
    };
    s.audit.log(
        "tag.write",
        Some(user.username),
        serde_json::json!({
            "tag": id.clone(), "value": value.clone(), "reason": body.reason,
        }),
    );
    // Prefer routing through a plugin (so the value is pushed to the device).
    // If no plugin owns the tag (purely virtual / scripted tags), fall back to
    // setting the TagDb directly so the UI write path keeps working.
    // F1: verso il device viaggia il valore RAW (scaling inverso); il
    // fallback TagDb resta in unità ingegneristiche (nessuno lo ri-scala).
    let raw = s.db.scale_to_raw(&id, value.clone()).await;
    match s.bus.write(&id, raw).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(WriteError::NoWriter(_)) => {
            s.db.set(id, value, TagQuality::Good).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e @ WriteError::ChannelClosed(_)) => {
            warn!("write_tag: {e}");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

// ── Script execution ─────────────────────────────────────────────────────────
//
// Gli script girano in RestrictedPython con `safe_builtins` **quando la
// libreria è installata** (Q1, decisa e attiva). Attenzione: sul PC di sviluppo
// spesso NON lo è, e il motore ricade sull'esecuzione non ristretta — è il
// motivo per cui uno script con `import` passa sul PC e fallisce sul pannello.
//
// Quel che resta vero della nota originale: **questo endpoint non è gated**.
// L'assunzione è che la LAN sia privata, e va chiusa quando il PoC diventa
// prodotto (vedi Q8, punti E ed F).

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct ScriptBody {
    code: String,
}

#[derive(serde::Serialize, Default)]
struct ScriptResult {
    ok: bool,
    /// Captured stdout from the script (empty string if none).
    stdout: String,
    /// Captured stderr — including the formatted traceback when the script raised.
    stderr: String,
    /// True when the script ran through RestrictedPython.
    sandboxed: bool,
    /// Human-readable error string on failure / timeout.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// `POST /api/script/check` — compila senza eseguire.
///
/// # Perché serviva
///
/// Prima di questo, l'unico modo di sapere se uno script Python stava in piedi
/// era **eseguirlo** (l'allora `/api/script/exec`, tolto con Q47): su un dispositivo in servizio vuol
/// dire accettare che una prova scriva i tag e faccia partire quel che lo script
/// fa partire. Qui non gira niente — nessun tag letto o scritto, nessun `print`,
/// nessun `send_telegram`, nessun timeout da armare.
///
/// Serve all'assistente per correggersi da sé, come già fa `valida` per la
/// struttura del progetto, e serve al maintainer anche senza assistente.
///
/// # Perché sta solo sul router admin
///
/// Non ha effetti — niente gira — ma è uno strumento di progettazione e il
/// viewer non ne ha bisogno.
async fn check_script(
    State(s): State<AppState>,
    Json(body): Json<ScriptBody>,
) -> Json<hmi_pyscript::CheckOutput> {
    // Nessuna voce di audit: non c'è niente da attribuire, non essendoci nessun
    // effetto. `script.exec` la registra perché quella esegue.
    Json(s.py.check(body.code).await)
}

/// `GET /api/script/nomi` — i nomi che uno script trova già pronti
/// (`NOMI_FORNITI`) e i builtin che la sandbox aggiunge. Per l'IDE: il
/// completamento mentre si scrive (L2) e l'aiuto dell'editor leggono da qui,
/// invece di tenere un quinto elenco da allineare a mano.
async fn nomi_script(State(s): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "forniti": hmi_pyscript::NOMI_FORNITI,
        "builtin_aggiunti": hmi_pyscript::BUILTIN_AGGIUNTI,
        "sandbox_attiva": s.py.is_sandboxed(),
    }))
}

// ── Historian endpoints ──────────────────────────────────────────────────────

#[derive(Deserialize)]
struct HistoryQuery {
    from: Option<u64>,
    to: Option<u64>,
    /// If provided, returns at most the last `limit` samples in the range.
    /// Legacy: tronca la coda senza decimare — per le finestre lunghe usare
    /// `bucket_ms` (F5.1), che aggrega invece di buttare l'inizio.
    limit: Option<usize>,
    /// F5.1: ampiezza del bucket di aggregazione in ms. Quando presente la
    /// risposta è `Vec<BucketSample>` (ts_ms/min/max/avg/first/last/count)
    /// invece di `Vec<Sample>` — ~un bucket per pixel qualunque sia la
    /// finestra, con la banda min/max che preserva i picchi.
    bucket_ms: Option<u64>,
    /// When true, transparently backfills from the OPC-UA server's historian
    /// for any tag that originates from an OPC-UA source. Merged with and
    /// deduplicated against the local historian samples.
    #[serde(default)]
    backfill: bool,
    /// Per i trend (1-10-2026): ripete all'inizio della finestra l'ultimo
    /// valore registrato prima e prolunga l'ultimo noto fino alla fine
    /// (`hmi_historian::ancora`). Senza, un valore fermo da più della finestra
    /// dava un grafico vuoto. L'esportazione CSV e gli altri usi restano i
    /// campioni veri.
    #[serde(default)]
    ancora: bool,
}

async fn get_history(
    State(s): State<AppState>,
    Path(tag): Path<String>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    // Con i secchi si aggrega sui campioni interi: decimare prima falsava le
    // medie della parte recente (vedi `Historian::query_interi`).
    let mut samples = if q.bucket_ms.is_some() {
        s.historian.query_interi(&tag, q.from, q.to).await
    } else {
        s.historian.query(&tag, q.from, q.to).await
    };

    if q.backfill {
        samples = opcua_backfill_history(&s, &tag, q.from, q.to, samples).await;
    }

    let adesso = hmi_core::now_ms();
    let a = q.to.unwrap_or(adesso).min(adesso);
    // Una finestra tutta nel futuro non ha niente da ripetere.
    if let (true, Some(da)) = (q.ancora, q.from.filter(|da| *da < a)) {
        let mut prima = s.historian.ultimo_prima(&tag, da).await;
        // Nessun campione registrato prima: vale il valore corrente, se è
        // più vecchio della finestra (un tag mai cambiato dall'avvio).
        if prima.is_none() {
            prima =
                s.db.get(&tag)
                    .await
                    // `timestamp_ms` 0 is «never received»: no value to
                    // repeat (review of the rc.30: a flat line at 0).
                    .filter(|t| t.timestamp_ms > 0 && t.timestamp_ms <= da)
                    .map(|t| hmi_historian::Sample {
                        ts_ms: t.timestamp_ms,
                        value: t.value,
                        quality: t.quality,
                    });
        }
        samples = hmi_historian::ancora(samples, prima, da, a);
    }

    if let Some(bucket_ms) = q.bucket_ms {
        if bucket_ms == 0 {
            return (StatusCode::BAD_REQUEST, "bucket_ms must be > 0").into_response();
        }
        return Json(hmi_historian::aggregate_samples(&samples, bucket_ms)).into_response();
    }

    if let Some(n) = q.limit {
        if samples.len() > n {
            samples = samples.split_off(samples.len() - n);
        }
    }
    Json(samples).into_response()
}

// ── Backfill di un xy_plot (F5.3x/T-70) ──────────────────────────────────────
//
// `x`/`y` sono due tag storicizzati indipendentemente: nessun timestamp in
// comune garantito. `hmi_historian::merge_xy` fa il merge a riempimento
// (forward-fill), non un join — vedi i suoi test per il comportamento sui
// bordi (nessun punto prima che entrambe le serie abbiano un campione).

#[derive(Deserialize)]
struct HistoryXyQuery {
    x: String,
    y: String,
    from: Option<u64>,
    to: Option<u64>,
    /// Come `HistoryQuery::limit`: tronca la coda, non decima — le due serie
    /// sono già decimate singolarmente da `Historian::query` a monte del merge.
    limit: Option<usize>,
}

async fn get_history_xy(State(s): State<AppState>, Query(q): Query<HistoryXyQuery>) -> Response {
    let x_samples = s.historian.query(&q.x, q.from, q.to).await;
    let y_samples = s.historian.query(&q.y, q.from, q.to).await;
    let mut points = hmi_historian::merge_xy(&x_samples, &y_samples);

    if let Some(n) = q.limit {
        if points.len() > n {
            points = points.split_off(points.len() - n);
        }
    }
    Json(points).into_response()
}

// ── Feature #4: CSV export ────────────────────────────────────────────────────

#[derive(Deserialize)]
struct ExportCsvQuery {
    /// Comma-separated list of tag IDs.
    tags: Option<String>,
    from_ms: Option<u64>,
    to_ms: Option<u64>,
}

/// GET /api/history/export?tags=a,b&from_ms=&to_ms=
/// Returns a CSV file with columns: ts_ms,ts_iso,tag_id,value,quality.
/// `ts_iso` is RFC 3339 UTC (e.g. 2026-05-22T10:30:00.000Z).
async fn export_history_csv(
    State(s): State<AppState>,
    Query(q): Query<ExportCsvQuery>,
) -> impl IntoResponse {
    let tag_list: Vec<String> = q
        .tags
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect();

    if tag_list.is_empty() {
        return (StatusCode::BAD_REQUEST, "tag parameter 'tags' required").into_response();
    }

    struct Row {
        ts_ms: u64,
        tag: String,
        val: String,
        quality: &'static str,
    }
    let mut rows: Vec<Row> = Vec::new();

    for tag in &tag_list {
        let samples = s.historian.query(tag, q.from_ms, q.to_ms).await;
        for sample in samples {
            let val = match &sample.value {
                TagValue::Float(f) => format!("{f}"),
                TagValue::Int(i) => format!("{i}"),
                TagValue::Bool(b) => {
                    if *b {
                        "1".into()
                    } else {
                        "0".into()
                    }
                }
                // Fase 1b: nel CSV un composito esce come JSON quotato.
                v @ (TagValue::Array(_) | TagValue::Struct(_)) => {
                    let j = serde_json::to_string(v).unwrap_or_default();
                    format!("\"{}\"", j.replace('"', "\"\""))
                }
                TagValue::Str(s) => format!("\"{s}\""),
            };
            let quality = match sample.quality {
                TagQuality::Good => "Good",
                TagQuality::Bad => "Bad",
                TagQuality::Uncertain => "Uncertain",
            };
            rows.push(Row {
                ts_ms: sample.ts_ms,
                tag: tag.clone(),
                val,
                quality,
            });
        }
    }

    rows.sort_by_key(|r| r.ts_ms);

    let mut csv = String::from("ts_ms,ts_iso,tag_id,value,quality\n");
    for r in &rows {
        let iso = ms_to_iso(r.ts_ms);
        csv.push_str(&format!(
            "{},{},{},{},{}\n",
            r.ts_ms, iso, r.tag, r.val, r.quality
        ));
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"export.csv\"",
            ),
        ],
        csv,
    )
        .into_response()
}

/// Convert a Unix millisecond timestamp to a compact ISO 8601 UTC string
/// (e.g. "2026-05-22T10:30:00.123Z") without requiring the `formatting`
/// feature of the `time` crate.
fn ms_to_iso(ts_ms: u64) -> String {
    use time::OffsetDateTime;
    let secs = (ts_ms / 1000) as i64;
    let millis = (ts_ms % 1000) as u32;
    match OffsetDateTime::from_unix_timestamp(secs) {
        Ok(dt) => {
            let mo = dt.month() as u8;
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
                dt.year(),
                mo,
                dt.day(),
                dt.hour(),
                dt.minute(),
                dt.second(),
                millis
            )
        }
        Err(_) => format!("{ts_ms}"),
    }
}

// ── Feature #5: Statistiche aggregate ────────────────────────────────────────

#[derive(Deserialize)]
struct StatsQuery {
    from_ms: Option<u64>,
    to_ms: Option<u64>,
}

#[derive(serde::Serialize)]
struct HistoryStats {
    tag: String,
    count: usize,
    min: f64,
    max: f64,
    avg: f64,
    stddev: f64,
    /// Time of the window covered by a value in force (28-11-2026): a window
    /// with no rows under an unchanged value has `count` 0 and a mean.
    covered_ms: u64,
    first_ts: Option<u64>,
    last_ts: Option<u64>,
}

/// GET /api/history/:tag/stats?from_ms=&to_ms=
async fn tag_history_stats(
    State(s): State<AppState>,
    Path(tag): Path<String>,
    Query(q): Query<StatsQuery>,
) -> impl IntoResponse {
    // Weighted by time (plan docs/archive/2026-11-28-sigkill-allo-stop.md): with
    // the history on change an unchanged value has few rows, and a plain mean
    // of the rows leans toward the moments when the value moves. The last
    // sample before the window gives the value in force at its start.
    let adesso = hmi_core::now_ms();
    let a = q.to_ms.unwrap_or(adesso).min(adesso);
    let mut samples = s.historian.query_interi(&tag, q.from_ms, q.to_ms).await;
    if let Some(da) = q.from_ms {
        if let Some(prima) = s.historian.ultimo_prima(&tag, da).await {
            samples.insert(0, prima);
        }
    }
    let first_ts = samples
        .iter()
        .find(|x| q.from_ms.is_none_or(|da| x.ts_ms >= da))
        .map(|x| x.ts_ms);
    let last_ts = samples
        .last()
        .map(|x| x.ts_ms)
        .filter(|_| first_ts.is_some());
    let da = q
        .from_ms
        .unwrap_or_else(|| samples.first().map(|x| x.ts_ms).unwrap_or(0));
    let st = hmi_historian::statistiche_nel_tempo(&samples, da, a);
    Json(HistoryStats {
        tag,
        count: st.map(|x| x.campioni as usize).unwrap_or(0),
        min: st.map(|x| x.min).unwrap_or(0.0),
        max: st.map(|x| x.max).unwrap_or(0.0),
        avg: st.map(|x| x.media).unwrap_or(0.0),
        stddev: st.map(|x| x.deviazione).unwrap_or(0.0),
        covered_ms: st.map(|x| x.coperto_ms).unwrap_or(0),
        first_ts,
        last_ts,
    })
    .into_response()
}

/// The most tags of one measures request: the traces of a trend.
const MAX_MEASURE_TAGS: usize = 16;

#[derive(Deserialize)]
struct MeasuresQuery {
    tags: String,
    from_ms: u64,
    to_ms: u64,
}

#[derive(Serialize)]
struct HistoryMeasures {
    from_ms: u64,
    to_ms: u64,
    measures: Vec<hmi_core::trend_measures::Measures>,
}

/// GET /api/history/measures?tags=a,b&from_ms=&to_ms=
///
/// The measures of the trend between two markers (plan
/// `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T3), computed from
/// the real samples of the interval: the browser and the panel show the same
/// numbers. The last sample before `from_ms` gives the value in force there.
/// `to_ms` stops at now. An old runtime reads this path as the history of a
/// tag named «measures» and answers a list: the clients show «—».
async fn history_measures(
    State(s): State<AppState>,
    Query(q): Query<MeasuresQuery>,
) -> impl IntoResponse {
    let to = q.to_ms.min(hmi_core::now_ms());
    if q.from_ms >= to {
        return (StatusCode::BAD_REQUEST, "from_ms must be before to_ms").into_response();
    }
    let tags: Vec<&str> = q
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    if tags.is_empty() || tags.len() > MAX_MEASURE_TAGS {
        return (
            StatusCode::BAD_REQUEST,
            format!("from 1 to {MAX_MEASURE_TAGS} tags"),
        )
            .into_response();
    }
    let mut measures = Vec::with_capacity(tags.len());
    for tag in tags {
        let mut samples = s
            .historian
            .query_interi(tag, Some(q.from_ms), Some(to))
            .await;
        if let Some(before) = s.historian.ultimo_prima(tag, q.from_ms).await {
            samples.insert(0, before);
        }
        let mut m = hmi_historian::measures_between(&samples, q.from_ms, to);
        m.tag = tag.to_string();
        // Without samples the kind of the trace comes from its value now.
        if samples.is_empty() {
            m.boolean = matches!(
                s.db.get(tag).await.map(|t| t.value),
                Some(TagValue::Bool(_))
            );
        }
        measures.push(m);
    }
    Json(HistoryMeasures {
        from_ms: q.from_ms,
        to_ms: to,
        measures,
    })
    .into_response()
}

/// If `tag` is subscribed from an OPC-UA source, query that server's historian
/// and merge the results with the existing local `samples`. No-ops silently when
/// the project can't be loaded or the tag has no OPC-UA source.
async fn opcua_backfill_history(
    s: &AppState,
    tag: &str,
    from_ms: Option<u64>,
    to_ms: Option<u64>,
    mut local: Vec<Sample>,
) -> Vec<Sample> {
    let Ok(dir) = active_dir(s).await else {
        return local;
    };
    let Ok(project) = hmi_core::project::Project::load(&dir) else {
        return local;
    };

    // Find the OPC-UA source that maps this tag to a node_id.
    for source in &project.sources {
        let SourceDef::OpcUaClient(cfg) = source else {
            continue;
        };
        let Some(mapping) = cfg.nodes.iter().find(|n| n.tag == tag) else {
            continue;
        };

        match hmi_plugin_opcua::read_history(cfg, &mapping.node_id, from_ms, to_ms, 1000).await {
            Ok(hist) => {
                // Build the set of timestamps already in local storage to
                // avoid adding duplicates for the overlap period.
                let local_ts: std::collections::HashSet<u64> =
                    local.iter().map(|s| s.ts_ms).collect();
                for h in hist {
                    if local_ts.contains(&h.ts_ms) {
                        continue;
                    }
                    local.push(Sample {
                        ts_ms: h.ts_ms,
                        value: TagValue::Float(h.value),
                        quality: match h.quality {
                            "Good" => TagQuality::Good,
                            "Bad" => TagQuality::Bad,
                            _ => TagQuality::Uncertain,
                        },
                    });
                }
                local.sort_unstable_by_key(|s| s.ts_ms);
                return local;
            }
            Err(e) => {
                warn!(tag = %tag, node = %mapping.node_id, "opcua history backfill: {e}");
                return local;
            }
        }
    }
    local
}

// ── Datastore endpoints ──────────────────────────────────────────────────────

#[derive(serde::Serialize)]
struct DatastoreListItem {
    id: String,
    connected: bool,
    error: Option<String>,
}

async fn list_datastores(State(s): State<AppState>) -> Json<Vec<DatastoreListItem>> {
    if let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) {
        let stats = reg.all_stats().await;
        return Json(
            stats
                .into_iter()
                .map(|(id, st)| DatastoreListItem {
                    id,
                    connected: st.connected,
                    error: st.error,
                })
                .collect(),
        );
    }
    Json(vec![])
}

/// Load a datastore backend from project.yaml for one-shot ops (test / stats).
async fn backend_from_project(
    s: &AppState,
    id: &str,
) -> Result<hmi_historian::DatastoreBackend, Response> {
    let dir = active_dir(s).await.map_err(|c| c.into_response())?;
    let project = hmi_core::project::Project::load(&dir).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("cannot load project: {e}"),
        )
            .into_response()
    })?;
    let cfg = project
        .datastores
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| {
            (StatusCode::NOT_FOUND, format!("datastore '{id}' not found")).into_response()
        })?;
    hmi_historian::DatastoreBackend::from_config(&cfg.backend, &dir)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("cannot connect: {e}")).into_response())
}

async fn datastore_stats(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    // Live registry first; fall back to one-shot query from project config.
    if let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) {
        if let Some(stats) = reg.backend_stats(&id).await {
            if let Some(ref err) = stats.error {
                warn!(datastore_id = %id, "datastore stats error: {err}");
            }
            return Json(stats).into_response();
        }
    }
    match backend_from_project(&s, &id).await {
        Ok(backend) => {
            let stats = backend.stats().await;
            if let Some(ref err) = stats.error {
                warn!(datastore_id = %id, "datastore stats error: {err}");
            }
            Json(stats).into_response()
        }
        Err(r) => r,
    }
}

async fn datastore_test(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    // Live registry first.
    if let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) {
        if reg.backend_ids().contains(&id) {
            return match reg.test_backend(&id).await {
                Ok(msg) => Json(msg).into_response(),
                Err(e) => {
                    warn!(datastore_id = %id, "datastore test failed: {e}");
                    (StatusCode::BAD_GATEWAY, e.to_string()).into_response()
                }
            };
        }
    }
    // Not in registry — one-shot test from project config (common when the
    // user just saved a new datastore and clicks Test before restarting).
    match backend_from_project(&s, &id).await {
        Ok(backend) => match backend.test().await {
            Ok(msg) => Json(msg).into_response(),
            Err(e) => {
                warn!(datastore_id = %id, "datastore test failed: {e}");
                (StatusCode::BAD_GATEWAY, e.to_string()).into_response()
            }
        },
        Err(r) => r,
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct PurgeBody {
    retention_rows: Option<u64>,
    retention_days: Option<u64>,
}

async fn datastore_purge(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(body): Json<PurgeBody>,
) -> Response {
    // La pulizia a mano cancella dati: nell'audit, come quella notturna (20-10-2026).
    s.audit.log(
        "datastore.purge",
        Some(user.username),
        serde_json::json!({ "datastore": id, "retention_rows": body.retention_rows, "retention_days": body.retention_days }),
    );
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    match reg
        .purge_backend(&id, body.retention_rows, body.retention_days)
        .await
    {
        Ok(n) => Json(serde_json::json!({ "deleted": n })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `GET /api/datastores/:id/tags` — tag presenti nel database, con l'indicazione
/// di quali sono **orfani**: hanno campioni ma il runtime non conosce più quel
/// tag, tipicamente dopo una rinomina o una rimozione dal progetto. Il loro
/// storico occupa spazio e non è raggiungibile da nessuna pagina.
///
/// Il confronto usa i tag che il runtime ha davvero in memoria (`TagDb`), non
/// solo `project.tags`: in molti progetti i tag nascono dalle mappature delle
/// sorgenti, e confrontarsi con la sola lista dichiarata marcherebbe come orfani
/// tag perfettamente in uso.
async fn datastore_tags(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    let db_tags = match reg.list_backend_tags(&id).await {
        Ok(t) => t,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let live: std::collections::HashSet<String> = s.db.snapshot().await.keys().cloned().collect();
    let orphan: Vec<String> = db_tags
        .iter()
        .filter(|t| !live.contains(*t))
        .cloned()
        .collect();
    Json(serde_json::json!({ "db_tags": db_tags, "orphan_tags": orphan })).into_response()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct DeleteTagBody {
    tag: String,
}

/// `POST /api/datastores/:id/delete-tag` — cancella lo storico di un tag.
/// Irreversibile e audit-logged: è una cancellazione di dati su richiesta admin.
async fn datastore_delete_tag(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(body): Json<DeleteTagBody>,
) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    s.audit.log(
        "datastore.delete_tag",
        Some(user.username),
        serde_json::json!({
            "datastore": id.clone(), "tag": body.tag.clone(),
        }),
    );
    match reg.delete_backend_tag(&id, &body.tag).await {
        Ok(n) => Json(serde_json::json!({ "deleted": n })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/datastores/:id/vacuum` — recupera lo spazio su disco.
/// Ritorna le dimensioni prima e dopo: senza quelle non si distingue un VACUUM
/// riuscito da uno che non aveva nulla da liberare.
async fn datastore_vacuum(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    s.audit.log(
        "datastore.vacuum",
        Some(user.username),
        serde_json::json!({ "datastore": id.clone() }),
    );
    match reg.vacuum_backend(&id).await {
        Ok((before, after)) => Json(serde_json::json!({
            "bytes_before": before, "bytes_after": after,
            "bytes_freed": before.saturating_sub(after),
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct PuliziaBody {
    #[serde(default)]
    anteprima: bool,
}

/// `POST /api/datastores/:id/clean-history` — `{anteprima: true}` conta
/// soltanto; senza, fa una copia del database accanto all'originale, toglie i
/// campioni dei tag senza `history: true` e le ripetizioni, e compatta.
///
/// Esiste per gli storici scritti prima del 26-09-2026, quando il buffer dei
/// grafici salvava ogni aggiornamento di ogni tag (CasaDemo: 590 MB, 93 %
/// ripetizioni). Da allora non si gonfiano più, ma quelli già gonfi restano.
/// `GET /api/update/status` — versione, canale e versione disponibile.
async fn aggiornamento_stato(State(s): State<AppState>) -> Response {
    Json(crate::aggiornamento::stato_con_esito(&s.config_dir).await).into_response()
}

/// `POST /api/update/esito/:id/visto` — l'esito dell'ultimo aggiornamento è stato chiuso
/// sullo schermo del pannello: non si ripropone, nemmeno dopo un riavvio del kiosk.
async fn aggiornamento_esito_visto(State(s): State<AppState>, Path(id): Path<i64>) -> Response {
    match crate::aggiornamento::segna_esito_visto(&s.config_dir, id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IgnoraBody {
    /// `None` = non ignorare più niente.
    versione: Option<String>,
}

/// `POST /api/update/ignora` — «Ignora questa versione» dallo schermo del pannello.
async fn aggiornamento_ignora(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(b): Json<IgnoraBody>,
) -> Response {
    s.audit.log(
        "update.ignora",
        Some(user.username),
        serde_json::json!({ "versione": b.versione }),
    );
    match crate::aggiornamento::ignora_versione(&s.config_dir, b.versione).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/update/apply` — avvia l'aggiornamento del runtime. Risponde
/// **prima** di chiedere a systemd: se l'aggiornamento c'è, questo processo
/// viene fermato e sostituito, e la risposta non partirebbe più.
async fn aggiornamento_avvia(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    use crate::aggiornamento::Canale;
    let st = crate::aggiornamento::stato().await;
    // A channel chosen from the IDE makes a fixed or archive image updatable
    // too: the update is the switch to that channel (25-11-2026).
    if st.canale_scelto.is_none()
        && !matches!(
            st.canale,
            Canale::Stabile | Canale::Prova | Canale::Sviluppo
        )
    {
        return (
            StatusCode::CONFLICT,
            "Questo runtime non segue un canale del registry (installato da archivio, o con una \
             versione fissata): si aggiorna dall'IDE, in Device → Installazione.",
        )
            .into_response();
    }
    // The head of the channel is above the version cap of the platform
    // (26-11-2026): «Update now» would install it. Said before the snapshot.
    if let (Some(head), Some(cap)) = (st.above_cap.as_deref(), st.cap.as_deref()) {
        return (
            StatusCode::CONFLICT,
            format!(
                "La {head} è oltre il blocco di versione della piattaforma (al massimo la {cap}): \
                 l'aggiornamento non parte."
            ),
        )
            .into_response();
    }
    // A chosen channel without a higher version: «Update now» would take the
    // panel down a version or follow the old channel. Neither happens
    // (review of 25-11-2026). And the switch's conditions before the snapshot.
    if st.canale_scelto.is_some() {
        if st.disponibile.is_none() {
            return (
                StatusCode::CONFLICT,
                "Il canale scelto non ha ancora una versione più alta di quella che gira.",
            )
                .into_response();
        }
        if let Err(e) = crate::update_channel::preflight().await {
            return (StatusCode::CONFLICT, e).into_response();
        }
    }
    let preparazione = match crate::aggiornamento::prenota(&s.config_dir).await {
        Ok(p) => p,
        Err(e) => return (StatusCode::CONFLICT, e).into_response(),
    };
    s.audit.log(
        "update.apply",
        Some(user.username),
        serde_json::json!({ "versione": st.versione, "disponibile": st.disponibile, "immagine": st.immagine }),
    );
    // «Aggiorna ora» è esplicito: una versione scartata con un ritorno smette di
    // esserlo (03-10-2026).
    crate::aggiornamento_finestra::scarta_versione(&s.config_dir, None).await;
    // L'istantanea dei dati prima di rispondere: se non si può prendere, chi ha
    // premuto deve leggerne il perché. Gira in un task a parte (11-11-2026): se
    // chi ha premuto se ne va (progetto chiuso nell'IDE, tunnel caduto) la
    // richiesta si interrompe, ma l'aggiornamento continua.
    let esito = crate::aggiornamento::prepara_e_avvia_staccato(
        preparazione,
        s.config_dir.as_ref().clone(),
        st.versione.clone(),
        st.disponibile.clone(),
        {
            let versione = st.versione.clone();
            async move { crate::istantanea_dati::prendi(&versione).await.map(|_| ()) }
        },
        crate::aggiornamento::avvia_scelto(),
    );
    match esito.await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return (StatusCode::CONFLICT, e).into_response(),
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "aggiornamento interrotto",
            )
                .into_response()
        }
    }
    (StatusCode::ACCEPTED, Json(st)).into_response()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelBody {
    /// `stable`, `test`, `dev` or `none`.
    #[serde(default)]
    channel: Option<String>,
    /// A fixed version instead of a channel (26-11-2026): `2.31.0`.
    #[serde(default)]
    pin: Option<String>,
}

/// `POST /api/update/channel` — the update channel chosen from the IDE
/// (25-11-2026, `update_channel.rs`). If the chosen channel has a version
/// higher than the one that runs, the panel switches now (202, the data
/// snapshot first, then a restart); otherwise the choice waits and the image
/// stays (200): a panel never goes down a version.
async fn aggiornamento_canale(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(b): Json<ChannelBody>,
) -> Response {
    use crate::aggiornamento::{self as agg, Canale};
    use crate::update_channel::{self as uc, Decision};
    // Nothing changes while an update is in preparation or in progress: the
    // choice would change the target of the update in flight (review of
    // 25-11-2026).
    if agg::in_preparazione()
        || crate::aggiornamento_finestra::carica(&s.config_dir)
            .await
            .in_corso
            .is_some()
    {
        return (StatusCode::CONFLICT, agg::GIA_IN_CORSO).into_response();
    }
    let channel = match (b.channel, b.pin) {
        (Some(c), None) => c,
        (None, Some(pin)) => return aggiornamento_fissa(&s, &user, &pin).await,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "serve `channel` oppure `pin`, uno solo",
            )
                .into_response()
        }
    };
    // `none`: take back a choice that waits (a fixed or archive panel goes back
    // to its pinned image; review of 25-11-2026).
    if channel == "none" {
        uc::clear(&s.config_dir).await;
        s.audit.log(
            "update.channel",
            Some(user.username.clone()),
            serde_json::json!({ "to": "none" }),
        );
        return Json(agg::stato_con_esito(&s.config_dir).await).into_response();
    }
    let Some(chosen) = uc::parse(&channel) else {
        return (
            StatusCode::BAD_REQUEST,
            "canale sconosciuto: stable, test, dev o none",
        )
            .into_response();
    };
    let Some(image) = std::env::var("HMI_IMAGE").ok().filter(|s| !s.is_empty()) else {
        return (
            StatusCode::CONFLICT,
            "Questo runtime non gira in un container installato con l'installer: il canale non si \
             cambia da qui.",
        )
            .into_response();
    };
    let (image_channel, _) = agg::canale(Some(&image));
    if image_channel == Canale::Sconosciuto {
        return (
            StatusCode::CONFLICT,
            "Immagine sconosciuta: il canale non si cambia da qui.",
        )
            .into_response();
    }
    let cap = crate::update_cap::read_max(&s.config_dir).await;
    let (_, decision, top) =
        match uc::decide_now(&image, &image_channel, &chosen, cap.as_ref()).await {
            Ok(d) => d,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("registry: {e}")).into_response(),
        };
    let audit = |s: &AppState, now: bool| {
        s.audit.log(
            "update.channel",
            Some(user.username.clone()),
            serde_json::json!({
                "from": image_channel, "to": chosen, "now": now,
                "running": agg::version(), "top": top.as_ref().map(agg::formatta),
            }),
        )
    };
    match decision {
        Decision::Same => {
            audit(&s, false);
            uc::clear(&s.config_dir).await;
            Json(agg::stato_con_esito(&s.config_dir).await).into_response()
        }
        Decision::Wait => {
            if let Err(e) = uc::write(&s.config_dir, &chosen).await {
                return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response();
            }
            audit(&s, false);
            Json(agg::stato_con_esito(&s.config_dir).await).into_response()
        }
        Decision::SwitchNow => {
            if let Err(e) = uc::preflight().await {
                return (StatusCode::CONFLICT, e).into_response();
            }
            let preparazione = match agg::prenota(&s.config_dir).await {
                Ok(p) => p,
                Err(e) => return (StatusCode::CONFLICT, e).into_response(),
            };
            // The choice is written only now, and taken back if the switch
            // does not start: what the file says is what the user was told.
            let previous = uc::read(&s.config_dir).await;
            if let Err(e) = uc::write(&s.config_dir, &chosen).await {
                return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response();
            }
            audit(&s, true);
            crate::aggiornamento_finestra::scarta_versione(&s.config_dir, None).await;
            // The answer is built now, before the snapshot: after it the
            // restart is on its way, and another registry round trip could
            // race it (review of 25-11-2026).
            let mut answer = agg::stato_con_esito(&s.config_dir).await;
            let versione = agg::version().to_string();
            let esito = agg::prepara_e_avvia_staccato(
                preparazione,
                s.config_dir.as_ref().clone(),
                versione.clone(),
                top.as_ref().map(agg::formatta),
                {
                    let versione = versione.clone();
                    async move { crate::istantanea_dati::prendi(&versione).await.map(|_| ()) }
                },
                agg::avvia_scelto(),
            );
            let restore = |dir: std::path::PathBuf, previous: Option<Canale>| async move {
                match previous {
                    Some(p) => {
                        let _ = uc::write(&dir, &p).await;
                    }
                    None => uc::clear(&dir).await,
                }
            };
            match esito.await {
                Ok(Ok(())) => {
                    answer.in_corso = true;
                    (StatusCode::ACCEPTED, Json(answer)).into_response()
                }
                Ok(Err(e)) => {
                    restore(s.config_dir.as_ref().clone(), previous).await;
                    (StatusCode::CONFLICT, e).into_response()
                }
                Err(_) => {
                    restore(s.config_dir.as_ref().clone(), previous).await;
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "cambio di canale interrotto",
                    )
                        .into_response()
                }
            }
        }
    }
}

/// The registry tags of the repository of the image that runs, with the
/// image, its architecture and the version that runs. `Err` is the answer.
async fn published_for_this_panel(
) -> Result<(String, &'static str, Vec<crate::aggiornamento::Versione>), Response> {
    let Some(image) = std::env::var("HMI_IMAGE").ok().filter(|s| !s.is_empty()) else {
        return Err((
            StatusCode::CONFLICT,
            "Questo runtime non gira in un container installato con l'installer: la versione \
             non si fissa da qui.",
        )
            .into_response());
    };
    let Some(arch) = crate::update_channel::image_arch(&image) else {
        return Err((
            StatusCode::CONFLICT,
            "L'immagine che gira non dice la sua architettura.",
        )
            .into_response());
    };
    // Any version names the repository: the tags list does not use the tag.
    let Some(r) = crate::aggiornamento::Versione::leggi("0.0.0")
        .and_then(|v| crate::update_channel::pin_target(&image, &v))
    else {
        return Err((StatusCode::CONFLICT, "Immagine sconosciuta.").into_response());
    };
    let tags = crate::aggiornamento::tag_del_registry(&r)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("registry: {e}")).into_response())?;
    Ok((
        image,
        arch,
        crate::update_channel::published_versions(&tags, arch),
    ))
}

/// `GET /api/update/versions` — the versions this panel can be fixed to
/// (26-11-2026): published for its architecture, from the one that runs up
/// to the version cap, ascending. The IDE shows «Fix a version…» only to
/// panels that answer this route.
async fn aggiornamento_versioni(State(s): State<AppState>) -> Response {
    use crate::aggiornamento as agg;
    let (image, arch, published) = match published_for_this_panel().await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let cap = crate::update_cap::read_max(&s.config_dir).await;
    let running = agg::Versione::leggi(agg::version());
    let versions: Vec<String> =
        crate::update_channel::pin_choices(&published, running.as_ref(), cap.as_ref())
            .iter()
            .map(agg::formatta)
            .collect();
    let channels = channel_heads(&image, cap.as_ref()).await;
    Json(serde_json::json!({
        "running": agg::version(),
        "arch": arch,
        "versions": versions,
        "cap": cap.as_ref().map(agg::formatta),
        "channels": channels,
    }))
    .into_response()
}

/// For each channel other than the image's own: the version behind its moving
/// tag and whether choosing it installs that version now (28-11-2026). The
/// confirmation in the IDE names the version, instead of «if the channel has a
/// higher version». A channel whose tag the registry does not answer for is
/// left out: the IDE keeps the general text for it.
async fn channel_heads(
    image: &str,
    cap: Option<&crate::aggiornamento::Versione>,
) -> serde_json::Map<String, serde_json::Value> {
    use crate::aggiornamento::{self as agg, Canale};
    use crate::update_channel::{self as uc, Decision};
    let (image_channel, _) = agg::canale(Some(image));
    let names = [
        ("stable", Canale::Stabile),
        ("test", Canale::Prova),
        ("dev", Canale::Sviluppo),
    ];
    let answers = futures_util::future::join_all(
        names
            .iter()
            .map(|(_, c)| uc::decide_now(image, &image_channel, c, cap)),
    )
    .await;
    let mut out = serde_json::Map::new();
    for ((name, _), answer) in names.iter().zip(answers) {
        if let Ok((_, decision, Some(top))) = answer {
            out.insert(
                (*name).to_string(),
                serde_json::json!({
                    "version": agg::formatta(&top),
                    "now": decision == Decision::SwitchNow,
                }),
            );
        }
    }
    out
}

/// `POST /api/update/channel` with `{ "pin": "2.31.0" }` (26-11-2026): the
/// panel goes to the image `2.31.0-<arch>`, without automatic updates. The
/// version must be published for the architecture, not lower than the one
/// that runs and not above the cap. The same road as a channel switch: the
/// data snapshot, then the installer, then a restart of about one minute.
async fn aggiornamento_fissa(s: &AppState, user: &AuthUser, pin: &str) -> Response {
    use crate::aggiornamento as agg;
    use crate::update_channel as uc;
    let Some(version) = agg::Versione::leggi(pin.trim()) else {
        return (StatusCode::BAD_REQUEST, "versione non valida").into_response();
    };
    let name = agg::formatta(&version);
    let (image, _, published) = match published_for_this_panel().await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let cap = crate::update_cap::read_max(&s.config_dir).await;
    let running = agg::Versione::leggi(agg::version());
    if let Err(refusal) = uc::check_pin(&version, &published, running.as_ref(), cap.as_ref()) {
        let cap_name = cap.as_ref().map(agg::formatta);
        return (
            StatusCode::CONFLICT,
            refusal.text(&name, agg::version(), cap_name.as_deref()),
        )
            .into_response();
    }
    let Some(target) = uc::pin_target(&image, &version) else {
        return (StatusCode::CONFLICT, "Immagine sconosciuta.").into_response();
    };
    if let Err(e) = uc::preflight().await {
        return (StatusCode::CONFLICT, e).into_response();
    }
    let preparazione = match agg::prenota(&s.config_dir).await {
        Ok(p) => p,
        Err(e) => return (StatusCode::CONFLICT, e).into_response(),
    };
    let image_ref = uc::image_ref(&target);
    s.audit.log(
        "update.pin",
        Some(user.username.clone()),
        serde_json::json!({ "from": image, "to": image_ref, "running": agg::version() }),
    );
    crate::aggiornamento_finestra::scarta_versione(&s.config_dir, None).await;
    let mut answer = agg::stato_con_esito(&s.config_dir).await;
    let running_name = agg::version().to_string();
    let dir = s.config_dir.as_ref().clone();
    let esito = agg::prepara_e_avvia_staccato(
        preparazione,
        dir.clone(),
        running_name.clone(),
        Some(name.clone()),
        async move {
            crate::istantanea_dati::prendi(&running_name)
                .await
                .map(|_| ())
        },
        {
            let dir = dir.clone();
            async move { uc::start_switch(&dir, &image_ref).await }
        },
    );
    match esito.await {
        Ok(Ok(())) => {
            // A channel that waited is gone: the panel is fixed now.
            uc::clear(&s.config_dir).await;
            answer.canale_scelto = None;
            answer.disponibile = Some(name);
            answer.in_corso = true;
            (StatusCode::ACCEPTED, Json(answer)).into_response()
        }
        Ok(Err(e)) => (StatusCode::CONFLICT, e).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "versione fissata: richiesta interrotta",
        )
            .into_response(),
    }
}

/// `POST /api/quadlet/aggiorna` — riscrive i quadlet del pannello dai template
/// di questa immagine (02-10-2026, il quadlet che viaggia). Risponde **prima**
/// di lanciare: il servizio transitorio riavvia questo processo.
async fn quadlet_aggiorna(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    let st = crate::quadlet::stato(&s.config_dir).await;
    if !st.da_aggiornare {
        return (
            StatusCode::CONFLICT,
            "La configurazione del servizio è già aggiornata.",
        )
            .into_response();
    }
    if !st.si_puo_aggiornare {
        return (StatusCode::CONFLICT, st.motivo.clone().unwrap_or_default()).into_response();
    }
    s.audit.log(
        "quadlet.aggiorna",
        Some(user.username),
        serde_json::json!({ "da": st.installata, "a": st.attesa }),
    );
    let dir = s.config_dir.as_ref().clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        match crate::quadlet::aggiorna(&dir).await {
            Ok(()) => tracing::info!("quadlet: aggiornamento avviato"),
            Err(e) => tracing::warn!("quadlet: aggiornamento non avviato: {e}"),
        }
    });
    (StatusCode::ACCEPTED, Json(st)).into_response()
}

/// `GET /api/simboli-lib` — gli id dei simboli di libreria che questa immagine
/// porta, dal manifesto della SPA (`<www>/symbols/lib/manifest.json`). 404 se
/// non c'è una SPA: allora il deploy non può dire niente, e lo dice così.
async fn simboli_lib_noti(State(s): State<AppState>) -> Response {
    let Some(dir) = s.www_dir.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(testo) = tokio::fs::read_to_string(dir.join("symbols/lib/manifest.json")).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match serde_json::from_str::<hmi_core::simboli_lib::ManifestLib>(&testo) {
        Ok(m) => Json(m.symbols.into_iter().map(|x| x.id).collect::<Vec<_>>()).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `POST /api/openplc/installa` — installa OpenPLC su un pannello che ha già
/// SWS (30-10-2026). Torna subito: il download dura minuti, e l'esito si legge
/// in `/api/system` (`openplc`).
async fn openplc_installa(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    s.audit.log(
        "openplc.installa",
        Some(user.username),
        serde_json::json!({}),
    );
    match crate::openplc::installa(&s.config_dir).await {
        Ok(()) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({ "avviata": true })),
        )
            .into_response(),
        Err(e) => (StatusCode::CONFLICT, e).into_response(),
    }
}

#[derive(serde::Deserialize)]
struct SceltaConferma {
    scelta: String,
}

/// `POST /api/aggiornamento/conferma` — la risposta alla domanda dopo un
/// aggiornamento (03-10-2026): `pulisci`, `dopo_riavvio`, `piu_tardi`, `ritorna`.
async fn conferma_aggiornamento(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(r): Json<SceltaConferma>,
) -> Response {
    if !matches!(
        r.scelta.as_str(),
        "pulisci" | "dopo_riavvio" | "piu_tardi" | "ritorna"
    ) {
        return (
            StatusCode::BAD_REQUEST,
            format!("scelta sconosciuta: {}", r.scelta),
        )
            .into_response();
    }
    let st = crate::conferma_aggiornamento::stato(&s.config_dir).await;
    let Some(d) = st.domanda else {
        return (StatusCode::CONFLICT, "Nessun aggiornamento da confermare.").into_response();
    };
    s.audit.log(
        "update.conferma",
        Some(user.username),
        serde_json::json!({ "scelta": r.scelta, "da": d.da, "a": d.a, "istantanea": d.istantanea }),
    );
    match r.scelta.as_str() {
        // Il ritorno ferma questo processo: si risponde prima.
        "ritorna" => {
            let dir = s.config_dir.as_ref().clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                if let Err(e) = crate::conferma_aggiornamento::scegli(&dir, "ritorna").await {
                    tracing::warn!("ritorno alla versione precedente non avviato: {e}");
                }
            });
            (
                StatusCode::ACCEPTED,
                Json(serde_json::json!({ "scelta": "ritorna" })),
            )
                .into_response()
        }
        // La pulizia può durare: parte, e l'esito arriva in /api/system.
        "pulisci" => {
            let dir = s.config_dir.as_ref().clone();
            tokio::spawn(async move {
                if let Err(e) = crate::conferma_aggiornamento::scegli(&dir, "pulisci").await {
                    tracing::warn!("pulizia delle immagini non riuscita: {e}");
                }
            });
            (
                StatusCode::ACCEPTED,
                Json(serde_json::json!({ "scelta": "pulisci" })),
            )
                .into_response()
        }
        altra => match crate::conferma_aggiornamento::scegli(&s.config_dir, altra).await {
            Ok(()) => Json(serde_json::json!({ "scelta": altra })).into_response(),
            Err(e) => (StatusCode::CONFLICT, e).into_response(),
        },
    }
}

/// `POST /api/aggiornamento/istantanea` — l'istantanea dei dati prima di un
/// aggiornamento da archivio: la chiede l'IDE prima del deploy (03-10-2026).
async fn istantanea_dati_prendi(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    let _scrittura = s.project_write_lock.lock().await;
    match crate::istantanea_dati::prendi(crate::aggiornamento::version()).await {
        Ok(Some(info)) => {
            s.audit.log(
                "update.istantanea",
                Some(user.username),
                serde_json::json!({ "byte": info.byte }),
            );
            Json(info).into_response()
        }
        Ok(None) => (
            StatusCode::CONFLICT,
            "Non è un dispositivo: niente istantanea.",
        )
            .into_response(),
        Err(e) => (StatusCode::CONFLICT, e).into_response(),
    }
}

/// `GET /api/firewall` — firewalld on this device: zones, entries, the ports
/// SWS listens on, the change that waits. Only on a device: the IDE machine
/// is not the one to manage from here.
async fn firewall_get(State(s): State<AppState>) -> Response {
    if !s.is_device() {
        return Json(serde_json::json!({ "available": false })).into_response();
    }
    crate::firewall::http::get(&s).await
}

/// `POST /api/firewall/apply` — applied at once, undone after 60 s unless
/// `POST /api/firewall/confirm` arrives.
async fn firewall_apply(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(change): Json<crate::firewall::Change>,
) -> Response {
    if !s.is_device() {
        return (StatusCode::NOT_FOUND, "not a device").into_response();
    }
    crate::firewall::http::apply(&s, change, Some(user.username)).await
}

async fn firewall_confirm(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    crate::firewall::http::confirm(&s, Some(user.username)).await
}

async fn firewall_rollback(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    crate::firewall::http::rollback(&s, Some(user.username)).await
}

/// `GET /api/update/schedule` — la finestra dell'aggiornamento e l'orologio del pannello.
/// `GET /api/security/frame-origins` — le origini ammesse in `frame-ancestors`.
async fn sicurezza_leggi() -> Response {
    Json(crate::sicurezza_http::Impostazioni {
        origini_iframe: crate::sicurezza_http::origini(),
    })
    .into_response()
}

/// `PUT /api/security/frame-origins` — le salva in `<config>/sicurezza.yaml` e le
/// applica subito. Un'origine scritta male è un 400 col suo nome, non un silenzio.
async fn sicurezza_scrivi(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(r): Json<crate::sicurezza_http::Impostazioni>,
) -> Response {
    use crate::sicurezza_http as sh;
    let origini: Vec<String> = r
        .origini_iframe
        .iter()
        .map(|o| o.trim().trim_end_matches('/').to_string())
        .filter(|o| !o.is_empty())
        .collect();
    if let Some(cattiva) = origini.iter().find(|o| !sh::origine_valida(o)) {
        return (
            StatusCode::BAD_REQUEST,
            format!("origine non valida: {cattiva} (es. https://casa.example:8123)"),
        )
            .into_response();
    }
    let imp = sh::Impostazioni {
        origini_iframe: origini,
    };
    let testo = serde_yaml::to_string(&imp).unwrap_or_default();
    if let Err(e) = tokio::fs::write(s.config_dir.join(sh::FILE), testo).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("non salvate: {e}"),
        )
            .into_response();
    }
    sh::imposta(&imp.origini_iframe);
    s.audit.log(
        "security.frame_origins",
        Some(user.username),
        serde_json::to_value(&imp).unwrap_or_default(),
    );
    Json(imp).into_response()
}

async fn finestra_leggi(State(s): State<AppState>) -> Response {
    Json(crate::aggiornamento_finestra::vista(&s.config_dir).await).into_response()
}

/// `PUT /api/update/schedule` — programma, annulla, accende o spegne il pilota.
async fn finestra_scrivi(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(r): Json<crate::aggiornamento_finestra::Richiesta>,
) -> Response {
    use crate::aggiornamento_finestra as f;
    let attuale = f::carica(&s.config_dir).await;
    // Solo se si programma una versione nuova serve sapere cosa offre il canale.
    let serve_stato = matches!(r.approvazione, Some(f::ApprovazioneRichiesta::Nuova { .. }));
    let disponibile = if serve_stato {
        crate::aggiornamento::stato().await.disponibile
    } else {
        None
    };
    match f::applica(&attuale, r, disponibile.as_deref(), &chrono::Local::now()) {
        Ok(p) => {
            if let Err(e) = f::salva(&s.config_dir, &p).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("non salvata: {e}"),
                )
                    .into_response();
            }
            f::sveglia();
            s.audit.log(
                "update.schedule",
                Some(user.username),
                serde_json::to_value(&p).unwrap_or_default(),
            );
            Json(f::vista(&s.config_dir).await).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

/// `POST /api/boot-image/reset` — l'immagine di accensione del pannello torna
/// quella di fabbrica (`ResetBackgroundImage`). Risponde con lo stato nuovo.
async fn boot_image_reset(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    s.audit.log(
        "boot_image.reset",
        Some(user.username),
        serde_json::json!({}),
    );
    match crate::boot_image::ripristina_fabbrica(&s.config_dir).await {
        Ok(stato) => Json(stato).into_response(),
        Err(e) => (StatusCode::CONFLICT, e).into_response(),
    }
}

async fn datastore_pulisci_storico(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(body): Json<PuliziaBody>,
) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    if body.anteprima {
        return match reg.pulisci_storico_backend(&id, true).await {
            Ok(e) => Json(serde_json::json!({ "anteprima": true, "esito": e })).into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        };
    }
    // La copia prima di toccare: accanto al database, con la data nel nome.
    // Resta finché qualcuno non la cancella — è un file grande quanto
    // l'originale, e il messaggio lo dice.
    let Some(percorso) = reg.backend_db_path(&id) else {
        return (
            StatusCode::BAD_REQUEST,
            "la pulizia dello storico vale solo per SQLite",
        )
            .into_response();
    };
    let quando = crate::backups::timestamp_name();
    let copia = percorso.with_file_name(format!("historian-prima-della-pulizia-{quando}.db"));
    if let Err(e) = reg.download_backend(&id, &copia).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("copia di sicurezza non riuscita, niente toccato: {e}"),
        )
            .into_response();
    }
    s.audit.log(
        "datastore.pulisci_storico",
        Some(user.username),
        serde_json::json!({ "datastore": id.clone(), "copia": copia.display().to_string() }),
    );
    let esito = match reg.pulisci_storico_backend(&id, false).await {
        Ok(e) => e,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match reg.vacuum_backend(&id).await {
        Ok((prima, dopo)) => Json(serde_json::json!({
            "anteprima": false,
            "esito": esito,
            "copia": copia.display().to_string(),
            "bytes_before": prima,
            "bytes_after": dopo,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("pulito, ma la compattazione è fallita: {e}"),
        )
            .into_response(),
    }
}

#[derive(serde::Deserialize)]
struct ExportQuery {
    tags: Option<String>, // comma-separated tag ids
    from_ms: Option<u64>,
    to_ms: Option<u64>,
}

#[derive(serde::Serialize)]
struct ExportTagResult {
    tag_id: String,
    samples: Vec<Sample>,
}

async fn datastore_export(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<ExportQuery>,
) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    let tags: Vec<String> = q
        .tags
        .unwrap_or_default()
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    match reg.export_backend(&id, &tags, q.from_ms, q.to_ms).await {
        Ok(pairs) => {
            let out: Vec<ExportTagResult> = pairs
                .into_iter()
                .map(|(tag_id, samples)| ExportTagResult { tag_id, samples })
                .collect();
            Json(out).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// GET /api/datastores/:id/download — raw SQLite database file, for
/// archiving. Uses `VACUUM INTO` (via `download_backend`) to produce a
/// consistent point-in-time copy in a temp file instead of reading the live
/// file directly — the live file is in WAL mode with continuous writes, so a
/// plain byte-copy could capture a torn/inconsistent snapshot.
async fn datastore_download(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_path = std::env::temp_dir().join(format!("sws-datastore-{id}-{now_ms}.db"));

    if let Err(e) = reg.download_backend(&id, &tmp_path).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }

    let bytes = tokio::fs::read(&tmp_path).await;
    let _ = tokio::fs::remove_file(&tmp_path).await; // best-effort cleanup
    match bytes {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{id}.db\""),
            )
            .body(axum::body::Body::from(bytes))
            .unwrap(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Serialize)]
struct DatastoreUploadResult {
    bytes_written: usize,
    backup_path: String,
    requires_restart: bool,
}

/// POST /api/datastores/:id/upload — replace the database file with the
/// uploaded bytes (raw `application/octet-stream` body, same convention as
/// `import_project_zip`). Keeps a timestamped backup of the previous file.
/// Does **not** hot-swap the live connection — an already-open `SqliteStore`
/// keeps writing to the old (renamed-away) file until the process restarts,
/// so the response always reports `requires_restart: true` and the caller
/// must surface that to the user.
async fn datastore_upload(
    State(s): State<AppState>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let Some(reg) = s.registry.read().await.as_ref().map(Arc::clone) else {
        return (StatusCode::NOT_FOUND, "no datastores configured").into_response();
    };
    match reg.replace_backend_file(&id, body.to_vec()).await {
        Ok(backup_path) => Json(DatastoreUploadResult {
            bytes_written: body.len(),
            backup_path: backup_path.display().to_string(),
            requires_restart: true,
        })
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ── Alarm endpoints ──────────────────────────────────────────────────────────

async fn get_alarms(State(s): State<AppState>) -> Json<Vec<AlarmState>> {
    Json(s.alarms.snapshot().await)
}

#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct AckRequest {
    #[serde(default)]
    by: Option<String>,
    /// F7.5 — motivo/commento della conferma. Non entra nell'AlarmEvent (che
    /// vive nello storico allarmi e avrebbe richiesto una migrazione dello
    /// schema): finisce nel journal di audit, che è già il registro
    /// hash-chained di chi-ha-fatto-cosa ed è interrogabile da /api/audit.
    #[serde(default)]
    reason: Option<String>,
}

async fn ack_alarm(
    State(s): State<AppState>,
    Path(id): Path<String>,
    user: Option<Extension<AuthUser>>,
    body: Option<Json<AckRequest>>,
) -> StatusCode {
    let (sent, reason) = match body {
        Some(Json(b)) => (b.by.unwrap_or_default(), b.reason),
        None => (String::new(), None),
    };
    // Who acknowledges is the signed-in user, as for the shelve: the name in
    // the body counts only on a panel without users (20-12-2026, before an
    // Operator could write another name in `acked_by` and in the audit).
    let by = alarm_actor(user, &sent);
    // Registrato prima dell'esito: un ack su un id inesistente è comunque un
    // tentativo che vale la pena vedere nel journal.
    s.audit.log(
        "alarm.ack",
        by.clone(),
        serde_json::json!({
            "alarm": id.clone(), "reason": reason,
        }),
    );
    if s.alarms.ack(&id, by).await {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

// ── Audit log (OPEN_QUESTIONS Q8) ────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct AuditQuery {
    #[serde(default = "default_audit_limit")]
    limit: usize,
}
fn default_audit_limit() -> usize {
    200
}

/// `GET /api/audit?limit=N` (Admin) — most recent N entries of the append-only
/// audit trail, oldest first within the window.
async fn get_audit_tail(
    State(s): State<AppState>,
    Query(q): Query<AuditQuery>,
) -> Json<Vec<hmi_audit::AuditEntry>> {
    Json(s.audit.tail(q.limit).await)
}

/// `GET /api/audit/verify` (Admin) — re-reads the on-disk log and checks the
/// hash chain (+ HMAC signature, when HMI_AUDIT_KEY is set) end to end.
async fn get_audit_verify(State(s): State<AppState>) -> Json<hmi_audit::VerifyReport> {
    Json(s.audit.verify_self().await)
}

#[derive(serde::Deserialize, Default)]
struct AlarmHistoryQuery {
    alarm_id: Option<String>,
    from_ms: Option<u64>,
    to_ms: Option<u64>,
    #[serde(default = "default_limit")]
    limit: usize,
}
fn default_limit() -> usize {
    200
}

async fn get_alarm_history(
    State(s): State<AppState>,
    Query(q): Query<AlarmHistoryQuery>,
) -> Json<Vec<AlarmEvent>> {
    // Try SQLite first; fall back to in-memory journal.
    let events = if let Some(store) = s.historian.sqlite_store().await {
        store
            .query_alarm_events(q.alarm_id.as_deref(), q.from_ms, q.to_ms, q.limit)
            .await
    } else {
        // Stessi filtri della query SQLite: prima il ripiego li ignorava, e
        // un widget legato a un allarme mostrava gli scatti di tutti.
        s.alarms
            .journal_filtrato(q.alarm_id.as_deref(), q.from_ms, q.to_ms, q.limit)
            .await
    };
    Json(events)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct ShelveRequest {
    reason: String,
    /// Duration in milliseconds; 0 = indefinite.
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    shelved_by: String,
}

/// Who acts on an alarm (ack, shelve, unshelve): the signed-in user, else the
/// name the client sends (`by`, `shelved_by`: only a panel without users has
/// no session name), else nobody.
fn alarm_actor(user: Option<Extension<AuthUser>>, sent: &str) -> Option<String> {
    user.map(|Extension(u)| u.username)
        .or_else(|| (!sent.trim().is_empty()).then(|| sent.trim().to_string()))
}

/// Shelves an alarm (ISA-18.2 since 18-12-2026): it returns to normal with no
/// acknowledgement and no notification, and the engine still evaluates it.
/// The audit log keeps who, why and for how long. Supervisor and above
/// (decision 17 of 18-12-2026): the route sits under `require_supervisor`.
async fn shelve_alarm(
    State(s): State<AppState>,
    Path(id): Path<String>,
    user: Option<Extension<AuthUser>>,
    Json(body): Json<ShelveRequest>,
) -> StatusCode {
    let actor = alarm_actor(user, &body.shelved_by);
    let shelved_by = actor.clone().unwrap_or(body.shelved_by);
    let detail = serde_json::json!({
        "alarm": id.clone(), "reason": body.reason.clone(), "duration_ms": body.duration_ms,
    });
    if s.alarms
        .shelve(&id, body.reason, body.duration_ms, shelved_by)
        .await
    {
        // Only a shelve that happened goes in the audit log: an unknown
        // alarm (404) changes nothing (review of D4, 18-12-2026).
        s.audit.log("alarm.shelve", actor, detail);
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// Ends the shelve of an alarm. The alarm is evaluated again from zero: an
/// alarm whose condition is still true fires again as a new activation.
async fn unshelve_alarm(
    State(s): State<AppState>,
    Path(id): Path<String>,
    user: Option<Extension<AuthUser>>,
) -> StatusCode {
    let was_shelved = s.alarms.unshelve(&id).await;
    if was_shelved {
        s.audit.log(
            "alarm.unshelve",
            alarm_actor(user, ""),
            serde_json::json!({ "alarm": id }),
        );
    }
    StatusCode::NO_CONTENT
}

async fn list_shelved_alarms(State(s): State<AppState>) -> Json<Vec<hmi_core::ShelvedAlarm>> {
    Json(s.alarms.shelved_snapshot().await)
}

async fn ws_alarms_handler(
    ws: WebSocketUpgrade,
    State(s): State<AppState>,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    da: Provenienza,
) -> impl IntoResponse {
    let guardia = GuardiaDaFuori::per_il_socket(&s, &uri, &headers, da).await;
    ws.on_upgrade(move |socket| handle_alarms_ws(socket, s.alarms, guardia))
}

async fn handle_alarms_ws(mut socket: WebSocket, alarms: Arc<AlarmDb>, guardia: GuardiaDaFuori) {
    // Send the current snapshot first so a fresh client sees the full state,
    // then forward live broadcasts.
    for state in alarms.snapshot().await {
        if let Ok(text) = serde_json::to_string(&state) {
            if socket.send(Message::Text(text)).await.is_err() {
                return;
            }
        }
    }
    let mut rx = alarms.subscribe();
    let mut controllo = tokio::time::interval(INTERVALLO_GUARDIA_DA_FUORI);
    controllo.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = controllo.tick(), if guardia.attiva() => {
                if !guardia.ancora_ammesso().await {
                    let _ = socket.send(guardia.chiusura()).await;
                    let _ = socket.close().await;
                    break;
                }
            }
            res = rx.recv() => match res {
                Ok(state) => {
                    if let Ok(text) = serde_json::to_string(&state) {
                        if socket.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    warn!("ws/alarms subscriber lagged by {n}");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            },
        }
    }
}

/// How often an open socket from outside checks that its user may still be
/// there (phase L1 of the remote link, review of 18-12-2026).
const INTERVALLO_GUARDIA_DA_FUORI: std::time::Duration = std::time::Duration::from_secs(2);

/// The close code of a socket from outside whose access ended: the flag
/// «Remote access» was turned off, or the session ended.
const CHIUSURA_ACCESSO_DA_FUORI_FINITO: u16 = 4403;

/// The guard of a live socket (tags, alarms) opened from outside the panel's
/// networks. The handshake passed `optional_auth`, so at that moment the user
/// had «Remote access». Without this guard the socket kept sending the plant's
/// values after the flag was turned off or the session ended, until the
/// client closed it: from outside nobody is anonymous, not even later
/// (review of phase L1, 18-12-2026).
struct GuardiaDaFuori {
    /// `None` inside the panel's networks, or where the rule does not apply.
    controllo: Option<(AppState, Option<String>)>,
}

/// Where a live socket comes from, as its handshake saw it: one extractor for
/// the address and the marks the auth layers left on the request.
struct Provenienza {
    /// The address of the connection: the one `main` puts, or the one of
    /// `axum::serve` with the connection info (the tests).
    indirizzo: Option<std::net::SocketAddr>,
    /// The cloud's remote screen, believed by the first layer (phase L2).
    schermo: bool,
    /// The handshake passed as the cloud user the gateway signed.
    dal_cloud: bool,
}

#[axum::async_trait]
impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Provenienza {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        let e = &parts.extensions;
        Ok(Self {
            indirizzo: e.get::<std::net::SocketAddr>().copied().or_else(|| {
                e.get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                    .map(|c| c.0)
            }),
            schermo: e.get::<crate::schermo::SchermoRemoto>().is_some(),
            dal_cloud: e.get::<UtenteDalCloud>().is_some(),
        })
    }
}

impl GuardiaDaFuori {
    /// The guard for a socket being opened: active only for a request from
    /// outside on a device with users (`FonteAutenticazione::Progetto`). The
    /// remote screen is outside (phase L2); its cloud user has no panel
    /// session to re-read, and the gateway checks the cloud session at every
    /// request instead: no guard for it.
    async fn per_il_socket(
        s: &AppState,
        uri: &axum::http::Uri,
        headers: &axum::http::HeaderMap,
        da: Provenienza,
    ) -> Self {
        let da_fuori = fonte_auth_corrente(s).await == FonteAutenticazione::Progetto
            && (da.schermo || crate::netif::da_fuori(da.indirizzo))
            && !da.dal_cloud;
        Self {
            controllo: da_fuori.then(|| (s.clone(), token_del_socket(uri, headers))),
        }
    }

    fn attiva(&self) -> bool {
        self.controllo.is_some()
    }

    /// May the socket go on? Always yes inside; from outside only while the
    /// session lives and its user has «Remote access» (read now).
    async fn ancora_ammesso(&self) -> bool {
        match &self.controllo {
            None => true,
            Some((s, token)) => scrive_da_fuori(s, token.as_ref()).await,
        }
    }

    fn chiusura(&self) -> Message {
        Message::Close(Some(axum::extract::ws::CloseFrame {
            code: CHIUSURA_ACCESSO_DA_FUORI_FINITO,
            reason: ACCESSO_REMOTO_NEGATO.into(),
        }))
    }
}

/// The token of a WebSocket: `?token=…` (a browser cannot set headers on a
/// WebSocket), or `Authorization: Bearer …` for a client that is not a browser.
///
/// The viewer's sentinel `?token=no-auth` is «nobody», not a session: then the
/// header counts. It is where the gateway puts the panel session of a panel
/// user who entered from the link (phase L3 of the remote link); without this
/// the socket of that screen re-read «no-auth», closed at the first check and
/// refused every write.
fn token_del_socket(uri: &axum::http::Uri, headers: &axum::http::HeaderMap) -> Option<String> {
    url_form_decode(uri.query().unwrap_or(""))
        .into_iter()
        .find(|(k, v)| k == "token" && !v.is_empty() && v != "no-auth")
        .map(|(_, v)| v)
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .map(str::to_string)
        })
}

// ── Project endpoints ─────────────────────────────────────────────────────────

/// Marker the API substitutes for stored MQTT passwords on GET responses.
/// The PUT handler treats this exact string as "keep the previous value"
/// so a round-trip GET → edit → PUT through the editor doesn't accidentally
/// wipe a secret the operator can't see.
pub(crate) const MASKED_PASSWORD: &str = "********";

/// La versione corrente di `project.yaml`: l'hash SHA-256 dei suoi byte, in
/// forma corta.
///
/// # Perché un hash e non un contatore (Q30)
///
/// Un contatore vorrebbe un posto dove vivere. In memoria si azzera a ogni
/// riavvio, e una scheda rimasta aperta si ritroverebbe un token che *combacia*
/// per caso — cioè la protezione salta proprio quando il runtime è ripartito
/// sotto i piedi di qualcuno. Dentro `project.yaml` sarebbe un campo nuovo che
/// viaggia col progetto nei deploy e negli export, per un dato che non riguarda
/// il progetto ma la sessione di chi lo modifica.
///
/// L'hash dei byte non ha nessuno dei due problemi: è esatto, sopravvive ai
/// riavvii, non aggiunge niente al file e si calcola da un testo che
/// `patch_project` **ha già in mano**.
///
/// Dell'hash del solo `project.yaml`, e non di `calcola_impronta`, che include
/// anche tutti i sinottici: con quella granularità chi salva un tag prenderebbe
/// un 409 perché un altro ha spostato un rettangolo su un'altra pagina, e un
/// conflitto che scatta quando non c'è conflitto insegna a ignorarlo.
pub(crate) fn versione_di(testo: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(testo.as_bytes());
    d.iter().take(8).fold(String::new(), |mut acc, b| {
        acc.push_str(&format!("{b:02x}"));
        acc
    })
}

/// Mette l'`ETag` su una risposta che consegna un file di progetto, calcolato
/// dal **testo con cui la risposta è stata costruita**.
///
/// Dal testo e non da una seconda lettura del file: fra le due qualcuno può
/// scrivere, e il client si porterebbe via una versione più nuova dei dati che
/// ha in mano — cioè un salvataggio che passa quando doveva essere rifiutato.
pub(crate) fn con_versione(mut r: Response, testo: &str) -> Response {
    if let Ok(hv) = axum::http::HeaderValue::from_str(&format!("\"{}\"", versione_di(testo))) {
        r.headers_mut().insert(axum::http::header::ETAG, hv);
    }
    r
}

/// Il 409 da restituire se `attesa` non combacia con quello che c'è sul disco;
/// `None` quando si può scrivere.
///
/// `attesa: None` — nessun `If-Match` — significa nessun controllo, cioè il
/// comportamento di prima: uno script o un `curl` non si rompono, e la
/// protezione vale per chi la chiede.
///
/// `cosa` finisce nel messaggio: «questa pagina», «questo faceplate». Un 409
/// che non dice *cosa* è cambiato manda a cercare.
pub(crate) fn conflitto_di_versione(
    attesa: Option<&str>,
    su_disco: Option<&str>,
    cosa: &str,
) -> Option<Response> {
    let attesa = attesa?;
    let corrente = su_disco.map(versione_di);
    if corrente.as_deref() == Some(attesa) {
        return None;
    }
    let mut r = (
        StatusCode::CONFLICT,
        format!(
            "{cosa} è stato modificato da qualcun altro mentre lavoravi, e il salvataggio è \
             stato rifiutato per non cancellare le sue modifiche.\n\nRicarica il progetto per \
             vedere cosa è cambiato, poi rifai la tua modifica."
        ),
    )
        .into_response();
    // Lo stesso header del conflitto su `project.yaml`: il client ha un solo
    // modo di riconoscere «sei partito da dati vecchi», qualunque file sia.
    r.headers_mut().insert(
        "x-sws-conflitto",
        axum::http::HeaderValue::from_static("versione"),
    );
    Some(r)
}

/// L'header `If-Match` della richiesta, se c'è. Assente = nessun controllo di
/// versione, che è il comportamento di prima: uno script o un `curl` non si
/// rompono, e la protezione vale per chi la chiede.
pub(crate) fn versione_attesa(h: &axum::http::HeaderMap) -> Option<String> {
    h.get(axum::http::header::IF_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim_matches('"').to_string())
}

async fn get_project(State(s): State<AppState>) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(code) => return code.into_response(),
    };
    // Q30: la versione va letta **dallo stesso testo** da cui si costruisce la
    // risposta, non da una seconda lettura del file: fra le due qualcuno può
    // scrivere, e il client si porterebbe via una versione più nuova dei dati
    // che ha in mano — cioè un salvataggio che passa quando doveva essere
    // rifiutato. È il difetto che un `GET /api/project/versione` separato
    // avrebbe avuto per costruzione.
    let testo = tokio::fs::read_to_string(dir.join("project.yaml"))
        .await
        .ok();
    let versione = testo.as_deref().map(versione_di);
    // `Project::load` è read_to_string + `serde_yaml::from_str`: qui si fa la
    // seconda metà sul testo che abbiamo già, così i dati e la versione vengono
    // dalla **stessa** lettura. Se il file non si è letto si ricade su `load`,
    // che produce il messaggio d'errore buono.
    let caricato = match testo.as_deref() {
        Some(t) => serde_yaml::from_str::<Project>(t)
            .map_err(|e| anyhow::anyhow!("parsing project.yaml: {e}")),
        None => Project::load(&dir),
    };
    match caricato {
        Ok(mut project) => {
            // I segreti vivono in `secrets.yaml`: senza rimetterli dentro,
            // `maschera` non trova niente da mascherare e i campi escono
            // **assenti** invece che col segnaposto. Sembra innocuo e non lo
            // è: l'IDE non può rimandare indietro un campo che non ha
            // ricevuto, quindi il ripristino del segnaposto (2f) non ha niente
            // da riconoscere e al primo salvataggio della sezione la
            // credenziale sparisce. Misurato il 23-09-2026 rinominando un
            // datastore ODBC: l'etichetta cambiava e la stringa di
            // connessione se ne andava.
            if let Ok(Some(seg)) = hmi_core::segreti::leggi_segreti(&dir) {
                hmi_core::segreti::applica(&mut project, &seg);
            }
            mask_project_secrets(&mut project);
            let mut r = Json(project).into_response();
            if let Some(v) = versione {
                if let Ok(hv) = axum::http::HeaderValue::from_str(&format!("\"{v}\"")) {
                    r.headers_mut().insert(axum::http::header::ETAG, hv);
                }
            }
            r
        }
        Err(e) => {
            tracing::error!("project load failed: {e:#}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project parse error: {e:#}"),
            )
                .into_response()
        }
    }
}

/// Sostituisce ogni campo sensibile del progetto con [`MASKED_PASSWORD`]
/// prima che venga serializzato verso chi l'ha chiesto.
///
/// Passo 2, 2f: fino al 22-09-2026 questa funzione aveva un elenco di campi
/// suo, e ne copriva **tre su sette** — token HomeAssistant, password del
/// client OPC-UA, password Postgres e stringa di connessione ODBC uscivano in
/// chiaro verso il browser (`GET /api/project`) e verso il fornitore LLM
/// esterno (`leggi_progetto`). Ora delega a `hmi_core::segreti`, che la
/// tabella dei campi segreti ce l'ha già: un elenco solo, e il prossimo campo
/// segreto è mascherato dal giorno in cui entra nella tabella.
pub(crate) fn mask_project_secrets(project: &mut Project) {
    hmi_core::segreti::maschera(project, MASKED_PASSWORD);
    // The control panel PIN is six hex digits: its hash out of the browser
    // would be worn down offline in hours. The IDE only needs to know a PIN
    // is set; `PUT /api/project/control-panel` never takes the hash back.
    if let Some(hash) = project
        .control_panel
        .as_mut()
        .and_then(|c| c.pin_hash.as_mut())
    {
        *hash = MASKED_PASSWORD.to_string();
    }
}

/// Read project.yaml (or build a minimal default), apply `f`, write back.
/// Applica `f` al progetto su disco e riscrive `project.yaml`.
///
/// Tre garanzie, tutte nate da perdite di dati reali:
///
/// 1. **Non si scrive mai un progetto che non si è riusciti a leggere.** Prima
///    un `project.yaml` illeggibile veniva sostituito da un progetto *vuoto*
///    chiamato "default": il file sopravviveva all'apertura con un avviso nel
///    log, e il primo salvataggio in qualunque tab lo azzerava. Un file assente
///    resta invece il caso legittimo di un progetto nuovo, e viene creato.
/// 2. **Le sorgenti che la struttura tipizzata non sa leggere si conservano.**
///    `deserialize_sources_tolerant` le scarta di proposito (forward-compat), ma
///    scartarle in lettura e riscrivere senza di loro significa cancellarle.
/// 3. **Le chiavi di primo livello sconosciute si conservano.** Così un
///    `project.yaml` scritto da una versione più nuova si apre su una più vecchia
///    *e sopravvive a un salvataggio*, che è la forward-compat che il punto 2
///    prometteva solo a metà.
///
/// Restituisce una `Response` e non uno `StatusCode` perché il rifiuto del punto
/// 1 deve poter spiegare cosa è successo: un 500 muto porterebbe l'utente a
/// riprovare, ed è l'unico caso in cui riprovare non serve a niente.
pub(crate) async fn patch_project<F>(
    lock: &tokio::sync::Mutex<()>,
    project_dir: &std::path::Path,
    f: F,
) -> Response
where
    F: FnOnce(&mut Project),
{
    patch_project_se(lock, project_dir, None, f).await
}

/// Come [`patch_project`], ma rifiuta se `project.yaml` è cambiato rispetto
/// alla versione `attesa` (Q30, la seconda metà).
///
/// # Cosa aggiunge al lock
///
/// Il lock impedisce a due scritture di **interlacciarsi**; non impedisce a
/// una scritta su dati vecchi di cancellare quella di prima. I `PUT` di sezione
/// sostituiscono l'elenco intero, quindi due schede che hanno caricato entrambe
/// le variabili e salvano una dopo l'altra si serializzano ordinatamente e la
/// seconda cancella comunque il lavoro della prima. Nessun lock può vederlo:
/// serve sapere **su cosa** si stava lavorando.
///
/// `attesa` è `None` per chi non porta un `If-Match`, e in quel caso si
/// comporta esattamente come prima: uno script o un `curl` non si rompono, e la
/// protezione vale per chi la chiede.
///
/// Il confronto sta **dentro** il lock, e non è un dettaglio: fuori, fra il
/// controllo e la scrittura passerebbe l'altra scrittura, e il 409 arriverebbe
/// a volte sì e a volte no.
pub(crate) async fn patch_project_se<F>(
    lock: &tokio::sync::Mutex<()>,
    project_dir: &std::path::Path,
    attesa: Option<String>,
    f: F,
) -> Response
where
    F: FnOnce(&mut Project),
{
    // Q30: il lock copre **tutto** il leggi-modifica-scrivi, non la sola
    // scrittura. Prenderlo più in basso non servirebbe a niente: la corsa sta
    // fra la lettura di uno e la scrittura dell'altro, non fra le due
    // scritture. Passato come parametro e non preso da un `static` perché è
    // `AppState::project_write_lock`, dove è documentato insieme agli altri due
    // e dove si vede — vedi lì per l'ordine dei lock e la non-rientranza.
    let _scrittura = lock.lock().await;
    let path = project_dir.join("project.yaml");
    // Il testo grezzo serve due volte: per distinguere "assente" da "illeggibile",
    // e per recuperare ciò che la struttura tipizzata non rappresenta.
    let raw_text = tokio::fs::read_to_string(&path).await.ok();

    // Q30: la versione si calcola dal testo appena letto **sotto il lock**.
    if let Some(attesa) = attesa {
        let corrente = raw_text.as_deref().map(versione_di);
        if corrente.as_deref() != Some(attesa.as_str()) {
            // L'header distingue **questo** 409 dagli altri che questa API
            // produce già — «project.yaml non è caricabile», «un deploy è in
            // corso» — senza che il client debba riconoscerli dal testo, che è
            // tradotto e riscrivibile. Un client che non lo guarda mostra il
            // messaggio e basta, che è il comportamento giusto per default.
            let mut r = (
                StatusCode::CONFLICT,
                "Questa sezione è stata modificata da qualcun altro mentre lavoravi, e il \
                 salvataggio è stato rifiutato per non cancellare le sue modifiche.\n\n\
                 Ricarica il progetto per vedere cosa è cambiato, poi rifai la tua modifica.",
            )
                .into_response();
            r.headers_mut().insert(
                "x-sws-conflitto",
                axum::http::HeaderValue::from_static("versione"),
            );
            return r;
        }
    }

    let mut project = match &raw_text {
        Some(text) => match serde_yaml::from_str::<Project>(text) {
            Ok(p) => p,
            Err(e) => {
                warn!(path = %path.display(), "patch_project: project.yaml non caricabile, salvataggio rifiutato: {e}");
                return (
                    StatusCode::CONFLICT,
                    format!(
                        "project.yaml non è caricabile e il salvataggio è stato rifiutato per non \
                         sovrascriverlo: il file su disco è intatto.\n\nErrore: {e}\n\nCorreggi il \
                         file a mano oppure ripristina un backup dalla tab Backup.",
                    ),
                )
                    .into_response();
            }
        },
        // Nessun file: progetto nuovo, si crea.
        None => Project {
            meta: ProjectMeta {
                name: "default".into(),
                version: "0.1.0".into(),
                plant_id: Some(crate::projects::new_plant_id()),
            },
            // Progetto vuoto: sorgenti non ce ne sono, niente da rivedere.
            sorgenti_da_rivedere: false,
            impostazione_iniziale: false,
            types: vec![],
            tags: vec![],
            sources: vec![],
            alarms: vec![],
            functions: vec![],
            custom_symbols: vec![],
            simboli: vec![],
            datastores: vec![],
            global_scripts: vec![],
            notifications: None,
            ldap: None,
            reports: Vec::new(),
            energy: None,
            saved_by: None,
            languages: Default::default(),
            page_layout: None,
            pannello: None,
            control_panel: None,
            last_device: None,
            symbol_style: None,
            object_style: None,
            ai: None,
            target: None,
            auto_backup_interval_minutes: None,
            auto_backup_retention: None,
            ritenzione_ora: None,
            tag_renames: Vec::new(),
        },
    };
    // Gli allarmi nel formato vecchio fermano il salvataggio (23-09-2026).
    //
    // Qui e non nel gestore di una sezione: il maintainer ha chiesto di non
    // poter salvare **il progetto**, non solo la scheda Allarmi, finché non li
    // ha convertiti. `patch_project_se` è il punto unico che scrive
    // `project.yaml`, quindi è l'unico posto dove la regola non si può
    // aggirare passando da un'altra scheda.
    //
    // Si guarda il progetto **dopo** la modifica, più sotto: così il
    // salvataggio che converte gli allarmi passa, ed è l'unico che passa.

    // I segreti che il progetto ha già, rimessi dentro prima della modifica.
    //
    // Senza questo, `estrai` più sotto vedeva **solo** il segreto che la
    // sezione appena salvata ha portato, e `scrivi_segreti` riscriveva
    // `secrets.yaml` con quello solo: configurare un database con password
    // cancellava il token Telegram, e viceversa. Il difetto era per giunta
    // intermittente — un salvataggio che non porta segreti lascia la mappa
    // vuota e non scrive niente, quindi sembrava funzionare finché non si
    // salvavano due sezioni con credenziali diverse. Misurato il 23-09-2026
    // sul progetto di prova, con Telegram e un datastore ODBC.
    //
    // I segreti non tornano in `project.yaml`: `estrai` li toglie prima della
    // serializzazione, che è l'invariante del 2b.
    let segreti_esistenti = match hmi_core::segreti::leggi_segreti(project_dir) {
        Ok(v) => v.unwrap_or_default(),
        Err(e) => {
            warn!(dir = %project_dir.display(), "patch_project: secrets.yaml non leggibile: {e}");
            return (
                StatusCode::CONFLICT,
                format!(
                    "secrets.yaml non è leggibile e il salvataggio è stato rifiutato per non \
                     cancellare le credenziali: i file su disco sono intatti.\n\nErrore: {e}",
                ),
            )
                .into_response();
        }
    };
    hmi_core::segreti::applica(&mut project, &segreti_esistenti);

    // Le chiavi che la struttura tipizzata produce **prima** della modifica.
    //
    // Servono a distinguere due cose che altrimenti si somigliano: una chiave
    // che il file ha e la struttura non conosce (va conservata), e una chiave
    // che la struttura conosce e che è stata appena azzerata (va cancellata).
    // Entrambe, dopo la modifica, mancano dalla serializzazione.
    //
    // Si ricava serializzando invece di tenere un elenco a mano: un elenco si
    // disallinea al primo campo nuovo, e il modo in cui si romperebbe è
    // silenzioso — quel campo diventerebbe semplicemente incancellabile.
    let known_before = serde_yaml::to_string(&project)
        .ok()
        .and_then(|y| serde_yaml::from_str::<serde_yaml::Value>(&y).ok())
        .and_then(|v| v.as_mapping().cloned())
        .map(|m| m.keys().cloned().collect::<std::collections::HashSet<_>>())
        .unwrap_or_default();

    // Gli allarmi prima della modifica: se questa richiesta non li tocca, il
    // blocco del formato vecchio (sotto) risponde con una frase sola invece
    // del testo intero — vedi `validate::blocco_salvataggio_altrove`.
    let allarmi_prima = serde_json::to_value(&project.alarms).ok();
    f(&mut project);
    if let Err(e) = tokio::fs::create_dir_all(project_dir).await {
        warn!("cannot create project dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    // Passo 2, sotto-passo 2b: i sette segreti escono dal progetto **prima**
    // di serializzarlo, e vanno su `secrets.yaml` (atomico, 0600) — mai su
    // `project.yaml`, che da qui in poi patch_project_se scrive sempre senza.
    // Deve succedere PRIMA della `stamp_and_serialize` sotto: un handler di
    // sezione (`update_project_notifications`, `update_project_sources`…)
    // scrive nel `Project` tipizzato attraverso `f`, quindi il segreto nuovo
    // che l'utente ha appena digitato è lì, non nel testo grezzo che
    // `merge_preserved` conserva.
    if let Some(motivo) = crate::validate::blocco_salvataggio(&project) {
        // Il testo intero serve a chi sta salvando gli allarmi. Alle altre
        // sezioni (variabili, funzioni, lingue…), che il blocco lo subiscono
        // senza poterci fare niente, basta dire dove andare: al primo progetto
        // vero riaperto (26-09-2026) lo stesso paragrafo ripetuto tre volte
        // nascondeva proprio quello.
        let tocca_allarmi = serde_json::to_value(&project.alarms).ok() != allarmi_prima;
        let motivo = if tocca_allarmi {
            motivo
        } else {
            crate::validate::blocco_salvataggio_altrove(&project)
        };
        return (StatusCode::CONFLICT, motivo).into_response();
    }

    // Si scrive **sempre**, anche a mappa vuota: `scrivi_segreti` in quel caso
    // cancella il file, ed è l'unico modo perché una credenziale tolta
    // dall'IDE sparisca davvero dal disco. Prima la scrittura era condizionata
    // a `!segreti.is_empty()` e l'ultima credenziale rimossa restava lì.
    let segreti = hmi_core::segreti::estrai(&mut project);
    {
        let dir = project_dir.to_path_buf();
        let esito =
            tokio::task::spawn_blocking(move || hmi_core::segreti::scrivi_segreti(&dir, &segreti))
                .await;
        if let Err(e) = esito.map_err(anyhow::Error::from).and_then(|r| r) {
            // Se secrets.yaml non si scrive, project.yaml (che ormai non ha
            // più il segreto) NON si scrive: il segreto resterebbe solo in
            // memoria e sparirebbe al prossimo riavvio. Meglio rifiutare il
            // salvataggio — il vecchio project.yaml (col segreto ancora in
            // chiaro, o quello di prima) resta intatto sul disco.
            warn!("write secrets.yaml: {e:#}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "il salvataggio dei segreti è fallito: nessuna modifica è stata scritta",
            )
                .into_response();
        }
    }
    let yaml = match project.stamp_and_serialize() {
        Ok(y) => y,
        Err(e) => {
            warn!("serialize project: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let yaml = match raw_text.as_deref() {
        Some(raw) => merge_preserved(&yaml, raw, &known_before),
        None => yaml,
    };
    // La versione nuova viaggia nella risposta: senza, la scheda che ha appena
    // salvato conserverebbe quella vecchia e il **suo** salvataggio successivo
    // prenderebbe un 409 contro se stessa.
    let nuova = versione_di(&yaml);
    match scrivi_atomico(&path, yaml.as_bytes()).await {
        Ok(()) => {
            let mut r = StatusCode::NO_CONTENT.into_response();
            if let Ok(hv) = axum::http::HeaderValue::from_str(&format!("\"{nuova}\"")) {
                r.headers_mut().insert(axum::http::header::ETAG, hv);
            }
            r
        }
        Err(e) => {
            warn!(path = %path.display(), "write project.yaml: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Scrive `path` in modo che sul disco ci sia sempre **o** il contenuto vecchio
/// intero **o** quello nuovo intero, mai mezzo.
///
/// Un `fs::write` diretto tronca il file e poi lo riempie: se il processo muore
/// in mezzo, o il disco è pieno, resta un `project.yaml` a metà. Non è un guaio
/// come un altro — `patch_project` a quel punto **rifiuta ogni salvataggio
/// successivo** (il ramo 409 «project.yaml non è caricabile», che esiste
/// proprio per non peggiorare le cose), quindi il progetto si riapre solo da un
/// backup. Su ext4 e ubifs il `rename` dentro la stessa directory è atomico.
///
/// Il temporaneo sta accanto al file, e non in `/tmp`: `rename` fra filesystem
/// diversi non esiste. Il suffisso `.tmp` non entra nei backup, che copiano per
/// nome (`backups::BACKED_UP`), e non è un `project.yaml`, quindi la lista dei
/// progetti non lo vede.
///
/// Il nome del temporaneo è **unico per chiamata**, e non un `.tmp` fisso.
/// Trovato provando: con un nome fisso, 50 scritture concorrenti si rubano il
/// temporaneo a vicenda e per la maggioranza il `rename` fallisce con ENOENT —
/// cioè la funzione era corretta *solo* se chi la chiama tiene
/// `project_write_lock`. Una funzione che si affida a un lock che non prende
/// lei è una trappola per il prossimo che la riusa altrove.
/// Il `sync_all` prima del rename non è pignoleria: senza, dopo un taglio di
/// corrente il rename può essere già visibile e i dati no, e si riapre un file
/// vuoto — che è lo stesso guasto di prima con un giro in più. Questi girano su
/// pannelli che si spengono staccando la spina, quindi vale la fsync.
/// Il nome del file di lavoro di una singola scrittura: `project.yaml.<n>.tmp`.
///
/// Il contatore è per-processo e monotono, che basta: due scritture nello stesso
/// processo non lo condividono mai, e due processi sulla stessa cartella di
/// progetto sono già fuori da ciò che questo PoC sostiene (un runtime per
/// dispositivo).
fn temporaneo_unico(path: &std::path::Path) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut nome = path.file_name().unwrap_or_default().to_os_string();
    nome.push(format!(".{n}.tmp"));
    path.with_file_name(nome)
}

/// Il gemello sincrono di [`scrivi_atomico`], per i due percorsi che girano
/// fuori da un contesto async (la migrazione all'apertura del progetto).
/// Esiste per non lasciare **un'unica** eccezione alla regola «un project.yaml
/// non si sostituisce mai con una scrittura non atomica»: un'invariante con
/// un'eccezione sola è quella che si dimentica.
pub(crate) fn scrivi_atomico_sync(path: &std::path::Path, dati: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let tmp = temporaneo_unico(path);
    let scritto = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(dati)?;
        f.sync_all()
    })();
    if let Err(e) = scritto {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub(crate) async fn scrivi_atomico(path: &std::path::Path, dati: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;

    let tmp = temporaneo_unico(path);
    let scritto = async {
        let mut f = tokio::fs::File::create(&tmp).await?;
        f.write_all(dati).await?;
        f.sync_all().await
    }
    .await;
    if let Err(e) = scritto {
        // Un temporaneo scritto a metà non va lasciato in giro.
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }
    if let Err(e) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e);
    }
    Ok(())
}

/// Rimette nel YAML da scrivere ciò che la struttura `Project` non rappresenta:
/// le sorgenti che non si parsano e le chiavi di primo livello sconosciute.
///
/// Le sorgenti preservate finiscono **in coda** alla lista: l'ordine relativo
/// rispetto a quelle conosciute non è recuperabile senza un'identità stabile, e
/// conservare la voce conta più di conservarne la posizione.
///
/// Se qualcosa non si parsa (a partire dal file grezzo) si restituisce il YAML
/// tipizzato invariato: questa funzione può solo aggiungere, mai far fallire un
/// salvataggio.
fn merge_preserved(
    typed_yaml: &str,
    raw_yaml: &str,
    known_before: &std::collections::HashSet<serde_yaml::Value>,
) -> String {
    let (Ok(mut typed), Ok(raw)) = (
        serde_yaml::from_str::<serde_yaml::Value>(typed_yaml),
        serde_yaml::from_str::<serde_yaml::Value>(raw_yaml),
    ) else {
        return typed_yaml.to_string();
    };
    let (Some(typed_map), Some(raw_map)) = (typed.as_mapping().cloned(), raw.as_mapping()) else {
        return typed_yaml.to_string();
    };

    // Nomi delle sorgenti che la struttura tipizzata sta già scrivendo.
    let typed_names: std::collections::HashSet<String> = typed_map
        .get(serde_yaml::Value::from("sources"))
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|e| {
                    e.get("name")
                        .and_then(|n| n.as_str())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();

    // Sorgenti da conservare: quelle che non si parsano **e** che non sono già
    // presenti fra le tipizzate.
    //
    // Il secondo controllo non è teorico: senza di lui basta una piccola
    // asimmetria fra come `SourceDef` si serializza e come si deserializza per
    // far sembrare "non parsabile" una sorgente valida — che verrebbe quindi
    // accodata a una copia di sé stessa, raddoppiando a ogni salvataggio. Un
    // test lo ha colto subito (`non_duplica_le_sorgenti_conosciute`).
    let unparsed: Vec<serde_yaml::Value> = raw_map
        .get(serde_yaml::Value::from("sources"))
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter(|entry| serde_yaml::from_value::<SourceDef>((*entry).clone()).is_err())
                .filter(|entry| {
                    entry
                        .get("name")
                        .and_then(|n| n.as_str())
                        .map(|n| !typed_names.contains(n))
                        .unwrap_or(true) // senza nome non si può dedurre: si conserva
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    let out = typed.as_mapping_mut().expect("verificato sopra");
    if !unparsed.is_empty() {
        let key = serde_yaml::Value::from("sources");
        let mut seq = out
            .get(&key)
            .and_then(|v| v.as_sequence())
            .cloned()
            .unwrap_or_default();
        let kept = unparsed.len();
        seq.extend(unparsed);
        out.insert(key, serde_yaml::Value::Sequence(seq));
        info!(
            kept,
            "patch_project: sorgenti non riconosciute conservate nel salvataggio"
        );
    }

    // Chiavi di primo livello che il file aveva e la struttura non conosce.
    //
    // `known_before` è ciò che rende possibile *cancellare*: senza,
    // qualunque campo opzionale azzerato sembrava una chiave sconosciuta e il
    // valore vecchio tornava al suo posto. `PUT /api/project/page-layout` con
    // corpo `null` rispondeva 204 e non cancellava niente — misurato sul WP630
    // il 2026-08-27, e valeva per ogni campo opzionale di primo livello.
    let mut extra = 0usize;
    for (k, v) in raw_map {
        if typed_map.contains_key(k) || known_before.contains(k) {
            continue;
        }
        out.insert(k.clone(), v.clone());
        extra += 1;
    }
    if extra > 0 {
        info!(
            extra,
            "patch_project: chiavi di primo livello sconosciute conservate"
        );
    }

    serde_yaml::to_string(&typed).unwrap_or_else(|_| typed_yaml.to_string())
}

async fn update_project_tags(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(tags): Json<Vec<TagDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "tags", "count": tags.len()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let per_db = tags.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.tags = tags,
    )
    .await;
    if res.status() != StatusCode::NO_CONTENT {
        return res;
    }
    // Un posto solo installa i tag nel runtime (Fase 0d): semina i nuovi,
    // toglie gli orfani, aggiorna scale/ruoli/tipi/calcolati — senza riavvio.
    // I tipi struttura (Fase 1b) si rileggono dal file appena scritto: questa
    // rotta non li tocca, ma le forme delle istanze dipendono da loro.
    let progetto = Project::load(&dir).ok();
    let tipi = progetto
        .as_ref()
        .map(|p| p.types.clone())
        .unwrap_or_default();
    crate::projects::apply_tags(&s.db, &s.derived_tags, &s.generator_tags, &per_db, &tipi).await;
    if let Some(p) = &progetto {
        refresh_history_routes(&s, p).await;
    }
    res
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct TagRenameBody {
    from: String,
    to: String,
}

/// A new id for a `TagRename`: the time in ms and in ns, and a counter, in
/// hexadecimal. It must not be the same as an id in the list: the history
/// database applies each id one time only.
fn new_tag_rename_id(existing: &[hmi_core::project::TagRename]) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    loop {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let id = format!(
            "{:x}-{:x}{:x}",
            t.as_millis(),
            t.subsec_nanos(),
            N.fetch_add(1, Ordering::Relaxed)
        );
        if !existing.iter().any(|r| r.id == id) {
            return id;
        }
    }
}

/// `POST /api/project/tag-renames` `{from, to}` — the history follows a tag
/// rename (plan `2026-11-27-cambio-di-nome-del-progetto`, part C).
///
/// The entry goes at the end of `tag_renames` in `project.yaml`, under the
/// project write lock, and applies at once to the history of the active
/// project. The deploy takes it to the panel, which applies it when it opens
/// the project. The IDE calls this route after «Rinomina ovunque», and for an
/// orphan history tag («Assegna a un tag…»).
///
/// No `If-Match`: the route only adds an entry, and a save of another section
/// at the same time does not change it. The answer has the new version.
async fn add_tag_rename(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(body): Json<TagRenameBody>,
) -> Response {
    let from = body.from.trim().to_string();
    let to = body.to.trim().to_string();
    if from.is_empty() || to.is_empty() || from == to {
        return (
            StatusCode::BAD_REQUEST,
            "from and to must be two different tag ids",
        )
            .into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "tag_renames", "from": from.clone(), "to": to.clone()}),
    );
    let mut entry = None;
    let res = patch_project(&s.project_write_lock, &dir, |p| {
        let r = hmi_core::project::TagRename {
            id: new_tag_rename_id(&p.tag_renames),
            from,
            to,
        };
        p.tag_renames.push(r.clone());
        entry = Some(r);
    })
    .await;
    if res.status() != StatusCode::NO_CONTENT {
        return res;
    }
    let Some(r) = entry else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    // The history of the active project follows at once. The panel applies
    // the same entry when it opens the project after the deploy.
    let reg = s.registry.read().await.as_ref().map(Arc::clone);
    let applied = match reg {
        Some(reg) => reg.apply_tag_renames(std::slice::from_ref(&r)).await,
        None => 0,
    };
    s.historian.rename_tag(&r.from, &r.to).await;
    // A persistent tag keeps its saved value under the new name (05-12-2026).
    crate::persistent_values::rename(&s.db, &r.from, &r.to).await;
    let mut out = Json(serde_json::json!({ "rename": r, "applied": applied })).into_response();
    if let Some(et) = res.headers().get(axum::http::header::ETAG) {
        out.headers_mut()
            .insert(axum::http::header::ETAG, et.clone());
    }
    out
}

/// Rebuilds the history routes from the project just written. A tag that
/// got a new name, or a new tag with `history: true`, records at once,
/// without a new open of the project (plan
/// `2026-11-27-cambio-di-nome-del-progetto`, part C, point 5).
async fn refresh_history_routes(s: &AppState, project: &Project) {
    let reg = s.registry.read().await.as_ref().map(Arc::clone);
    if let Some(reg) = reg {
        reg.update_routes(project).await;
    }
}

/// `PUT /api/project/types` — i tipi struttura del progetto (Fase 2).
///
/// Cambiare un tipo cambia **tutte le sue istanze**: la forma, il valore
/// iniziale, le mappe di scala, tipo e ruolo, e le rotte dello storico. Per
/// questo dopo la scrittura si ripassa da `apply_tags`, che è l'unico posto
/// che installa i tag nel runtime (Fase 0d), coi tag riletti dal file.
async fn update_project_types(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(types): Json<Vec<hmi_core::TypeDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "types", "count": types.len()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let per_db = types.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.types = types,
    )
    .await;
    if res.status() != StatusCode::NO_CONTENT {
        return res;
    }
    let progetto = Project::load(&dir).ok();
    let tags = progetto
        .as_ref()
        .map(|p| p.tags.clone())
        .unwrap_or_default();
    crate::projects::apply_tags(&s.db, &s.derived_tags, &s.generator_tags, &tags, &per_db).await;
    if let Some(p) = &progetto {
        refresh_history_routes(&s, p).await;
    }
    res
}

/// PUT /api/project/languages
/// Body: the full `LanguageTable` (default lang, lang codes, entries). Persists
/// it into project.yaml. The viewer resolves `{{token}}` client-side (T-40), but
/// notifications resolve server-side from a snapshot: they are restarted here.
async fn update_project_languages(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(table): Json<LanguageTable>,
) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.languages = table,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        // Le notifiche tengono una fotografia della tabella: va rifatta, o un
        // messaggio d'allarme appena tokenizzato parte come `{{t0031}}`.
        ricarica_lingue_notifiche(&s, &dir).await;
    }
    res
}

/// Le righe di un CSV, virgolette comprese (RFC 4180 in piccolo).
///
/// `split(',')` non bastava: l'esportazione **mette fra virgolette** i campi
/// che contengono una virgola o un a capo, e la lettura le ignorava — una
/// descrizione come «pompa 1, mandata» tornava indietro spezzata in due
/// colonne, e con un a capo dentro spezzava la riga. Andata e ritorno dello
/// stesso file: è il giro che si fa per davvero.
fn righe_csv(testo: &str) -> Vec<Vec<String>> {
    let mut righe = Vec::new();
    let mut riga: Vec<String> = Vec::new();
    let mut campo = String::new();
    let mut fra_virgolette = false;
    let mut chars = testo.chars().peekable();
    while let Some(c) = chars.next() {
        if fra_virgolette {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    campo.push('"');
                } else {
                    fra_virgolette = false;
                }
            } else {
                campo.push(c);
            }
        } else {
            match c {
                '"' if campo.trim().is_empty() => {
                    campo.clear();
                    fra_virgolette = true;
                }
                ',' => riga.push(std::mem::take(&mut campo)),
                '\n' => {
                    riga.push(std::mem::take(&mut campo));
                    righe.push(std::mem::take(&mut riga));
                }
                '\r' => {}
                _ => campo.push(c),
            }
        }
    }
    if !campo.is_empty() || !riga.is_empty() {
        riga.push(campo);
        righe.push(riga);
    }
    righe
}

/// Le dimensioni di un array come le scrive l'esportazione: `4`, `2x3`.
///
/// Non `[2,3]`: dentro un CSV una virgola costringerebbe alle virgolette ogni
/// volta, e il file si aprirebbe storto nei fogli di calcolo che il formato
/// esiste per servire.
fn dimensioni_csv(v: &str) -> Option<Vec<u32>> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let dims: Vec<u32> = v
        .split(['x', 'X', '*'])
        .filter_map(|d| d.trim().parse::<u32>().ok())
        .collect();
    (!dims.is_empty()).then_some(dims)
}

/// I campi che una riga di CSV dichiara, per nome di colonna.
///
/// Una mappa e non venti campi tipati: le colonne sono quelle di `TagDef` e di
/// `Membro` messe insieme, e tenerle come struct voleva dire venti righe
/// identiche per ogni campo nuovo. Quello che conta è la regola, non la forma:
/// **una colonna che il file non ha non compare qui**, quindi non tocca
/// niente; una cella **vuota** su una colonna presente svuota il campo.
#[derive(Default)]
struct Modifiche {
    campi: Vec<(String, String)>,
}

/// I numeri: una cella vuota è «togli il valore», una cella illeggibile si
/// ignora invece di far fallire l'import di tutto il file.
fn num_csv(v: &str) -> Option<Option<f64>> {
    let v = v.trim();
    if v.is_empty() {
        return Some(None);
    }
    v.replace(',', ".").parse::<f64>().ok().map(Some)
}

fn bool_csv(v: &str) -> bool {
    matches!(
        v.trim().to_lowercase().as_str(),
        "true" | "1" | "yes" | "si" | "sì"
    )
}

impl Modifiche {
    fn get(&self, nome: &str) -> Option<&str> {
        self.campi
            .iter()
            .find(|(k, _)| k == nome)
            .map(|(_, v)| v.as_str())
    }

    /// I campi che `TagDef` e `Membro` hanno in comune, applicati con due
    /// chiusure perché i due tipi non condividono un tratto (e uno solo per
    /// questo non vale la pena).
    fn per_ogni_comune(&self, mut f: impl FnMut(&str, &str)) {
        for (k, v) in &self.campi {
            f(k, v);
        }
    }

    fn applica(&self, t: &mut TagDef) {
        self.per_ogni_comune(|k, v| {
            let testo = || (!v.is_empty()).then(|| v.to_string());
            match k {
                "data_type" => {
                    if !v.is_empty() {
                        t.data_type = v.to_string();
                    }
                }
                "description" => t.description = v.to_string(),
                "history" => t.history = bool_csv(v),
                "persistent" => t.persistent = bool_csv(v),
                "member_history" => t.member_history = member_history_csv(v),
                "member_write_roles" => t.member_write_roles = member_write_roles_csv(v),
                "expression" => t.expression = testo(),
                "unit" => t.unit = testo(),
                "type_ref" => t.type_ref = testo(),
                "write_min_role" => t.write_min_role = testo(),
                "array" => t.array = dimensioni_csv(v),
                "decimals" => {
                    if let Some(n) = num_csv(v) {
                        t.decimals = n.map(|x| x as u8);
                    }
                }
                "history_min_interval_ms" => {
                    if let Some(n) = num_csv(v) {
                        t.history_min_interval_ms = n.map(|x| x as u64);
                    }
                }
                "history_deadband" => set_f64(&mut t.history_deadband, v),
                "raw_min" => set_f64(&mut t.raw_min, v),
                "raw_max" => set_f64(&mut t.raw_max, v),
                "eng_min" => set_f64(&mut t.eng_min, v),
                "eng_max" => set_f64(&mut t.eng_max, v),
                "range_lo" => set_f64(&mut t.range_lo, v),
                "range_hi" => set_f64(&mut t.range_hi, v),
                "limit_lo_lo" => set_f64(&mut t.limit_lo_lo, v),
                "limit_lo" => set_f64(&mut t.limit_lo, v),
                "limit_hi" => set_f64(&mut t.limit_hi, v),
                "limit_hi_hi" => set_f64(&mut t.limit_hi_hi, v),
                _ => {}
            }
        });
    }

    fn applica_membro(&self, m: &mut Membro) {
        self.per_ogni_comune(|k, v| {
            let testo = || (!v.is_empty()).then(|| v.to_string());
            match k {
                "data_type" => m.data_type = testo(),
                "description" => m.description = v.to_string(),
                "history" => m.history = bool_csv(v),
                "unit" => m.unit = testo(),
                "type_ref" => m.type_ref = testo(),
                "write_min_role" => m.write_min_role = testo(),
                "array" => m.array = dimensioni_csv(v),
                "decimals" => {
                    if let Some(n) = num_csv(v) {
                        m.decimals = n.map(|x| x as u8);
                    }
                }
                "history_min_interval_ms" => {
                    if let Some(n) = num_csv(v) {
                        m.history_min_interval_ms = n.map(|x| x as u64);
                    }
                }
                "history_deadband" => set_f64(&mut m.history_deadband, v),
                "raw_min" => set_f64(&mut m.raw_min, v),
                "raw_max" => set_f64(&mut m.raw_max, v),
                "eng_min" => set_f64(&mut m.eng_min, v),
                "eng_max" => set_f64(&mut m.eng_max, v),
                "range_lo" => set_f64(&mut m.range_lo, v),
                "range_hi" => set_f64(&mut m.range_hi, v),
                "limit_lo_lo" => set_f64(&mut m.limit_lo_lo, v),
                "limit_lo" => set_f64(&mut m.limit_lo, v),
                "limit_hi" => set_f64(&mut m.limit_hi, v),
                "limit_hi_hi" => set_f64(&mut m.limit_hi_hi, v),
                _ => {}
            }
        });
    }
}

/// The history choice per leaf, from one cell: `a.b=true;c=false` (phase C2,
/// 02-12-2026). An empty cell removes the map; a part without `=` is ignored.
fn member_history_csv(v: &str) -> Option<std::collections::BTreeMap<String, bool>> {
    let map: std::collections::BTreeMap<String, bool> = v
        .split(';')
        .filter_map(|part| {
            let (k, val) = part.split_once('=')?;
            let k = k.trim();
            (!k.is_empty()).then(|| (k.to_string(), bool_csv(val)))
        })
        .collect();
    (!map.is_empty()).then_some(map)
}

/// The write role per leaf, from one cell: `a.b=Viewer;c=Admin` (phase C3).
fn member_write_roles_csv(v: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let map: std::collections::BTreeMap<String, String> = v
        .split(';')
        .filter_map(|part| {
            let (k, r) = part.split_once('=')?;
            let (k, r) = (k.trim(), r.trim());
            (!k.is_empty() && !r.is_empty()).then(|| (k.to_string(), r.to_string()))
        })
        .collect();
    (!map.is_empty()).then_some(map)
}

fn set_f64(dst: &mut Option<f64>, v: &str) {
    if let Some(n) = num_csv(v) {
        *dst = n;
    }
}

/// Cosa dichiara una riga. La prima colonna (`kind`) lo dice; un file senza
/// quella colonna è un `tags.csv` di prima del 22-09-2026 e sono tutte
/// variabili, come è sempre stato.
enum RigaCsv {
    Tipo { id: String, m: Modifiche },
    Membro { owner: String, m: Modifiche },
    Variabile { id: String, m: Modifiche },
}

/// Fonde le righe di un CSV dentro il progetto. Pura: prende il progetto e lo
/// modifica, niente stato e niente disco, così l'ordine di applicazione (tipi,
/// membri, variabili) si può provare senza un server in piedi.
fn applica_csv(p: &mut Project, imported: &[RigaCsv]) {
    // 1. I tipi per primi: un'istanza senza il suo tipo è una forma
    //    che non sta in piedi, e il validatore la rifiuterebbe.
    for r in imported {
        if let RigaCsv::Tipo { id, m } = r {
            if let Some(esistente) = p.types.iter_mut().find(|t| &t.id == id) {
                if let Some(d) = m.get("description") {
                    esistente.description = d.to_string();
                }
            } else {
                p.types.push(TypeDef {
                    id: id.clone(),
                    description: m.get("description").unwrap_or("").to_string(),
                    members: Vec::new(),
                });
            }
        }
    }

    // 2. I membri. Un tipo che il file **nomina** prende l'elenco del
    //    file, nel suo ordine: l'ordine dei membri è l'ordine delle
    //    foglie, quindi riordinarlo è una modifica vera e non si può
    //    fondere alla cieca. Ogni membro parte da quello esistente
    //    con lo stesso nome, così le colonne assenti non azzerano.
    let mut per_tipo: Vec<(String, Vec<&Modifiche>)> = Vec::new();
    for r in imported {
        if let RigaCsv::Membro { owner, m } = r {
            match per_tipo.iter_mut().find(|(o, _)| o == owner) {
                Some((_, v)) => v.push(m),
                None => per_tipo.push((owner.clone(), vec![m])),
            }
        }
    }
    for (owner, membri) in &per_tipo {
        // Un membro di un tipo mai dichiarato: il tipo nasce qui.
        if !p.types.iter().any(|t| &t.id == owner) {
            p.types.push(TypeDef {
                id: owner.clone(),
                description: String::new(),
                members: Vec::new(),
            });
        }
        let Some(td) = p.types.iter_mut().find(|t| &t.id == owner) else {
            continue;
        };
        let vecchi = std::mem::take(&mut td.members);
        for m in membri {
            let nome = m.get("name").unwrap_or("").to_string();
            if nome.is_empty() {
                continue;
            }
            let mut nuovo = vecchi
                .iter()
                .find(|x| x.name == nome)
                .cloned()
                .unwrap_or_else(|| Membro::nuovo(&nome));
            m.applica_membro(&mut nuovo);
            td.members.push(nuovo);
        }
    }

    // 3. Le variabili.
    for r in imported {
        if let RigaCsv::Variabile { id, m } = r {
            if let Some(esistente) = p.tags.iter_mut().find(|t| &t.id == id) {
                m.applica(esistente);
            } else {
                let mut t = TagDef::nuovo(id.clone(), "float");
                m.applica(&mut t);
                p.tags.push(t);
            }
        }
    }
}

/// POST /api/project/tags/import-csv
/// Body: plain text CSV (UTF-8). La prima riga è l'intestazione e deve avere
/// almeno `id`. Con una colonna `kind` il file porta **variabili e tipi
/// insieme**: `type` è la definizione di un tipo, `member` un suo membro (il
/// tipo sta in `owner`, il nome del membro in `id`), `tag` una variabile.
/// Senza `kind`, ogni riga è una variabile — i file esportati prima del
/// 22-09-2026 si reimportano come sempre. Le colonne sconosciute si ignorano.
///
/// Fonde: aggiunge ciò che non c'è, aggiorna ciò che ha lo stesso id, lascia
/// stare ciò che il file non nomina. **Una colonna assente non azzera il
/// campo**: fino al 22-09-2026 la riga sostituiva il tag intero, quindi
/// reimportare un `tags.csv` esportato cancellava in silenzio scala, limiti,
/// unità — e, dalla Fase 2, `type_ref` e `array`, cioè trasformava una
/// struttura in uno scalare lasciando ogni pagina legata a percorsi che non
/// esistevano più.
async fn import_tags_csv(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let text = match std::str::from_utf8(&body) {
        Ok(t) => t,
        Err(_) => return (StatusCode::BAD_REQUEST, "CSV must be UTF-8").into_response(),
    };

    let righe = righe_csv(text);
    let Some(header_line) = righe.first() else {
        return (StatusCode::BAD_REQUEST, "Empty CSV").into_response();
    };

    let cols: Vec<String> = header_line.iter().map(|c| c.trim().to_string()).collect();
    let col = |name: &str| -> Option<usize> { cols.iter().position(|c| c == name) };
    let Some(id_col) = col("id") else {
        return (StatusCode::BAD_REQUEST, "CSV missing 'id' column").into_response();
    };
    let kind_col = col("kind");
    let owner_col = col("owner");

    // Le colonne di dato: tutte quelle che non sono struttura della riga.
    let dati: Vec<(usize, String)> = cols
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            Some(*i) != Some(id_col)
                && Some(*i) != kind_col
                && Some(*i) != owner_col
                && !c.is_empty()
        })
        .map(|(i, c)| (i, c.clone()))
        .collect();

    let mut imported: Vec<RigaCsv> = Vec::new();
    for fields in righe.iter().skip(1) {
        if fields.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        let get =
            |idx: usize| -> String { fields.get(idx).map(|s| s.trim()).unwrap_or("").to_string() };
        let id = get(id_col);
        if id.is_empty() {
            continue;
        }
        let m = Modifiche {
            campi: dati
                .iter()
                .filter(|(i, _)| *i < fields.len())
                .map(|(i, nome)| (nome.clone(), get(*i)))
                .collect(),
        };
        let kind = kind_col.map(&get).unwrap_or_default().to_lowercase();
        imported.push(match kind.as_str() {
            "type" | "tipo" => RigaCsv::Tipo { id, m },
            "member" | "membro" => {
                let owner = owner_col.map(&get).unwrap_or_default();
                if owner.is_empty() {
                    continue; // un membro senza tipo non sta da nessuna parte
                }
                RigaCsv::Membro {
                    owner,
                    m: Modifiche {
                        campi: [vec![("name".into(), id)], m.campi].concat(),
                    },
                }
            }
            _ => RigaCsv::Variabile { id, m },
        });
    }

    if imported.is_empty() {
        return (StatusCode::BAD_REQUEST, "No valid rows in CSV").into_response();
    }

    // Merge: load current, upsert imported.
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| applica_csv(p, &imported),
    )
    .await;
    if res.status() != StatusCode::NO_CONTENT {
        return res;
    }
    // Il runtime segue il file appena scritto: stesso posto degli altri
    // cinque siti (Fase 0d). Prima qui mancavano scale, tipi e ruoli.
    if let Ok(proj) = Project::load(&dir) {
        crate::projects::apply_tags(
            &s.db,
            &s.derived_tags,
            &s.generator_tags,
            &proj.tags,
            &proj.types,
        )
        .await;
        refresh_history_routes(&s, &proj).await;
    }
    // `imported` sono le variabili, per non cambiare il significato del campo
    // a chi lo legge già; i tipi si contano a parte.
    let variabili = imported
        .iter()
        .filter(|r| matches!(r, RigaCsv::Variabile { .. }))
        .count();
    let tipi = imported
        .iter()
        .filter_map(|r| match r {
            RigaCsv::Tipo { id, .. } => Some(id.clone()),
            RigaCsv::Membro { owner, .. } => Some(owner.clone()),
            RigaCsv::Variabile { .. } => None,
        })
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    Json(serde_json::json!({ "imported": variabili, "tipi": tipi })).into_response()
}

async fn update_project_sources(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(mut sources): Json<Vec<SourceDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "sources", "count": sources.len()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };

    // Q8-C, validate-before-apply: si valida PRIMA di persistere e ricaricare.
    // Il supervisor indicizza le sorgenti per id: un id duplicato non è un
    // errore visibile ma una sorgente che sparisce in silenzio (l'ultima
    // vince), un id vuoto è una chiave inutilizzabile. Meglio un 400 chiaro.
    {
        let mut seen = std::collections::HashSet::new();
        for src in &sources {
            let id = crate::source_supervisor::source_id(src);
            if id.trim().is_empty() {
                return (
                    StatusCode::BAD_REQUEST,
                    "una sorgente ha id vuoto — ogni sorgente deve avere un id univoco",
                )
                    .into_response();
            }
            if !seen.insert(id.to_string()) {
                return (
                    StatusCode::BAD_REQUEST,
                    format!(
                        "id sorgente duplicato: \"{id}\" — gli id devono essere univoci, \
                             altrimenti una delle due sorgenti verrebbe scartata in silenzio"
                    ),
                )
                    .into_response();
            }
        }
    }

    // Ripristino dei segreti mascherati: un campo che torna indietro col
    // segnaposto vuol dire «lascia com'era», e il valore vero si ripesca dal
    // progetto su disco. Senza questo giro una modifica qualunque fatta
    // dall'IDE cancellerebbe le credenziali salvate.
    //
    // 2f: vale per **tutti** i campi segreti di una sorgente (password MQTT,
    // token HomeAssistant, password del client OPC-UA), non più per il solo
    // MQTT — prima gli altri due non erano nemmeno mascherati, quindi non
    // c'era niente da ripristinare; ora che lo sono, un salvataggio senza
    // questo giro li scriverebbe letteralmente «********».
    let previous = Project::load(&dir).ok();
    if let Some(prev) = previous.as_ref() {
        let precedenti = hmi_core::segreti::estrai_sorgenti(&mut prev.sources.clone());
        let attuali = hmi_core::segreti::estrai_sorgenti(&mut sources);
        let finali = hmi_core::segreti::ripristina(attuali, &precedenti, MASKED_PASSWORD);
        hmi_core::segreti::applica_sorgenti(&mut sources, &finali);
    }

    // 2026-09-07 — le righe MQTT senza topic non arrivano al disco.
    //
    // Perché si scartano invece di rifiutare il salvataggio con un 400, come
    // si fa qui sopra per gli id duplicati: un id duplicato farebbe perdere una
    // sorgente **configurata** (c'è del lavoro dentro, e va detto); una riga con
    // il topic vuoto non porta alcuna informazione — non c'è niente da perdere,
    // e rifiutare bloccherebbe il salvataggio di tutto il resto. Lasciarla
    // passare invece costa carissimo: il broker chiude la connessione appena
    // riceve una SUBSCRIBE con un filtro a lunghezza zero, e muore l'intera
    // sorgente (Sandokan, 2026-09-07: 27 topic buoni uccisi dal ventottesimo
    // vuoto). Il runtime ormai le tollera; qui si evita che tornino sul disco
    // e finiscano nel deploy.
    let mut righe_tolte: Vec<String> = Vec::new();
    for src in &mut sources {
        if let SourceDef::Mqtt(cfg) = src {
            let prima = cfg.topics.len();
            cfg.topics.retain(|t| !t.topic.trim().is_empty());
            let tolte = prima - cfg.topics.len();
            if tolte > 0 {
                righe_tolte.push(format!("{} ({tolte})", cfg.id));
            }
        }
    }
    if !righe_tolte.is_empty() {
        warn!(sorgenti = %righe_tolte.join(", "),
              "salvataggio sorgenti: righe senza topic tolte prima di scrivere");
    }

    // Hot-reload: persist first, then diff against the supervisor's current
    // set. New/removed sources are spawned/cancelled in-place — no runtime
    // restart needed.
    let mut clone = sources.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| {
            p.sources = sources;
            // Q58: salvare le sorgenti **è** la conferma. Chi arriva qui le ha
            // sotto gli occhi — la scheda mostra la banda che dice che non sono
            // avviate e perché — quindi non serve un secondo pulsante che
            // chieda la stessa cosa in un altro punto («una sezione per dato»,
            // regola UI del 2026-08-23).
            p.sorgenti_da_rivedere = false;
        },
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        // Stessa risoluzione degli altri percorsi di reload (open/import/
        // system_start): senza, dopo un salvataggio dall'IDE i client MQTT
        // con random_client_id si connettevano col client_id BASE (niente
        // suffisso instance) fino alla riapertura del progetto — id diverso
        // a seconda di quale percorso ha fatto l'ultimo reload.
        let project_name = previous
            .as_ref()
            .map(|p| p.meta.name.clone())
            .or_else(|| Project::load(&dir).ok().map(|p| p.meta.name))
            .unwrap_or_default();
        crate::projects::resolve_mqtt_client_ids(
            &project_name,
            &mut clone,
            &s.config_dir,
            &s.instance_id,
        );
        s.supervisor.reload(clone).await;
    }
    res
}

async fn update_project_alarms(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(alarms): Json<Vec<AlarmDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "alarms", "count": alarms.len()}),
    );
    // Hot-reload: AlarmDb::load fully replaces the registry (clear + insert).
    // In-flight active alarms are reset; the next TagDb update will re-evaluate
    // and re-fire any still-tripped conditions.
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let clone = alarms.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.alarms = alarms,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.alarms.load(clone).await;
        s.alarms.seed_inhibit_values(&s.db).await;
    }
    res
}

/// Validate + persist + hot-swap the reusable Python functions list.
/// Rejects unsafe param names and oversized code bodies before writing.
async fn update_project_functions(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(functions): Json<Vec<FunctionDef>>,
) -> Response {
    // 1. Code-size cap — keeps `project.yaml` from ballooning.
    for f in &functions {
        if f.code.len() > MAX_FUNCTION_CODE_BYTES {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                format!(
                    "function '{}' code is {} bytes; max {}",
                    f.name,
                    f.code.len(),
                    MAX_FUNCTION_CODE_BYTES
                ),
            )
                .into_response();
        }
    }

    // 2. Param-name validation — must be a Python identifier, not a keyword.
    for f in &functions {
        for p in &f.params {
            // JSON with a code (22-11-2026): the IDE shows the sentence of its
            // language files (`apiError.<code>`), `error` stays for the others.
            if !is_valid_python_identifier(&p.name) {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({
                        "error": format!("function '{}': param '{}' is not a valid Python identifier", f.name, p.name),
                        "code": "function_param_invalid", "function": f.name, "param": p.name,
                    })),
                )
                    .into_response();
            }
            if let Some(why) = param_name_shadows(&p.name) {
                let code = if p.name.starts_with('_') {
                    "function_param_underscore"
                } else {
                    "function_param_reserved"
                };
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({
                        "error": format!("function '{}': param '{}' {why}", f.name, p.name),
                        "code": code, "function": f.name, "param": p.name,
                    })),
                )
                    .into_response();
            }
        }
    }

    // 3. Unique names — the registry is keyed by `name`; duplicates collapse
    //    silently otherwise.
    let mut seen = std::collections::HashSet::new();
    for f in &functions {
        if !seen.insert(f.name.as_str()) {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("duplicate function name '{}'", f.name),
            )
                .into_response();
        }
    }

    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let clone = functions.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.functions = functions,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        let mut map = s.functions.write().await;
        map.clear();
        for f in clone {
            map.insert(f.name.clone(), f);
        }
    }
    res
}

/// Il markup SVG di un simbolo custom contiene qualcosa che esegue codice o
/// carica risorse da fuori? `Some(motivo)` se sì.
///
/// Difesa in profondità, non sostituto della sanificazione lato browser
/// (`customSvg.ts`): quella toglie e disegna, questa RIFIUTA il salvataggio.
/// Un simbolo è grafica — se arriva con `<script>` dentro, o è un errore di
/// chi incolla o è un tentativo, e in entrambi i casi non va sul disco: da lì
/// finirebbe nel viewer di operatori anonimi, e in un deploy. Regex volutamente
/// larghe: un falso positivo qui costa un messaggio d'errore, un falso negativo
/// costa uno script eseguito nel browser di qualcun altro.
pub(crate) fn svg_ostile(svg: &str) -> Option<&'static str> {
    let basso = svg.to_ascii_lowercase();
    // tolgo gli spazi bianchi dentro i valori per prendere `java\nscript:` e simili
    let compatto: String = basso.chars().filter(|c| !c.is_whitespace()).collect();
    if basso.contains("<script") {
        return Some("contiene <script>");
    }
    if compatto.contains("javascript:") {
        return Some("contiene un URL javascript:");
    }
    if basso.contains("<foreignobject") {
        return Some("contiene <foreignObject>");
    }
    if basso.contains("<iframe") || basso.contains("<embed") || basso.contains("<object") {
        return Some("contiene un elemento che incorpora un documento esterno");
    }
    // Inline handlers: `onload=`, `onclick =`, with or without spaces.
    //
    // Looked for in the text as written, not in the compacted one: there
    // `<polygon points=` became `<polygonpoints=` and read as a handler called
    // `onpoints`, so every symbol with a polygon was refused (found on
    // 16-11-2026, when the assistant started drawing free SVG). An attribute
    // starts after white space, after the closing quote of the one before, or
    // after a `/`: those are the only places a handler can be.
    let bytes = basso.as_bytes();
    let mut from = 0;
    while let Some(k) = basso[from..].find("on") {
        let i = from + k;
        from = i + 2;
        let starts_attribute = i > 0
            && (bytes[i - 1].is_ascii_whitespace() || matches!(bytes[i - 1], b'"' | b'\'' | b'/'));
        if !starts_attribute {
            continue;
        }
        let after = &basso[i + 2..];
        let name_len = after
            .bytes()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        if name_len > 0 && after[name_len..].trim_start().starts_with('=') {
            return Some("contiene un gestore di eventi (on*=)");
        }
    }
    None
}

async fn update_project_custom_symbols(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(symbols): Json<Vec<CustomSymbol>>,
) -> Response {
    for sym in &symbols {
        if let Some(svg) = sym.svg.as_deref() {
            if let Some(motivo) = svg_ostile(svg) {
                return (
                    StatusCode::BAD_REQUEST,
                    format!(
                        "simbolo «{}» rifiutato: il markup {motivo}. Un simbolo è solo grafica.\n",
                        sym.id
                    ),
                )
                    .into_response();
            }
        }
        // The ports of a symbol with ports (G3): refused only when a pipe
        // could not be attached where they say.
        if let Some(errors) = custom_symbol_ports_errors(sym) {
            return (
                StatusCode::BAD_REQUEST,
                format!("symbol «{}» refused: {}\n", sym.id, errors.join("; ")),
            )
                .into_response();
        }
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.custom_symbols = symbols,
    )
    .await
}

/// What makes the ports of a custom symbol impossible to place, if anything:
/// outside the drawing, an unknown side, two with the same id.
///
/// The same rule as the validator (`validate::custom_symbol_ports_findings`),
/// and no more: this `PUT` carries the whole list at every Save of the IDE,
/// so what it refuses blocks the Save. Ports without the size of the drawing
/// are ignored by both engines and pass (the validator says it, as a
/// warning); the grid of 10 and the 510 units are rules of the assistant's
/// drawings (`free_symbol::check`), not of a symbol written by hand.
pub(crate) fn custom_symbol_ports_errors(symbol: &CustomSymbol) -> Option<Vec<String>> {
    let (view_box, ports) = symbol.ports_with_view_box()?;
    let errors = hmi_core::free_symbol::check_ports(view_box, ports);
    (!errors.is_empty()).then_some(errors)
}

async fn update_project_datastores(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(mut datastores): Json<Vec<hmi_core::DatastoreConfig>>,
) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| {
            // 2f: la password Postgres e la stringa di connessione ODBC ora
            // escono mascherate dalla GET, quindi rientrano col segnaposto.
            // Il ripristino va fatto **qui dentro**, sul progetto che
            // `patch_project_se` ha appena letto: è la stessa lettura che
            // verrà riscritta, e usarla evita la corsa con una GET fatta
            // fuori dal lock.
            let precedenti = hmi_core::segreti::estrai_datastores(&mut p.datastores);
            let attuali = hmi_core::segreti::estrai_datastores(&mut datastores);
            let finali = hmi_core::segreti::ripristina(attuali, &precedenti, MASKED_PASSWORD);
            hmi_core::segreti::applica_datastores(&mut datastores, &finali);
            p.datastores = datastores;
        },
    )
    .await
}

// ── Project import / export (Admin only) ─────────────────────────────────────
//
// Bundle layout inside the ZIP:
//   manifest.json         {"format_version":"1.0","name":"...","exported_at_ms":...,"secrets_masked":<bool>}
//   project.yaml          SENZA segreti (Passo 2): i sette campi sono sempre vuoti qui
//   secrets.yaml          presente solo quando i segreti viaggiano — vedi sotto
//   synoptics/<name>.yaml one per page, name sanitised via `safe_filename`
//   users.yaml            when present, so accounts travel with the project
//
// **I segreti viaggiano in un file separato, non più dentro `project.yaml`**
// (Passo 2, sotto-passo 2d, 22-09-2026 — supera la decisione del 2026-07-29
// per l'EXPORT, la conferma per il DEPLOY):
// - **Deploy** (`build_project_zip`, usato da `remote_deploy`): `secrets.yaml`
//   **sempre incluso**. Un dispositivo che riceve un progetto senza le sue
//   credenziali non si collega a niente — stesso motivo di sempre, file diverso.
// - **Export** (`GET /api/project/export`): `secrets.yaml` **escluso di
//   default**; `?segreti=1` (casella «Includi i segreti» nell'IDE, spenta) lo
//   include. Un backup/condivisione normale non deve portare le credenziali
//   solo perché qualcuno vuole le pagine.
// `secrets_masked` nel manifest dice quale dei due casi è: `true` = il bundle
// non ha `secrets.yaml` (nessun segreto disponibile a chi lo riceve), `false`
// = ce l'ha. Il nome del campo è lo stesso di prima — vuol dire "i segreti non
// sono nel bundle in chiaro", cosa ancora vera anche se prima erano dentro
// `project.yaml` e ora sono in un file loro.
//
// **`project.yaml` non ha mai i sette segreti, in nessuno dei due casi**: quel
// principio ("un posto solo", 2a) non ha eccezioni per import/export.
//
// Questo è deliberatamente diverso dal mascheramento `********` sulle GET
// (`MASKED_PASSWORD`): quello tiene i segreti fuori dal browser e si
// ripristina lato server al salvataggio. Qui il bundle è il mezzo di backup e
// trasferimento, e quando li porta li porta veri.

const BUNDLE_FORMAT_VERSION: &str = "1.0";

/// Il tetto dei corpi di upload (immagini, PNG di boot, ZIP di deploy). axum lo
/// fissa a 2 MiB per ogni estrattore `Bytes`: sotto il tetto **dichiarato** dai
/// singoli handler (5 MiB per immagini e PNG), quindi il tetto vero era quello,
/// e un PNG 1920×1080 con sfumature lo supera.
pub(crate) const LIMITE_CORPO_UPLOAD: usize = 8 * 1024 * 1024;

/// The header of an export that an import would refuse, with the reason.
const EXPORT_WARNING_HEADER: &str = "x-sws-export-warning";

#[derive(serde::Serialize, serde::Deserialize)]
struct BundleManifest {
    format_version: String,
    name: String,
    exported_at_ms: u64,
    secrets_masked: bool,
}

/// Build a ZIP of the active project from `dir` (same logic as the export
/// endpoint but callable internally — used by `remote_deploy`).
/// Il bundle che viaggia col deploy.
///
/// `con_segreti` è **falso** quando il dispositivo non sa leggere
/// `secrets.yaml` (`segreti_separati` assente nel suo `/api/system`). In quel
/// caso mandarglielo sarebbe il peggio dei due mondi, misurato sul WP630 a
/// 2.11.0 il 23-09-2026: il file arriva, il runtime vecchio non lo legge, le
/// notifiche si spengono **in silenzio**, e intanto il token resta sul disco
/// del pannello in chiaro con i permessi dell'umask (0644: il `chmod 0600`
/// all'upload è codice nuovo, che lì non c'è). Meglio non mandarlo e dirlo.
pub(crate) async fn build_project_zip(
    dir: &std::path::Path,
    con_segreti: bool,
) -> anyhow::Result<Vec<u8>> {
    // Segreti inclusi, ma da 2d in `secrets.yaml` e non più dentro
    // `project.yaml`: il dispositivo che riceve il deploy deve potersi
    // collegare al broker, e prima la password MQTT veniva spogliata proprio qui.
    let mut project =
        Project::load(dir).map_err(|e| anyhow::anyhow!("cannot load project: {e}"))?;
    let segreti = hmi_core::segreti::estrai(&mut project);
    let pages = load_all_synoptics(&synoptics_dir_at(dir))
        .await
        .map_err(|e| anyhow::anyhow!("cannot read synoptics: {e}"))?;
    let faceplates = read_yaml_dir(&faceplates_dir_at(dir)).await;
    let cornici = read_yaml_dir(&cornici_dir_at(dir)).await;
    let planimetrie = read_yaml_dir(&crate::planimetrie::cartella_di(dir)).await;
    let recipes = read_yaml_dir(&recipes_dir_at(dir)).await;
    let images = read_images_dir(&images_dir_at(dir)).await;
    let boot = crate::boot::leggi_per_bundle(dir).await;
    // La logica PLC (23-10-2026): viaggia col progetto, come i sinottici.
    let logica = crate::logica_plc::leggi_per_bundle(dir).await;
    let project_name = project.meta.name.clone();
    let exported_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let manifest = BundleManifest {
        format_version: BUNDLE_FORMAT_VERSION.into(),
        name: project_name,
        exported_at_ms,
        // Il deploy li include, tranne verso un dispositivo che non li sa
        // leggere: allora il bundle è come un export senza segreti, e il
        // manifest lo deve dire — chi lo riapre non deve credere di avere
        // delle credenziali che non ci sono.
        secrets_masked: !con_segreti,
    };
    let users_yaml = std::fs::read_to_string(dir.join("users.yaml")).ok();
    build_export_zip(
        &manifest,
        &project,
        &pages,
        users_yaml.as_deref(),
        &faceplates,
        &cornici,
        &planimetrie,
        &recipes,
        &images,
        &boot,
        &logica,
        con_segreti.then_some(&segreti),
    )
}

async fn export_project_zip(
    State(s): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    // `?segreti=1` (o `=true`): la casella «Includi i segreti» dell'IDE,
    // spenta di default (Passo 2, 2d). Senza, il bundle non porta
    // `secrets.yaml` — un export/condivisione normale non deve portare le
    // credenziali solo perché qualcuno vuole le pagine.
    let vuoi_segreti = matches!(
        params.get("segreti").map(String::as_str),
        Some("1" | "true")
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    // 1. Load the project from disk. `estrai` toglie i segreti da `project`
    //    (mai più dentro `project.yaml`, 2a): se `vuoi_segreti` li rimettiamo
    //    sotto forma di `secrets.yaml` più sotto, altrimenti restano fuori.
    let mut project = match Project::load(&dir) {
        Ok(p) => p,
        Err(e) => {
            warn!("export: cannot load project: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "cannot load project").into_response();
        }
    };
    let segreti = hmi_core::segreti::estrai(&mut project);

    // 2. Load every synoptic page from disk.
    let pages = match load_all_synoptics(&synoptics_dir_at(&dir)).await {
        Ok(v) => v,
        Err(e) => {
            warn!("export: cannot read synoptics: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("cannot read synoptics: {e}"),
            )
                .into_response();
        }
    };
    let faceplates = read_yaml_dir(&faceplates_dir_at(&dir)).await;
    let cornici = read_yaml_dir(&cornici_dir_at(&dir)).await;
    let planimetrie = read_yaml_dir(&crate::planimetrie::cartella_di(&dir)).await;
    let recipes = read_yaml_dir(&recipes_dir_at(&dir)).await;
    let images = read_images_dir(&images_dir_at(&dir)).await;
    let boot = crate::boot::leggi_per_bundle(&dir).await;

    // 3. Build the ZIP in memory.
    let project_name = project.meta.name.clone();
    let exported_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let manifest = BundleManifest {
        format_version: BUNDLE_FORMAT_VERSION.into(),
        name: project_name.clone(),
        exported_at_ms,
        secrets_masked: !vuoi_segreti,
    };

    // Include users.yaml if present so credentials travel with the project.
    let users_yaml = std::fs::read_to_string(dir.join("users.yaml")).ok();

    let buf = match build_export_zip(
        &manifest,
        &project,
        &pages,
        users_yaml.as_deref(),
        &faceplates,
        &cornici,
        &planimetrie,
        &recipes,
        &images,
        &boot,
        &crate::logica_plc::leggi_per_bundle(&dir).await,
        vuoi_segreti.then_some(&segreti),
    ) {
        Ok(b) => b,
        Err(e) => {
            warn!("export: zip build failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "zip build failed").into_response();
        }
    };

    let filename = format!(
        "sws-project-{}-{}.zip",
        sanitize_filename_chunk(&project_name),
        timestamp_for_filename(exported_at_ms),
    );

    tracing::info!(name = %project_name, bytes = buf.len(), "project export");

    // The archive is still given: it is the project, and a backup. But if an
    // import would refuse it, the IDE says so now, not on the day it is needed.
    let refused = crate::zip_limits::will_be_refused(&buf, LIMITE_CORPO_UPLOAD);
    if let Some(why) = &refused {
        warn!(name = %project_name, "export: {why}");
    }
    let mut response = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        buf,
    )
        .into_response();
    if let Some(v) = refused.and_then(|why| header::HeaderValue::from_str(&why).ok()) {
        response.headers_mut().insert(EXPORT_WARNING_HEADER, v);
    }
    response
}

// Ogni cartella del bundle è un argomento: raggrupparle in una struct sposterebbe
// il numero, non lo ridurrebbe.
#[allow(clippy::too_many_arguments)]
fn build_export_zip(
    manifest: &BundleManifest,
    project: &Project,
    pages: &[SynopticPage],
    users_yaml: Option<&str>,
    faceplates: &[(String, String)],
    cornici: &[(String, String)],
    planimetrie: &[(String, String)],
    recipes: &[(String, String)],
    images: &[(String, Vec<u8>)],
    boot: &[(String, Vec<u8>)],
    // La logica PLC, coi percorsi relativi dentro `openplc/`: a differenza di
    // tutte le altre è un **albero**, non una cartella piatta.
    logica: &[(String, Vec<u8>)],
    // `None` = niente `secrets.yaml` nel bundle (export senza `?segreti=1`).
    // `Some(map)` = lo include, a meno che `map` sia vuota (progetto senza
    // segreti: niente da scrivere, stessa regola di `segreti::scrivi_segreti`).
    // `project` non ha MAI i segreti, in nessuno dei due casi — li toglie
    // `estrai()` presso il chiamante, prima di arrivare qui.
    secreti: Option<&hmi_core::segreti::Segreti>,
) -> anyhow::Result<Vec<u8>> {
    use zip::write::SimpleFileOptions;
    let mut cursor = Cursor::new(Vec::<u8>::new());
    {
        let mut z = zip::ZipWriter::new(&mut cursor);
        // Stored (uncompressed) keeps us off the flate2 codec path; the
        // bundle is a handful of small YAML files so compression saves
        // negligible bytes.
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

        z.start_file("manifest.json", opts)?;
        z.write_all(serde_json::to_string_pretty(manifest)?.as_bytes())?;

        z.start_file("project.yaml", opts)?;
        z.write_all(serde_yaml::to_string(project)?.as_bytes())?;

        if let Some(segreti) = secreti {
            if !segreti.is_empty() {
                z.start_file("secrets.yaml", opts)?;
                z.write_all(serde_yaml::to_string(segreti)?.as_bytes())?;
            }
        }

        for page in pages {
            let path = format!("synoptics/{}.yaml", safe_filename(&page.name));
            z.start_file(path, opts)?;
            z.write_all(serde_yaml::to_string(page)?.as_bytes())?;
        }
        // Faceplates/recipes di progetto (non i built-in, compilati nel
        // binario) — mancavano dal bundle: un deploy verso un runtime remoto
        // non li portava mai, quindi un faceplate built-in modificato in
        // locale (es. "Tank Level") restava alla versione vecchia/built-in
        // sul device di destinazione dopo il deploy.
        for (fname, yaml) in faceplates {
            z.start_file(format!("faceplates/{fname}"), opts)?;
            z.write_all(yaml.as_bytes())?;
        }
        // Cornici di pagina (15-10-2026): senza, il deploy porterebbe pagine che
        // ne chiedono una che il dispositivo non ha.
        for (fname, yaml) in cornici {
            z.start_file(format!("cornici/{fname}"), opts)?;
            z.write_all(yaml.as_bytes())?;
        }
        for (fname, yaml) in planimetrie {
            z.start_file(format!("{}/{fname}", crate::planimetrie::CARTELLA), opts)?;
            z.write_all(yaml.as_bytes())?;
        }
        for (fname, yaml) in recipes {
            z.start_file(format!("recipes/{fname}"), opts)?;
            z.write_all(yaml.as_bytes())?;
        }
        // Immagini di progetto (binarie, copiate byte-per-byte): senza, un
        // deploy/export perderebbe gli sfondi referenziati dai sinottici via
        // /api/project/images/<nome>.
        for (fname, bytes) in images {
            z.start_file(format!("images/{fname}"), opts)?;
            z.write_all(bytes)?;
        }
        // Pagine di boot e loro PNG (T-72), byte per byte.
        for (fname, bytes) in boot {
            z.start_file(format!("boot/{fname}"), opts)?;
            z.write_all(bytes)?;
        }
        crate::logica_plc::nel_bundle(&mut z, opts, logica)?;
        if let Some(users) = users_yaml {
            z.start_file("users.yaml", opts)?;
            z.write_all(users.as_bytes())?;
        }
        z.finish()?;
    }
    Ok(cursor.into_inner())
}

/// Elenca e legge ogni `*.yaml` in `dir` come coppie (nome-file, contenuto) —
/// usato per infilare `faceplates/`/`recipes/` nel bundle di deploy/export
/// così come sono, senza bisogno di deserializzarli in `FaceplateDef`/
/// `RecipeDef`: il bundle li porta grezzi, il device di destinazione li
/// interpreta lui stesso con lo stesso codice usato in locale.
/// Come `read_yaml_dir` ma binario e filtrato dalla whitelist immagini —
/// per infilare `images/` nel bundle così com'è.
async fn read_images_dir(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if image_content_type(&name).is_none() {
                continue;
            }
            if let Ok(bytes) = tokio::fs::read(entry.path()).await {
                out.push((name, bytes));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

async fn read_yaml_dir(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(_) => return out,
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(content) = tokio::fs::read_to_string(&path).await {
            out.push((fname.to_string(), content));
        }
    }
    out
}

/// Tutte le pagine di `synoptics/`. Una pagina che non si legge **ferma** chi la
/// chiede, con il suo nome: fino al 17-10-2026 si saltava con un `warn!` del
/// server, e siccome il dispositivo svuota `synoptics/` prima di scrivere quelle
/// nuove, la pagina spariva dal pannello senza che il registro del deploy ne
/// dicesse niente (piano docs/archive/2026-10-14-revisione-ide-collaudo-wp630.md).
async fn load_all_synoptics(dir: &std::path::Path) -> std::io::Result<Vec<SynopticPage>> {
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let text = tokio::fs::read_to_string(&path).await?;
        match serde_yaml::from_str::<SynopticPage>(&text) {
            Ok(page) => out.push(page),
            Err(e) => {
                let nome = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("la pagina «{nome}» non si legge ({e}): correggila o toglila prima del deploy"),
                ));
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

async fn import_project_zip(
    State(s): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    // `?segreti=1`/`=true`: come per l'export, importare un bundle che
    // qualcun altro ha esportato CON i segreti non deve rimpiazzare le
    // credenziali del progetto corrente senza che l'operatore lo chieda
    // esplicitamente (Passo 2, 2d — «lo scrive solo se presente E richiesto»).
    let vuoi_segreti = matches!(
        params.get("segreti").map(String::as_str),
        Some("1" | "true")
    );
    let active_project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    // 1. Parse the ZIP from raw bytes.
    let mut archive = match crate::zip_limits::open(body.as_ref()) {
        Ok(a) => a,
        Err(e) => return (StatusCode::BAD_REQUEST, e).into_response(),
    };

    // 2. Read manifest.json and validate format_version.
    let manifest: BundleManifest = match read_zip_text(&mut archive, "manifest.json") {
        Ok(Some(text)) => match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    format!("manifest.json parse error: {e}"),
                )
                    .into_response()
            }
        },
        Ok(None) => return (StatusCode::BAD_REQUEST, "missing manifest.json").into_response(),
        Err(e) => return (StatusCode::BAD_REQUEST, format!("zip read error: {e}")).into_response(),
    };
    if manifest.format_version != BUNDLE_FORMAT_VERSION {
        return (
            StatusCode::BAD_REQUEST,
            format!("unsupported format_version: {}", manifest.format_version),
        )
            .into_response();
    }

    // 3. Read project.yaml.
    let project_text = match read_zip_text(&mut archive, "project.yaml") {
        Ok(Some(t)) => t,
        Ok(None) => return (StatusCode::BAD_REQUEST, "missing project.yaml").into_response(),
        Err(e) => return (StatusCode::BAD_REQUEST, format!("zip read error: {e}")).into_response(),
    };
    let mut project: Project = match serde_yaml::from_str(&project_text) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("project.yaml parse error: {e}"),
            )
                .into_response()
        }
    };
    // Difensivo: si toglie il segnaposto "********" nel caso che il bundle sia
    // stato costruito a mano da una GET mascherata. Vale «nessuna password
    // impostata» — scrivere il segnaposto sembrerebbe una password configurata
    // e fallirebbe al collegamento senza dire perché. I bundle esportati dal
    // runtime portano il segreto vero, in `secrets.yaml`.
    //
    // 2f: per tutti e sette i campi, non più per il solo MQTT — dalla stessa
    // tabella della maschera. `ripristina` con un passato **vuoto** è
    // esattamente «il segnaposto sparisce»: qui non c'è un valore precedente a
    // cui tornare, il progetto sta arrivando da fuori.
    {
        let attuali = hmi_core::segreti::estrai(&mut project);
        let finali = hmi_core::segreti::ripristina(attuali, &Default::default(), MASKED_PASSWORD);
        hmi_core::segreti::applica(&mut project, &finali);
    }

    // 4. Read every synoptics/*.yaml in the archive.
    let mut pages: Vec<SynopticPage> = Vec::new();
    let file_names: Vec<String> = archive
        .file_names()
        .filter_map(|s| s.ok().map(|s| s.into_owned()))
        .collect();
    for name in file_names {
        if !name.starts_with("synoptics/") || !name.ends_with(".yaml") {
            continue;
        }
        let text = match read_zip_text(&mut archive, &name) {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    format!("zip read error on {name}: {e}"),
                )
                    .into_response()
            }
        };
        match serde_yaml::from_str::<SynopticPage>(&text) {
            Ok(p) => pages.push(p),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, format!("{name} parse error: {e}"))
                    .into_response()
            }
        }
    }

    // 5. Atomically replace on disk.
    let project_dir: &std::path::Path = active_project_dir.as_path();
    if let Err(e) = tokio::fs::create_dir_all(project_dir).await {
        warn!("import: cannot create project dir: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot create project dir",
        )
            .into_response();
    }
    let project_path = project_dir.join("project.yaml");
    // Q30: l'import sostituisce project.yaml per intero. Non è un
    // leggi-modifica-scrivi del file su disco — il contenuto viene dal bundle —
    // ma la perdita è la stessa: un `PUT /api/project/tags` in volo può
    // sovrascrivere l'import, o scrivere sopra il progetto appena importato.
    let _scrittura = s.project_write_lock.lock().await;
    let serialized_project = match project.stamp_and_serialize() {
        Ok(y) => y,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project.yaml serialize: {e}"),
            )
                .into_response()
        }
    };
    // Q10: il project.yaml del bundle può contenere sorgenti che questo
    // binario non sa parsare (scritte da una versione più nuova) e chiavi di
    // primo livello sconosciute. Il giro dalla struct tipizzata le perderebbe:
    // si rimettono dal testo grezzo del bundle, come fa ogni patch_project.
    // Insieme vuoto: qui non c'è un "prima" da cui dedurre una cancellazione
    // voluta — il progetto È quello importato. Tutto ciò che il bundle ha e la
    // struttura non produce è per definizione da conservare.
    let serialized_project = merge_preserved(
        &serialized_project,
        &project_text,
        &std::collections::HashSet::new(),
    );
    if let Err(e) = scrivi_atomico(&project_path, serialized_project.as_bytes()).await {
        warn!("import: write project.yaml: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "write project.yaml").into_response();
    }

    // secrets.yaml: solo se il bundle lo porta E l'operatore l'ha chiesto.
    // Assente da uno dei due: il progetto corrente tiene il suo (se esiste),
    // esattamente come per un deploy senza secrets.yaml nello zip.
    if vuoi_segreti {
        if let Ok(Some(testo)) = read_zip_text(&mut archive, "secrets.yaml") {
            let segreti_path = project_dir.to_path_buf();
            let esito = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                let segreti: hmi_core::segreti::Segreti = serde_yaml::from_str(&testo)?;
                hmi_core::segreti::scrivi_segreti(&segreti_path, &segreti)
            })
            .await;
            if let Err(e) = esito.map_err(anyhow::Error::from).and_then(|r| r) {
                warn!("import: write secrets.yaml: {e:#}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "il progetto è stato importato ma i segreti no: riprova, o importa senza",
                )
                    .into_response();
            }
        }
    }

    let syn_dir = synoptics_dir_at(project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&syn_dir).await {
        warn!("import: cannot create synoptics dir: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot create synoptics dir",
        )
            .into_response();
    }

    // 5a. Compute the set of filenames the bundle declares (after sanitising).
    let kept_files: std::collections::HashSet<String> = pages
        .iter()
        .map(|p| format!("{}.yaml", safe_filename(&p.name)))
        .collect();

    // 5b. Replace mode — delete any synoptic on disk not in the bundle.
    if let Ok(mut entries) = tokio::fs::read_dir(&syn_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                continue;
            }
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if !kept_files.contains(&fname) {
                if let Err(e) = tokio::fs::remove_file(&path).await {
                    warn!("import: cannot delete orphan synoptic {:?}: {e}", path);
                }
            }
        }
    }

    // 5c. Write each imported synoptic.
    for page in &pages {
        let path = syn_dir.join(format!("{}.yaml", safe_filename(&page.name)));
        let yaml = match serde_yaml::to_string(page) {
            Ok(y) => y,
            Err(e) => {
                warn!("import: serialize synoptic '{}': {e}", page.name);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("serialize synoptic '{}'", page.name),
                )
                    .into_response();
            }
        };
        if let Err(e) = tokio::fs::write(&path, yaml).await {
            warn!("import: write synoptic '{}': {e}", page.name);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("write synoptic '{}'", page.name),
            )
                .into_response();
        }
    }

    // 5d. Faceplates/recipes di progetto — stesso pattern replace-mode di
    //     5a-5c sopra, mancava del tutto: il bundle non li portava, quindi un
    //     faceplate/recipe modificato o cancellato in locale non si
    //     rifletteva mai sul device dopo un deploy.
    if let Err(e) =
        sync_yaml_dir_from_zip(&mut archive, "faceplates", &faceplates_dir_at(project_dir)).await
    {
        warn!("import: sync faceplates: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync faceplates").into_response();
    }
    if let Err(e) =
        sync_yaml_dir_from_zip(&mut archive, "cornici", &cornici_dir_at(project_dir)).await
    {
        warn!("import: sync cornici: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync cornici").into_response();
    }
    if let Err(e) = sync_yaml_dir_from_zip(
        &mut archive,
        crate::planimetrie::CARTELLA,
        &crate::planimetrie::cartella_di(project_dir),
    )
    .await
    {
        warn!("import: sync planimetrie: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync planimetrie").into_response();
    }
    if let Err(e) =
        sync_yaml_dir_from_zip(&mut archive, "recipes", &recipes_dir_at(project_dir)).await
    {
        warn!("import: sync recipes: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync recipes").into_response();
    }
    if let Err(e) =
        crate::logica_plc::sincronizza_da_zip(&mut archive, &crate::logica_plc::dir_at(project_dir))
            .await
    {
        warn!("import: sync logica PLC: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync logica PLC").into_response();
    }
    if let Err(e) =
        crate::boot::sincronizza_da_zip(&mut archive, &crate::boot::boot_dir_at(project_dir)).await
    {
        warn!("import: sync boot: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "sync boot").into_response();
    }

    // 6. Hot-reload — mirror the per-section PUT handlers' side effects so
    //    the runtime reflects the new project without a restart.
    crate::projects::apply_tags(
        &s.db,
        &s.derived_tags,
        &s.generator_tags,
        &project.tags,
        &project.types,
    )
    .await;
    refresh_history_routes(&s, &project).await;
    s.alarms.load(project.alarms.clone()).await;
    s.alarms.seed_inhibit_values(&s.db).await;
    crate::projects::resolve_mqtt_client_ids(
        &project.meta.name,
        &mut project.sources,
        &s.config_dir,
        &s.instance_id,
    );
    s.supervisor.reload(project.sources.clone()).await;
    {
        let mut map = s.functions.write().await;
        map.clear();
        for f in project.functions.iter().cloned() {
            map.insert(f.name.clone(), f);
        }
    }

    tracing::info!(
        name  = %project.meta.name,
        tags  = project.tags.len(),
        pages = pages.len(),
        "project import",
    );

    // Il progetto è stato sostituito: chi lo sta guardando deve rileggerlo.
    // È il caso che ha motivato Q20 — deploy dall'IDE, e il pannello che
    // continuava a mostrare la pagina di prima.
    signal_project_changed(&s, "import");
    StatusCode::NO_CONTENT.into_response()
}

fn read_zip_text(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> std::io::Result<Option<String>> {
    let mut file = match archive.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
    };
    crate::zip_limits::read_entry_text(&mut file).map(Some)
}

/// Replace-mode sync of a flat `<prefix>/*.yaml` directory from an import
/// bundle into `target_dir` — same pattern as the synoptics sync in
/// `import_project_zip` (write every file the bundle declares, delete any
/// `*.yaml` already on disk that the bundle doesn't mention), extracted so
/// `faceplates/` and `recipes/` share it instead of duplicating it twice.
async fn sync_yaml_dir_from_zip(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    prefix: &str,
    target_dir: &std::path::Path,
) -> std::io::Result<()> {
    tokio::fs::create_dir_all(target_dir).await?;
    let file_names: Vec<String> = archive
        .file_names()
        .filter_map(|s| s.ok().map(|s| s.into_owned()))
        .collect();
    let bundle_prefix = format!("{prefix}/");
    let mut kept: std::collections::HashSet<String> = std::collections::HashSet::new();
    for name in &file_names {
        let Some(fname) = name.strip_prefix(&bundle_prefix) else {
            continue;
        };
        // Solo file diretti dentro prefix/ — nessuna sottocartella attesa.
        if !fname.ends_with(".yaml") || fname.contains('/') {
            continue;
        }
        if let Some(text) = read_zip_text(archive, name)? {
            kept.insert(fname.to_string());
            tokio::fs::write(target_dir.join(fname), text).await?;
        }
    }
    if let Ok(mut entries) = tokio::fs::read_dir(target_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                continue;
            }
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if !kept.contains(&fname) {
                let _ = tokio::fs::remove_file(&path).await;
            }
        }
    }
    Ok(())
}

/// Strip filename-unsafe characters; reused for the download attachment.
fn sanitize_filename_chunk(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' => c,
            _ => '_',
        })
        .collect()
}

/// `YYYY-MM-DDTHH-MM` from a Unix-millis timestamp, UTC. Self-rolled so
/// we don't pull in `chrono` just for a filename.
fn timestamp_for_filename(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let (y, mo, d, h, mi) = unix_to_ymdhm(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}-{mi:02}")
}

fn unix_to_ymdhm(secs: i64) -> (i32, u32, u32, u32, u32) {
    // Days since 1970-01-01.
    let total_minutes = secs.div_euclid(60);
    let mi = (total_minutes.rem_euclid(60)) as u32;
    let total_hours = total_minutes.div_euclid(60);
    let h = (total_hours.rem_euclid(24)) as u32;
    let mut days = total_hours.div_euclid(24);

    // Forward-walk through years from 1970. Works fine for any reasonable
    // present-day timestamp; nothing fancier needed for filename use.
    let mut y: i32 = 1970;
    loop {
        let leap = is_leap(y);
        let yd = if leap { 366 } else { 365 };
        if days >= yd as i64 {
            days -= yd as i64;
            y += 1;
        } else {
            break;
        }
    }
    let leap = is_leap(y);
    let months: [i64; 12] = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut mo: u32 = 1;
    for (i, n) in months.iter().enumerate() {
        if days < *n {
            mo = (i + 1) as u32;
            break;
        }
        days -= n;
    }
    let d = (days + 1) as u32;
    (y, mo, d, h, mi)
}

fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct RunBody {
    #[serde(default)]
    args: serde_json::Map<String, serde_json::Value>,
}

/// Execute a named function with the provided argument bindings.
/// Restituisce `ScriptResult`, la forma che aveva anche `/api/script/exec` (tolto, Q47).
async fn run_function(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(name): Path<String>,
    headers: axum::http::HeaderMap,
    body: Option<Json<RunBody>>,
) -> Response {
    s.audit.log(
        "script.run",
        Some(user.username.clone()),
        serde_json::json!({"name": name.clone()}),
    );
    // The name to show of who runs it (a directory user has it only on the
    // session).
    let caller_name = match headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    {
        Some(t) => match s.auth.session_profile(t).await {
            Some((n, _)) => n,
            None => s
                .auth_dispositivo
                .session_profile(t)
                .await
                .and_then(|(n, _)| n),
        },
        None => None,
    };
    let mut passati = body.map(|Json(b)| b.args).unwrap_or_default();
    // Who runs it is said by the session, never by the caller.
    passati.remove(hmi_pyscript::CALLER_ARG);
    // Il codice e gli argomenti, coi default dei parametri che il chiamante non
    // ha passato (L0, 05-11-2026): un pulsante manda `on_press_args ?? {}`, una
    // cella `{}`, e prima la funzione finiva in `NameError` sul parametro.
    let (code, args) = {
        let map = s.functions.read().await;
        match map.get(&name) {
            Some(f) => {
                let needed = f.role_needed();
                if user.role < role_from_name(needed) {
                    return (
                        StatusCode::FORBIDDEN,
                        Json(serde_json::json!({
                            "code": "function_role", "function": name, "role": needed,
                        })),
                    )
                        .into_response();
                }
                let mut args = f.argomenti(passati);
                if !user.username.is_empty() {
                    args.insert(
                        hmi_pyscript::CALLER_ARG.to_string(),
                        serde_json::json!({
                            "name": caller_name.clone().unwrap_or_else(|| user.username.clone()),
                            "username": user.username,
                            "role": user.role.as_str(),
                        }),
                    );
                }
                (f.code.clone(), args)
            }
            None => {
                return (StatusCode::NOT_FOUND, format!("no function named '{name}'"))
                    .into_response()
            }
        }
    };
    // T-69: `name` è l'identità per `uptime_ms()`/`delta_ms()`/`state` — così
    // una funzione richiamata da più punti (pulsante, `functions.run` di uno
    // script globale, questa stessa rotta) mantiene il proprio stato ritenuto
    // a prescindere da chi la invoca.
    match s.py.execute_with_args(code, args, &name).await {
        Ok(ExecOutput {
            stdout,
            stderr,
            sandboxed,
        }) => {
            metrics::counter!("sws_script_exec_total", "endpoint" => "run", "status" => "ok")
                .increment(1);
            Json(ScriptResult {
                ok: true,
                stdout,
                stderr,
                sandboxed,
                error: None,
            })
            .into_response()
        }
        Err(e) => {
            metrics::counter!("sws_script_exec_total", "endpoint" => "run", "status" => "error")
                .increment(1);
            Json(ScriptResult {
                ok: false,
                error: Some(e),
                sandboxed: s.py.is_sandboxed(),
                ..Default::default()
            })
            .into_response()
        }
    }
}

/// Tight Python-identifier check used for FunctionParam.name. Rejects the
/// hard-coded keyword list (a subset of `keyword.kwlist` — covers everything
/// you'd reasonably shadow as a parameter).
fn is_valid_python_identifier(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    const KEYWORDS: &[&str] = &[
        "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
        "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
        "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
        "try", "while", "with", "yield", "match", "case",
    ];
    !KEYWORDS.contains(&s)
}

/// Why a parameter name would cover something the sandbox puts in the globals,
/// or `None` when it is fine (21-11-2026, sandbox seed A3).
///
/// Parameters enter the globals after the guards and the provided names, so a
/// parameter called `_print_` or `state` replaced them for that function: its
/// `print` stopped working, or `state.set` hit a number.
fn param_name_shadows(name: &str) -> Option<&'static str> {
    if name.starts_with('_') {
        return Some("starts with '_', which the sandbox keeps for its own names");
    }
    if hmi_pyscript::NOMI_FORNITI.iter().any(|n| n.nome == name) {
        return Some("has the name of something every script already gets (tags, state, print…)");
    }
    None
}

#[cfg(test)]
mod tests_alarm_actor {
    use super::*;

    fn session(name: &str) -> Option<Extension<AuthUser>> {
        let mut u = admin_sintetico();
        u.username = name.into();
        Some(Extension(u))
    }

    /// 20-12-2026: an Operator sent `by: "someone else"` and that name went
    /// into `acked_by` and the audit. The session name wins.
    #[test]
    fn the_session_name_wins_over_the_name_sent() {
        assert_eq!(
            alarm_actor(session("op_lan"), "admin").as_deref(),
            Some("op_lan")
        );
        assert_eq!(
            alarm_actor(session("op_lan"), "").as_deref(),
            Some("op_lan")
        );
    }

    /// A panel without users has no session: the name sent is all there is.
    #[test]
    fn without_a_session_the_name_sent_counts() {
        assert_eq!(alarm_actor(None, " Mario ").as_deref(), Some("Mario"));
        assert_eq!(alarm_actor(None, "  "), None);
    }
}

#[cfg(test)]
mod tests_param_names {
    use super::param_name_shadows;

    #[test]
    fn a_param_cannot_cover_a_guard_or_a_provided_name() {
        for bad in [
            "_print_",
            "__builtins__",
            "_x",
            "state",
            "tags",
            "print",
            "functions",
        ] {
            assert!(param_name_shadows(bad).is_some(), "{bad}");
        }
        for good in ["chi", "valore", "x_1", "states", "tag"] {
            assert!(param_name_shadows(good).is_none(), "{good}");
        }
    }
}

// ── Synoptic endpoints ───────────────────────────────────────────────────────

/// Compute the synoptics directory for a given project root.
pub fn synoptics_dir_at(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("synoptics")
}

/// Returns true if `user_zones` (empty = all zones) can access a page with `page_zones`
/// (None or empty = accessible to all).
fn zone_allowed(user_zones: &[String], page_zones: &Option<Vec<String>>) -> bool {
    match page_zones {
        None => true,
        Some(pz) if pz.is_empty() => true,
        Some(pz) => {
            // user_zones empty = user has no zone restriction → can access any page
            if user_zones.is_empty() {
                return true;
            }
            user_zones.iter().any(|z| pz.contains(z))
        }
    }
}

async fn list_synoptics(
    State(s): State<AppState>,
    axum::extract::Extension(user): axum::extract::Extension<AuthUser>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    let mut names = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("yaml") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    // Zone filter: peek at zones field without fully parsing objects.
                    let allowed = if user.allowed_zones.is_empty() {
                        true // admin/no-restriction users see all pages
                    } else if let Ok(text) = tokio::fs::read_to_string(&path).await {
                        if let Ok(page) = serde_yaml::from_str::<SynopticPage>(&text) {
                            zone_allowed(&user.allowed_zones, &page.zones)
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    if allowed {
                        names.push(stem.to_owned());
                    }
                }
            }
        }
    }
    names.sort();
    Json(names).into_response()
}

/// Una pagina per il navigatore: id e nome.
#[derive(serde::Serialize)]
struct PaginaNav {
    id: String,
    name: String,
}

#[derive(serde::Serialize)]
struct PagesNav {
    pages: Vec<PaginaNav>,
    tree: Vec<hmi_core::PageTreeNode>,
    /// The home page of the project: «back» of a navigator with
    /// `nav_source: drill` on a top group opens it (13-12-2026).
    #[serde(skip_serializing_if = "Option::is_none")]
    home: Option<String>,
}

/// `GET /api/pages/nav` — le pagine sinottiche visibili all'utente (id e nome,
/// per nome di file) e l'albero delle pagine del progetto. Serve al viewer LVGL,
/// che legge una pagina per volta e con `GET /api/synoptics` avrebbe solo i nomi
/// dei file: senza gli id un navigatore di pagine non saprebbe dove portare.
/// L'albero è quello **grezzo** di `page_layout`: lo riconcilia chi lo legge
/// (`hmi_core::page_tree::riconcilia`), come l'editor.
async fn pages_nav(
    State(s): State<AppState>,
    axum::extract::Extension(user): axum::extract::Extension<AuthUser>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    let mut pages: Vec<(String, PaginaNav)> = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            let Ok(text) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            let Ok(page) = serde_yaml::from_str::<SynopticPage>(&text) else {
                continue;
            };
            // Una pagina-finestra (P1) si apre solo da un bottone: nei navigatori
            // del pannello non deve comparire.
            if page.finestra.is_some() {
                continue;
            }
            if zone_allowed(&user.allowed_zones, &page.zones) {
                pages.push((
                    stem,
                    PaginaNav {
                        id: page.id,
                        name: page.name,
                    },
                ));
            }
        }
    }
    pages.sort_by(|a, b| a.0.cmp(&b.0));
    let layout = hmi_core::Project::load(&project_dir)
        .ok()
        .and_then(|p| p.page_layout);
    let home = layout.as_ref().and_then(|l| l.home_page_id.clone());
    let tree = layout.and_then(|l| l.page_tree).unwrap_or_default();
    Json(PagesNav {
        pages: pages.into_iter().map(|(_, p)| p).collect(),
        tree,
        home,
    })
    .into_response()
}

#[derive(serde::Deserialize, Default)]
struct SynopticQuery {
    /// `?cornice=1`: la pagina **composta** con la sua cornice (`cornici.rs`).
    /// La chiedono i viewer; l'IDE legge la pagina com'è nel file.
    #[serde(default)]
    cornice: Option<String>,
}

async fn get_synoptic(
    State(s): State<AppState>,
    axum::extract::Extension(user): axum::extract::Extension<AuthUser>,
    Path(name): Path<String>,
    Query(q): Query<SynopticQuery>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    let path = crate::synoptic::trova_file_pagina(&dir, &name, crate::synoptic::Come::Leggere)
        .await
        .unwrap_or_else(|| dir.join(format!("{}.yaml", safe_filename(&name))));
    match tokio::fs::read_to_string(&path).await {
        Ok(text) => match serde_yaml::from_str::<SynopticPage>(&text) {
            Ok(mut page) => {
                if !zone_allowed(&user.allowed_zones, &page.zones) {
                    return StatusCode::FORBIDDEN.into_response();
                }
                // The object style of the project, for the composed page only.
                let mut object_style: Option<Option<String>> = None;
                if matches!(q.cornice.as_deref(), Some("1") | Some("true")) {
                    let progetto = hmi_core::Project::load(&project_dir).ok();
                    object_style = Some(
                        progetto
                            .as_ref()
                            .and_then(|p| p.object_style.as_ref())
                            .map(|o| o.name.clone()),
                    );
                    let predefinita = progetto
                        .as_ref()
                        .and_then(|p| p.page_layout.as_ref())
                        .and_then(|l| l.cornice_predefinita.clone());
                    let mut cornice = None;
                    if let Some(id) =
                        crate::cornici::cornice_della_pagina(&page, predefinita.as_deref())
                    {
                        // Una cornice che non c'è non rompe la pagina: si mostra
                        // senza, e il validatore lo dice.
                        if let Some(c) = leggi_cornice(&project_dir, &id).await {
                            let nome = progetto
                                .as_ref()
                                .map(|p| p.meta.name.clone())
                                .unwrap_or_default();
                            crate::cornici::componi(&mut page, &c, &nome);
                            cornice = Some(c);
                        }
                    }
                    // L'immagine dell'area attiva, sotto tutto (25-10-2026).
                    crate::cornici::sfondo_area(&mut page, cornice.as_ref());
                    // I predefiniti dei tag (30-10-2026): il web li applica da
                    // sé, il pannello LVGL no. Un viewer li riceve già messi.
                    if let Some(p) = &progetto {
                        crate::synoptic::applica_predefiniti_tag(
                            &mut page.objects,
                            &p.tags,
                            &p.types,
                        );
                        // The same for the children of the faceplates, which
                        // the panel composes by itself (defect 14 of
                        // sws-validator, 02-12-2026).
                        let mut defs = std::collections::HashMap::new();
                        for id in page.objects.iter().filter_map(|o| o.faceplate_id.clone()) {
                            if defs.contains_key(&id) {
                                continue;
                            }
                            if let Some(d) = leggi_faceplate(&project_dir, &id).await {
                                defs.insert(id, d);
                            }
                        }
                        crate::synoptic::predefiniti_dei_figli(
                            &mut page.objects,
                            &defs,
                            &p.tags,
                            &p.types,
                        );
                    }
                }
                // Q30: la versione di **questa** pagina. Le pagine sono file
                // distinti, quindi la corsa è fra due che salvano la stessa —
                // e la versione va per file, non per progetto.
                // A viewer receives the fields of the style already filled:
                // the LVGL panel has no table of its own. The frame objects
                // and the children of the grid cells are in the page by now.
                if let Some(style) = object_style {
                    if let Ok(mut v) = serde_json::to_value(&page) {
                        hmi_core::object_style::apply_page(&mut v, style.as_deref());
                        return con_versione(Json(v).into_response(), &text);
                    }
                }
                con_versione(Json(page).into_response(), &text)
            }
            Err(e) => {
                warn!("failed to parse synoptic {name}: {e}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /api/synoptics/:name/export` — returns the synoptic file as raw YAML
/// with a `Content-Disposition: attachment` header so browsers download it.
/// Same content as `/api/synoptics/:name` (the file on disk), just bytes —
/// no JSON round-trip — and Content-Type set to `application/x-yaml`.
async fn export_synoptic_yaml(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    let path = crate::synoptic::trova_file_pagina(&dir, &name, crate::synoptic::Come::Leggere)
        .await
        .unwrap_or_else(|| dir.join(format!("{}.yaml", safe_filename(&name))));
    match tokio::fs::read(&path).await {
        Ok(bytes) => {
            let filename = path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            (
                StatusCode::OK,
                [
                    (
                        header::CONTENT_TYPE,
                        "application/x-yaml; charset=utf-8".to_string(),
                    ),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{filename}\""),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `POST /api/synoptics/import` — accepts raw YAML in the request body and
/// installs it as a new page. The page's internal `id` is regenerated to
/// avoid collisions with existing pages, and the filename is derived from
/// the page's `name` (with collision handling: appending `-2`, `-3`, …).
///
/// Returns 200 + `{ id, name, filename }` on success so the editor can
/// jump to the imported page.
async fn import_synoptic_yaml(State(s): State<AppState>, body: Bytes) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        warn!("import_synoptic: cannot create synoptics dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let text = match std::str::from_utf8(&body) {
        Ok(t) => t,
        Err(_) => return (StatusCode::BAD_REQUEST, "body is not UTF-8").into_response(),
    };
    let mut page: SynopticPage = match serde_yaml::from_str(text) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("invalid synoptic YAML: {e}"),
            )
                .into_response()
        }
    };

    if crate::boot::e_pagina_di_boot(&page) {
        return (
            StatusCode::BAD_REQUEST,
            "una pagina di boot si importa con POST /api/boot-pages/import",
        )
            .into_response();
    }

    // Always allocate a fresh id so imports never collide with existing pages.
    // Format mirrors the editor's `genId()` (alphanumeric base36).
    let new_id = format!(
        "imported-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    page.id = new_id.clone();

    // Resolve a non-colliding filename. If `<name>.yaml` already exists, try
    // `<name>-2.yaml`, `<name>-3.yaml`, … and rename the page in-memory to
    // match so the human-readable label stays in sync with the file on disk.
    let base = safe_filename(&page.name);
    let mut filename = format!("{base}.yaml");
    let mut suffix = 2;
    while dir.join(&filename).exists() {
        let new_name = format!("{} ({})", page.name, suffix);
        filename = format!("{}.yaml", safe_filename(&new_name));
        if !dir.join(&filename).exists() {
            page.name = new_name;
            break;
        }
        suffix += 1;
        if suffix > 100 {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "too many name collisions",
            )
                .into_response();
        }
    }

    let yaml = match serde_yaml::to_string(&page) {
        Ok(y) => y,
        Err(e) => {
            warn!("import_synoptic: serialize: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let path = dir.join(&filename);
    if let Err(e) = tokio::fs::write(&path, yaml).await {
        warn!("import_synoptic: write {}: {e}", path.display());
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    Json(serde_json::json!({
        "id":       new_id,
        "name":     page.name,
        "filename": filename,
    }))
    .into_response()
}

/// L'`id` della pagina scritta in un file, se il file c'è e si legge.
async fn id_nel_file(path: &std::path::Path) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct IdOnly {
        id: String,
    }
    let testo = tokio::fs::read_to_string(path).await.ok()?;
    serde_yaml::from_str::<IdOnly>(&testo).ok().map(|p| p.id)
}

/// Il file in cui sta già la pagina con questo `id`, se ci sta col **nome**
/// `nome` (12-11-2026, decisione del maintainer). Un template ha
/// `Impianto.yaml` con dentro la pagina `{{t0001}}`: salvandola, il file
/// diventava `{{t0001}}.yaml`, perché il nome del file seguiva il nome della
/// pagina, che è il token. Ora il file tiene il nome con cui è nato finché la
/// pagina non viene rinominata: un nome diverso vuol dire una rinomina, e lì il
/// file segue come prima.
async fn file_della_pagina(dir: &std::path::Path, id: &str, nome: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct IdNome {
        id: String,
        #[serde(default)]
        name: String,
    }
    let mut voci = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(v)) = voci.next_entry().await {
        let f = v.file_name().to_string_lossy().into_owned();
        if !f.ends_with(".yaml") {
            continue;
        }
        let Ok(testo) = tokio::fs::read_to_string(v.path()).await else {
            continue;
        };
        if let Ok(p) = serde_yaml::from_str::<IdNome>(&testo) {
            if p.id == id {
                return (p.name == nome).then_some(f);
            }
        }
    }
    None
}

async fn save_synoptic(
    State(s): State<AppState>,
    Path(name): Path<String>,
    headers: axum::http::HeaderMap,
    Json(mut page): Json<SynopticPage>,
) -> Response {
    // Gli oggetti di una cornice composta non sono della pagina: se una pagina
    // letta con `?cornice=1` tornasse indietro, la cornice si raddoppierebbe a
    // ogni salvataggio. Si tolgono qui, dove nessun client può dimenticarlo.
    page.objects
        .retain(|o| !o.id.starts_with(crate::cornici::PREFISSO_ID));
    // Una pagina di boot vive in `boot/`, non qui: lasciarla passare la
    // farebbe vedere ai viewer, che leggono solo `synoptics/`.
    if crate::boot::e_pagina_di_boot(&page) {
        return (
            StatusCode::BAD_REQUEST,
            "una pagina di boot si salva con PUT /api/boot-pages/:name",
        )
            .into_response();
    }
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = synoptics_dir_at(&project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        warn!("cannot create synoptics dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let new_filename = match file_della_pagina(&dir, &page.id, &page.name).await {
        Some(f) => f,
        None => format!("{}.yaml", safe_filename(&name)),
    };
    let path = dir.join(&new_filename);
    // Un file con quel nome che contiene **un'altra** pagina non si sovrascrive
    // (04-11-2026): succede con un template, dove `Impianto.yaml` contiene la
    // pagina `{{t0001}}`, e una seconda pagina chiamata davvero «Impianto»
    // l'avrebbe cancellata salvando. Meglio un 409 che si legge.
    if let Some(altro) = id_nel_file(&path).await {
        if altro != page.id {
            return (
                StatusCode::CONFLICT,
                format!(
                    "il file {new_filename} contiene un'altra pagina (id {altro}): rinomina questa \
                     pagina, o salva prima l'altra"
                ),
            )
                .into_response();
        }
    }

    // Q30 per i sinottici: se la pagina su disco è cambiata da quando chi
    // salva l'ha caricata, non si sovrascrive. Una pagina che ancora non esiste
    // non ha versione, e `conflitto_di_versione` la lascia passare — creare non
    // è sovrascrivere.
    let su_disco = tokio::fs::read_to_string(&path).await.ok();
    if let Some(r) = conflitto_di_versione(
        versione_attesa(&headers).as_deref(),
        su_disco.as_deref(),
        "Questa pagina",
    ) {
        return r;
    }

    let yaml = match serde_yaml::to_string(&page) {
        Ok(y) => y,
        Err(e) => {
            warn!("serialize synoptic: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    // Atomica come `project.yaml`, e per lo stesso motivo: una pagina troncata
    // da un processo ucciso a metà scrittura non si carica più, e il progetto
    // si riapre senza quella pagina.
    if let Err(e) = scrivi_atomico(&path, yaml.as_bytes()).await {
        warn!("write {}: {e}", path.display());
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    // Remove any stale files that share this page's `id` but have a different
    // filename — left behind when the user renames a page.
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let fname = entry.file_name();
            let fname_str = fname.to_string_lossy();
            if !fname_str.ends_with(".yaml") || fname_str == new_filename.as_str() {
                continue;
            }
            // Only remove if this stale file has the same internal id.
            if let Ok(text) = tokio::fs::read_to_string(entry.path()).await {
                #[derive(serde::Deserialize)]
                struct IdOnly {
                    id: String,
                }
                if let Ok(p) = serde_yaml::from_str::<IdOnly>(&text) {
                    if p.id == page.id {
                        if let Err(e) = tokio::fs::remove_file(entry.path()).await {
                            warn!("save_synoptic: cannot remove stale {:?}: {e}", entry.path());
                        }
                    }
                }
            }
        }
    }

    // Una pagina salvata è una modifica al progetto: il viewer LVGL che la
    // sta disegnando deve rileggerla (Q20).
    signal_project_changed(&s, "synoptic");
    // La versione nuova, o il prossimo salvataggio della stessa scheda
    // prenderebbe un 409 contro se stessa.
    con_versione(StatusCode::NO_CONTENT.into_response(), &yaml)
}

/// `DELETE /api/synoptics/:name` — removes the page's YAML file from disk.
/// Without this, `deletePage`/`renamePage` in the editor were purely
/// in-memory: `list_synoptics` enumerates every `*.yaml` under `synoptics/`,
/// so a page removed only from the in-memory array reappeared on the next
/// load (project reopen, deploy zip, viewer refresh) because its file was
/// never actually removed. Same pattern as `delete_faceplate`/`delete_recipe`.
async fn delete_synoptic(State(s): State<AppState>, Path(name): Path<String>) -> StatusCode {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c,
    };
    let Some(path) = crate::synoptic::trova_file_pagina(
        &synoptics_dir_at(&project_dir),
        &name,
        crate::synoptic::Come::Cancellare,
    )
    .await
    else {
        return StatusCode::NOT_FOUND;
    };
    match tokio::fs::remove_file(&path).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::NOT_FOUND,
    }
}

// ── Faceplate endpoints ──────────────────────────────────────────────────────

// Built-in faceplates embedded at compile time — always available.
const BUILTIN_FACEPLATES: &[(&str, &str)] = &[
    (
        "motor_basic",
        include_str!("../../../assets/faceplates/motor_basic.yaml"),
    ),
    (
        "valve_basic",
        include_str!("../../../assets/faceplates/valve_basic.yaml"),
    ),
    (
        "tank_level",
        include_str!("../../../assets/faceplates/tank_level.yaml"),
    ),
];

// ── Project images ────────────────────────────────────────────────────────────
// Immagini caricate dall'utente (sfondi widget via bg_image, ecc.), salvate in
// <progetto>/images/ — cartella visibile, come history/backups/. Viaggiano col
// progetto: incluse nel bundle export/deploy, nei backup (BACKED_UP) e
// sovrascritte dal deploy (DESIGN_ARTIFACTS). Gli oggetti le referenziano con
// l'URL relativo `/api/project/images/<nome>`, servito da entrambe le porte.

pub fn images_dir_at(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("images")
}

/// Nome file sicuro + estensione riconosciuta → content-type. `None` = rifiuto.
/// Whitelist deliberata: la cartella è servita al viewer anonimo, non deve
/// poter ospitare contenuti arbitrari (html/js) caricati da un supervisor.
fn image_content_type(name: &str) -> Option<&'static str> {
    if name.is_empty() || name.len() > 128 {
        return None;
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return None;
    }
    if name.starts_with('.') || name.contains("..") {
        return None;
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

#[derive(Serialize)]
struct ProjectImageInfo {
    name: String,
    size_bytes: u64,
    /// The size in pixels, when it can be read (19-11-2026: the image library
    /// places a picture with its own proportions). PNG and JPEG from the
    /// header, SVG from `width`/`height` or the `viewBox`; GIF and WebP none.
    width: Option<u32>,
    height: Option<u32>,
}

/// The pixel size of an image file of the project, if it can be read cheaply.
fn image_dimensions(path: &std::path::Path, name: &str) -> Option<(u32, u32)> {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if ext == "svg" {
        let text = std::fs::read_to_string(path).ok()?;
        return svg_dimensions(&text);
    }
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        return None;
    }
    image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// `width`/`height` of the root `<svg>` (plain numbers or px), otherwise the
/// last two numbers of its `viewBox`.
fn svg_dimensions(text: &str) -> Option<(u32, u32)> {
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let attr = |k: &str| {
        let i = tag.find(&format!(" {k}=\""))? + k.len() + 3;
        let j = tag[i..].find('"')? + i;
        Some(&tag[i..j])
    };
    let px = |v: &str| {
        v.trim()
            .trim_end_matches("px")
            .parse::<f64>()
            .ok()
            .filter(|n| *n > 0.0)
    };
    if let (Some(w), Some(h)) = (attr("width").and_then(px), attr("height").and_then(px)) {
        return Some((w.round() as u32, h.round() as u32));
    }
    let vb: Vec<f64> = attr("viewBox")?
        .split([' ', ','])
        .filter_map(|n| n.trim().parse::<f64>().ok())
        .collect();
    match vb.as_slice() {
        [_, _, w, h] if *w > 0.0 && *h > 0.0 => Some((w.round() as u32, h.round() as u32)),
        _ => None,
    }
}

/// `GET /api/project/images` — elenco delle immagini del progetto attivo.
async fn list_project_images(State(s): State<AppState>) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let mut out: Vec<ProjectImageInfo> = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(images_dir_at(&dir)).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if image_content_type(&name).is_none() {
                continue;
            }
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            let path = entry.path();
            let n = name.clone();
            let dims = tokio::task::spawn_blocking(move || image_dimensions(&path, &n))
                .await
                .ok()
                .flatten();
            out.push(ProjectImageInfo {
                name,
                size_bytes: size,
                width: dims.map(|d| d.0),
                height: dims.map(|d| d.1),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Json(out).into_response()
}

/// `GET /api/project/images/:name` — serve il file. Anche sul viewer: i
/// sinottici che referenziano un'immagine devono poterla mostrare all'operatore
/// anonimo esattamente come mostrano le pagine.
/// `?w=&h=`: the image at that size (`sized_image`), for a panel that draws it
/// exactly there. Without them, the file as it is.
#[derive(Deserialize)]
struct ImageSize {
    w: Option<u32>,
    h: Option<u32>,
    /// `contain`: inside the size, proportions kept (a photo in a symbol).
    fit: Option<String>,
}

async fn get_project_image(
    State(s): State<AppState>,
    Path(name): Path<String>,
    Query(size): Query<ImageSize>,
) -> Response {
    let Some(ctype) = image_content_type(&name) else {
        return (StatusCode::BAD_REQUEST, "nome immagine non valido").into_response();
    };
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    if let (Some(w), Some(h)) = (size.w, size.h) {
        let ok = |v: u32| (1..=crate::sized_image::MAX_SIDE).contains(&v);
        if crate::sized_image::resizable(&name) && ok(w) && ok(h) {
            let original = images_dir_at(&dir).join(&name);
            let cache = crate::sized_image::cache_dir(&s.config_dir);
            let fit = crate::sized_image::Fit::parse(size.fit.as_deref());
            let ctype = crate::sized_image::content_type(&original, fit);
            let made = tokio::task::spawn_blocking(move || {
                crate::sized_image::sized(&cache, &original, w, h, fit)
            })
            .await;
            return match made {
                Ok(Ok(bytes)) => Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, ctype)
                    .header(header::CACHE_CONTROL, "max-age=60")
                    .body(Body::from(bytes))
                    .unwrap(),
                Ok(Err(e)) => {
                    tracing::warn!("image {name} at {w}x{h}: {e}");
                    (StatusCode::NOT_FOUND, "immagine non trovata").into_response()
                }
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            };
        }
    }
    match tokio::fs::read(images_dir_at(&dir).join(&name)).await {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, ctype)
            // Cacheabile a breve: i canvas le richiedono a ogni render della
            // pagina; il nome resta stabile, chi la sostituisce ricarica.
            .header(header::CACHE_CONTROL, "max-age=60")
            .body(Body::from(bytes))
            .unwrap(),
        Err(_) => (StatusCode::NOT_FOUND, "immagine non trovata").into_response(),
    }
}

#[derive(Deserialize)]
struct UploadOptions {
    /// `1` or `true`: an image with the same name is replaced. Without it the
    /// upload answers 409 (19-11-2026: a file with the same name was
    /// overwritten without a word, and every object using it changed).
    replace: Option<String>,
}

/// `POST /api/project/images/:name` — upload (corpo raw). Supervisor+.
async fn upload_project_image(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(name): Path<String>,
    Query(opts): Query<UploadOptions>,
    body: Bytes,
) -> Response {
    if image_content_type(&name).is_none() {
        return (
            StatusCode::BAD_REQUEST,
            "nome non valido: solo lettere/numeri/._- ed estensioni png, jpg, jpeg, gif, svg, webp",
        )
            .into_response();
    }
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "file vuoto").into_response();
    }
    if body.len() > MAX_IMAGE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            format!(
                "immagine troppo grande ({} KB, max {} KB)",
                body.len() / 1024,
                MAX_IMAGE_BYTES / 1024
            ),
        )
            .into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let images = images_dir_at(&dir);
    if let Err(e) = tokio::fs::create_dir_all(&images).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("mkdir images: {e}"),
        )
            .into_response();
    }
    let replace = matches!(opts.replace.as_deref(), Some("1" | "true"));
    if !replace
        && tokio::fs::try_exists(images.join(&name))
            .await
            .unwrap_or(false)
    {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "exists": true, "name": name })),
        )
            .into_response();
    }
    if let Err(e) = tokio::fs::write(images.join(&name), &body).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("scrittura fallita: {e}"),
        )
            .into_response();
    }
    s.audit.log(
        "project.image_upload",
        Some(user.username),
        serde_json::json!({
            "name": name, "size_bytes": body.len(),
        }),
    );
    Json(serde_json::json!({ "name": name, "url": format!("/api/project/images/{name}") }))
        .into_response()
}

#[derive(Deserialize)]
struct RenameImage {
    to: String,
}

/// `POST /api/project/images/:name/rename` `{ "to": … }` — the file only; the
/// IDE rewrites the objects that use it (19-11-2026, the image library).
/// Supervisor+. 404 if it doesn't exist, 409 if `to` does.
async fn rename_project_image(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(name): Path<String>,
    Json(body): Json<RenameImage>,
) -> Response {
    if image_content_type(&name).is_none() || image_content_type(&body.to).is_none() {
        return (
            StatusCode::BAD_REQUEST,
            "nome non valido: solo lettere/numeri/._- ed estensioni png, jpg, jpeg, gif, svg, webp",
        )
            .into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let images = images_dir_at(&dir);
    if !tokio::fs::try_exists(images.join(&name))
        .await
        .unwrap_or(false)
    {
        return (StatusCode::NOT_FOUND, "immagine non trovata").into_response();
    }
    if name != body.to
        && tokio::fs::try_exists(images.join(&body.to))
            .await
            .unwrap_or(false)
    {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "exists": true, "name": body.to })),
        )
            .into_response();
    }
    if let Err(e) = tokio::fs::rename(images.join(&name), images.join(&body.to)).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("rename: {e}")).into_response();
    }
    s.audit.log(
        "project.image_rename",
        Some(user.username),
        serde_json::json!({ "from": name, "to": body.to }),
    );
    Json(serde_json::json!({ "name": body.to, "url": format!("/api/project/images/{}", body.to) }))
        .into_response()
}

/// `DELETE /api/project/images/:name` — rimozione. Supervisor+.
async fn delete_project_image(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(name): Path<String>,
) -> Response {
    if image_content_type(&name).is_none() {
        return (StatusCode::BAD_REQUEST, "nome immagine non valido").into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    match tokio::fs::remove_file(images_dir_at(&dir).join(&name)).await {
        Ok(()) => {
            s.audit.log(
                "project.image_delete",
                Some(user.username),
                serde_json::json!({ "name": name }),
            );
            StatusCode::NO_CONTENT.into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "immagine non trovata").into_response(),
    }
}

fn faceplates_dir_at(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("faceplates")
}

#[derive(Deserialize)]
struct ElencoFaceplateQuery {
    /// `?dettagli=1`: per ogni faceplate anche se è predefinito e se il
    /// progetto ne ha una versione sua. Senza, l'elenco di id di sempre — lo
    /// leggono il viewer e il pannello.
    #[serde(default)]
    dettagli: Option<String>,
}

/// Un faceplate nell'elenco con i dettagli (29-10-2026): all'IDE serve sapere
/// quali sono predefiniti — si ripristinano, non si eliminano — e quali di
/// quelli il progetto ha personalizzato.
#[derive(Debug, PartialEq, Serialize)]
struct FaceplateInElenco {
    id: String,
    predefinito: bool,
    personalizzato: bool,
}

/// L'elenco con i dettagli, dai file che il progetto ha in `faceplates/`:
/// quelli più i predefiniti, in ordine di id.
fn elenco_faceplate(su_disco: &std::collections::HashSet<String>) -> Vec<FaceplateInElenco> {
    let mut ids: std::collections::BTreeSet<String> = su_disco.iter().cloned().collect();
    ids.extend(BUILTIN_FACEPLATES.iter().map(|(id, _)| id.to_string()));
    ids.into_iter()
        .map(|id| {
            let predefinito = testo_builtin_faceplate(&id).is_some();
            let personalizzato = predefinito && su_disco.contains(&id);
            FaceplateInElenco {
                id,
                predefinito,
                personalizzato,
            }
        })
        .collect()
}

async fn list_faceplates(
    State(s): State<AppState>,
    Query(q): Query<ElencoFaceplateQuery>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = faceplates_dir_at(&project_dir);
    let mut su_disco: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("yaml") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    su_disco.insert(stem.to_owned());
                }
            }
        }
    }
    let elenco = elenco_faceplate(&su_disco);
    if q.dettagli.is_some() {
        return Json(elenco).into_response();
    }
    Json(elenco.into_iter().map(|f| f.id).collect::<Vec<String>>()).into_response()
}

/// Tutti i faceplate che una pagina di questo progetto può usare: quelli in
/// `faceplates/` e i predefiniti del runtime (il file del progetto vince), con
/// accanto se è predefinito. Per l'assistente (`leggi_faceplate`, `valida`).
pub(crate) async fn faceplate_disponibili(
    project_dir: &std::path::Path,
) -> Vec<(FaceplateDef, bool)> {
    let mut out: std::collections::BTreeMap<String, (FaceplateDef, bool)> = Default::default();
    for (id, yaml) in BUILTIN_FACEPLATES {
        if let Ok(fp) = serde_yaml::from_str::<FaceplateDef>(yaml) {
            out.insert(id.to_string(), (fp, true));
        }
    }
    if let Ok(mut entries) = tokio::fs::read_dir(faceplates_dir_at(project_dir)).await {
        while let Ok(Some(e)) = entries.next_entry().await {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("yaml") {
                continue;
            }
            if let Ok(testo) = tokio::fs::read_to_string(&path).await {
                if let Ok(fp) = serde_yaml::from_str::<FaceplateDef>(&testo) {
                    let predefinito = testo_builtin_faceplate(&fp.id).is_some();
                    out.insert(fp.id.clone(), (fp, predefinito));
                }
            }
        }
    }
    out.into_values().collect()
}

/// Il testo di un faceplate builtin, se `id` è uno di loro.
fn testo_builtin_faceplate(id: &str) -> Option<&'static str> {
    BUILTIN_FACEPLATES
        .iter()
        .find(|(bid, _)| *bid == id)
        .map(|(_, yaml)| *yaml)
}

/// A faceplate definition: the project file, else the builtin one. `None`
/// when there is none or it does not parse.
async fn leggi_faceplate(project_dir: &std::path::Path, id: &str) -> Option<FaceplateDef> {
    let path = faceplates_dir_at(project_dir).join(format!("{}.yaml", safe_filename(id)));
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(t) => t,
        Err(_) => testo_builtin_faceplate(id)?.to_string(),
    };
    serde_yaml::from_str(&text).ok()
}

async fn get_faceplate(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let path = faceplates_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    // Project-specific faceplate wins over built-in.
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(t) => t,
        Err(_) => {
            // Fall back to built-in.
            match testo_builtin_faceplate(&id) {
                Some(yaml) => yaml.to_string(),
                None => return StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    match serde_yaml::from_str::<FaceplateDef>(&text) {
        // Q30: la versione di questo faceplate, dal testo appena letto.
        Ok(fp) => con_versione(Json(fp).into_response(), &text),
        Err(e) => {
            warn!("failed to parse faceplate {id}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn save_faceplate(
    State(s): State<AppState>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Json(mut fp): Json<FaceplateDef>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = faceplates_dir_at(&project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        warn!("cannot create faceplates dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    fp.id = id.clone();
    let path = dir.join(format!("{}.yaml", safe_filename(&id)));
    // Q30, stesso meccanismo dei sinottici: un file per entità, e la corsa è
    // fra due che salvano lo stesso.
    let su_disco = tokio::fs::read_to_string(&path).await.ok();
    // Un faceplate builtin non ha file nel progetto finché qualcuno non lo
    // personalizza: la GET risponde col testo builtin e la sua versione, e
    // quella è la versione su cui il client sta lavorando. Confrontarla col
    // file assente rifiutava con un 409 **ogni** prima personalizzazione di un
    // builtin (misurato il 25-09-2026 su «Tank Level» del template).
    let base = su_disco.as_deref().or_else(|| testo_builtin_faceplate(&id));
    if let Some(r) = conflitto_di_versione(
        versione_attesa(&headers).as_deref(),
        base,
        "Questo faceplate",
    ) {
        return r;
    }
    match serde_yaml::to_string(&fp) {
        Ok(yaml) => match scrivi_atomico(&path, yaml.as_bytes()).await {
            Ok(()) => con_versione(StatusCode::NO_CONTENT.into_response(), &yaml),
            Err(e) => {
                warn!("cannot write faceplate {id}: {e}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
        Err(e) => {
            warn!("cannot serialize faceplate {id}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn delete_faceplate(State(s): State<AppState>, Path(id): Path<String>) -> StatusCode {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c,
    };
    let path = faceplates_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    match tokio::fs::remove_file(&path).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::NOT_FOUND,
    }
}

// ── Cornici di pagina ─────────────────────────────────────────────────────────

pub fn cornici_dir_at(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("cornici")
}

/// Una cornice dal disco, se c'è e si legge.
async fn leggi_cornice(project_dir: &std::path::Path, id: &str) -> Option<crate::cornici::Cornice> {
    let path = cornici_dir_at(project_dir).join(format!("{}.yaml", safe_filename(id)));
    let text = tokio::fs::read_to_string(&path).await.ok()?;
    match serde_yaml::from_str(&text) {
        Ok(c) => Some(c),
        Err(e) => {
            warn!("cornice {id} illeggibile: {e}");
            None
        }
    }
}

/// `GET /api/cornici` — `[{id, nome, larghezza, altezza}]`, in ordine di id.
async fn list_cornici(State(s): State<AppState>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let mut out = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(cornici_dir_at(&project_dir)).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                continue;
            }
            let Ok(text) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            match serde_yaml::from_str::<crate::cornici::Cornice>(&text) {
                Ok(c) => out.push(serde_json::json!({
                    "id": c.id, "nome": c.nome, "larghezza": c.larghezza, "altezza": c.altezza,
                })),
                Err(e) => warn!("cornice {} illeggibile: {e}", path.display()),
            }
        }
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Json(out).into_response()
}

async fn get_cornice(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let path = cornici_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    let Ok(text) = tokio::fs::read_to_string(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match serde_yaml::from_str::<crate::cornici::Cornice>(&text) {
        Ok(c) => con_versione(Json(c).into_response(), &text),
        Err(e) => {
            warn!("cornice {id} illeggibile: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn save_cornice(
    State(s): State<AppState>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Json(mut c): Json<crate::cornici::Cornice>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = cornici_dir_at(&project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        warn!("cannot create cornici dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    c.id = id.clone();
    // Un oggetto con il prefisso è il riflesso di una composizione finito in un
    // salvataggio: non appartiene alla cornice, toglierlo evita il raddoppio.
    c.oggetti
        .retain(|o| !o.id.starts_with(crate::cornici::PREFISSO_ID));
    let path = dir.join(format!("{}.yaml", safe_filename(&id)));
    let su_disco = tokio::fs::read_to_string(&path).await.ok();
    if let Some(r) = conflitto_di_versione(
        versione_attesa(&headers).as_deref(),
        su_disco.as_deref(),
        "Questa cornice",
    ) {
        return r;
    }
    match serde_yaml::to_string(&c) {
        Ok(yaml) => match scrivi_atomico(&path, yaml.as_bytes()).await {
            Ok(()) => {
                // Le pagine che la usano cambiano aspetto: i viewer ricaricano.
                signal_project_changed(&s, "cornice");
                con_versione(StatusCode::NO_CONTENT.into_response(), &yaml)
            }
            Err(e) => {
                warn!("cannot write cornice {id}: {e}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
        Err(e) => {
            warn!("cannot serialize cornice {id}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn delete_cornice(State(s): State<AppState>, Path(id): Path<String>) -> StatusCode {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c,
    };
    let path = cornici_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    match tokio::fs::remove_file(&path).await {
        Ok(()) => {
            signal_project_changed(&s, "cornice");
            StatusCode::NO_CONTENT
        }
        Err(_) => StatusCode::NOT_FOUND,
    }
}

// ── Recipes ───────────────────────────────────────────────────────────────────

fn recipes_dir_at(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("recipes")
}

async fn list_recipes(State(s): State<AppState>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = recipes_dir_at(&project_dir);
    let mut recipes: Vec<serde_json::Value> = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("yaml") {
                if let Ok(text) = tokio::fs::read_to_string(&path).await {
                    if let Ok(r) = serde_yaml::from_str::<RecipeDef>(&text) {
                        recipes.push(serde_json::json!({
                            "id": r.id,
                            "name": r.name,
                            "setpoints_count": r.setpoints.len()
                        }));
                    }
                }
            }
        }
    }
    recipes.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Json(recipes).into_response()
}

async fn get_recipe(State(s): State<AppState>, Path(id): Path<String>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let path = recipes_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    match tokio::fs::read_to_string(&path).await {
        Err(_) => StatusCode::NOT_FOUND.into_response(),
        Ok(text) => match serde_yaml::from_str::<RecipeDef>(&text) {
            // Q30: la versione di questa ricetta.
            Ok(r) => con_versione(Json(r).into_response(), &text),
            Err(e) => {
                warn!("failed to parse recipe {id}: {e}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
    }
}

async fn save_recipe(
    State(s): State<AppState>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Json(mut recipe): Json<RecipeDef>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let dir = recipes_dir_at(&project_dir);
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        warn!("cannot create recipes dir: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    recipe.id = id.clone();
    let path = dir.join(format!("{}.yaml", safe_filename(&id)));
    // Q30, come sinottici e faceplate.
    let su_disco = tokio::fs::read_to_string(&path).await.ok();
    if let Some(r) = conflitto_di_versione(
        versione_attesa(&headers).as_deref(),
        su_disco.as_deref(),
        "Questa ricetta",
    ) {
        return r;
    }
    match serde_yaml::to_string(&recipe) {
        Ok(yaml) => match scrivi_atomico(&path, yaml.as_bytes()).await {
            Ok(()) => con_versione(StatusCode::NO_CONTENT.into_response(), &yaml),
            Err(e) => {
                warn!("cannot write recipe {id}: {e}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
        Err(e) => {
            warn!("cannot serialize recipe {id}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn delete_recipe(State(s): State<AppState>, Path(id): Path<String>) -> StatusCode {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c,
    };
    let path = recipes_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    match tokio::fs::remove_file(&path).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::NOT_FOUND,
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct ApplyRecipeBody {
    #[serde(default = "default_applied_by")]
    applied_by: String,
}
fn default_applied_by() -> String {
    "operator".to_string()
}

async fn apply_recipe(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    Json(body): Json<ApplyRecipeBody>,
) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let path = recipes_dir_at(&project_dir).join(format!("{}.yaml", safe_filename(&id)));
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(t) => t,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let recipe = match serde_yaml::from_str::<RecipeDef>(&text) {
        Ok(r) => r,
        Err(e) => {
            warn!("recipe parse error {id}: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    // Q17 — la soglia per-tag vale anche qui, come su PUT e WS (F3.1), e
    // vale ALL-OR-NOTHING: il ruolo di ogni setpoint è conoscibile prima di
    // toccare l'impianto, e applicare mezza ricetta è peggio che rifiutarla.
    // (Gli errori di *runtime* — tipo, canale chiuso — restano per-setpoint
    // più sotto: quelli prima non si possono sapere.)
    let mut vietati: Vec<String> = Vec::new();
    for sp in &recipe.setpoints {
        if !tag_write_allowed(&s.db, &sp.tag, user.role).await {
            vietati.push(sp.tag.clone());
        }
    }
    if !vietati.is_empty() {
        s.audit.log(
            "recipe.apply_denied",
            Some(user.username),
            serde_json::json!({
                "recipe": recipe.id, "role": user.role.as_str(), "tags": vietati,
            }),
        );
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({
            "error": format!("la ricetta «{}» scrive tag sopra il tuo ruolo ({}) — nessun setpoint applicato", recipe.id, user.role.as_str()),
            "denied": vietati,
        }))).into_response();
    }

    let mut applied = 0usize;
    let mut errors: Vec<String> = Vec::new();
    for sp in &recipe.setpoints {
        let tv = match json_to_tag_value(&sp.value) {
            Some(v) => v,
            None => {
                errors.push(format!("{}: unsupported value type", sp.tag));
                continue;
            }
        };
        // Q27: le ricette sono un percorso di scrittura utente come gli altri.
        let tv = match s.db.coerce_for_write(&sp.tag, tv).await {
            Ok(v) => v,
            Err(msg) => {
                errors.push(msg);
                continue;
            }
        };
        let raw = s.db.scale_to_raw(&sp.tag, tv.clone()).await;
        match s.bus.write(&sp.tag, raw).await {
            Ok(()) => applied += 1,
            Err(WriteError::NoWriter(_)) => {
                s.db.set(sp.tag.clone(), tv, TagQuality::Good).await;
                applied += 1;
            }
            Err(e) => errors.push(format!("{}: {e}", sp.tag)),
        }
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    s.recipe_log.write().await.push(RecipeApplyEvent {
        recipe_id: recipe.id.clone(),
        recipe_name: recipe.name.clone(),
        ts_ms: now,
        applied_by: body.applied_by.clone(),
        setpoints_count: applied,
    });
    // Q17 — lo storico ricette tiene l'`applied_by` del body (campo libero,
    // «chi era al pannello»); la verità firmata sta nell'audit hash-chained,
    // dove prima l'apply non lasciava traccia — unico percorso di scrittura
    // senza. `errors` qui è il conteggio dei setpoint falliti a runtime.
    s.audit.log(
        "recipe.apply",
        Some(user.username),
        serde_json::json!({
            "recipe": recipe.id, "applied": applied,
            "total": recipe.setpoints.len(), "errors": errors.len(),
            "applied_by": body.applied_by,
        }),
    );

    Json(serde_json::json!({
        "recipe_id": recipe.id,
        "applied": applied,
        "total": recipe.setpoints.len(),
        "errors": errors,
        "applied_by": body.applied_by,
        "ts_ms": now,
    }))
    .into_response()
}

async fn get_recipe_history(State(s): State<AppState>) -> impl IntoResponse {
    let mut events: Vec<RecipeApplyEvent> = s.recipe_log.read().await.clone();
    events.sort_by(|a, b| b.ts_ms.cmp(&a.ts_ms));
    Json(events)
}

fn json_to_tag_value(v: &serde_json::Value) -> Option<TagValue> {
    match v {
        serde_json::Value::Bool(b) => Some(TagValue::Bool(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(TagValue::Int(i))
            } else {
                n.as_f64().map(TagValue::Float)
            }
        }
        serde_json::Value::String(s) => Some(TagValue::Str(s.clone())),
        // Fase 1d: una ricetta può portare il valore di un array o di una
        // struttura intera. `null` resta fuori: non è un valore, è l'assenza.
        serde_json::Value::Array(a) => a
            .iter()
            .map(json_to_tag_value)
            .collect::<Option<Vec<_>>>()
            .map(TagValue::Array),
        serde_json::Value::Object(m) => m
            .iter()
            .map(|(k, v)| json_to_tag_value(v).map(|tv| (k.clone(), tv)))
            .collect::<Option<std::collections::BTreeMap<_, _>>>()
            .map(TagValue::Struct),
        serde_json::Value::Null => None,
    }
}

// ── WebSocket (T-16 delta batching + T-17 per-page subscription) ─────────────
//
// Protocol v2 (from this commit):
//   Client → Server:
//     {type:"subscribe", tags:["id1","id2",...]}  — ["*"] or [] = all tags
//     {type:"write", tag, value, req_id?}           — Operator+ only
//
//   Server → Client:
//     {type:"snapshot", tags:[{id,value,quality,ts}], seq:N}  — on connect or re-subscribe
//     {type:"delta",   changed:[{id,value,quality,ts}], seq:N} — batched updates (≤50ms window)
//     {type:"ack",     tag, ok, req_id?, error?}               — write response

/// Inbound message frame for `/ws/tags`.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum InboundMsg {
    Write {
        tag: String,
        value: TagValue,
        #[serde(default)]
        req_id: Option<String>,
    },
    /// Replace the subscription filter. ["*"] or empty = all tags (default).
    Subscribe {
        tags: Vec<String>,
        /// Fase 1d: `true` = mandami le **radici** composite intere invece
        /// delle foglie. Assente o `false` = foglie, che è il default perché
        /// questi frame sono tipizzati e una sola voce composita farebbe
        /// perdere l'intero pacchetto ai client che non se l'aspettano — il
        /// viewer LVGL fra questi.
        #[serde(default)]
        composito: bool,
    },
}

#[derive(serde::Serialize)]
struct WsTagEntry<'a> {
    id: &'a str,
    value: &'a TagValue,
    quality: &'a TagQuality,
    ts: u64,
}

#[derive(serde::Serialize)]
struct WsSnapshotMsg<'a> {
    #[serde(rename = "type")]
    ty: &'static str,
    tags: Vec<WsTagEntry<'a>>,
    seq: u64,
}

#[derive(serde::Serialize)]
struct WsDeltaMsg<'a> {
    #[serde(rename = "type")]
    ty: &'static str,
    changed: Vec<WsTagEntry<'a>>,
    seq: u64,
}

#[derive(serde::Serialize)]
struct WriteAck {
    #[serde(rename = "type")]
    ty: &'static str,
    req_id: Option<String>,
    tag: String,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Segnala che il PROGETTO è cambiato: chi guarda una pagina deve rileggerla.
///
/// Da chiamare dove il progetto viene sostituito o modificato sul disco, non a
/// ogni scrittura di tag — quelle viaggiano già come delta su `/ws/tags` e non
/// richiedono di ridisegnare niente.
pub fn signal_project_changed(s: &AppState, what: &str) {
    s.project_epoch.send_modify(|e| *e = e.wrapping_add(1));
    tracing::debug!(what, "progetto cambiato: notificati i viewer connessi");

    // Q25: il progetto dichiara quale motore vuole a schermo, e il pezzo lato
    // host lo legge da un file. Si aggiorna qui perché questo è l'unico punto
    // per cui passa ogni sostituzione del progetto — apertura, import,
    // ripristino di backup — invece di ripetere la stessa chiamata in tre
    // gestori che possono divergere.
    //
    // In un task a parte: questa funzione è sincrona e viene chiamata da
    // gestori che hanno già risposto o stanno per farlo. Far aspettare una
    // risposta HTTP per una lettura di file e un confronto sarebbe pagare due
    // volte per niente, e un errore qui non deve poter far fallire il
    // salvataggio che l'ha provocata.
    let config_dir = s.config_dir.clone();
    let project_dir = s.project_dir.clone();
    let what = what.to_string();
    let ide_only = s.ide_only;
    tokio::spawn(async move {
        match project_dir.read().await.clone() {
            Some(dir) => {
                // Fase 4 (29-09-2026): il runtime commuta lo schermo da sé. Mai
                // da un'istanza IDE, che non ha uno schermo di pannello.
                if !ide_only {
                    let motivo = match what.as_str() {
                        "open" | "import" | "restore" | "hot" => {
                            crate::display_target::Motivo::Progetto
                        }
                        _ => crate::display_target::Motivo::Modifica,
                    };
                    crate::display_target::publish(&config_dir, &dir, motivo).await;
                }
                // T-72 F5: anche l'immagine di boot abilitata dal progetto.
                crate::boot_image::publish(
                    &config_dir,
                    &dir,
                    crate::boot_image::Occasione::Modifica,
                )
                .await;
                crate::control_panel::enforce_project(&config_dir, &dir).await;
                // The page backgrounds at the panel's size, ahead of the first
                // visit (plan 2026-11-14-sfondi-alla-misura). Not on an IDE
                // instance: no panel asks it for them.
                if !ide_only {
                    let config = config_dir.as_ref().clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::sized_image::prepare(&dir, &config)
                    })
                    .await;
                }
            }
            // Non un `if let` muto: senza questa riga il caso «nessun progetto
            // attivo» era indistinguibile da «pubblicato correttamente», ed è
            // costato una diagnosi. Su un dispositivo appena installato il
            // segnale di apertura arrivava prima che la directory attiva fosse
            // impostata, quindi qui non c'era niente da leggere e il pannello
            // non commutava — senza che nulla lo dicesse.
            None => tracing::warn!(
                what,
                "display-target non aggiornato: nessun progetto attivo al momento del segnale"
            ),
        }
    });
}

async fn ws_tags_handler(
    ws: WebSocketUpgrade,
    State(s): State<AppState>,
    axum::Extension(user): axum::Extension<AuthUser>,
    // Il token viaggia come `?token=…` nell'URL del socket, perché un browser
    // non può mettere intestazioni su una WebSocket (`editor/src/ws/wsUrl.ts`).
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    da: Provenienza,
) -> impl IntoResponse {
    // From outside the panel's networks the user must keep its «Remote
    // access» while the socket lives, not only at the handshake (phase L1 of
    // the remote link): turning the flag off stops the commands at once, and
    // the values within `INTERVALLO_GUARDIA_DA_FUORI`.
    let dal_cloud = da.dal_cloud;
    let guardia = GuardiaDaFuori::per_il_socket(&s, &uri, &headers, da).await;
    let epoch_rx = s.project_epoch.subscribe();
    // A client that is not a browser can send it as on the REST routes: it
    // must be re-read at every write all the same (CRA session 3). The cloud
    // user of the remote screen (phase L2) has no panel session: a token the
    // browser kept (expired, or it would have won) is not re-read, and every
    // write goes as `cloud:<name>` with the role of the handshake.
    let token = if dal_cloud {
        None
    } else {
        token_del_socket(&uri, &headers)
    };
    // Whoever must change the password reads but does not command, from the
    // handshake on (D17), not only once a token is re-read.
    let handshake = if user.must_change_password {
        Role::Viewer
    } else {
        user.role
    };
    let stato = s.clone();
    let handshake_user = user.username;
    ws.on_upgrade(move |socket| {
        handle_ws(
            socket,
            s.db,
            s.bus,
            handshake,
            epoch_rx,
            stato,
            token,
            handshake_user,
            guardia,
        )
    })
}

/// Il ruolo **adesso**, non quello catturato all'handshake (22-10-2026, piano
/// `docs/archive/2026-10-22-sessione-che-non-sopravvive-al-deploy.md`).
///
/// Il socket dei tag teneva il `Role` preso al momento della connessione e non
/// lo rileggeva più. Un deploy non chiude il socket — manda
/// `{"type":"project_changed"}`, che nel client non ha nessun gestore — quindi
/// i comandi continuavano a passare con privilegi che il server non
/// riconosceva più via HTTP. È l'unico difetto di questa serie che non è
/// comodità.
///
/// Costa una lettura da una mappa in memoria per messaggio: niente, rispetto
/// alla scrittura del tag che segue. Senza token si ripiega sul ruolo
/// dell'handshake, che è il caso del runtime senza utenti.
#[cfg(test)]
async fn ruolo_adesso(s: &AppState, token: Option<&String>, handshake: Role) -> Role {
    writer_now(s, token, handshake, "").await.0
}

/// The role **and the name** of whoever writes on the tag socket, re-read at
/// every write like [`ruolo_adesso`]. The name goes to the audit log: until
/// rc.30 the socket wrote no row at all, while the manual says every tag write
/// ends up there (collaudo on the PLX800, 23-11-2026). Without a token the
/// handshake's name is kept (`handshake_user`); with a token that is no longer
/// valid the writer is anonymous.
async fn writer_now(
    s: &AppState,
    token: Option<&String>,
    handshake: Role,
    handshake_user: &str,
) -> (Role, String) {
    let Some(tok) = token else {
        return (handshake, handshake_user.to_string());
    };
    match valida_utente_dispositivo(s, tok).await {
        // Chi deve ancora cambiare la password vede ma non comanda (03-11-2026,
        // tutorial T11): le API REST lo fermano con `require_password_changed`,
        // ma il socket dei tag lasciava scrivere un Operator al primo accesso.
        Some(u) if u.must_change_password => (Role::Viewer, u.username),
        Some(u) => (u.role, u.username),
        // Token non più valido: anonimo, come fa `optional_auth` sulle rotte
        // HTTP. Non è un errore di protocollo, è una sessione finita.
        None => (Role::Viewer, String::new()),
    }
}

/// From outside the panel's networks: may the session `token` still write?
/// Only a user with «Remote access» (or the Admin of the pairing), read now.
async fn scrive_da_fuori(s: &AppState, token: Option<&String>) -> bool {
    match token {
        Some(t) => matches!(
            valida_utente_dispositivo_con_accesso(s, t).await,
            Some((_, true))
        ),
        None => false,
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_ws(
    socket: WebSocket,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    role: Role,
    mut epoch_rx: tokio::sync::watch::Receiver<u64>,
    stato: AppState,
    token: Option<String>,
    handshake_user: String,
    guardia: GuardiaDaFuori,
) {
    use futures_util::{SinkExt, StreamExt};
    use std::collections::{HashMap, HashSet};

    let (mut ws_tx, mut ws_rx) = socket.split();
    let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<Message>(64);
    // The audit rows of this socket's writes (rc.30): one per write, gathered
    // per tag and bounded per socket — see `ws_audit.rs`.
    let ws_audit = crate::ws_audit::WsAudit::start(stato.audit.clone());

    // Sequence counter (per-connection monotonic).
    let mut seq: u64 = 0;

    // Helper: build + send snapshot for the current subscription.
    let send_snapshot = |sub: &Option<HashSet<String>>,
                         snapshot: Vec<(TagId, TagState)>,
                         seq: u64,
                         tx: &tokio::sync::mpsc::Sender<Message>| {
        let tags: Vec<_> = snapshot
            .iter()
            .filter(|(id, _)| sub.as_ref().is_none_or(|s| s.contains(id)))
            .map(|(id, st)| (id.clone(), st.clone()))
            .collect();
        let entries: Vec<WsTagEntry> = tags
            .iter()
            .map(|(id, st)| WsTagEntry {
                id,
                value: &st.value,
                quality: &st.quality,
                ts: st.timestamp_ms,
            })
            .collect();
        let msg = WsSnapshotMsg {
            ty: "snapshot",
            tags: entries,
            seq,
        };
        if let Ok(text) = serde_json::to_string(&msg) {
            let _ = tx.try_send(Message::Text(text));
        }
    };

    // Initial snapshot. Espanso in foglie: è il default del filo (Fase 1d),
    // e finché nessuno chiede `composito` resta così.
    let snapshot = db.snapshot_foglie().await;
    {
        let entries: Vec<_> = snapshot
            .iter()
            .map(|(id, st)| (id.clone(), st.clone()))
            .collect();
        let ws_entries: Vec<WsTagEntry> = entries
            .iter()
            .map(|(id, st)| WsTagEntry {
                id,
                value: &st.value,
                quality: &st.quality,
                ts: st.timestamp_ms,
            })
            .collect();
        let msg = WsSnapshotMsg {
            ty: "snapshot",
            tags: ws_entries,
            seq,
        };
        if let Ok(text) = serde_json::to_string(&msg) {
            if out_tx.send(Message::Text(text)).await.is_err() {
                return;
            }
        }
    }

    // Forwarder: pumps mpsc → socket.
    let forward_task = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    // Delta batcher: collects incoming tag updates into a 50ms window,
    // then flushes as one delta frame.
    let mut rx = db.subscribe();
    let broadcast_tx = out_tx.clone();

    // pending accumulator: id → latest state within the current window.
    let mut pending: HashMap<String, TagState> = HashMap::new();
    let flush_interval = std::time::Duration::from_millis(50);
    let mut flush_tick = tokio::time::interval(flush_interval);
    flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // subscription_rx: notified when the subscription changes so the batcher
    // can use the current filter. We share it via an atomic-guarded cell.
    use std::sync::Arc as StdArc;
    // Fase 1d: il client vuole le radici composite intere? Un flag, condiviso
    // col batcher come `sub_cell`. Atomico e non RwLock: è un bool letto a
    // ogni flush, e un lock in più sul percorso caldo non paga.
    let composito_cell = StdArc::new(std::sync::atomic::AtomicBool::new(false));
    let composito_batcher = StdArc::clone(&composito_cell);

    let sub_cell: StdArc<tokio::sync::RwLock<Option<HashSet<String>>>> =
        StdArc::new(tokio::sync::RwLock::new(None));
    let sub_cell_batcher = StdArc::clone(&sub_cell);

    let mut batcher_seq: u64 = seq + 1; // seq 0 used by snapshot
    let db_batcher = db.clone();
    // Il battito (12-11-2026, seme «viewer, prestazioni e protocollo» C1): un
    // `{"type":"tick"}` ogni 2 s anche a impianto fermo. Un cavo staccato non
    // chiude il socket per minuti, e senza valori nuovi il client non sapeva
    // distinguere un impianto fermo da un collegamento morto. I client che lo
    // conoscono, dopo 5 s di silenzio, danno il socket per caduto; quelli
    // vecchi scartano un tipo che non conoscono.
    let mut battito = tokio::time::interval(std::time::Duration::from_secs(2));
    battito.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // From outside, the battito checks too that the user may still be there
    // (review of phase L1): when not, the socket closes with its reason.
    let guardia = StdArc::new(guardia);
    let guardia_batcher = StdArc::clone(&guardia);
    let broadcast_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = battito.tick() => {
                    if guardia_batcher.attiva() && !guardia_batcher.ancora_ammesso().await {
                        let _ = broadcast_tx.send(guardia_batcher.chiusura()).await;
                        break;
                    }
                    let msg = serde_json::json!({ "type": "tick", "ts": hmi_core::now_ms() }).to_string();
                    if broadcast_tx.send(Message::Text(msg)).await.is_err() { break; }
                }
                res = rx.recv() => {
                    match res {
                        Ok(update) => {
                            pending.insert(update.id, update.state);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                            warn!("ws/tags subscriber lagged by {n}");
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                // Il progetto è cambiato sul disco: chi disegna una pagina deve
                // rileggerla. Si manda una notifica secca, senza il contenuto:
                // il client sa quale pagina sta guardando, il server no — e
                // spedire l'intera pagina a ogni salvataggio, a chiunque sia
                // connesso, costerebbe molto più del round-trip che risparmia.
                res = epoch_rx.changed() => {
                    if res.is_err() { break; }  // il mittente non c'è più: il runtime sta chiudendo
                    let msg = serde_json::json!({ "type": "project_changed" }).to_string();
                    if broadcast_tx.send(Message::Text(msg)).await.is_err() { break; }
                }
                _ = flush_tick.tick() => {
                    if pending.is_empty() { continue; }
                    // Un invio a un client, dall'espansione alla serializzazione
                    // (piano «dove se ne va il tempo»): la voce cresce coi client.
                    let _invio = hmi_core::prestazioni::Misura::nuova("ws.tags");
                    // Fase 1d: una radice composita si espande nelle sue
                    // foglie PRIMA del filtro, così chi si è iscritto a
                    // `motore1.velocita` riceve quella e non la struttura.
                    let grezzi: Vec<(String, TagState)> = pending.drain().collect();
                    let composito = composito_batcher.load(std::sync::atomic::Ordering::Relaxed);
                    let mut espansi: Vec<(String, TagState)> = Vec::with_capacity(grezzi.len());
                    for (id, state) in grezzi {
                        if composito {
                            espansi.push((id, state));
                        } else {
                            let update = TagUpdate { id, state };
                            espansi.extend(db_batcher.espandi_foglie(&update).await);
                        }
                    }
                    let sub = sub_cell_batcher.read().await;
                    let changed: Vec<(String, TagState)> = espansi.into_iter()
                        .filter(|(id, _)| sub.as_ref().is_none_or(|s| s.contains(id)))
                        .collect();
                    drop(sub);
                    if changed.is_empty() { continue; }
                    let entries: Vec<WsTagEntry> = changed.iter().map(|(id, st)| WsTagEntry {
                        id,
                        value: &st.value,
                        quality: &st.quality,
                        ts: st.timestamp_ms,
                    }).collect();
                    let msg = WsDeltaMsg { ty: "delta", changed: entries, seq: batcher_seq };
                    batcher_seq = batcher_seq.wrapping_add(1);
                    if let Ok(text) = serde_json::to_string(&msg) {
                        if broadcast_tx.send(Message::Text(text)).await.is_err() { break; }
                    }
                }
            }
        }
    });

    // Inbound loop: writes and subscribe messages.
    while let Some(frame) = ws_rx.next().await {
        let frame = match frame {
            Ok(f) => f,
            Err(_) => break,
        };
        match frame {
            Message::Text(text) => {
                let parsed: Result<InboundMsg, _> = serde_json::from_str(&text);
                let Ok(msg) = parsed else {
                    let ack = WriteAck {
                        ty: "ack",
                        req_id: None,
                        tag: String::new(),
                        ok: false,
                        error: Some("invalid frame".into()),
                    };
                    let _ = out_tx
                        .send(Message::Text(
                            serde_json::to_string(&ack).unwrap_or_default(),
                        ))
                        .await;
                    continue;
                };
                match msg {
                    InboundMsg::Write { tag, value, req_id } => {
                        // From outside the panel's networks a write needs a
                        // user with «Remote access» now, not only at the
                        // handshake (phase L1 of the remote link): turning
                        // the flag off, or the session ending, stops the
                        // commands of an open socket. Not even a tag open to
                        // «anyone» is written: from outside nobody is anonymous.
                        if !guardia.ancora_ammesso().await {
                            ws_audit.record(crate::ws_audit::WsWrite {
                                action: "tag.write_denied",
                                who: None,
                                tag: tag.clone(),
                                detail: serde_json::json!({"tag": tag.clone(), "motivo": ACCESSO_REMOTO_NEGATO, "via": "ws"}),
                            });
                            let ack = WriteAck {
                                ty: "ack",
                                req_id,
                                tag,
                                ok: false,
                                error: Some(format!("forbidden: {ACCESSO_REMOTO_NEGATO}")),
                            };
                            let _ = out_tx
                                .send(Message::Text(
                                    serde_json::to_string(&ack).unwrap_or_default(),
                                ))
                                .await;
                            continue;
                        }
                        // Il ruolo si rilegge dal token a OGNI scrittura: fidarsi
                        // di quello dell'handshake vuol dire che una sessione
                        // finita continua a comandare finché il socket regge.
                        let (role, who) =
                            writer_now(&stato, token.as_ref(), role, &handshake_user).await;
                        // The audit row of the REST write, with `via: ws`: the
                        // viewer writes from here (rc.30, collaudo on the PLX800),
                        // gathered per tag and bounded by `ws_audit`.
                        let who = (!who.is_empty()).then_some(who);
                        // F3.1: soglia per-tag (TagDef.write_min_role), default Operator+.
                        // Dal 25-10-2026 è l'unico controllo, come sulla PUT: prima un
                        // `role < Operator` lo precedeva, e un tag aperto a «Chiunque»
                        // restava chiuso all'anonimo.
                        if !tag_write_allowed(&db, &tag, role).await {
                            ws_audit.record(crate::ws_audit::WsWrite {
                                action: "tag.write_denied",
                                who,
                                tag: tag.clone(),
                                detail: serde_json::json!({"tag": tag.clone(), "role": role.as_str(), "via": "ws"}),
                            });
                            let ack = WriteAck {
                                ty: "ack",
                                req_id,
                                tag,
                                ok: false,
                                error: Some("forbidden: ruolo insufficiente per questo tag".into()),
                            };
                            let _ = out_tx
                                .send(Message::Text(
                                    serde_json::to_string(&ack).unwrap_or_default(),
                                ))
                                .await;
                            continue;
                        }
                        // T-69 on the socket too (review of the rc.30): a computed tag
                        // takes no user write, as on the PUT.
                        if db.is_computed(&tag).await {
                            ws_audit.record(crate::ws_audit::WsWrite {
                                action: "tag.write_rejected_computed",
                                who,
                                tag: tag.clone(),
                                detail: serde_json::json!({"tag": tag.clone(), "via": "ws"}),
                            });
                            let ack = WriteAck {
                                ty: "ack",
                                req_id,
                                error: Some(format!(
                                    "il tag «{tag}» è calcolato (espressione o generatore): non è scrivibile"
                                )),
                                tag,
                                ok: false,
                            };
                            let _ = out_tx
                                .send(Message::Text(
                                    serde_json::to_string(&ack).unwrap_or_default(),
                                ))
                                .await;
                            continue;
                        }
                        // Q27: stesso contratto del PUT — l'ack negativo porta il motivo.
                        let value = match db.coerce_for_write(&tag, value).await {
                            Ok(v) => v,
                            Err(msg) => {
                                ws_audit.record(crate::ws_audit::WsWrite {
                                    action: "tag.write_rejected_type",
                                    who,
                                    tag: tag.clone(),
                                    detail: serde_json::json!({"tag": tag.clone(), "error": msg.clone(), "via": "ws"}),
                                });
                                let ack = WriteAck {
                                    ty: "ack",
                                    req_id,
                                    tag,
                                    ok: false,
                                    error: Some(msg),
                                };
                                let _ = out_tx
                                    .send(Message::Text(
                                        serde_json::to_string(&ack).unwrap_or_default(),
                                    ))
                                    .await;
                                continue;
                            }
                        };
                        ws_audit.record(crate::ws_audit::WsWrite {
                            action: "tag.write",
                            who,
                            tag: tag.clone(),
                            detail: serde_json::json!({"tag": tag.clone(), "value": value.clone(), "via": "ws"}),
                        });
                        let raw = db.scale_to_raw(&tag, value.clone()).await;
                        let (ok, err) = match bus.write(&tag, raw).await {
                            Ok(()) => (true, None),
                            Err(WriteError::NoWriter(_)) => {
                                db.set(tag.clone(), value, TagQuality::Good).await;
                                (true, None)
                            }
                            Err(e @ WriteError::ChannelClosed(_)) => (false, Some(e.to_string())),
                        };
                        let ack = WriteAck {
                            ty: "ack",
                            req_id,
                            tag,
                            ok,
                            error: err,
                        };
                        let _ = out_tx
                            .send(Message::Text(
                                serde_json::to_string(&ack).unwrap_or_default(),
                            ))
                            .await;
                    }
                    InboundMsg::Subscribe { tags, composito } => {
                        // Update subscription filter.
                        let new_sub: Option<HashSet<String>> =
                            if tags.is_empty() || tags.iter().any(|t| t == "*") {
                                None // all tags
                            } else {
                                Some(tags.into_iter().collect())
                            };
                        // Update shared filter for the batcher task.
                        *sub_cell.write().await = new_sub.clone();
                        composito_cell.store(composito, std::sync::atomic::Ordering::Relaxed);
                        // Send fresh snapshot for the new subscription.
                        seq = seq.wrapping_add(1);
                        let snap = if composito {
                            db.snapshot().await
                        } else {
                            db.snapshot_foglie().await
                        };
                        let snap_vec: Vec<(TagId, TagState)> = snap.into_iter().collect();
                        send_snapshot(&new_sub, snap_vec, seq, &out_tx);
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    broadcast_task.abort();
    drop(out_tx);
    let _ = forward_task.await;
}

// ── Log streaming ────────────────────────────────────────────────────────────

async fn get_logs(State(s): State<AppState>) -> Json<Vec<LogEvent>> {
    Json(s.logs.snapshot())
}

/// `GET /api/logs/files` — list available historical JSONL files in logs_dir.
/// Returns `[{ date: "YYYY-MM-DD", size_bytes }]` sorted newest-first.
async fn list_log_files(State(s): State<AppState>) -> Response {
    #[derive(serde::Serialize)]
    struct FileEntry {
        date: String,
        size_bytes: u64,
    }

    let dir = s.logs_dir.as_path();
    let mut out: Vec<FileEntry> = Vec::new();

    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let fname = entry.file_name();
            let fname_str = fname.to_string_lossy();
            // Match "runtime-YYYY-MM-DD.jsonl"
            if let Some(date) = fname_str
                .strip_prefix("runtime-")
                .and_then(|s| s.strip_suffix(".jsonl"))
            {
                // Validate date format: YYYY-MM-DD (10 chars, digits and dashes)
                if date.len() == 10 && date.chars().all(|c| c.is_ascii_digit() || c == '-') {
                    let size_bytes = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
                    out.push(FileEntry {
                        date: date.to_string(),
                        size_bytes,
                    });
                }
            }
        }
    }

    out.sort_by(|a, b| b.date.cmp(&a.date)); // newest first
    Json(out).into_response()
}

/// `GET /api/logs/file?date=YYYY-MM-DD` — parse and return a historical log file.
async fn get_log_file(
    State(s): State<AppState>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let date = match q.get("date") {
        Some(d) if d.len() == 10 && d.chars().all(|c| c.is_ascii_digit() || c == '-') => d.clone(),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "missing or invalid ?date=YYYY-MM-DD",
            )
                .into_response()
        }
    };
    let path = s.logs_dir.join(format!("runtime-{date}.jsonl"));
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (StatusCode::NOT_FOUND, "log file not found").into_response();
        }
        Err(e) => {
            warn!("get_log_file: read {}: {e}", path.display());
            return (StatusCode::INTERNAL_SERVER_ERROR, "cannot read log file").into_response();
        }
    };

    let events: Vec<LogEvent> = text
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();

    Json(events).into_response()
}

async fn ws_logs_handler(ws: WebSocketUpgrade, State(s): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_logs_ws(socket, s.logs, false))
}

/// `/ws/logs` sulla porta di gestione di un dispositivo (18-10-2026): lo stesso
/// flusso, **da INFO in su**. Il DEBUG di un pannello è tanto e serve a chi
/// lavora sul codice, non a chi guarda un deploy dall'IDE.
///
/// `?livello=debug` toglie il filtro: lo chiede il relay dell'IDE solo per un
/// amministratore di piattaforma (`remote_relay.rs`). Chi arriva qui è comunque
/// Admin del dispositivo.
async fn ws_logs_dispositivo(
    ws: WebSocketUpgrade,
    State(s): State<AppState>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let solo_info = !q
        .get("livello")
        .is_some_and(|l| l.eq_ignore_ascii_case("debug"));
    ws.on_upgrade(move |socket| handle_logs_ws(socket, s.logs, solo_info))
}

/// Da INFO in su: niente TRACE e DEBUG.
fn da_info_in_su(level: &str) -> bool {
    !matches!(level.to_ascii_uppercase().as_str(), "TRACE" | "DEBUG")
}

async fn handle_logs_ws(mut socket: WebSocket, logs: Arc<LogBus>, solo_info: bool) {
    // Chi chiede il DEBUG lo tiene acceso finché resta collegato: alla chiusura
    // la richiesta cade e, se era l'ultima, il bus torna al livello di base.
    let _debug = (!solo_info).then(hmi_core::logbus::richiedi_debug);
    // Snapshot first so a fresh client sees recent history before the live tail.
    for ev in logs.snapshot() {
        if solo_info && !da_info_in_su(&ev.level) {
            continue;
        }
        if let Ok(text) = serde_json::to_string(&ev) {
            if socket.send(Message::Text(text)).await.is_err() {
                return;
            }
        }
    }
    let mut rx = logs.subscribe();
    loop {
        match rx.recv().await {
            Ok(ev) => {
                if solo_info && !da_info_in_su(&ev.level) {
                    continue;
                }
                if let Ok(text) = serde_json::to_string(&ev) {
                    if socket.send(Message::Text(text)).await.is_err() {
                        break;
                    }
                }
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                // Lagged subscribers silently miss events — the snapshot
                // already covered everything up to subscribe-time and we
                // don't emit a "log about logs" to avoid a feedback loop.
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
    }
}

// ── MQTT broker browse ────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct MqttBrowseRequest {
    host: String,
    port: u16,
    /// If provided and `password` is the masked sentinel, the real password is
    /// resolved from the saved project source with this ID.
    source_id: Option<String>,
    client_id: String,
    username: Option<String>,
    password: Option<String>,
    #[serde(default)]
    tls_enabled: bool,
    #[serde(default)]
    insecure_skip_verify: bool,
    ca_cert_path: Option<String>,
    /// Seconds to listen. Capped at 15 to avoid long-blocking requests.
    duration_secs: Option<u8>,
}

#[derive(serde::Serialize)]
struct BrowsedTopicDto {
    topic: String,
    sample_payload: String,
}

#[derive(serde::Serialize)]
struct MqttBrowseResponse {
    topics: Vec<BrowsedTopicDto>,
}

// ── OPC-UA browse (BL-005 step 3) ────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct OpcUaBrowseRequest {
    endpoint_url: String,
    /// When the caller sends the masked sentinel password, we substitute the
    /// real one from project.yaml by looking up the matching source id.
    /// Same pattern as mqtt_browse_handler.
    #[serde(default)]
    source_id: Option<String>,
    #[serde(default)]
    auth: Option<hmi_core::OpcUaAuth>,
    /// Optional NodeId to browse under (e.g. `ns=2;s=Machine`). Defaults to
    /// the Objects folder on the server.
    #[serde(default)]
    parent_node_id: Option<String>,
    /// Optional browse direction: "forward" (default), "inverse" (inbound
    /// refs), or "both". Forward is what the UI tree uses.
    #[serde(default)]
    direction: Option<hmi_plugin_opcua::BrowseDir>,
    /// Optional security policy override (defaults to "None" if unset).
    /// Useful when the caller wants to test a Basic256Sha256 connection
    /// without saving the source first.
    #[serde(default)]
    security_policy: Option<String>,
}

async fn opcua_browse_handler(
    State(s): State<AppState>,
    Json(mut req): Json<OpcUaBrowseRequest>,
) -> Response {
    // Resolve a masked password from project.yaml when the editor sends
    // the sentinel — keeps secrets out of round-trips just like the MQTT
    // path. Only `UsernamePassword` carries a password.
    if let Some(hmi_core::OpcUaAuth::UsernamePassword {
        password: Some(ref p),
        ..
    }) = req.auth
    {
        if p == MASKED_PASSWORD {
            if let (Some(sid), Ok(dir)) = (req.source_id.as_ref(), active_dir(&s).await) {
                if let Ok(project) = Project::load(&dir) {
                    for src in &project.sources {
                        if let SourceDef::OpcUaClient(c) = src {
                            if c.id.as_str() == sid.as_str() {
                                if let hmi_core::OpcUaAuth::UsernamePassword {
                                    password: Some(stored),
                                    ..
                                } = &c.auth
                                {
                                    if let hmi_core::OpcUaAuth::UsernamePassword {
                                        password, ..
                                    } = &mut req.auth.as_mut().unwrap()
                                    {
                                        *password = Some(stored.clone());
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // Build a throwaway OpcUaClientConfig for the helper. We don't touch
    // the persisted project — the browse is a one-shot lookup.
    let cfg = hmi_core::OpcUaClientConfig {
        enabled: true,
        id: "browse".into(),
        endpoint_url: req.endpoint_url,
        security_policy: req.security_policy.unwrap_or_else(|| "None".into()),
        auth: req.auth.unwrap_or_default(),
        subscription_interval_ms: 1000,
        nodes: Vec::new(),
        trust_all_certs: true,
    };
    let direction = req.direction.unwrap_or_default();

    match hmi_plugin_opcua::browse_one_level(&cfg, req.parent_node_id.as_deref(), direction).await {
        Ok(nodes) => Json(serde_json::json!({ "nodes": nodes })).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("opcua browse failed: {e}")).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct OpcUaDetectEuromapRequest {
    endpoint_url: String,
    #[serde(default)]
    source_id: Option<String>,
    #[serde(default)]
    auth: Option<hmi_core::OpcUaAuth>,
    #[serde(default)]
    security_policy: Option<String>,
}

async fn opcua_detect_euromap_handler(
    State(s): State<AppState>,
    Json(mut req): Json<OpcUaDetectEuromapRequest>,
) -> Response {
    // Same masked-password sentinel resolution pattern as opcua_browse.
    if let Some(hmi_core::OpcUaAuth::UsernamePassword {
        password: Some(ref p),
        ..
    }) = req.auth
    {
        if p == MASKED_PASSWORD {
            if let (Some(sid), Ok(dir)) = (req.source_id.as_ref(), active_dir(&s).await) {
                if let Ok(project) = Project::load(&dir) {
                    for src in &project.sources {
                        if let SourceDef::OpcUaClient(c) = src {
                            if c.id.as_str() == sid.as_str() {
                                if let hmi_core::OpcUaAuth::UsernamePassword {
                                    password: Some(stored),
                                    ..
                                } = &c.auth
                                {
                                    if let hmi_core::OpcUaAuth::UsernamePassword {
                                        password, ..
                                    } = &mut req.auth.as_mut().unwrap()
                                    {
                                        *password = Some(stored.clone());
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let cfg = hmi_core::OpcUaClientConfig {
        enabled: true,
        id: "euromap".into(),
        endpoint_url: req.endpoint_url,
        security_policy: req.security_policy.unwrap_or_else(|| "None".into()),
        auth: req.auth.unwrap_or_default(),
        subscription_interval_ms: 1000,
        nodes: Vec::new(),
        trust_all_certs: true,
    };

    match hmi_plugin_opcua::detect_euromap(&cfg).await {
        Ok(det) => Json(det).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            format!("opcua euromap detection failed: {e}"),
        )
            .into_response(),
    }
}

// ── OPC-UA historical read ────────────────────────────────────────────────────
//
// POST /api/sources/opcua/history
// Body: { endpoint_url, auth?, security_policy?, node_id, from_ms?, to_ms?, max_values? }
// Returns: [ { ts_ms, value, quality }, … ] sorted ascending by ts_ms.
//
// Operator+ can call this. The source_id field (optional) is used to resolve
// credentials from project.yaml when the editor sends the masked sentinel.

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct OpcUaHistoryRequest {
    endpoint_url: String,
    #[serde(default)]
    source_id: Option<String>,
    #[serde(default)]
    auth: Option<hmi_core::OpcUaAuth>,
    #[serde(default)]
    security_policy: Option<String>,
    node_id: String,
    #[serde(default)]
    from_ms: Option<u64>,
    #[serde(default)]
    to_ms: Option<u64>,
    /// Maximum data points returned by the server. Capped at 2000 server-side.
    #[serde(default)]
    max_values: Option<u32>,
}

async fn opcua_history_handler(
    State(s): State<AppState>,
    Json(mut req): Json<OpcUaHistoryRequest>,
) -> Response {
    // Resolve masked credentials from project.yaml (same pattern as browse).
    if let Some(ref sid) = req.source_id.clone() {
        if req.auth.as_ref().is_none_or(|a| {
            matches!(a, hmi_core::OpcUaAuth::UsernamePassword { password: Some(p), .. } if p == MASKED_PASSWORD)
        }) {
            if let Ok(dir) = active_dir(&s).await {
                if let Ok(project) = Project::load(&dir) {
                    if let Some(hmi_core::SourceDef::OpcUaClient(c)) = project.sources.iter().find(|src| {
                            matches!(src, hmi_core::SourceDef::OpcUaClient(c) if c.id == *sid)
                        }) {
                            req.auth = Some(c.auth.clone());
                        }
                }
            }
        }
    }

    let cfg = hmi_core::OpcUaClientConfig {
        enabled: true,
        id: "history".into(),
        endpoint_url: req.endpoint_url,
        security_policy: req.security_policy.unwrap_or_else(|| "None".into()),
        auth: req.auth.unwrap_or_default(),
        subscription_interval_ms: 1000,
        nodes: Vec::new(),
        trust_all_certs: true,
    };

    let max_values = req.max_values.unwrap_or(500).min(2000);

    match hmi_plugin_opcua::read_history(&cfg, &req.node_id, req.from_ms, req.to_ms, max_values)
        .await
    {
        Ok(samples) => Json(samples).into_response(),
        Err(e) => {
            warn!(node = %req.node_id, "opcua history read failed: {e}");
            (
                StatusCode::BAD_GATEWAY,
                format!("opcua history read failed: {e}"),
            )
                .into_response()
        }
    }
}

async fn mqtt_browse_handler(
    State(s): State<AppState>,
    Json(mut req): Json<MqttBrowseRequest>,
) -> Response {
    // Resolve a masked password from the saved project if the caller sent the
    // sentinel and told us which source ID to look up.
    if req.password.as_deref() == Some(MASKED_PASSWORD) {
        if let Some(ref sid) = req.source_id {
            if let Ok(dir) = active_dir(&s).await {
                if let Ok(project) = Project::load(&dir) {
                    for src in &project.sources {
                        if let SourceDef::Mqtt(c) = src {
                            if &c.id == sid {
                                req.password = c.password.clone();
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let duration = req.duration_secs.unwrap_or(30).min(120);
    let params = hmi_plugin_mqtt::BrowseParams {
        host: req.host,
        port: req.port,
        client_id: req.client_id,
        username: req.username,
        password: req.password,
        tls_enabled: req.tls_enabled,
        insecure_skip_verify: req.insecure_skip_verify,
        ca_cert_path: req.ca_cert_path,
        duration_secs: duration,
        certificati: s.supervisor.mqtt_certificati.clone(),
    };

    let topics = hmi_plugin_mqtt::browse(params)
        .await
        .into_iter()
        .map(|t| BrowsedTopicDto {
            topic: t.topic,
            sample_payload: t.sample_payload,
        })
        .collect();

    Json(MqttBrowseResponse { topics }).into_response()
}

// ── OPC-UA certificate trust management ──────────────────────────────────────
//
// async-opcua scrive i certificati del server in:
//   {pki_root}/{source_id}/trusted/*.der    — fidati
//   {pki_root}/{source_id}/rejected/*.der   — rifiutati, in attesa
//
// Il pki_root sta in {project_dir}/opcua-pki/ (lo decide `source_supervisor`).
//
// **Il livello `certs/` non c'è, e fino al 23-10-2026 queste tre rotte lo
// cercavano.** Leggevano una cartella che nessuno crea mai: l'elenco era
// **sempre vuoto**, «Fidati» rispondeva 204 senza fare niente ed «Elimina»
// 404. Il peggio è che il messaggio della fiducia al primo contatto dice
// «fidati del nuovo dal trust store della sorgente» — e mandava in una
// tabella che non poteva funzionare.
//
// La verità è nella libreria (`async-opcua-crypto`, `certificate_store.rs`:
// `TRUSTED_CERTS_DIR = "trusted"`) e nel nostro stesso plugin, che usa
// `pki.join("trusted")` per la fiducia al primo contatto. Erano due letture
// della stessa cartella che non si parlavano.

// I nomi delle due cartelle vengono dal plugin, che possiede la disposizione
// della PKI: non si riscrivono qui. È proprio la riscrittura a mano che aveva
// prodotto `trusted/certs`.
use hmi_plugin_opcua::{DIR_FIDATI, DIR_RIFIUTATI};

#[derive(serde::Serialize)]
struct OpcUaCertEntry {
    filename: String,
    status: &'static str, // "trusted" | "rejected"
    size_bytes: u64,
}

/// `GET /api/certificati` — la vista dei certificati (25-10-2026, decisioni 3,
/// 4 e 8 del piano dei certificati): tutti gli archivi di questa istanza.
async fn certificati_elenco(State(s): State<AppState>) -> Response {
    let progetto = active_dir(&s).await.ok();
    let sorgenti: Vec<String> = progetto
        .as_ref()
        .and_then(|d| Project::load(d).ok())
        .map(|p| {
            p.sources
                .iter()
                .filter_map(|src| match src {
                    SourceDef::OpcUaClient(c) => Some(c.id.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    // L'archivio del viewer LVGL: nel runtime in container lo monta il quadlet 7
    // in sola lettura (decisione 4); fuori, dove lo dice `HMI_VIEWER_DATA`.
    let viewer = std::env::var("HMI_VIEWER_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(hmi_core::prodotto::container_path("viewer")));
    let pki_server = std::env::current_dir().unwrap_or_default().join("pki");
    let home = std::env::var("HOME").ok().map(std::path::PathBuf::from);
    let config = s.config_dir.clone();
    let inv = tokio::task::spawn_blocking(move || {
        crate::certificati::inventario(&crate::certificati::Cartelle {
            config: &config,
            progetto: progetto.as_deref(),
            sorgenti_opcua: &sorgenti,
            viewer: &viewer,
            pki_server: &pki_server,
            home: home.as_deref(),
        })
    })
    .await;
    match inv {
        Ok(i) => Json(i).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DimenticaImpronta {
    /// `dispositivi` o `mqtt`. Il viewer LVGL è in sola lettura (decisione 4).
    archivio: String,
    /// `host:porta`, esattamente come compare nell'elenco.
    chiave: String,
}

/// `POST /api/certificati/dimentica` — toglie una riga da un archivio di
/// impronte (decisione 8: anche le righe morte delle porte non più in uso).
async fn certificati_dimentica(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(b): Json<DimenticaImpronta>,
) -> Response {
    let esito = match b.archivio.as_str() {
        "dispositivi" => crate::certificati::store_dispositivi(&s.config_dir).dimentica(&b.chiave),
        "mqtt" => s.supervisor.mqtt_certificati.dimentica(&b.chiave),
        altro => {
            return (
                StatusCode::BAD_REQUEST,
                format!("archivio «{altro}» sconosciuto o in sola lettura"),
            )
                .into_response()
        }
    };
    match esito {
        Ok(tolta) => {
            s.audit.log(
                "cert.forget",
                Some(user.username.clone()),
                serde_json::json!({ "archivio": b.archivio, "chiave": b.chiave, "tolta": tolta }),
            );
            Json(serde_json::json!({ "tolta": tolta })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// List certs in the per-source trust store.
/// I `.der` di `trusted/` e `rejected/`.
async fn opcua_list_certs(State(s): State<AppState>, Path(source_id): Path<String>) -> Response {
    let Ok(dir) = active_dir(&s).await else {
        return (StatusCode::SERVICE_UNAVAILABLE, "no active project").into_response();
    };
    let pki_root = dir.join("opcua-pki").join(&source_id);
    let mut entries: Vec<OpcUaCertEntry> = vec![];
    for (subdir, status) in [(DIR_FIDATI, "trusted"), (DIR_RIFIUTATI, "rejected")] {
        let cert_dir = pki_root.join(subdir);
        let Ok(mut rd) = tokio::fs::read_dir(&cert_dir).await else {
            continue;
        };
        while let Ok(Some(ent)) = rd.next_entry().await {
            let name = ent.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".der") {
                continue;
            }
            let size = ent.metadata().await.map(|m| m.len()).unwrap_or(0);
            entries.push(OpcUaCertEntry {
                filename: name,
                status,
                size_bytes: size,
            });
        }
    }
    Json(entries).into_response()
}

/// Move a cert from rejected/certs to trusted/certs (or no-op if already there).
async fn opcua_trust_cert(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((source_id, filename)): Path<(String, String)>,
) -> Response {
    if !is_safe_cert_filename(&filename) {
        return (StatusCode::BAD_REQUEST, "invalid filename").into_response();
    }
    let Ok(dir) = active_dir(&s).await else {
        return (StatusCode::SERVICE_UNAVAILABLE, "no active project").into_response();
    };
    let pki_root = dir.join("opcua-pki").join(&source_id);
    let rejected = pki_root.join(DIR_RIFIUTATI).join(&filename);
    let trusted = pki_root.join(DIR_FIDATI);
    if rejected.exists() {
        if let Err(e) = tokio::fs::create_dir_all(&trusted).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
        if let Err(e) = tokio::fs::rename(&rejected, trusted.join(&filename)).await {
            warn!(source = %source_id, file = %filename, "opcua trust: rename failed: {e}");
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
        // Dopo lo spostamento, e solo se è successo davvero: fidarsi di un
        // certificato è la decisione che si va a rileggere, e una voce scritta
        // anche quando il file non c'era racconterebbe una fiducia mai data.
        s.audit.log(
            "opcua.cert_trust",
            Some(user.username),
            serde_json::json!({ "sorgente": source_id, "file": filename }),
        );
    }
    StatusCode::NO_CONTENT.into_response()
}

/// Remove a cert from either trusted or rejected store.
async fn opcua_delete_cert(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path((source_id, filename)): Path<(String, String)>,
) -> Response {
    if !is_safe_cert_filename(&filename) {
        return (StatusCode::BAD_REQUEST, "invalid filename").into_response();
    }
    let Ok(dir) = active_dir(&s).await else {
        return (StatusCode::SERVICE_UNAVAILABLE, "no active project").into_response();
    };
    let pki_root = dir.join("opcua-pki").join(&source_id);
    let mut deleted = false;
    for subdir in [DIR_FIDATI, DIR_RIFIUTATI] {
        let path = pki_root.join(subdir).join(&filename);
        if path.exists() {
            if let Err(e) = tokio::fs::remove_file(&path).await {
                warn!(source = %source_id, file = %filename, "opcua delete cert: {e}");
                return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
            }
            deleted = true;
        }
    }
    if deleted {
        s.audit.log(
            "opcua.cert_delete",
            Some(user.username),
            serde_json::json!({ "sorgente": source_id, "file": filename }),
        );
        StatusCode::NO_CONTENT.into_response()
    } else {
        (StatusCode::NOT_FOUND, "cert not found").into_response()
    }
}

/// Safety check: filename must be a plain `*.der` with no path components.
fn is_safe_cert_filename(name: &str) -> bool {
    !name.contains('/') && !name.contains('\\') && !name.starts_with('.') && name.ends_with(".der")
}

// ── HomeAssistant entity browse ───────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct HaBrowseRequest {
    /// Source id from the project's sources list — used to look up url+token.
    source_id: String,
    /// URL e token espliciti (25-10-2026): li manda l'IDE quando lo sfoglia
    /// gira sul pannello collegato, risolti dal progetto dell'IDE — sul pannello
    /// la sorgente può non esserci ancora, o avere un altro token. Se ci sono
    /// tutti e due vincono sulla ricerca nel progetto.
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    token: Option<String>,
    /// Optional filter: only return entities whose id starts with this prefix
    /// (e.g. "sensor.", "light.", "binary_sensor.").
    #[serde(default)]
    domain_filter: Option<String>,
}

#[derive(serde::Serialize)]
struct HaBrowsedEntity {
    entity_id: String,
    state: String,
    friendly_name: Option<String>,
    /// Non-empty attribute names for this entity (sorted, for UI display).
    attributes: Vec<String>,
}

/// `GET /api/sources/stato`: per ogni sorgente avviata, lo stato del bus e dei
/// suoi dispositivi. Le sorgenti ferme (o l'acquisizione disarmata) non ci
/// sono: l'IDE le mostra «non attive».
///
/// A source in its expected absence shows «at rest» (`expected_absence`)
/// instead of «not responding» (17-12-2026).
async fn stato_sorgenti_handler(State(s): State<AppState>) -> Response {
    Json(s.supervisor.stato.snapshot_for_ide()).into_response()
}

async fn ha_browse_handler(
    State(s): State<AppState>,
    Json(req): Json<HaBrowseRequest>,
) -> Response {
    let espliciti = match (req.url.as_deref(), req.token.as_deref()) {
        (Some(u), Some(t)) if !u.trim().is_empty() && !t.is_empty() => {
            Some((u.to_string(), t.to_string()))
        }
        _ => None,
    };
    let (url, token) = match espliciti {
        Some(ut) => ut,
        None => match ha_url_token_dal_progetto(&s, &req.source_id).await {
            Ok(ut) => ut,
            Err(r) => return r,
        },
    };
    ha_browse_su(&url, &token, req.domain_filter.as_deref()).await
}

/// URL e token della sorgente HA `source_id` dal progetto aperto.
async fn ha_url_token_dal_progetto(
    s: &AppState,
    source_id: &str,
) -> Result<(String, String), Response> {
    let dir = match active_dir(s).await {
        Ok(d) => d,
        Err(_) => return Err((StatusCode::BAD_REQUEST, "no project open").into_response()),
    };
    let project = match Project::load(&dir) {
        Ok(p) => p,
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project load: {e}"),
            )
                .into_response())
        }
    };

    let (url, token) = match project.sources.iter().find_map(|src| {
        if let SourceDef::HomeAssistant(c) = src {
            if c.id == source_id {
                return Some((c.url.clone(), c.token.clone(), c.token_env.clone()));
            }
        }
        None
    }) {
        Some((url, token_plain, token_env)) => {
            let tok = if let Some(env) = token_env {
                std::env::var(&env).unwrap_or_default()
            } else {
                token_plain.unwrap_or_default()
            };
            (url, tok)
        }
        None => {
            return Err((StatusCode::NOT_FOUND, "HomeAssistant source not found").into_response())
        }
    };

    if token.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "HomeAssistant token not configured",
        )
            .into_response());
    }
    Ok((url, token))
}

/// `GET {url}/api/states` su Home Assistant e le entità filtrate.
async fn ha_browse_su(url: &str, token: &str, domain_filter: Option<&str>) -> Response {
    let states_url = format!("{}/api/states", url.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let resp = match client
        .get(&states_url)
        .header("Authorization", format!("Bearer {token}"))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("HA unreachable: {e}")).into_response(),
    };

    if !resp.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            format!("HA returned {}", resp.status()),
        )
            .into_response();
    }

    let raw: Vec<serde_json::Value> = match resp.json().await {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("HA parse error: {e}")).into_response(),
    };

    let domain_filter = domain_filter.unwrap_or("");
    let mut entities: Vec<HaBrowsedEntity> = raw
        .into_iter()
        .filter_map(|v| {
            let entity_id = v.get("entity_id")?.as_str()?.to_string();
            if !domain_filter.is_empty() && !entity_id.starts_with(domain_filter) {
                return None;
            }
            let state = v
                .get("state")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let attrs = v.get("attributes").and_then(|a| a.as_object());
            let friendly_name = attrs
                .and_then(|a| a.get("friendly_name"))
                .and_then(|f| f.as_str())
                .map(|s| s.to_string());
            let mut attribute_names: Vec<String> = attrs
                .map(|a| {
                    let mut names: Vec<String> = a
                        .keys()
                        .filter(|k| *k != "friendly_name")
                        .cloned()
                        .collect();
                    names.sort();
                    names
                })
                .unwrap_or_default();
            attribute_names.sort();
            Some(HaBrowsedEntity {
                entity_id,
                state,
                friendly_name,
                attributes: attribute_names,
            })
        })
        .collect();

    entities.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
    Json(entities).into_response()
}

// ── Global scripts ────────────────────────────────────────────────────────────

/// `PUT /api/project/global-scripts` — replace the global script list.
/// Saves to project.yaml and hot-swaps the supervisor.
async fn update_project_global_scripts(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(scripts): Json<Vec<GlobalScriptDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "global_scripts", "count": scripts.len()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.global_scripts = scripts.clone(),
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        // Hot-swap: cancel running scripts, start new set.
        if let Some(old) = s.script_supervisor.write().await.take() {
            old.stop();
        }
        if !scripts.is_empty() {
            // Reuse the running Telegram sink (if any) so restarted scripts keep
            // the send_telegram binding.
            let telegram_tx = s
                .telegram_sender
                .read()
                .await
                .as_ref()
                .map(|ts| ts.text_sender());
            let sc = crate::global_scripts::GlobalScriptSupervisor::start(
                scripts,
                s.db.clone(),
                s.bus.clone(),
                telegram_tx,
                s.functions.clone(),
                s.py.clone(),
            );
            *s.script_supervisor.write().await = Some(sc);
        }
    }
    res
}

/// `PUT /api/project/reports` — i report programmati (P3, 26-10-2026). Non c'è
/// niente da riavviare: il compito dei report rilegge il progetto a ogni minuto.
async fn update_project_reports(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(reports): Json<Vec<hmi_core::ReportDef>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "reports", "count": reports.len()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.reports = reports.clone(),
    )
    .await
}

/// `PUT /api/project/energy` — the energy section (05-12-2026). `null` takes it
/// away. The engine starts again with the new section, on a device; on an IDE
/// instance nothing runs.
async fn update_project_energy(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(energy): Json<Option<hmi_core::EnergyConfig>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "energy"}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.energy = energy.clone(),
    )
    .await;
    if res.status().is_success() && !s.ide_only {
        if let Ok(project) = Project::load(&dir) {
            crate::energy::start(s.db.clone(), &dir, &project).await;
        }
    }
    res
}

// ── T-24 Project fingerprint ─────────────────────────────────────────────────

/// SHA-256 di `project.yaml` più tutti i sinottici, in ordine di nome.
///
/// Estratta dall'handler quando l'assistente (T-50) ha avuto bisogno della
/// stessa impronta da dentro il processo: la proposta se la porta dietro e il
/// browser rifiuta di applicarla se nel frattempo il progetto è cambiato. Una
/// seconda implementazione sarebbe divergita — è già successo tre volte in
/// questo repo, e ogni volta in silenzio.
pub(crate) fn calcola_impronta(dir: &std::path::Path) -> anyhow::Result<String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();

    let yaml = std::fs::read(dir.join("project.yaml"))
        .map_err(|e| anyhow::anyhow!("project.yaml: {e}"))?;
    hasher.update(&yaml);

    // I sinottici in ordine di nome file, per determinismo.
    let syn_dir = dir.join("synoptics");
    if syn_dir.is_dir() {
        let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(&syn_dir)
            .map_err(|e| anyhow::anyhow!("synoptics/: {e}"))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("yaml"))
            .collect();
        entries.sort();
        for path in &entries {
            // Il nome entra nell'hash: due file con lo stesso contenuto e nomi
            // diversi non sono lo stesso progetto.
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                hasher.update(name.as_bytes());
            }
            let content =
                std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            hasher.update(&content);
        }
    }

    // Le altre cartelle che il deploy porta: cornici (15-10-2026), faceplate,
    // ricette e immagini (17-10-2026). Cambiarne una cambia quello che il
    // pannello mostra, quindi il deploy non è più aggiornato; prima faceplate,
    // ricette e immagini non entravano, e un pannello con un faceplate vecchio
    // risultava «in sync» (piano docs/archive/2026-10-14-revisione-ide-collaudo-wp630.md).
    // Entrano solo le cartelle che ci sono: l'impronta di un progetto che non
    // le ha resta quella di prima.
    for (cartella, estensioni) in [
        ("cornici", &["yaml"][..]),
        ("planimetrie", &["yaml"][..]),
        ("faceplates", &["yaml"][..]),
        ("recipes", &["yaml"][..]),
        ("images", &["png", "jpg", "jpeg", "svg", "webp", "gif"][..]),
    ] {
        let d = dir.join(cartella);
        if !d.is_dir() {
            continue;
        }
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&d)
            .map_err(|e| anyhow::anyhow!("{cartella}/: {e}"))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|x| estensioni.contains(&x.to_ascii_lowercase().as_str()))
            })
            .collect();
        files.sort();
        for path in &files {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                hasher.update(cartella.as_bytes());
                hasher.update(b"/");
                hasher.update(name.as_bytes());
            }
            let content =
                std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            hasher.update(&content);
        }
    }

    // Le pagine di boot (T-72): una modifica allo splash marca il deploy come
    // non aggiornato. Entrano nell'hash solo se `boot/` c'è, così l'impronta di
    // un progetto senza pagine di boot resta quella di prima.
    let boot_dir = dir.join("boot");
    if boot_dir.is_dir() {
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&boot_dir)
            .map_err(|e| anyhow::anyhow!("boot/: {e}"))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("yaml") | Some("png")
                )
            })
            .collect();
        files.sort();
        for path in &files {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                hasher.update(b"boot/");
                hasher.update(name.as_bytes());
            }
            let content =
                std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            hasher.update(&content);
        }
    }

    // La logica PLC (23-10-2026): una modifica al programma del PLC marca il
    // deploy come non aggiornato. Entra solo se la cartella c'è, come `boot/`.
    crate::logica_plc::aggiungi_all_impronta(&mut hasher, dir);

    let digest = hasher.finalize();
    Ok(digest.iter().fold(String::new(), |mut s, b| {
        s.push_str(&format!("{:02x}", b));
        s
    }))
}

/// `GET /api/project/fingerprint` — SHA-256 of project.yaml + all synoptic YAMLs.
/// The fingerprint is deterministic: same file contents = same hash regardless of
/// when it is computed. Clients compare local vs. remote fingerprint to verify that
/// a deployment is in sync.
async fn get_project_fingerprint(State(s): State<AppState>) -> impl IntoResponse {
    use std::time::{SystemTime, UNIX_EPOCH};

    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let result = tokio::task::spawn_blocking(move || calcola_impronta(&dir)).await;

    match result {
        Ok(Ok(sha256)) => {
            let computed_at_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            Json(serde_json::json!({ "sha256": sha256, "computed_at_ms": computed_at_ms }))
                .into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ── T-20 GitOps ──────────────────────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct GitLogQuery {
    #[serde(default = "git_log_limit")]
    limit: u32,
    #[serde(default)]
    skip: u32,
}
fn git_log_limit() -> u32 {
    50
}

/// `GET /api/project/git/log?limit&skip` — i commit del ramo corrente.
async fn get_git_log(State(s): State<AppState>, Query(q): Query<GitLogQuery>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::task::spawn_blocking(move || gd.log(q.limit, q.skip)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Gli estremi di un confronto: nessuno = modifiche non committate, solo
/// `to` = quel commit contro il genitore, entrambi = due commit qualsiasi.
#[derive(serde::Deserialize)]
struct GitDiffQuery {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    path: Option<String>,
}

/// `GET /api/project/git/changes?from&to` — i file cambiati.
async fn get_git_changes(
    State(s): State<AppState>,
    Query(q): Query<GitDiffQuery>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::task::spawn_blocking(move || gd.file_cambiati(q.from.as_deref(), q.to.as_deref()))
        .await
    {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `GET /api/project/git/diff?from&to&path` — il diff unificato, in testo.
async fn get_git_diff(
    State(s): State<AppState>,
    Query(q): Query<GitDiffQuery>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::task::spawn_blocking(move || {
        gd.diff(q.from.as_deref(), q.to.as_deref(), q.path.as_deref())
    })
    .await
    {
        Ok(Ok(testo)) => Json(serde_json::json!({ "diff": testo })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Durante una prova git (il progetto riportato a un commit vecchio) ogni
/// richiesta che cambierebbe i file del progetto si ferma qui con 409.
///
/// Perché un filtro e non un controllo negli handler: i file del progetto si
/// scrivono da una dozzina di punti — `patch_project_se` per project.yaml, ma
/// sinottici, pagine di boot, faceplate, ricette e utenti hanno handler loro,
/// che non passano da `project_write_lock` — e un salvataggio fatto durante la
/// prova finirebbe su nessun ramo, sparendo al ritorno. Quali rotte: vedi
/// `git_deploy::rotta_bloccata_in_prova`, che copre per prefisso anche gli
/// endpoint che verranno.
async fn blocca_in_prova(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let modifica = !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    );
    if modifica && crate::git_deploy::rotta_bloccata_in_prova(req.uri().path()) {
        if let Some(dir) = s.project_dir.read().await.clone() {
            if let Some(sha) = crate::git_deploy::prova_in_corso(&dir) {
                let breve = sha.get(..8).unwrap_or(&sha);
                return (
                    StatusCode::CONFLICT,
                    format!(
                        "Stai provando la versione {breve} del progetto: finché la prova dura non si \
                         salva niente. Nella scheda Git scegli «Torna all'ultima» o «Riparti da qui»."
                    ),
                )
                    .into_response();
            }
        }
    }
    next.run(req).await
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct GitProvaBody {
    sha: String,
}

/// Dopo un cambio dei file da git: il runtime rilegge il progetto e avvisa i
/// client, come dopo un Deploy.
async fn dopo_cambio_git(s: &AppState, dir: &std::path::Path, cosa: &str) {
    soft_reload_project(s, dir).await;
    signal_project_changed(s, cosa);
}

/// `POST /api/project/git/prova` — riporta il progetto a un commit vecchio,
/// in prova: salvare è bloccato finché non si esce.
async fn git_entra_in_prova(
    State(s): State<AppState>,
    Json(body): Json<GitProvaBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    // Il lock: nessun salvataggio a metà mentre i file cambiano sotto.
    let esito = {
        let _scrittura = s.project_write_lock.lock().await;
        tokio::task::spawn_blocking(move || gd.entra_in_prova(&body.sha)).await
    };
    match esito {
        Ok(Ok(prova)) => {
            dopo_cambio_git(&s, &dir, "git: prova").await;
            Json(prova).into_response()
        }
        Ok(Err(e)) => (StatusCode::CONFLICT, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct GitForkBody {
    sha: String,
    new_name: String,
    /// Copiare anche `secrets.yaml`, che git non porta. Spento di default
    /// nell'editor: un fork per un altro impianto vuole credenziali sue.
    #[serde(default)]
    copia_segreti: bool,
}

/// `POST /api/project/git/fork` — un progetto nuovo nato da un commit di
/// questo, con la sua storia, senza `origin`. Nome e collocazione come
/// «Duplica» (`projects::cartella_nuovo_progetto`); il nuovo entra nel
/// registro dei progetti ma **non** si apre: lo sceglie chi l'ha creato.
async fn git_fork(State(s): State<AppState>, Json(body): Json<GitForkBody>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let nome = match crate::projects::safe_project_name(&body.new_name) {
        Ok(n) => n,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    let dst = match crate::projects::cartella_nuovo_progetto(&s, &dir, &nome).await {
        Ok(d) => d,
        Err(r) => return r,
    };
    // Il lock protegge un **lettore**, come in «Duplica»: un salvataggio a
    // metà durante la copia non deve finire nel fork.
    let esito = {
        let _scrittura = s.project_write_lock.lock().await;
        let dst = dst.clone();
        tokio::task::spawn_blocking(move || gd.fork_in(&dst, &body.sha, body.copia_segreti)).await
    };
    match esito {
        Ok(Ok(())) => {
            let chiave = crate::project_registry::riferimento(
                &crate::projects::segmento_da_percorso(s.projects_root.as_path(), &dst),
                &nome,
            );
            s.known_projects.touch(&chiave, &dst).await;
            (
                StatusCode::CREATED,
                Json(serde_json::json!({ "name": nome, "riferimento": chiave })),
            )
                .into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/git/prova/esci` — torna all'ultima versione.
async fn git_esci_dalla_prova(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    let esito = {
        let _scrittura = s.project_write_lock.lock().await;
        tokio::task::spawn_blocking(move || gd.esci_dalla_prova()).await
    };
    match esito {
        Ok(Ok(())) => {
            dopo_cambio_git(&s, &dir, "git: fine prova").await;
            Json(serde_json::json!({ "message": "ok" })).into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/git/prova/riparti` — «Riparti da qui»: un commit nuovo
/// con la versione provata, sul ramo, senza riscrivere la storia.
async fn git_riparti_da_qui(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    let esito = {
        let _scrittura = s.project_write_lock.lock().await;
        tokio::task::spawn_blocking(move || gd.riparti_da_qui()).await
    };
    match esito {
        Ok(Ok(msg)) => {
            dopo_cambio_git(&s, &dir, "git: riparti da qui").await;
            Json(serde_json::json!({ "message": msg })).into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `GET /api/project/git-status` — git commit info for the active project dir.
async fn get_git_status(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match gd.status() {
        Ok(st) => Json(st).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/deploy` — `git pull --ff-only` then soft-reload.
async fn trigger_deploy(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.pull()).await {
        Ok(Ok(msg)) => {
            soft_reload_project(&s, &dir).await;
            Json(serde_json::json!({ "message": msg })).into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/rollback` — `git reset --hard HEAD~1` then soft-reload.
async fn trigger_rollback(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir.clone());
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.rollback()).await {
        Ok(Ok(msg)) => {
            soft_reload_project(&s, &dir).await;
            Json(serde_json::json!({ "message": msg })).into_response()
        }
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9
struct GitCommitBody {
    #[serde(default)]
    message: String,
}

/// `POST /api/project/git/commit` — `git add -A && git commit -m <message>`.
async fn git_commit(
    State(s): State<AppState>,
    Json(body): Json<GitCommitBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    let message = body.message.trim().to_string();
    if message.is_empty() {
        return (StatusCode::BAD_REQUEST, "commit message is required").into_response();
    }
    let done = tokio::task::spawn_blocking(move || {
        let (stdout, warnings) = gd.commit_with_warnings(&message)?;
        Ok::<_, anyhow::Error>((stdout, warnings, gd.last_commit_summary().ok()))
    })
    .await;
    match done {
        // `message` keeps the old shape (output of git, then the warnings) for
        // other clients; the IDE reads `summary` and `warnings`.
        Ok(Ok((stdout, warnings, summary))) => Json(serde_json::json!({
            "message": std::iter::once(stdout).chain(warnings.iter().cloned()).collect::<Vec<_>>().join("\n\n"),
            "warnings": warnings,
            "summary": summary,
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// An error of the last-commit commands as a response: 409 for a published
/// commit (the IDE says it in its own words), 400 for the rest.
fn last_commit_error(e: anyhow::Error) -> Response {
    let text = e.to_string();
    let code = if text == crate::git_deploy::LAST_COMMIT_PUBLISHED {
        StatusCode::CONFLICT
    } else {
        StatusCode::BAD_REQUEST
    };
    (code, text).into_response()
}

/// `POST /api/project/git/amend` — a new message for the last commit, if it
/// is not published (plan `2026-11-30-scheda-git-per-flusso.md`).
async fn git_amend(
    State(s): State<AppState>,
    Json(body): Json<GitCommitBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    let message = body.message.trim().to_string();
    if message.is_empty() {
        return (StatusCode::BAD_REQUEST, "commit message is required").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.amend_message(&message)).await {
        Ok(Ok(summary)) => Json(serde_json::json!({ "summary": summary })).into_response(),
        Ok(Err(e)) => last_commit_error(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/git/undo-commit` — the last commit goes, its changes
/// stay in the project. The files do not change: no reload.
async fn git_undo_commit(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.undo_last_commit()).await {
        Ok(Ok(())) => Json(serde_json::json!({ "message": "ok" })).into_response(),
        Ok(Err(e)) => last_commit_error(e),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/git/push` — `git push` to default remote/branch.
async fn git_push(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.push()).await {
        Ok(Ok(msg)) => Json(serde_json::json!({ "message": msg })).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct GitInitBody {
    /// `None` = solo `git init` (progetto già locale senza remote, o non
    /// ancora deciso a quale repository agganciarlo). `Some(url)` = imposta/
    /// sostituisce anche `origin`.
    #[serde(default)]
    remote_url: Option<String>,
    /// Nome di una chiave in `~/.ssh` (vedi `GET /api/project/git/ssh-keys`);
    /// `None` = quella che ssh sceglierebbe da solo.
    #[serde(default)]
    ssh_key: Option<String>,
}

/// `POST /api/project/git/init` — aggancia il progetto (non l'app SWS) a un
/// repository: `git init` (idempotente) + opzionale `origin`. Prima di questo
/// endpoint `GitOpsPanel` restava vuoto per un progetto senza `.git` — non
/// c'era modo di iniziare da qui.
async fn git_init(State(s): State<AppState>, Json(body): Json<GitInitBody>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    let remote_url = body
        .remote_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(String::from);
    let ssh_key = body.ssh_key.filter(|k| !k.trim().is_empty());
    match tokio::task::spawn_blocking(move || {
        gd.init_remote(remote_url.as_deref(), ssh_key.as_deref())
    })
    .await
    {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `GET /api/project/git/ssh-keys` — i nomi delle chiavi private in `~/.ssh`
/// della macchina che esegue git (quella del runtime, non del browser).
async fn list_git_ssh_keys(State(s): State<AppState>) -> impl IntoResponse {
    // Prima la chiave del progetto, se c'è: nel cloud è l'unica che può
    // esistere (il container non ha un `~/.ssh` suo).
    let progetto = active_dir(&s).await.ok();
    match tokio::task::spawn_blocking(move || {
        let mut nomi = Vec::new();
        if let Some(d) = progetto {
            if crate::git_deploy::GitDeploy::new(d)
                .chiave_pubblica_progetto()
                .is_some()
            {
                nomi.push(crate::git_deploy::CHIAVE_PROGETTO.to_string());
            }
        }
        nomi.extend(crate::git_deploy::chiavi_ssh_disponibili());
        nomi
    })
    .await
    {
        Ok(nomi) => Json(nomi).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Serialize)]
struct ChiaveProgetto {
    /// La chiave pubblica (`ssh-ed25519 AAAA… sws:<progetto>`), `None` se non c'è.
    pubblica: Option<String>,
}

/// `GET /api/project/git/ssh-key/progetto` — la chiave pubblica del progetto.
async fn get_chiave_progetto(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    Json(ChiaveProgetto {
        pubblica: gd.chiave_pubblica_progetto(),
    })
    .into_response()
}

/// `POST /api/project/git/ssh-key/progetto` — genera la chiave del progetto (se
/// non c'è già) e restituisce la pubblica, da registrare come deploy key.
async fn genera_chiave_progetto(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    match tokio::task::spawn_blocking(move || gd.genera_chiave_progetto()).await {
        Ok(Ok(p)) => Json(ChiaveProgetto { pubblica: Some(p) }).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct GitSshKeyBody {
    /// `None` (o vuoto) = torna alla chiave predefinita di ssh.
    #[serde(default)]
    ssh_key: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct GitIdentityBody {
    /// Vuoto o assente = si torna al valore globale di git.
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

/// `PUT /api/project/git/identity` — nome ed email con cui si firmano i
/// commit di **questo** progetto, nel suo `.git/config`.
async fn set_git_identity(
    State(s): State<AppState>,
    Json(body): Json<GitIdentityBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || {
        gd.imposta_identita(body.name.as_deref(), body.email.as_deref())
    })
    .await
    {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `PUT /api/project/git/ssh-key` — sceglie la chiave SSH del repository del
/// progetto (per un repository già agganciato; al primo aggancio la porta
/// `git/init`).
async fn set_git_ssh_key(
    State(s): State<AppState>,
    Json(body): Json<GitSshKeyBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    let ssh_key = body.ssh_key.filter(|k| !k.trim().is_empty());
    match tokio::task::spawn_blocking(move || gd.imposta_chiave_ssh(ssh_key.as_deref())).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `GET /api/project/git/tags` — elenco tag del progetto, più recente prima.
async fn list_git_tags(State(s): State<AppState>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.list_tags()).await {
        Ok(Ok(tags)) => Json(tags).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct CreateTagBody {
    name: String,
    #[serde(default)]
    message: Option<String>,
}

/// `POST /api/project/git/tags` — crea un tag (annotato se `message` è dato).
async fn create_git_tag(
    State(s): State<AppState>,
    Json(body): Json<CreateTagBody>,
) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "tag name is required").into_response();
    }
    let message = body
        .message
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(String::from);
    match tokio::task::spawn_blocking(move || gd.create_tag(&name, message.as_deref())).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/project/git/tags/:name/push` — pubblica un tag esistente su `origin`.
async fn push_git_tag(State(s): State<AppState>, Path(name): Path<String>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.push_tag(&name)).await {
        Ok(Ok(msg)) => Json(serde_json::json!({ "message": msg })).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `DELETE /api/project/git/tags/:name` — elimina un tag (locale + remote se configurato).
async fn delete_git_tag(State(s): State<AppState>, Path(name): Path<String>) -> impl IntoResponse {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let gd = crate::git_deploy::GitDeploy::new(dir);
    if !gd.is_git_repo() {
        return (StatusCode::BAD_REQUEST, "not a git repository").into_response();
    }
    match tokio::task::spawn_blocking(move || gd.delete_tag(&name)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Reload project YAML without restarting sources or clearing the historian.
/// Used by GitOps deploy/rollback to apply config changes from new commits.
async fn soft_reload_project(s: &AppState, dir: &std::path::Path) {
    let project = match Project::load(dir) {
        Ok(p) => p,
        Err(e) => {
            warn!("git deploy: project reload failed: {e:#}");
            return;
        }
    };
    // Prima qui mancavano scale, tipi, ruoli di scrittura e la rimozione dei
    // tag spariti: un deploy da git con una scala nuova mostrava il valore
    // grezzo fino al riavvio (Fase 0d).
    crate::projects::apply_tags(
        &s.db,
        &s.derived_tags,
        &s.generator_tags,
        &project.tags,
        &project.types,
    )
    .await;
    refresh_history_routes(s, &project).await;
    s.alarms.load(project.alarms.clone()).await;
    s.alarms.seed_inhibit_values(&s.db).await;
    {
        let mut funcs = s.functions.write().await;
        funcs.clear();
        for f in &project.functions {
            funcs.insert(f.name.clone(), f.clone());
        }
    }
    ricarica_lingue_notifiche(s, dir).await;
    info!(dir = %dir.display(), "git deploy: project soft-reloaded");
}

/// Il token di Twilio che torna dall'IDE mascherato o vuoto vuol dire «tieni
/// quello salvato» (P4, 26-10-2026). Uno nuovo, scritto a mano, vince.
///
/// Lo stesso per il **segreto della chiave API** (29-10-2026). Mancava: l'IDE
/// lo rilegge mascherato come gli altri segreti, e al salvataggio successivo
/// tornava `********`, che finiva su disco come se fosse il segreto vero — e
/// Twilio rispondeva 401 a ogni invio. Con una differenza: il segreto salvato
/// si tiene **solo se la chiave è la stessa**. Il segreto di una chiave vecchia
/// non apre quella nuova, e rimetterlo direbbe «a posto» a una configurazione
/// che non lo è.
fn ripristina_token_twilio(
    cfg: &mut hmi_core::NotificationConfig,
    salvata: Option<&hmi_core::NotificationConfig>,
) {
    if let Some(tw) = cfg.twilio.as_mut() {
        let prima = salvata.and_then(|n| n.twilio.as_ref());
        if tw.auth_token == MASKED_PASSWORD || tw.auth_token.is_empty() {
            tw.auth_token = prima.map(|t| t.auth_token.clone()).unwrap_or_default();
        }
        if segreto_chiave_da_ripristinare(tw) {
            tw.api_key_secret = prima
                .filter(|t| !tw.api_key_sid.is_empty() && t.api_key_sid == tw.api_key_sid)
                .map(|t| t.api_key_secret.clone())
                .unwrap_or_default();
        }
    }
}

/// Il segreto della chiave API è tornato mascherato, o vuoto accanto a un SID
/// di chiave: vuol dire «tieni quello salvato».
fn segreto_chiave_da_ripristinare(tw: &hmi_core::TwilioConfig) -> bool {
    tw.api_key_secret == MASKED_PASSWORD
        || (tw.api_key_secret.is_empty() && !tw.api_key_sid.is_empty())
}

#[cfg(test)]
mod prove_token_twilio {
    use super::*;

    #[test]
    fn il_token_mascherato_o_vuoto_resta_quello_salvato() {
        let salvata = hmi_core::NotificationConfig {
            twilio: Some(hmi_core::TwilioConfig {
                account_sid: "AC".into(),
                auth_token: "vero".into(),
                api_key_sid: String::new(),
                api_key_secret: String::new(),
                numero: "+39".into(),
            }),
            ..Default::default()
        };
        for arriva in [MASKED_PASSWORD, ""] {
            let mut c = hmi_core::NotificationConfig {
                twilio: Some(hmi_core::TwilioConfig {
                    account_sid: "AC".into(),
                    auth_token: arriva.into(),
                    api_key_sid: String::new(),
                    api_key_secret: String::new(),
                    numero: "+39".into(),
                }),
                ..Default::default()
            };
            ripristina_token_twilio(&mut c, Some(&salvata));
            assert_eq!(
                c.twilio.unwrap().auth_token,
                "vero",
                "«{arriva}» non deve cancellare il token"
            );
        }
        let mut nuovo = hmi_core::NotificationConfig {
            twilio: Some(hmi_core::TwilioConfig {
                account_sid: "AC".into(),
                auth_token: "nuovo".into(),
                api_key_sid: String::new(),
                api_key_secret: String::new(),
                numero: "+39".into(),
            }),
            ..Default::default()
        };
        ripristina_token_twilio(&mut nuovo, Some(&salvata));
        assert_eq!(nuovo.twilio.unwrap().auth_token, "nuovo");
    }

    /// Il segreto della chiave API tornava `********` e finiva su disco così.
    #[test]
    fn il_segreto_della_chiave_mascherato_resta_quello_salvato_se_la_chiave_e_la_stessa() {
        let tw = |sid: &str, segreto: &str| hmi_core::NotificationConfig {
            twilio: Some(hmi_core::TwilioConfig {
                account_sid: "AC".into(),
                auth_token: "tok".into(),
                api_key_sid: sid.into(),
                api_key_secret: segreto.into(),
                numero: "+39".into(),
            }),
            ..Default::default()
        };
        let salvata = tw("SK1", "vero");
        for arriva in [MASKED_PASSWORD, ""] {
            let mut c = tw("SK1", arriva);
            ripristina_token_twilio(&mut c, Some(&salvata));
            assert_eq!(
                c.twilio.unwrap().api_key_secret,
                "vero",
                "«{arriva}» con la stessa chiave"
            );
        }
        // Una chiave nuova col segreto mascherato: niente segreto, non quello della vecchia.
        let mut altra = tw("SK2", MASKED_PASSWORD);
        ripristina_token_twilio(&mut altra, Some(&salvata));
        assert_eq!(altra.twilio.unwrap().api_key_secret, "");
        // Un segreto nuovo scritto a mano vince.
        let mut nuovo = tw("SK1", "nuovo");
        ripristina_token_twilio(&mut nuovo, Some(&salvata));
        assert_eq!(nuovo.twilio.unwrap().api_key_secret, "nuovo");
        // Senza chiave, un segreto vuoto resta vuoto.
        let mut senza = tw("", "");
        ripristina_token_twilio(&mut senza, Some(&salvata));
        assert_eq!(senza.twilio.unwrap().api_key_secret, "");
    }
}

/// `PUT /api/project/notifications` — save SMTP / notification config and hot-swap supervisor.
/// Preserves the existing SMTP password if the caller sends the masked placeholder.
async fn update_project_notifications(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(config): Json<Option<NotificationConfig>>,
) -> Response {
    s.audit.log(
        "project.change",
        Some(user.username),
        serde_json::json!({"what": "notifications", "enabled": config.is_some()}),
    );
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };

    // Difesa in profondità: se stiamo per perdere un bot_token già salvato,
    // dirlo. Non è ipotetico — un client che manda `notifications` senza la
    // sezione `telegram` (bozza della UI disallineata) cancellava il token in
    // silenzio, e la sola guardia sul placeholder mascherato non lo copriva.
    // Qui non si cambia semantica (disabilitare Telegram deve poterlo
    // rimuovere), si rende l'evento visibile nel log invece che invisibile.
    if let Ok(existing) = Project::load(&dir) {
        let had_token = existing
            .notifications
            .as_ref()
            .and_then(|n| n.telegram.as_ref())
            .map(|t| !t.bot_token.trim().is_empty())
            .unwrap_or(false);
        let keeps_telegram = config
            .as_ref()
            .map(|c| c.telegram.is_some())
            .unwrap_or(false);
        if had_token && !keeps_telegram {
            warn!(
                "notifications: la nuova configurazione non contiene Telegram —                  il bot_token salvato viene rimosso. Se non era intenzionale,                  ri-inseriscilo in Configurazione → Progetto → Notifiche."
            );
        }
    }

    // Preserve existing secrets when the UI sends the masked placeholder
    // (SMTP password, Telegram bot token).
    let config = if let Some(mut cfg) = config {
        let needs_smtp = cfg
            .smtp
            .as_ref()
            .map(|s| s.password.as_deref() == Some(MASKED_PASSWORD))
            .unwrap_or(false);
        let needs_tg = cfg
            .telegram
            .as_ref()
            .map(|t| t.bot_token == MASKED_PASSWORD)
            .unwrap_or(false);
        // Il token di Twilio (P4, 26-10-2026): mascherato come gli altri, e
        // vuoto vuol dire «tieni quello salvato» (il campo lo dice).
        let needs_tw = cfg
            .twilio
            .as_ref()
            .map(|t| {
                t.auth_token == MASKED_PASSWORD
                    || t.auth_token.is_empty()
                    || segreto_chiave_da_ripristinare(t)
            })
            .unwrap_or(false);
        if needs_smtp || needs_tg || needs_tw {
            if let Ok(existing) = Project::load(&dir) {
                let existing_notif = existing.notifications;
                if needs_smtp {
                    if let Some(smtp) = &mut cfg.smtp {
                        smtp.password = existing_notif
                            .as_ref()
                            .and_then(|n| n.smtp.as_ref())
                            .and_then(|s| s.password.clone());
                    }
                }
                if needs_tw {
                    ripristina_token_twilio(&mut cfg, existing_notif.as_ref());
                }
                if needs_tg {
                    if let (Some(tg), Some(tok)) = (
                        cfg.telegram.as_mut(),
                        existing_notif
                            .as_ref()
                            .and_then(|n| n.telegram.as_ref())
                            .map(|t| t.bot_token.clone()),
                    ) {
                        tg.bot_token = tok;
                    }
                }
            }
        }
        Some(cfg)
    } else {
        None
    };

    let config_clone = config.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.notifications = config_clone,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        riavvia_notifiche(&s, config).await;
    }
    res
}

/// Rifà la fotografia della tabella lingue delle notifiche, **solo se stanno
/// già girando**: a impianto disarmato dall'operatore (Q33) o con le notifiche
/// spente non si avvia niente per un cambio di traduzioni.
async fn ricarica_lingue_notifiche(s: &AppState, dir: &std::path::Path) {
    if s.notification_supervisor.read().await.is_none() {
        return;
    }
    let notifiche = Project::load(dir).ok().and_then(|p| p.notifications);
    riavvia_notifiche(s, notifiche).await;
}

/// Riavvia il canale Telegram e il supervisore delle notifiche con la
/// configurazione data e la tabella lingue **riletta dal progetto aperto**.
/// Serve a chi cambia le notifiche e a chi cambia la tabella lingue: entrambi
/// fotografano `LanguageTable` all'avvio, e senza un riavvio un token nuovo
/// (`{{t0031}}`) arriva grezzo sul telefono di chi è di turno.
async fn riavvia_notifiche(s: &AppState, config: Option<hmi_core::NotificationConfig>) {
    // Hot-swap the Telegram sender (config swap keeps the script `tx` alive)
    // then restart the notification supervisor with the shared sink.
    // La tabella lingue si rilegge dal progetto aperto: cambiare le
    // notifiche non deve far ripartire il canale con una tabella vuota, che
    // manderebbe token grezzi a chi è di turno.
    let lingue_tg = crate::router::active_dir(s)
        .await
        .ok()
        .and_then(|d| hmi_core::Project::load(&d).ok())
        .map(|p| p.languages)
        .unwrap_or_default();
    let codice_tg = config
        .as_ref()
        .map(|n| n.lingua_per(hmi_core::CanaleNotifica::Telegram, &lingue_tg.default))
        .unwrap_or_else(|| lingue_tg.default.clone());
    let sinks = crate::telegram::restart_sender(
        s,
        config.as_ref().and_then(|n| n.telegram.clone()),
        (lingue_tg, codice_tg),
    )
    .await;
    // Aggiorna anche il sink delle funzioni (engine condiviso) senza reopen.
    s.py.set_telegram_sink(sinks.as_ref().map(|k| k.text.clone()));
    if let Some(old) = s.notification_supervisor.write().await.take() {
        old.stop();
    }
    if s.ide_only {
        // Stessa regola dell'apertura (`start_project_services`): nell'IDE
        // salvare le notifiche non le accende.
        return;
    }
    if let Some(mut cfg) = config {
        // Senza una posta del progetto, quella dell'istanza (10-11-2026).
        cfg.smtp = crate::notifications::smtp_effettivo(s, cfg.smtp.as_ref()).await;
        // La tabella lingue si rilegge dal progetto aperto: cambiare le
        // notifiche non deve far ripartire il supervisore con una tabella
        // vuota, che manderebbe token grezzi.
        let lingue = crate::router::active_dir(s)
            .await
            .ok()
            .and_then(|d| hmi_core::Project::load(&d).ok())
            .map(|p| p.languages)
            .unwrap_or_default();
        let sup = crate::notifications::NotificationSupervisor::start(
            s.alarms.clone(),
            cfg,
            sinks.map(|k| k.messages),
            lingue,
        );
        *s.notification_supervisor.write().await = Some(sup);
    }
}

/// DTO API di `PageLayoutConfig` (Q9): stessa forma, ma con
/// `deny_unknown_fields`. L'attributo non può stare su `PageLayoutConfig`
/// stessa, che è anche la struct di `project.yaml` — la tolleranza su disco
/// è voluta (forward-compat). Questo endpoint è il caso che ha originato Q9:
/// un PUT con `width`/`height` rispondeva 204 scartandoli in silenzio.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PageLayoutBody {
    size_mode: hmi_core::project::PageSizeMode,
    #[serde(default)]
    aspect_ratio: Option<String>,
    #[serde(default)]
    home_page_id: Option<String>,
    #[serde(default)]
    hide_viewer_chrome: Option<bool>,
    #[serde(default)]
    show_function_tester: Option<bool>,
    #[serde(default)]
    boot_page_id: Option<String>,
    #[serde(default)]
    default_width: Option<f64>,
    #[serde(default)]
    default_height: Option<f64>,
    #[serde(default)]
    default_background: Option<String>,
    #[serde(default)]
    default_background_dark: Option<String>,
    #[serde(default)]
    page_tree: Option<Vec<hmi_core::PageTreeNode>>,
    #[serde(default)]
    cornice_predefinita: Option<String>,
    #[serde(default)]
    dispositivo: Option<String>,
    #[serde(default)]
    orientation: Option<hmi_core::project::Orientation>,
}

impl From<PageLayoutBody> for PageLayoutConfig {
    fn from(b: PageLayoutBody) -> Self {
        PageLayoutConfig {
            size_mode: b.size_mode,
            aspect_ratio: b.aspect_ratio,
            home_page_id: b.home_page_id,
            hide_viewer_chrome: b.hide_viewer_chrome,
            show_function_tester: b.show_function_tester,
            boot_page_id: b.boot_page_id,
            default_width: b.default_width,
            default_height: b.default_height,
            default_background: b.default_background,
            default_background_dark: b.default_background_dark,
            page_tree: b.page_tree,
            cornice_predefinita: b.cornice_predefinita,
            dispositivo: b.dispositivo,
            // Landscape is the absence of the field, as in every project so far.
            orientation: b
                .orientation
                .filter(|o| *o == hmi_core::project::Orientation::Portrait),
        }
    }
}

/// `PUT /api/project/page-layout` — save the project-wide page sizing mode
/// (Fixed/Ratio/Fluid) + home page. `null` body clears it (reverts to legacy
/// Fixed default).
async fn update_project_page_layout(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(config): Json<Option<PageLayoutBody>>,
) -> Response {
    let config: Option<PageLayoutConfig> = config.map(Into::into);
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let config_clone = config.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.page_layout = config_clone,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "page_layout"}),
        );
        // T-72 F5: abilitare (o togliere) la pagina di boot cambia cosa l'host
        // deve installare. Non passa da `signal_project_changed`: nessun viewer
        // deve ricaricare niente per questo.
        let config_dir = s.config_dir.clone();
        crate::boot_image::publish(&config_dir, &dir, crate::boot_image::Occasione::Modifica).await;
    }
    res
}

/// `PUT /api/project/pannello` — lo schermo del pannello (12-11-2026): i
/// fotogrammi al secondo dei viewer e, dal 13-11, luce, riposo e beep. Corpo
/// `null` (o tutto vuoto) = i predefiniti. Un valore fuori dai limiti
/// (`PannelloConfig::valida`) è un 400: meglio dirlo che riportarlo nei
/// limiti in silenzio.
async fn update_project_pannello(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(pannello): Json<Option<hmi_core::project::PannelloConfig>>,
) -> Response {
    use hmi_core::project::PannelloConfig;
    let pannello = pannello.filter(|p| *p != PannelloConfig::default());
    if let Some(Err(e)) = pannello.as_ref().map(PannelloConfig::valida) {
        return (StatusCode::BAD_REQUEST, e).into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.pannello = pannello,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "pannello"}),
        );
    }
    res
}

#[derive(Debug, serde::Deserialize)]
struct LockBody {
    tab: String,
    /// Take the lock from the tab that holds it.
    #[serde(default)]
    take: bool,
}

/// A tab id as the IDE makes them: short, letters, digits and dashes.
fn tab_id_ok(tab: &str) -> bool {
    !tab.is_empty() && tab.len() <= 64 && tab.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The key of the open project's lock: its folder.
async fn lock_key(s: &AppState) -> Option<String> {
    s.project_dir
        .read()
        .await
        .as_ref()
        .map(|d| d.to_string_lossy().to_string())
}

/// `POST /api/project/lock` — claim the lock of the open project, or keep it
/// alive (the heartbeat). Body `{tab, take}`; answer `{held, holder?}`.
async fn project_lock_claim(
    State(s): State<AppState>,
    user: Option<Extension<AuthUser>>,
    Json(body): Json<LockBody>,
) -> Response {
    if !tab_id_ok(&body.tab) {
        return (StatusCode::BAD_REQUEST, "invalid tab id").into_response();
    }
    let Some(key) = lock_key(&s).await else {
        return (StatusCode::SERVICE_UNAVAILABLE, "no active project").into_response();
    };
    let user = user.map(|Extension(u)| u.username);
    let claim = s.project_lock.claim(
        &key,
        &body.tab,
        user.as_deref(),
        body.take,
        std::time::Instant::now(),
        hmi_core::now_ms(),
    );
    if body.take {
        info!(project = %key, user = ?user, "project lock: control taken");
    }
    Json(claim).into_response()
}

/// `POST /api/project/lock/release` — the tab lets the lock go.
async fn project_lock_release(State(s): State<AppState>, Json(body): Json<LockBody>) -> Response {
    if let Some(key) = lock_key(&s).await {
        s.project_lock.release(&key, &body.tab);
    }
    StatusCode::NO_CONTENT.into_response()
}

/// A project write from a tab that does not hold the lock: 423. Requests
/// without the tab header pass, as without `If-Match`.
async fn guard_project_lock(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let write = !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
    );
    if write && crate::project_lock::route_needs_lock(req.uri().path()) {
        let tab = req
            .headers()
            .get(crate::project_lock::TAB_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        if let (Some(tab), Some(key)) = (tab, lock_key(&s).await) {
            if !s
                .project_lock
                .may_write(&key, &tab, std::time::Instant::now())
            {
                let mut r = (
                    StatusCode::LOCKED,
                    "the project is being edited in another IDE tab: this one is read-only",
                )
                    .into_response();
                r.headers_mut().insert(
                    "x-sws-conflitto",
                    axum::http::HeaderValue::from_static("lock"),
                );
                return r;
            }
        }
    }
    next.run(req).await
}

/// `PUT /api/project/last-device` — the panel this project was last connected
/// to (plan `docs/archive/2026-11-20-dispositivo-ricordato-per-progetto.md`).
/// Body `{url, username}`, or `null` to forget it. Never a password.
async fn update_project_last_device(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(device): Json<Option<hmi_core::project::LastDevice>>,
) -> Response {
    let device = device.map(|d| hmi_core::project::LastDevice {
        url: d.url.trim().trim_end_matches('/').to_string(),
        username: d.username.trim().to_string(),
    });
    if let Some(Err(e)) = device.as_ref().map(hmi_core::project::LastDevice::validate) {
        return (StatusCode::BAD_REQUEST, e).into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.last_device = device,
    )
    .await
}

/// The body of `PUT /api/project/control-panel`. The PIN goes in plain and is
/// stored hashed; leaving `pin` out keeps the one there is.
#[derive(Debug, serde::Deserialize)]
struct ControlPanelUpdate {
    enabled: bool,
    /// The two opening ways, one by one; left out = as they are.
    #[serde(default)]
    gesture_enabled: Option<bool>,
    #[serde(default)]
    button_enabled: Option<bool>,
    /// A new project PIN: six characters `0-9a-f`, what the screen's keypad types.
    #[serde(default)]
    pin: Option<String>,
    /// Back to the device's initial PIN (the low six hex digits of the MAC).
    #[serde(default)]
    reset_pin: bool,
    /// Whether the device may have a corner that reboots; left out = as it is.
    #[serde(default)]
    reboot_corner_enabled: Option<bool>,
}

/// The project PIN as the keypad of the control panel can type it.
fn valid_control_panel_pin(pin: &str) -> Result<String, &'static str> {
    let pin = pin.trim().to_ascii_lowercase();
    if pin.len() != 6 || !pin.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("the PIN is six characters, digits 0-9 and letters a-f");
    }
    Ok(pin)
}

/// The project's `control_panel` after an update: a new hash replaces the old
/// one, `reset` drops it, neither keeps it. The defaults leave no section.
fn apply_control_panel(
    p: &mut Project,
    enabled: bool,
    ways: (Option<bool>, Option<bool>),
    new_hash: Option<String>,
    reset: bool,
    reboot_corner: Option<bool>,
) {
    use hmi_core::project::ControlPanelConfig;
    let old = p.control_panel.take().unwrap_or_default();
    let pin_hash = if reset {
        None
    } else {
        new_hash.or(old.pin_hash)
    };
    let cfg = ControlPanelConfig {
        enabled,
        gesture_enabled: ways.0.unwrap_or(old.gesture_enabled),
        button_enabled: ways.1.unwrap_or(old.button_enabled),
        pin_hash,
        reboot_corner_enabled: reboot_corner.unwrap_or(old.reboot_corner_enabled),
    };
    p.control_panel = (cfg != ControlPanelConfig::default()).then_some(cfg);
}

/// `PUT /api/project/control-panel` — the device control panel (plan
/// `docs/archive/2026-11-13-pannello-di-controllo.md`, phase 6): whether the
/// gesture and the synoptic action open it, and the project's service PIN.
async fn update_project_control_panel(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(body): Json<ControlPanelUpdate>,
) -> Response {
    let new_hash = match body.pin.as_deref().map(valid_control_panel_pin) {
        None => None,
        Some(Err(e)) => return (StatusCode::BAD_REQUEST, e).into_response(),
        Some(Ok(pin)) => match hmi_auth::hash_password(&pin) {
            Ok(h) => Some(h),
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
    };
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let pin_changed = new_hash.is_some() || body.reset_pin;
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| {
            apply_control_panel(
                p,
                body.enabled,
                (body.gesture_enabled, body.button_enabled),
                new_hash,
                body.reset_pin,
                body.reboot_corner_enabled,
            )
        },
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        crate::control_panel::enforce_project(&s.config_dir, &dir).await;
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "control_panel", "enabled": body.enabled, "pin_changed": pin_changed, "reboot_corner_enabled": body.reboot_corner_enabled}),
        );
    }
    res
}

/// `PUT /api/project/ai` — le regole di contesto dell'IA del progetto. Corpo
/// `null` (o tutto vuoto) = nessuna regola. Un campo oltre il tetto di
/// lunghezza è un 400, come nel validatore.
async fn update_project_ai(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(regole): Json<Option<hmi_core::project::RegoleIa>>,
) -> Response {
    let regole = regole.filter(|r| *r != hmi_core::project::RegoleIa::default());
    if let Some((campo, n)) = regole
        .as_ref()
        .and_then(|r| r.troppo_lunghi().into_iter().next())
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": format!(
                "la regola IA «{campo}» è lunga {n} caratteri: il massimo è {}",
                hmi_core::project::REGOLE_IA_MAX) })),
        )
            .into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.ai = regole,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "ai"}),
        );
    }
    res
}

/// `PUT /api/project/symbol-style` — lo stile dei simboli del progetto. Corpo
/// `null` = tutto predefinito. Un colore che non è `#rrggbb`, un volume fuori da
/// 0..100 o una durata negativa sono un 400: è meglio dirlo qui che scoprire sul
/// pannello un colore che LVGL scarta in silenzio.
async fn update_project_symbol_style(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(stile): Json<Option<StileSimboliBody>>,
) -> Response {
    let stile = match stile.map(StileSimboliBody::valida).transpose() {
        Ok(v) => v.filter(|x| *x != hmi_core::project::StileSimboliProgetto::default()),
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response()
        }
    };
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.symbol_style = stile,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "symbol_style"}),
        );
        // I viewer aperti devono ridisegnare i simboli con lo stile nuovo.
        signal_project_changed(&s, "symbol_style");
    }
    res
}

/// `PUT /api/project/object-style` — the object style of the project. Body
/// `null` or `{ "name": "classic" }` = no key in the file, the look of today.
/// A name that is not in the table is a 400: the panel would draw `classic`
/// and nobody would know why.
async fn update_project_object_style(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Option<ObjectStyleBody>>,
) -> Response {
    let style = match body {
        Some(b) if !hmi_core::object_style::is_known(&b.name) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("unknown object style: {}", b.name),
                    "names": hmi_core::object_style::names(),
                })),
            )
                .into_response()
        }
        Some(b) if b.name != hmi_core::object_style::DEFAULT_STYLE => {
            Some(hmi_core::project::ObjectStyle { name: b.name })
        }
        _ => None,
    };
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.object_style = style,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "object_style"}),
        );
        // The open viewers must draw the pages again with the new style.
        signal_project_changed(&s, "object_style");
    }
    res
}

#[derive(serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)] // Q9: API-only payload, an unknown field is a 400
struct ObjectStyleBody {
    name: String,
}

#[derive(serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct StileSimboliBody {
    #[serde(default)]
    state_off_color: Option<String>,
    #[serde(default)]
    state_on_color: Option<String>,
    #[serde(default)]
    state_alarm_color: Option<String>,
    #[serde(default)]
    materials: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    volume: Option<f64>,
    #[serde(default)]
    outline_color: Option<String>,
    #[serde(default)]
    outline_width: Option<f64>,
    #[serde(default)]
    spin_s: Option<f64>,
    #[serde(default)]
    blink_ms: Option<f64>,
    #[serde(default)]
    level_transition_ms: Option<f64>,
}

impl StileSimboliBody {
    fn valida(self) -> Result<hmi_core::project::StileSimboliProgetto, String> {
        let hex = |nome: &str, v: Option<String>| -> Result<Option<String>, String> {
            match v
                .map(|x| x.trim().to_ascii_lowercase())
                .filter(|x| !x.is_empty())
            {
                None => Ok(None),
                Some(x)
                    if x.len() == 7
                        && x.starts_with('#')
                        && x[1..].chars().all(|c| c.is_ascii_hexdigit()) =>
                {
                    Ok(Some(x))
                }
                Some(x) => Err(format!("{nome}: «{x}» non è un colore #rrggbb")),
            }
        };
        let mut materials = std::collections::BTreeMap::new();
        for (k, v) in self.materials {
            if let Some(c) = hex(&format!("materials.{k}"), Some(v))? {
                materials.insert(k, c);
            }
        }
        let fra = |nome: &str, v: Option<f64>, min: f64, max: f64| -> Result<Option<f64>, String> {
            match v {
                Some(x) if !x.is_finite() || x < min || x > max => {
                    Err(format!("{nome}: {x} fuori da {min}..{max}"))
                }
                v => Ok(v),
            }
        };
        Ok(hmi_core::project::StileSimboliProgetto {
            state_off_color: hex("state_off_color", self.state_off_color)?,
            state_on_color: hex("state_on_color", self.state_on_color)?,
            state_alarm_color: hex("state_alarm_color", self.state_alarm_color)?,
            materials,
            volume: fra("volume", self.volume, 0.0, 100.0)?,
            outline_color: hex("outline_color", self.outline_color)?,
            outline_width: fra("outline_width", self.outline_width, 0.0, 10.0)?,
            spin_s: fra("spin_s", self.spin_s, 0.05, 3600.0)?,
            blink_ms: fra("blink_ms", self.blink_ms, 50.0, 60000.0)?,
            level_transition_ms: fra(
                "level_transition_ms",
                self.level_transition_ms,
                0.0,
                60000.0,
            )?,
        })
    }
}

/// Il motore di rendering del progetto. `None` significa **togliere** il
/// campo, cioè tornare al default: un progetto senza `target` è web, come
/// tutti quelli creati prima che il campo esistesse (`wanted_engine`).
#[derive(serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct ProjectTargetBody {
    kind: hmi_core::project::ProjectTargetKind,
    /// Tolto dal modello l'08-11-2026 (non lo leggeva nessuno). Si accetta
    /// ancora e si butta: un IDE di prima che lo manda non deve prendere un 400.
    #[serde(default, rename = "framebuffer_device")]
    _framebuffer_device: Option<serde::de::IgnoredAny>,
}

impl From<ProjectTargetBody> for hmi_core::project::ProjectTarget {
    fn from(b: ProjectTargetBody) -> Self {
        hmi_core::project::ProjectTarget { kind: b.kind }
    }
}

/// `DELETE /api/project/impostazione-iniziale` — la finestra «Impostazioni
/// progetto» aperta da sola su un progetto appena creato è stata chiusa: non
/// si riapre più da sola (`Project::impostazione_iniziale`).
async fn fine_impostazione_iniziale(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.impostazione_iniziale = false,
    )
    .await
}

/// `PUT /api/project/target` — cambia il motore di rendering del progetto
/// attivo. Corpo `null` = torna al default (web), togliendo il campo.
///
/// **Non è un campo decorativo**: all'apertura e a ogni cambio del target il
/// runtime del pannello commuta lo schermo fra browser e viewer LVGL (via D-Bus,
/// `display_target.rs`; fino al 29-09-2026 scrivendo `display-target` per uno
/// script sull'host). Quindi
/// convertire un progetto cambia che cosa si vede sul pannello al deploy
/// successivo.
///
/// **Il verso rischioso è uno solo.** LVGL → web non perde niente: il browser
/// disegna più tipi di quanti ne disegni il pannello. web → LVGL sì, e finché
/// non c'è il referto di compatibilità (T-59) la rotta non può dirlo — lo dice
/// l'editor, che avvisa prima di chiamarla.
async fn update_project_target(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Option<ProjectTargetBody>>,
) -> Response {
    let target: Option<hmi_core::project::ProjectTarget> = body.map(Into::into);
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let kind = target.as_ref().map(|t| t.kind);
    let target_clone = target.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| p.target = target_clone,
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({"what": "target", "kind": kind.map(|k| format!("{k:?}"))}),
        );
        // Il file che fa commutare lo schermo del pannello: si riscrive subito,
        // non al prossimo salvataggio, altrimenti la conversione resterebbe
        // senza effetto fino a una modifica qualsiasi.
        if !s.ide_only {
            let config_dir = s.config_dir.clone();
            crate::display_target::publish(
                &config_dir,
                &dir,
                crate::display_target::Motivo::Modifica,
            )
            .await;
        }
    }
    res
}

#[derive(serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct BackupConfigBody {
    /// `None` = eredita il default di processo (`--auto-backup-interval-minutes`).
    interval_minutes: Option<u64>,
    /// `None` = eredita il default di processo (`--auto-backup-retention`).
    retention: Option<u64>,
}

/// `PUT /api/project/backup-config` — override per-progetto dell'intervallo/
/// retention di auto-backup, letto dal loop in `main.rs` a ogni tick (non
/// serve un riavvio). Campi `None` tornano a ereditare il default di processo.
async fn update_project_backup_config(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(body): Json<BackupConfigBody>,
) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let body_clone = body.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        |p| {
            p.auto_backup_interval_minutes = body_clone.interval_minutes;
            p.auto_backup_retention = body_clone.retention;
        },
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({
                "what": "backup_config",
                "interval_minutes": body.interval_minutes,
                "retention": body.retention,
            }),
        );
    }
    res
}

#[derive(serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct RitenzioneOraBody {
    /// `"HH:MM"`; `None` = l'ora predefinita (03:00).
    ora: Option<String>,
}

/// `PUT /api/project/retention-time` — l'ora del giro notturno di ritenzione dei
/// datastore (20-10-2026). Un'ora che non si legge è un 400: salvarla vorrebbe dire
/// un giro che ripiega in silenzio sulle 03:00.
async fn update_ritenzione_ora(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    headers: axum::http::HeaderMap,
    Json(body): Json<RitenzioneOraBody>,
) -> Response {
    let ora = body
        .ora
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty());
    if let Some(o) = &ora {
        if hmi_historian::ritenzione::leggi_ora(o).is_none() {
            return (
                StatusCode::BAD_REQUEST,
                format!("ora non valida: «{o}» (serve HH:MM)"),
            )
                .into_response();
        }
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let nuova = ora.clone();
    let res = patch_project_se(
        &s.project_write_lock,
        &dir,
        versione_attesa(&headers),
        move |p| {
            p.ritenzione_ora = nuova.clone();
        },
    )
    .await;
    if res.status() == StatusCode::NO_CONTENT {
        s.audit.log(
            "project.change",
            Some(user.username),
            serde_json::json!({ "what": "ritenzione_ora", "ora": ora }),
        );
    }
    res
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct DetectChatsRequest {
    #[serde(default)]
    bot_token: String,
}

#[derive(serde::Serialize)]
struct DetectedChat {
    id: String,
    label: String,
    #[serde(rename = "type")]
    kind: String,
}

/// `POST /api/notifications/telegram-chats` — elenca le chat che hanno scritto
/// al bot (`getUpdates`), risolvendo il token salvato quando la UI non lo ha in
/// chiaro. Prima questo giro lo faceva il browser: funzionava solo appena dopo
/// aver digitato il token, e non diceva nulla sulla capacità del runtime di
/// raggiungere Telegram.
/// `POST /api/notifications/telegram-bot` — chi è il bot di questo token.
///
/// Serve a **dire all'utente a chi deve scrivere**. «Rileva chat» legge i
/// messaggi arrivati al bot, ma se nessuno gli ha ancora scritto non trova
/// niente, e il messaggio che lo spiegava («manda /start al bot») non nominava
/// il bot: mancava il soggetto della frase. Il maintainer, che quel bot l'aveva
/// creato lui, non ha capito cosa doveva fare (23-09-2026).
///
/// Con lo username l'IDE può mostrare il nome e un link `t.me/<username>` che
/// apre la chat. In più un token sbagliato si scopre qui, invece che al primo
/// allarme che non parte.
async fn telegram_bot_identity(
    State(s): State<AppState>,
    Json(req): Json<DetectChatsRequest>,
) -> Response {
    let token = match risolvi_token_telegram(&s, req.bot_token).await {
        Ok(t) => t,
        Err(r) => return r,
    };
    let url = format!("https://api.telegram.org/bot{}/getMe", token.trim());
    let body: serde_json::Value = match reqwest::Client::new().get(&url).send().await {
        Ok(r) => match r.json().await {
            Ok(j) => j,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    format!(
                        "risposta non valida da Telegram: {}",
                        crate::telegram::redigi(e)
                    ),
                )
                    .into_response()
            }
        },
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!(
                    "impossibile raggiungere Telegram: {}",
                    crate::telegram::redigi(e)
                ),
            )
                .into_response()
        }
    };
    if body.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("errore sconosciuto");
        return (StatusCode::BAD_GATEWAY, format!("Telegram: {desc}")).into_response();
    }
    let r = &body["result"];
    Json(serde_json::json!({
        "username": r["username"].as_str().unwrap_or(""),
        "nome": r["first_name"].as_str().unwrap_or(""),
    }))
    .into_response()
}

/// Il token da usare: quello che arriva, o quello salvato se la UI ha mandato
/// il segnaposto (o niente). Il browser non ha mai il token in chiaro, quindi
/// senza questo il pulsante funzionerebbe solo appena dopo averlo digitato.
async fn risolvi_token_telegram(s: &AppState, fornito: String) -> Result<String, Response> {
    let mut token = fornito;
    if token == MASKED_PASSWORD || token.trim().is_empty() {
        if let Ok(dir) = active_dir(s).await {
            if let Ok(existing) = Project::load(&dir) {
                if let Some(tok) = existing
                    .notifications
                    .and_then(|n| n.telegram)
                    .map(|t| t.bot_token)
                {
                    token = tok;
                }
            }
        }
    }
    if token.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "nessun bot token salvato né fornito",
        )
            .into_response());
    }
    Ok(token)
}

async fn detect_telegram_chats(
    State(s): State<AppState>,
    Json(req): Json<DetectChatsRequest>,
) -> Response {
    let token = match risolvi_token_telegram(&s, req.bot_token).await {
        Ok(t) => t,
        Err(r) => return r,
    };

    let client = reqwest::Client::new();
    // Il token sta nell'URL, e `reqwest::Error` l'URL se lo porta dietro nel
    // `Display`: senza `crate::telegram::redigi` un DNS che non risolve
    // rispedirebbe la credenziale al browser dentro il messaggio d'errore
    // (2f).
    let url = format!("https://api.telegram.org/bot{}/getUpdates", token.trim());
    let body: serde_json::Value = match client.get(&url).send().await {
        Ok(r) => match r.json().await {
            Ok(j) => j,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    format!(
                        "risposta non valida da Telegram: {}",
                        crate::telegram::redigi(e)
                    ),
                )
                    .into_response()
            }
        },
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!(
                    "impossibile raggiungere Telegram: {}",
                    crate::telegram::redigi(e)
                ),
            )
                .into_response()
        }
    };
    if body.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("errore sconosciuto");
        return (StatusCode::BAD_GATEWAY, format!("Telegram: {desc}")).into_response();
    }

    // Un update può portare la chat in campi diversi a seconda del tipo di
    // evento; si guardano tutti quelli che nella pratica compaiono.
    let mut seen: std::collections::BTreeMap<String, DetectedChat> = Default::default();
    for upd in body
        .get("result")
        .and_then(|v| v.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let chat = [
            "message",
            "edited_message",
            "channel_post",
            "edited_channel_post",
            "my_chat_member",
            "chat_member",
        ]
        .iter()
        .filter_map(|k| upd.get(*k))
        .filter_map(|c| c.get("chat"))
        .next();
        let Some(chat) = chat else { continue };
        let Some(id) = chat.get("id").and_then(|v| v.as_i64()) else {
            continue;
        };
        let id = id.to_string();
        let str_of = |k: &str| {
            chat.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let title = str_of("title");
        let label = if !title.is_empty() {
            title
        } else {
            let name = format!("{} {}", str_of("first_name"), str_of("last_name"))
                .trim()
                .to_string();
            if !name.is_empty() {
                name
            } else if !str_of("username").is_empty() {
                format!("@{}", str_of("username"))
            } else {
                id.clone()
            }
        };
        seen.entry(id.clone()).or_insert(DetectedChat {
            id,
            label,
            kind: str_of("type"),
        });
    }
    Json(seen.into_values().collect::<Vec<_>>()).into_response()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
struct TestTelegramRequest {
    bot_token: String,
    #[serde(default)]
    chat_ids: Vec<String>,
    #[serde(default)]
    text: Option<String>,
}

/// `POST /api/notifications/test-telegram` — send a one-off test message with
/// the supplied Telegram config. Restores the real token when the UI sends the
/// masked placeholder. 204 on success; 502 + error text on failure so the UI
/// can show why (bad token, wrong chat id, no network…).
async fn test_telegram(
    State(s): State<AppState>,
    Json(req): Json<TestTelegramRequest>,
) -> Response {
    let mut token = req.bot_token;
    // Placeholder o campo vuoto: la UI non ha il token in chiaro (il server non
    // lo rimanda mai indietro), quindi si usa quello salvato. È ciò che rende
    // il test utilizzabile dopo un semplice cambio di tab, e soprattutto ciò
    // che fa provare la STESSA catena che manda gli allarmi.
    if token == MASKED_PASSWORD || token.trim().is_empty() {
        if let Ok(dir) = active_dir(&s).await {
            if let Ok(existing) = Project::load(&dir) {
                if let Some(tok) = existing
                    .notifications
                    .and_then(|n| n.telegram)
                    .map(|t| t.bot_token)
                {
                    token = tok;
                }
            }
        }
    }
    let text = req
        .text
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "✅ Messaggio di test da ClearHMI.".to_string());
    let client = reqwest::Client::new();
    match crate::telegram::send_message(&client, &token, &req.chat_ids, &text).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("{e:#}")).into_response(),
    }
}

#[derive(Deserialize)]
struct TestEmailRequest {
    smtp: hmi_core::project::SmtpConfig,
    /// A chi mandarla. Vuoto: i destinatari di progetto, e se non ce ne sono
    /// il mittente stesso — che è sempre una casella del maintainer.
    #[serde(default)]
    to: Vec<String>,
}

/// `POST /api/notifications/test-email` — manda **una** email di prova e
/// aspetta l'esito.
///
/// # Perché aspetta, a differenza di tutti gli altri invii
///
/// Le email vere sono fire-and-forget: partono su un task e un fallimento
/// finisce nel log, perché nessuno deve restare fermo ad aspettare la posta
/// mentre un impianto va. Qui è l'opposto: chi ha appena scritto host, porta e
/// password vuole sapere **adesso** se quei dati sono giusti, e soprattutto
/// vuole leggere l'errore vero — «authentication failed», «connection
/// refused», un nome di host che non risolve. Un pulsante di prova che dice
/// solo «inviata» non prova niente.
///
/// Chiesto dal maintainer il 30-09-2026: «dove configuro SMTP serve un
/// pulsante di test». Gemello di `test_telegram`, compresa la regola della
/// password mascherata: la UI non ha mai il segreto in chiaro (il server non
/// lo rimanda indietro), quindi se arriva il placeholder o il campo vuoto si
/// usa quella salvata — ed è anche ciò che fa provare la **stessa** catena che
/// manderà gli allarmi, invece di una configurazione che esiste solo qui.
async fn test_email(State(s): State<AppState>, Json(req): Json<TestEmailRequest>) -> Response {
    let mut smtp = req.smtp;
    let salvata = match active_dir(&s).await {
        Ok(dir) => Project::load(&dir).ok(),
        Err(_) => None,
    };
    let cfg_salvata = salvata.as_ref().and_then(|p| p.notifications.clone());
    if smtp
        .password
        .as_deref()
        .map(|p| p == MASKED_PASSWORD || p.trim().is_empty())
        .unwrap_or(true)
    {
        smtp.password = cfg_salvata
            .as_ref()
            .and_then(|n| n.smtp.as_ref())
            .and_then(|s| s.password.clone());
    }
    // Senza un server del progetto, la posta di ripiego dell'istanza
    // (10-11-2026): nel cloud quella dell'azienda o dell'installazione, che il
    // gateway ha scritto all'apertura. È la sola email che un container del
    // cloud spedisce oggi, e il modo di provare la catena.
    let mut di_ripiego = false;
    if smtp.host.trim().is_empty() {
        if let Some(r) = crate::notifications::smtp_effettivo(&s, None).await {
            smtp = r;
            di_ripiego = true;
        }
    }
    if smtp.host.trim().is_empty() || smtp.from.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            "Servono almeno l'host SMTP e l'indirizzo del mittente.",
        )
            .into_response();
    }
    let mut to: Vec<String> = req
        .to
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if to.is_empty() {
        to = cfg_salvata
            .as_ref()
            .map(|n| {
                n.destinatari_email
                    .iter()
                    .map(|d| d.indirizzo.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
    }
    if to.is_empty() {
        to = vec![smtp.from.clone()];
    }
    let elenco = to.join(", ");
    // Il corpo dice quale posta ha usato: con il ripiego, chi riceve deve
    // sapere che non era quella del progetto.
    let quale = if di_ripiego {
        "il server di posta dell'azienda (o dell'installazione), usato perché il progetto non ne \
         ha uno suo,"
    } else {
        "il server di posta configurato nel progetto"
    };
    let corpo = format!(
        "Prova di invio da {}.\n\nSe leggi questo messaggio, {quale} funziona: host {}, porta {}, \
         mittente {}.",
        hmi_core::prodotto::product_name(),
        smtp.host,
        smtp.port.unwrap_or(587),
        smtp.from
    );
    match tokio::task::spawn_blocking(move || {
        crate::notifications::invia_una_prova(
            &smtp,
            &to,
            &format!("[{}] Prova di invio", hmi_core::prodotto::product_name()),
            &corpo,
        )
    })
    .await
    {
        // JSON e non testo semplice: il client fa `res.json()` su ogni
        // risposta con un corpo.
        Ok(Ok(())) => (StatusCode::OK, Json(elenco)).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, format!("{e:#}")).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("invio non eseguito: {e}"),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod bundle_tests {
    use super::*;

    /// Un progetto minimo su disco con dentro tutti i tipi di segreto che il
    /// modello prevede: password MQTT, bot token Telegram, password SMTP.
    fn project_with_secrets(dir: &std::path::Path) {
        std::fs::write(
            dir.join("project.yaml"),
            r#"
meta:
  name: segreti
  version: "1"
tags: []
sources:
  - kind: mqtt
    id: broker
    host: 127.0.0.1
    username: utente
    password: password-mqtt-vera
    topics: []
notifications:
  smtp:
    host: smtp.example.com
    from: sws@example.com
    username: utente
    password: password-smtp-vera
  telegram:
    bot_token: "1234567890:TOKEN-TELEGRAM-VERO"
    chat_ids: ["-100999"]
"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("synoptics")).unwrap();
    }

    fn zip_entry(zip: &[u8], name: &str) -> String {
        let mut a = zip::ZipArchive::new(Cursor::new(zip.to_vec())).unwrap();
        let mut f = a
            .by_name(name)
            .unwrap_or_else(|_| panic!("{name} assente dal bundle"));
        let mut s = String::new();
        std::io::Read::read_to_string(&mut f, &mut s).unwrap();
        s
    }

    /// L'elenco con i dettagli dice all'IDE quali faceplate sono predefiniti
    /// e quali di quelli il progetto ha personalizzato (29-10-2026).
    #[test]
    fn l_elenco_dei_faceplate_distingue_predefiniti_e_personalizzati() {
        let su_disco: std::collections::HashSet<String> =
            ["tank_level".to_string(), "pompa".to_string()].into();
        let elenco = elenco_faceplate(&su_disco);
        let di = |id: &str| elenco.iter().find(|f| f.id == id).expect(id);
        assert_eq!(
            di("tank_level"),
            &FaceplateInElenco {
                id: "tank_level".into(),
                predefinito: true,
                personalizzato: true
            }
        );
        assert_eq!(
            di("motor_basic"),
            &FaceplateInElenco {
                id: "motor_basic".into(),
                predefinito: true,
                personalizzato: false
            }
        );
        assert_eq!(
            di("pompa"),
            &FaceplateInElenco {
                id: "pompa".into(),
                predefinito: false,
                personalizzato: false
            }
        );
        let ids: Vec<&str> = elenco.iter().map(|f| f.id.as_str()).collect();
        let mut ordinati = ids.clone();
        ordinati.sort();
        assert_eq!(ids, ordinati, "in ordine di id, come l'elenco semplice");
    }

    /// La misura dichiarata va e torna dal YAML, e un faceplate che non ce
    /// l'ha resta senza: non la si inventa sul disco.
    #[test]
    fn la_misura_del_faceplate_va_e_torna() {
        let fp: crate::synoptic::FaceplateDef =
            serde_yaml::from_str("id: f\nlabel: F\nwidth: 240\nheight: 160\n").unwrap();
        assert_eq!((fp.width, fp.height), (Some(240.0), Some(160.0)));
        let testo = serde_yaml::to_string(&fp).unwrap();
        assert!(
            testo
                .lines()
                .any(|l| l == "width: 240.0" || l == "width: 240"),
            "{testo}"
        );
        for (_, yaml) in BUILTIN_FACEPLATES {
            let b: crate::synoptic::FaceplateDef = serde_yaml::from_str(yaml).unwrap();
            assert_eq!((b.width, b.height), (None, None));
            let testo = serde_yaml::to_string(&b).unwrap();
            assert!(
                !testo.lines().any(|l| l.starts_with("width:")),
                "nessuna misura inventata"
            );
        }
    }

    /// L'impronta segue faceplate, ricette e immagini (17-10-2026): prima un
    /// pannello con un faceplate vecchio risultava «in sync». E le cartelle che
    /// mancano non la cambiano.
    #[test]
    fn l_impronta_segue_faceplate_ricette_e_immagini() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::write(d.join("project.yaml"), "meta: { name: p, version: '1' }\n").unwrap();
        let base = calcola_impronta(d).unwrap();
        std::fs::create_dir(d.join("faceplates")).unwrap();
        assert_eq!(
            calcola_impronta(d).unwrap(),
            base,
            "una cartella vuota non cambia l'impronta"
        );
        std::fs::write(d.join("faceplates/motore.yaml"), "id: motore\n").unwrap();
        let con_fp = calcola_impronta(d).unwrap();
        assert_ne!(con_fp, base);
        std::fs::write(d.join("faceplates/motore.yaml"), "id: motore\nlabel: M\n").unwrap();
        assert_ne!(
            calcola_impronta(d).unwrap(),
            con_fp,
            "un faceplate cambiato cambia l'impronta"
        );
        std::fs::create_dir(d.join("images")).unwrap();
        std::fs::write(d.join("images/logo.png"), [1u8, 2, 3]).unwrap();
        assert_ne!(calcola_impronta(d).unwrap(), base);
    }

    /// Le planimetrie (29-10-2026) viaggiano come le cornici: l'impronta le
    /// segue — un IDE su un'altra macchina deve vederle cambiare — e il bundle
    /// di export e deploy le porta.
    #[tokio::test]
    async fn le_planimetrie_entrano_nell_impronta_e_nel_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::write(d.join("project.yaml"), "meta: { name: p, version: '1' }\n").unwrap();
        let base = calcola_impronta(d).unwrap();
        std::fs::create_dir(d.join(crate::planimetrie::CARTELLA)).unwrap();
        std::fs::write(
            d.join("planimetrie/casa.yaml"),
            "id: casa\nnome: Casa\nmuri: []\n",
        )
        .unwrap();
        assert_ne!(
            calcola_impronta(d).unwrap(),
            base,
            "una planimetria nuova cambia l'impronta"
        );
        let zip = build_project_zip(d, false).await.expect("build zip");
        assert!(zip_entry(&zip, "planimetrie/casa.yaml").contains("nome: Casa"));
    }

    /// I segreti sono dati di progetto e devono viaggiare: un backup che li
    /// perde non ripristina, e un deploy che li perde consegna al dispositivo un
    /// progetto che non riesce a collegarsi. Decisione del maintainer, 2026-07-29
    /// — confermata per il deploy dal Passo 2 (2d, 22-09-2026), che sposta
    /// **dove** viaggiano: da dentro `project.yaml` a un `secrets.yaml` a parte.
    ///
    /// Prima la password MQTT veniva azzerata in `build_project_zip`, che è la
    /// funzione usata **anche dal deploy remoto** (`remote.rs`): il dispositivo
    /// riceveva quindi un broker senza credenziali, mentre nello stesso bundle
    /// viaggiavano in chiaro token Telegram e password SMTP — e il manifest
    /// dichiarava `secrets_masked: true`.
    #[tokio::test]
    async fn il_bundle_porta_tutti_i_segreti() {
        let tmp = tempfile::tempdir().unwrap();
        project_with_secrets(tmp.path());

        let zip = build_project_zip(tmp.path(), true)
            .await
            .expect("build zip");

        // project.yaml non li ha mai (2a): sono in secrets.yaml, un file a parte.
        let project_yaml = zip_entry(&zip, "project.yaml");
        for segreto in [
            "password-mqtt-vera",
            "TOKEN-TELEGRAM-VERO",
            "password-smtp-vera",
        ] {
            assert!(
                !project_yaml.contains(segreto),
                "«{segreto}» è ancora in project.yaml, non in secrets.yaml:\n{project_yaml}"
            );
        }

        let yaml = zip_entry(&zip, "secrets.yaml");
        assert!(
            yaml.contains("password-mqtt-vera"),
            "password MQTT persa:\n{yaml}"
        );
        assert!(
            yaml.contains("TOKEN-TELEGRAM-VERO"),
            "bot token Telegram perso:\n{yaml}"
        );
        assert!(
            yaml.contains("password-smtp-vera"),
            "password SMTP persa:\n{yaml}"
        );
        // Nessun segreto sostituito dal sentinella della UI.
        assert!(
            !yaml.contains(MASKED_PASSWORD),
            "un segreto è stato mascherato:\n{yaml}"
        );

        // Il manifest deve dirlo, così chi riceve il bundle sa cosa ha in mano.
        let manifest = zip_entry(&zip, "manifest.json");
        let m: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(
            m["secrets_masked"],
            serde_json::json!(false),
            "manifest: {manifest}"
        );
    }

    /// L'export normale (senza `?segreti=1`) non porta `secrets.yaml`, e
    /// `project.yaml` non porta comunque i segreti (mai, in nessun caso):
    /// chi apre un export condiviso non trova credenziali dentro.
    #[tokio::test]
    async fn l_export_senza_flag_non_porta_secrets_yaml() {
        let tmp = tempfile::tempdir().unwrap();
        project_with_secrets(tmp.path());
        let mut project = Project::load(tmp.path()).unwrap();
        let segreti = hmi_core::segreti::estrai(&mut project);

        let manifest = BundleManifest {
            format_version: BUNDLE_FORMAT_VERSION.into(),
            name: "p".into(),
            exported_at_ms: 0,
            secrets_masked: true,
        };
        let zip = build_export_zip(
            &manifest,
            &project,
            &[],
            None,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            None,
        )
        .expect("build zip senza segreti");

        let mut a = zip::ZipArchive::new(Cursor::new(zip.clone())).unwrap();
        assert!(
            a.by_name("secrets.yaml").is_err(),
            "secrets.yaml non deve esserci"
        );
        let project_yaml = zip_entry(&zip, "project.yaml");
        assert!(
            !project_yaml.contains("password-mqtt-vera"),
            "{project_yaml}"
        );

        // E con la casella accesa, secrets.yaml compare.
        let manifest2 = BundleManifest {
            secrets_masked: false,
            ..manifest
        };
        let zip2 = build_export_zip(
            &manifest2,
            &project,
            &[],
            None,
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[], // niente logica PLC in questa prova
            Some(&segreti),
        )
        .expect("build zip con segreti");
        assert!(zip_entry(&zip2, "secrets.yaml").contains("password-mqtt-vera"));
    }
}

#[cfg(test)]
mod control_panel_project_tests {
    use super::{
        apply_control_panel, mask_project_secrets, valid_control_panel_pin, MASKED_PASSWORD,
    };
    use hmi_core::project::{ControlPanelConfig, Project};

    fn project() -> Project {
        serde_yaml::from_str("meta:\n  name: p\n  version: '1'\n").unwrap()
    }

    #[test]
    fn the_pin_is_what_the_keypad_types() {
        assert_eq!(valid_control_panel_pin(" 06E990 ").as_deref(), Ok("06e990"));
        assert!(valid_control_panel_pin("12345").is_err());
        assert!(valid_control_panel_pin("1234567").is_err());
        assert!(valid_control_panel_pin("12345g").is_err());
    }

    #[test]
    fn a_pin_is_kept_replaced_or_dropped() {
        let mut p = project();
        apply_control_panel(&mut p, true, (None, None), Some("h1".into()), false, None);
        assert_eq!(
            p.control_panel.as_ref().and_then(|c| c.pin_hash.as_deref()),
            Some("h1")
        );
        // Only the switch changes: the PIN stays.
        apply_control_panel(&mut p, false, (None, None), None, false, None);
        assert_eq!(
            p.control_panel,
            Some(ControlPanelConfig {
                enabled: false,
                gesture_enabled: true,
                button_enabled: true,
                pin_hash: Some("h1".into()),
                reboot_corner_enabled: true,
            })
        );
        apply_control_panel(&mut p, false, (None, None), Some("h2".into()), false, None);
        assert_eq!(
            p.control_panel.as_ref().and_then(|c| c.pin_hash.as_deref()),
            Some("h2")
        );
        // Back to the device PIN and enabled: the defaults, no section left.
        apply_control_panel(&mut p, true, (None, None), None, true, None);
        assert_eq!(p.control_panel, None);
    }

    #[test]
    fn the_gesture_and_the_button_are_two_switches_under_the_master() {
        let mut p = project();
        // Gesture off, button on: the master is on and only the gesture is off.
        apply_control_panel(&mut p, true, (Some(false), Some(true)), None, false, None);
        let c = p.control_panel.clone().unwrap();
        assert!(!c.gesture() && c.button());
        // Only the master changes: the two keep what they had.
        apply_control_panel(&mut p, true, (None, None), None, false, None);
        let c = p.control_panel.clone().unwrap();
        assert!(!c.gesture_enabled && c.button_enabled);
        // The master off closes both, whatever they say.
        apply_control_panel(&mut p, false, (Some(true), Some(true)), None, false, None);
        let c = p.control_panel.clone().unwrap();
        assert!(!c.gesture() && !c.button());
        // A project of before the split knows only `enabled`.
        let old: hmi_core::project::ControlPanelConfig =
            serde_yaml::from_str("enabled: false\n").unwrap();
        assert!(!old.gesture() && !old.button());
        let old: hmi_core::project::ControlPanelConfig = serde_yaml::from_str("{}").unwrap();
        assert!(old.gesture() && old.button());
        // Everything on is the default: no section left.
        apply_control_panel(&mut p, true, (Some(true), Some(true)), None, false, None);
        assert_eq!(p.control_panel, None);
    }

    #[test]
    fn the_hash_never_reaches_the_browser() {
        let mut p = project();
        apply_control_panel(
            &mut p,
            true,
            (None, None),
            Some("$argon2id$secret".into()),
            false,
            None,
        );
        mask_project_secrets(&mut p);
        assert_eq!(
            p.control_panel.and_then(|c| c.pin_hash).as_deref(),
            Some(MASKED_PASSWORD)
        );
    }
}

#[cfg(test)]
mod write_safety_tests {
    use super::{merge_preserved, PageLayoutBody};

    /// Le chiavi che la struttura produceva prima della modifica: ciò che
    /// distingue "cancellata apposta" da "non la conosco".
    fn prima_conteneva(chiavi: &[&str]) -> std::collections::HashSet<serde_yaml::Value> {
        chiavi.iter().map(|k| serde_yaml::Value::from(*k)).collect()
    }

    /// Nessuna cancellazione in gioco: tutto ciò che manca è sconosciuto.
    fn niente_da_cancellare() -> std::collections::HashSet<serde_yaml::Value> {
        std::collections::HashSet::new()
    }

    /// Il YAML che la struttura tipizzata produrrebbe: contiene solo ciò che sa
    /// rappresentare.
    const TYPED: &str = "meta:\n  name: impianto\n  version: '1'\nsources:\n- kind: mqtt\n  name: broker\n  url: mqtt://localhost:1883\ntags: []\n";

    #[test]
    fn conserva_una_sorgente_che_non_si_parsa() {
        // Il caso di Q10: sul disco c'è una sorgente di un protocollo che questa
        // versione non conosce. Veniva scartata in lettura (di proposito) e poi
        // cancellata dalla riscrittura — cioè persa per sempre al primo
        // salvataggio di una qualunque altra sezione.
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources:\n- kind: mqtt\n  name: broker\n  url: mqtt://localhost:1883\n- kind: protocollo_futuro\n  name: misterioso\n  parametro: 42\n";
        let out = merge_preserved(TYPED, raw, &niente_da_cancellare());
        assert!(
            out.contains("protocollo_futuro"),
            "sorgente sconosciuta persa:\n{out}"
        );
        assert!(
            out.contains("misterioso"),
            "nome della sorgente sconosciuta perso:\n{out}"
        );
        assert!(out.contains("broker"), "sorgente conosciuta persa:\n{out}");
    }

    #[test]
    fn una_lista_sostituita_dall_utente_conserva_comunque_le_non_parsabili() {
        // L'utente riscrive le sorgenti dalla tab Protocolli: la sua lista vince,
        // ma la voce che la UI non ha mai visto non può essere stata "rimossa da
        // lui", quindi resta.
        let typed_svuotato = "meta:\n  name: impianto\n  version: '1'\nsources: []\ntags: []\n";
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources:\n- kind: protocollo_futuro\n  name: misterioso\n";
        let out = merge_preserved(typed_svuotato, raw, &niente_da_cancellare());
        assert!(
            out.contains("protocollo_futuro"),
            "conservazione mancata su lista svuotata:\n{out}"
        );
    }

    /// Il rovescio della conservazione: una chiave che la struttura **conosce**
    /// e che è stata deliberatamente azzerata deve sparire.
    ///
    /// Il difetto era questo: azzerare un campo opzionale lo fa sparire dalla
    /// serializzazione (`skip_serializing_if`), quindi la conservazione lo
    /// scambiava per "chiave che non conosco" e **rimetteva il valore
    /// vecchio**. Effetto: nessun campo opzionale di primo livello poteva
    /// essere cancellato — `PUT /api/project/page-layout` con corpo `null`
    /// rispondeva 204 e non cancellava niente. Misurato sul WP630 il
    /// 2026-08-27.
    #[test]
    fn una_chiave_conosciuta_e_azzerata_viene_davvero_cancellata() {
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources: []\npage_layout:\n  size_mode: fixed\n  home_page_id: p1\n";
        let out = merge_preserved(TYPED, raw, &prima_conteneva(&["page_layout"]));
        assert!(
            !out.contains("page_layout"),
            "page_layout azzerato ma rimesso dalla conservazione:\n{out}"
        );
        assert!(
            !out.contains("home_page_id"),
            "il valore vecchio è tornato:\n{out}"
        );
    }

    /// La conservazione deve restare selettiva: le chiavi davvero sconosciute
    /// si tengono anche mentre quelle conosciute si possono cancellare.
    #[test]
    fn cancellare_una_conosciuta_non_butta_via_le_sconosciute() {
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources: []\npage_layout:\n  size_mode: fixed\nimpostazioni_future:\n  qualcosa: vero\n";
        let out = merge_preserved(TYPED, raw, &prima_conteneva(&["page_layout"]));
        assert!(
            !out.contains("page_layout"),
            "la conosciuta doveva sparire:\n{out}"
        );
        assert!(
            out.contains("impostazioni_future"),
            "la sconosciuta doveva restare:\n{out}"
        );
    }

    #[test]
    fn conserva_le_chiavi_di_primo_livello_sconosciute() {
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources: []\nimpostazioni_future:\n  qualcosa: vero\n";
        let out = merge_preserved(TYPED, raw, &niente_da_cancellare());
        assert!(
            out.contains("impostazioni_future"),
            "chiave sconosciuta persa:\n{out}"
        );
        assert!(
            out.contains("qualcosa"),
            "contenuto della chiave sconosciuta perso:\n{out}"
        );
    }

    #[test]
    fn page_layout_porta_il_formato_predefinito_e_la_pagina_di_boot() {
        // T-72: il DTO dell'API deve accettare i campi nuovi, o l'editor che li
        // manda prenderebbe un 400 su ogni salvataggio delle Impostazioni pagine.
        let b = serde_json::from_str::<PageLayoutBody>(
            r##"{"size_mode":"fixed","boot_page_id":"b1","default_width":1024,"default_height":600,
                "default_background":"#112233","default_background_dark":"#000000"}"##,
        )
        .expect("i campi del formato predefinito vanno accettati");
        let c: hmi_core::project::PageLayoutConfig = b.into();
        assert_eq!(c.default_width, Some(1024.0));
        assert_eq!(c.boot_page_id.as_deref(), Some("b1"));
        // E su disco: assenti quando non impostati, così i project.yaml esistenti non cambiano.
        let solo = hmi_core::project::PageLayoutConfig {
            size_mode: hmi_core::project::PageSizeMode::Fixed,
            aspect_ratio: None,
            home_page_id: None,
            hide_viewer_chrome: None,
            show_function_tester: None,
            boot_page_id: None,
            default_width: None,
            default_height: None,
            default_background: None,
            default_background_dark: None,
            page_tree: None,
            cornice_predefinita: None,
            dispositivo: None,
            orientation: None,
        };
        let y = serde_yaml::to_string(&solo).unwrap();
        assert!(
            !y.contains("default_") && !y.contains("page_tree"),
            "campi vuoti scritti su disco:\n{y}"
        );
    }

    #[test]
    fn page_layout_takes_the_function_tester_switch() {
        // 05-12-2026: the IDE sends `show_function_tester`; without it in the
        // DTO, every save of the project settings would get a 400.
        let b = serde_json::from_str::<PageLayoutBody>(
            r#"{"size_mode":"fixed","show_function_tester":true}"#,
        )
        .expect("show_function_tester must be accepted");
        let c: hmi_core::project::PageLayoutConfig = b.into();
        assert_eq!(c.show_function_tester, Some(true));
        // Absent stays absent on disk: existing project.yaml files do not change.
        let off = serde_json::from_str::<PageLayoutBody>(r#"{"size_mode":"fixed"}"#).unwrap();
        let y = serde_yaml::to_string(&hmi_core::project::PageLayoutConfig::from(off)).unwrap();
        assert!(
            !y.contains("show_function_tester"),
            "absent field written:\n{y}"
        );
    }

    #[test]
    fn page_layout_accetta_l_albero_delle_pagine_e_lo_scrive_annidato() {
        let b: PageLayoutBody = serde_json::from_str(
            r#"{"size_mode":"fixed","page_tree":[{"id":"home","children":[{"id":"a"},{"id":"b"}]},{"id":"z"}]}"#,
        )
        .expect("page_tree va accettato");
        let c: hmi_core::project::PageLayoutConfig = b.into();
        let albero = c.page_tree.clone().expect("albero perso");
        assert_eq!(
            hmi_core::page_tree::appiattisci(&albero),
            vec!["home", "a", "b", "z"]
        );
        // Sul disco i figli vuoti non compaiono e il giro tiene la forma.
        let y = serde_yaml::to_string(&c).unwrap();
        assert!(y.contains("page_tree"), "albero non scritto:\n{y}");
        let indietro: hmi_core::project::PageLayoutConfig = serde_yaml::from_str(&y).unwrap();
        assert_eq!(indietro.page_tree, c.page_tree);
    }

    #[test]
    fn page_layout_rifiuta_i_campi_sconosciuti() {
        // Il caso che ha originato Q9: PUT /api/project/page-layout con
        // width/height rispondeva 204 scartandoli in silenzio. Col DTO
        // deny_unknown_fields la stessa chiamata deve fallire il parse.
        let ok =
            serde_json::from_str::<PageLayoutBody>(r#"{"size_mode":"fixed","home_page_id":"p1"}"#);
        assert!(ok.is_ok(), "payload valido rifiutato: {:?}", ok.err());
        let bad = serde_json::from_str::<PageLayoutBody>(
            r#"{"size_mode":"fixed","width":1920,"height":1080}"#,
        );
        assert!(bad.is_err(), "campi sconosciuti accettati in silenzio");
    }

    #[test]
    fn non_duplica_le_sorgenti_conosciute() {
        // Il file grezzo e quello tipizzato contengono la stessa sorgente: deve
        // comparire una volta sola, altrimenti ogni salvataggio raddoppierebbe.
        let raw = "meta:\n  name: impianto\n  version: '1'\nsources:\n- kind: mqtt\n  name: broker\n  url: mqtt://localhost:1883\ntags: []\n";
        let out = merge_preserved(TYPED, raw, &niente_da_cancellare());
        assert_eq!(
            out.matches("name: broker").count(),
            1,
            "sorgente duplicata:\n{out}"
        );
    }

    #[test]
    fn il_valore_tipizzato_vince_sulle_chiavi_conosciute() {
        // Se il file grezzo e la patch discordano su una chiave conosciuta, deve
        // vincere la patch: è la modifica che l'utente ha appena chiesto.
        let raw = "meta:\n  name: nome_vecchio\n  version: '1'\nsources: []\n";
        let out = merge_preserved(TYPED, raw, &niente_da_cancellare());
        assert!(out.contains("impianto"), "la patch non ha vinto:\n{out}");
        assert!(
            !out.contains("nome_vecchio"),
            "il valore vecchio è sopravvissuto:\n{out}"
        );
    }

    #[test]
    fn un_file_grezzo_illeggibile_non_fa_fallire_il_salvataggio() {
        // merge_preserved può solo aggiungere: se il grezzo non si parsa,
        // restituisce il tipizzato invariato invece di rompere la scrittura.
        assert_eq!(
            merge_preserved(
                TYPED,
                "questo: [non è: yaml valido",
                &niente_da_cancellare()
            ),
            TYPED
        );
    }
}

/// Q30: le scritture su `project.yaml` non si perdono a vicenda, e non lasciano
/// il file a metà.
///
/// L'ordine dei lock non è verificabile a runtime senza provocare deadlock veri:
/// sta documentato in `AppState::project_write_lock`, e la regola è una sola —
/// `project_write_lock` è **sempre il più interno**.
#[cfg(test)]
mod q30_tests {
    use super::*;

    /// Un progetto minimo, come lo trova `patch_project` al primo salvataggio.
    fn progetto_minimo(dir: &std::path::Path) {
        std::fs::write(
            dir.join("project.yaml"),
            "meta:\n  name: prova\n  version: \"1\"\ntags: []\n",
        )
        .unwrap();
    }

    /// I `TagDef` si costruiscono per deserializzazione e non a mano: la struct
    /// ha una decina di campi con `serde(default)`, e passare da YAML usa
    /// esattamente i default del file vero invece di una copia da tenere in
    /// pari.
    fn tag(id: &str) -> hmi_core::project::TagDef {
        serde_yaml::from_str(&format!("id: {id}\n")).unwrap()
    }

    fn tags_su_disco(dir: &std::path::Path) -> Vec<String> {
        let testo = std::fs::read_to_string(dir.join("project.yaml")).unwrap();
        let p: Project = serde_yaml::from_str(&testo).unwrap();
        p.tags.into_iter().map(|t| t.id).collect()
    }

    /// **Il test che conta.** Cinquanta salvataggi in volo insieme, ognuno che
    /// aggiunge un tag diverso: alla fine devono esserci tutti e cinquanta.
    ///
    /// Non è un test di velocità: la finestra fra la lettura e la scrittura di
    /// `patch_project` è un punto di `await`, quindi i task si interlacciano
    /// anche su un runtime a thread singolo e senza il lock le perdite sono
    /// sistematiche, non occasionali.
    ///
    /// **Provato rotto a mano**: togliendo il `lock.lock().await` da
    /// `patch_project`, di 50 tag ne sopravvivono una manciata. Un test
    /// concorrente che passa anche senza la cura non prova niente, ed è l'unico
    /// modo di sapere che questo la prova.
    #[tokio::test]
    async fn cinquanta_salvataggi_concorrenti_non_si_perdono() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());

        let lock = Arc::new(tokio::sync::Mutex::new(()));
        let mut task = Vec::new();
        for i in 0..50 {
            let lock = lock.clone();
            let percorso = dir.path().to_path_buf();
            task.push(tokio::spawn(async move {
                let t = tag(&format!("t{i:02}"));
                patch_project(&lock, &percorso, move |p| p.tags.push(t)).await
            }));
        }
        for t in task {
            let resp = t.await.unwrap();
            assert_eq!(resp.status(), StatusCode::NO_CONTENT);
        }

        let mut trovati = tags_su_disco(dir.path());
        trovati.sort();
        assert_eq!(
            trovati.len(),
            50,
            "salvataggi perduti: sul disco ce ne sono {} invece di 50 — {:?}",
            trovati.len(),
            trovati
        );
    }

    /// La scrittura non lascia il temporaneo in giro, e il file resta leggibile.
    ///
    /// Il `.tmp` non è innocuo: `backups::BACKED_UP` copia per nome e non lo
    /// prenderebbe, ma un file di lavoro dimenticato nella cartella del
    /// progetto è comunque una cosa che qualcuno prima o poi apre.
    #[tokio::test]
    async fn la_scrittura_non_lascia_temporanei() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());

        let resp = patch_project(&lock, dir.path(), |p| p.tags.push(tag("uno"))).await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);

        let residui: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(residui.is_empty(), "temporanei rimasti: {residui:?}");
        assert_eq!(tags_su_disco(dir.path()), vec!["uno".to_string()]);
    }

    /// Il file su disco è sempre uno YAML intero: mai il vecchio troncato, mai
    /// il nuovo a metà. Con `fs::write` diretto questa proprietà non c'era, e il
    /// modo in cui non c'era era cattivo — `patch_project` rifiuta ogni
    /// salvataggio successivo su un `project.yaml` non caricabile, quindi una
    /// scrittura interrotta rendeva il progetto riapribile solo da un backup.
    #[tokio::test]
    async fn la_scrittura_sostituisce_e_non_tronca() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.yaml");
        std::fs::write(
            &path,
            "meta:\n  name: vecchio\n  version: \"1\"\ntags: []\n",
        )
        .unwrap();

        // Il contenuto nuovo è più corto del vecchio: con una scrittura in
        // luogo senza troncamento resterebbe della coda del precedente.
        scrivi_atomico(&path, b"meta:\n  name: n\n  version: \"1\"\n")
            .await
            .unwrap();

        let testo = std::fs::read_to_string(&path).unwrap();
        assert!(
            !testo.contains("vecchio"),
            "coda del file precedente:\n{testo}"
        );
        let doc: serde_yaml::Value = serde_yaml::from_str(&testo).unwrap();
        assert_eq!(doc["meta"]["name"].as_str(), Some("n"));
    }

    // ── Passo 2, sotto-passo 2b: patch_project_se non riscrive segreti ──────

    /// Un handler di sezione (qui: `f` imita `update_project_notifications`)
    /// scrive un `bot_token` nel `Project` tipizzato: `project.yaml` sul
    /// disco non deve contenerlo, e `secrets.yaml` sì, con permessi 0600.
    #[tokio::test]
    async fn un_segreto_scritto_da_una_sezione_finisce_in_secrets_yaml_non_in_project_yaml() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());

        let resp = patch_project(&lock, dir.path(), |p| {
            p.notifications = Some(hmi_core::project::NotificationConfig {
                telegram: Some(hmi_core::project::TelegramConfig {
                    bot_token: "123:segretissimo".into(),
                    chat_ids: vec![],
                }),
                ..Default::default()
            });
        })
        .await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);

        let project_yaml = std::fs::read_to_string(dir.path().join("project.yaml")).unwrap();
        assert!(
            !project_yaml.contains("123:segretissimo"),
            "il token è ancora in project.yaml:\n{project_yaml}"
        );

        let secrets_path = dir.path().join("secrets.yaml");
        let secrets_yaml = std::fs::read_to_string(&secrets_path).unwrap();
        assert!(secrets_yaml.contains("123:segretissimo"), "{secrets_yaml}");
        use std::os::unix::fs::PermissionsExt;
        let perm = std::fs::metadata(&secrets_path).unwrap().permissions();
        assert_eq!(perm.mode() & 0o777, 0o600);

        // E Project::load lo rimette in chiaro per chi legge il progetto.
        let ricaricato = Project::load(dir.path()).unwrap();
        assert_eq!(
            ricaricato
                .notifications
                .unwrap()
                .telegram
                .unwrap()
                .bot_token,
            "123:segretissimo"
        );
    }

    /// Una sezione che NON tocca segreti non produce un `secrets.yaml` vuoto.
    #[tokio::test]
    async fn una_sezione_senza_segreti_non_crea_secrets_yaml() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());

        let resp = patch_project(&lock, dir.path(), |p| p.tags.push(tag("uno"))).await;
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
        assert!(!dir.path().join("secrets.yaml").exists());
    }
}

/// Q30, la seconda metà: due schede che salvano la **stessa** sezione.
#[cfg(test)]
mod q30_versione_tests {
    use super::*;

    fn progetto_minimo(dir: &std::path::Path) {
        std::fs::write(
            dir.join("project.yaml"),
            "meta:\n  name: prova\n  version: \"1\"\ntags: []\n",
        )
        .unwrap();
    }

    fn tag(id: &str) -> hmi_core::project::TagDef {
        serde_yaml::from_str(&format!("id: {id}\n")).unwrap()
    }

    fn versione_su_disco(dir: &std::path::Path) -> String {
        versione_di(&std::fs::read_to_string(dir.join("project.yaml")).unwrap())
    }

    fn etag(r: &Response) -> Option<String> {
        r.headers()
            .get(axum::http::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim_matches('"').to_string())
    }

    /// Senza `If-Match` niente cambia: uno script o un `curl` che non conoscono
    /// il meccanismo continuano a salvare come prima.
    #[tokio::test]
    async fn senza_if_match_si_salva_come_prima() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());
        let r = patch_project_se(&lock, dir.path(), None, |p| p.tags.push(tag("a"))).await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
    }

    /// Con la versione giusta si salva, e la risposta porta quella **nuova**:
    /// senza, la scheda che ha appena salvato prenderebbe un 409 contro se
    /// stessa al salvataggio successivo.
    #[tokio::test]
    async fn con_la_versione_giusta_si_salva_e_torna_la_nuova() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());

        let v0 = versione_su_disco(dir.path());
        let r = patch_project_se(&lock, dir.path(), Some(v0.clone()), |p| {
            p.tags.push(tag("a"))
        })
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let v1 = etag(&r).expect("la risposta deve portare la versione nuova");
        assert_ne!(v1, v0, "la versione deve cambiare dopo una scrittura");
        assert_eq!(v1, versione_su_disco(dir.path()), "e combaciare col disco");

        // Con la versione tornata si salva di nuovo, senza rileggere.
        let r2 = patch_project_se(&lock, dir.path(), Some(v1), |p| p.tags.push(tag("b"))).await;
        assert_eq!(r2.status(), StatusCode::NO_CONTENT);
    }

    /// **Il test di Q30, seconda metà.** Due schede partono dalla stessa
    /// versione; la prima salva, la seconda viene rifiutata — e soprattutto il
    /// lavoro della prima è ancora sul disco.
    #[tokio::test]
    async fn la_seconda_scheda_viene_rifiutata_e_non_cancella_la_prima() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());

        let vista_da_entrambe = versione_su_disco(dir.path());

        let prima = patch_project_se(&lock, dir.path(), Some(vista_da_entrambe.clone()), |p| {
            p.tags = vec![tag("della_prima")]
        })
        .await;
        assert_eq!(prima.status(), StatusCode::NO_CONTENT);

        let seconda = patch_project_se(&lock, dir.path(), Some(vista_da_entrambe), |p| {
            p.tags = vec![tag("della_seconda")]
        })
        .await;
        assert_eq!(
            seconda.status(),
            StatusCode::CONFLICT,
            "la seconda scheda partiva da dati vecchi e va rifiutata"
        );

        let testo = std::fs::read_to_string(dir.path().join("project.yaml")).unwrap();
        assert!(
            testo.contains("della_prima"),
            "il lavoro della prima scheda deve essere ancora là:\n{testo}"
        );
        assert!(
            !testo.contains("della_seconda"),
            "e quello rifiutato non deve essere finito sul disco:\n{testo}"
        );
    }

    /// Il 409 deve **spiegarsi**: senza il rimedio, chi lo riceve non sa cosa
    /// fare e prova a risalvare.
    #[tokio::test]
    async fn il_rifiuto_dice_cosa_fare() {
        let dir = tempfile::tempdir().unwrap();
        progetto_minimo(dir.path());
        let lock = tokio::sync::Mutex::new(());
        let r = patch_project_se(&lock, dir.path(), Some("non-combacia".into()), |p| {
            p.tags.push(tag("x"))
        })
        .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
        let corpo = axum::body::to_bytes(r.into_body(), 8192).await.unwrap();
        let testo = String::from_utf8_lossy(&corpo);
        assert!(testo.contains("Ricarica"), "manca il rimedio: {testo}");
    }
}

/// Q30 per i file di progetto: sinottici, faceplate, ricette. Un file per
/// entità, quindi la corsa è fra due che salvano **lo stesso**.
#[cfg(test)]
mod q30_file_tests {
    use super::*;

    #[test]
    fn senza_if_match_si_scrive() {
        assert!(conflitto_di_versione(None, Some("qualsiasi cosa"), "X").is_none());
    }

    /// **Il caso che conta.** La versione attesa non combacia con il disco:
    /// niente scrittura, e un 409 che si spiega.
    #[tokio::test]
    async fn versione_vecchia_rifiutata_con_rimedio() {
        let r = conflitto_di_versione(Some("vecchia"), Some("contenuto nuovo"), "Questa pagina")
            .expect("doveva rifiutare");
        assert_eq!(r.status(), StatusCode::CONFLICT);
        assert_eq!(
            r.headers()
                .get("x-sws-conflitto")
                .and_then(|v| v.to_str().ok()),
            Some("versione"),
            "il client riconosce questo 409 dall'header, non dal testo tradotto"
        );
        let corpo = axum::body::to_bytes(r.into_body(), 8192).await.unwrap();
        let testo = String::from_utf8_lossy(&corpo);
        assert!(
            testo.contains("Questa pagina"),
            "deve dire COSA è cambiato: {testo}"
        );
        assert!(testo.contains("Ricarica"), "e cosa fare: {testo}");
    }

    #[test]
    fn versione_giusta_passa() {
        let disco = "contenuto";
        let v = versione_di(disco);
        assert!(conflitto_di_versione(Some(&v), Some(disco), "X").is_none());
    }

    /// **Creare non è sovrascrivere.** Un file che ancora non esiste non ha
    /// versione: se il client manda un `If-Match` (perché aveva in mano una
    /// pagina poi cancellata da un altro) il rifiuto è giusto — quella pagina
    /// non c'è più, e riscriverla senza saperlo la resusciterebbe.
    #[test]
    fn su_un_file_assente_una_versione_attesa_e_un_conflitto() {
        assert!(conflitto_di_versione(Some("qualcosa"), None, "X").is_some());
        // ...ma senza pretese si crea liberamente.
        assert!(conflitto_di_versione(None, None, "X").is_none());
    }

    /// Un faceplate builtin non ha file nel progetto finché non lo si
    /// personalizza: la versione su cui il client lavora è quella del testo
    /// builtin, e la prima personalizzazione deve passare. Fino al 25-09-2026
    /// la base era il file assente, e ogni builtin modificato prendeva un 409.
    #[test]
    fn un_builtin_mai_personalizzato_si_salva_con_la_sua_versione() {
        let (id, testo) = BUILTIN_FACEPLATES[0];
        assert_eq!(testo_builtin_faceplate(id), Some(testo));
        let base = None.or_else(|| testo_builtin_faceplate(id));
        assert!(conflitto_di_versione(Some(&versione_di(testo)), base, "X").is_none());
        // Una versione che non è quella builtin resta un conflitto.
        assert!(conflitto_di_versione(Some("vecchia"), base, "X").is_some());
        assert_eq!(testo_builtin_faceplate("non-esiste"), None);
    }

    /// La versione è dei **byte**: due contenuti diversi non possono
    /// combaciare, e lo stesso contenuto dà sempre lo stesso valore.
    #[test]
    fn la_versione_e_deterministica_e_distingue() {
        assert_eq!(versione_di("a"), versione_di("a"));
        assert_ne!(versione_di("a"), versione_di("b"));
        assert_eq!(versione_di("a").len(), 16, "otto byte in esadecimale");
    }

    /// Difesa in profondità sui simboli SVG: il browser sanifica, il server
    /// rifiuta. Revisione del 2026-09-09.
    #[test]
    fn un_simbolo_con_codice_dentro_viene_rifiutato() {
        use super::svg_ostile;
        assert!(svg_ostile("<svg><script>alert(1)</script></svg>").is_some());
        assert!(svg_ostile("<svg><SCRIPT src=x></svg>").is_some());
        assert!(svg_ostile("<svg><rect onload=\"alert(1)\"/></svg>").is_some());
        assert!(svg_ostile("<svg><rect onload=alert(1) /></svg>").is_some());
        assert!(svg_ostile("<svg><a href=\"java\nscript:alert(1)\"/></svg>").is_some());
        assert!(svg_ostile("<svg><foreignObject><body/></foreignObject></svg>").is_some());
        assert!(svg_ostile("<svg><iframe src=x/></svg>").is_some());
    }

    #[test]
    fn un_simbolo_normale_passa() {
        use super::svg_ostile;
        let ok = r##"<svg viewBox="0 0 100 100"><g id="body"><rect x="1" y="2" width="10" height="20" fill="#f00"/><path d="M0 0L10 10" stroke="#000"/><text>on</text></g></svg>"##;
        assert_eq!(svg_ostile(ok), None);
        // A polygon is not a handler called `onpoints`, and a handler is one
        // also glued to the attribute before it or with spaces before `=`.
        assert_eq!(
            svg_ostile(
                r#"<svg><polygon points="0,0 4,4 8,0"/><polygon
                points="1,1 2,2 3,1"/></svg>"#
            ),
            None
        );
        assert!(svg_ostile(r#"<svg><rect x="1"onload="x()"/></svg>"#).is_some());
        assert!(svg_ostile("<svg><rect/onload=x()></svg>").is_some());
        assert!(svg_ostile("<svg><rect onload = \"x()\"/></svg>").is_some());
        assert!(svg_ostile("<svg><polygon\tonclick='x()' points=\"0,0\"/></svg>").is_some());
        // `stop-color`, `stroke-linejoin`: contengono "on" senza essere handler.
        assert_eq!(
            svg_ostile(
                r##"<svg><stop offset="0" stop-color="#fff"/><path stroke-linejoin="round"/></svg>"##
            ),
            None
        );
    }
}

/// Chi decide se una richiesta è autenticata, e chi può essere il primo utente.
///
/// Il guasto da cui nascono questi test, 14-09-2026: nell'IDE, definire il primo
/// utente del progetto (`user`, Operator) dalla scheda Utenti rispondeva
/// «Sessione scaduta» e lasciava il progetto **inaccessibile**. Nessun pezzo era
/// rotto da solo — l'autenticazione si accende a `users.yaml` scritto, il token
/// che l'editor porta in no-auth non è mai stato emesso dal server, e un
/// Operator non può configurare niente. Rotto era il punto in cui i pezzi si
/// incontrano.
#[cfg(test)]
mod primo_utente_tests {
    use super::*;

    use FonteAutenticazione as F;

    /// Da dove arriva `amministratore_piattaforma`, e dove non deve arrivare.
    ///
    /// È un booleano che apre la console: l'errore realistico non è nella
    /// guardia — che legge un campo e basta — ma nel costruire un `AuthUser`
    /// con il valore sbagliato. Qui si guardano i tre posti dove nasce.
    #[test]
    fn solo_chi_deve_amministra_la_piattaforma() {
        // Un utente del PROGETTO non amministra la piattaforma: quel concetto
        // nel suo elenco non esiste.
        let progetto = AuthUser {
            username: "operatore".into(),
            role: Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        };
        assert!(!progetto.amministratore_piattaforma);

        // Un utente dell'INSTALLAZIONE se lo porta dall'archivio, qualunque
        // sia il suo ruolo in azienda.
        let senza = auth_user_da_identita(hmi_identita::Utente {
            id: 1,
            email: "chi@soligo.net".into(),
            nome: String::new(),
            ruolo: hmi_identita::Ruolo::Amministratore,
            attivo: true,
            deve_cambiare_password: false,
            amministratore_piattaforma: false,
            creato_ms: 0,
        });
        assert!(
            !senza.amministratore_piattaforma,
            "un amministratore d'azienda non deve poter approvare sé stesso"
        );
        let con = auth_user_da_identita(hmi_identita::Utente {
            id: 2,
            email: "capo@soligo.net".into(),
            nome: String::new(),
            ruolo: hmi_identita::Ruolo::Sviluppatore,
            attivo: true,
            deve_cambiare_password: false,
            amministratore_piattaforma: true,
            creato_ms: 0,
        });
        assert!(
            con.amministratore_piattaforma,
            "il flag dell'archivio non arriva all'AuthUser"
        );

        // Con `--senza-autenticazione` si è tutto, console compresa:
        // altrimenti la scorciatoia di sviluppo la renderebbe inutilizzabile.
        assert!(admin_sintetico().amministratore_piattaforma);
    }

    /// Dietro il gateway vince la delega, su qualunque altra regola.
    ///
    /// Nel container di un progetto `identita.db` non c'e (si monta solo la
    /// cartella del progetto, decisione 25): se un'altra regola vincesse
    /// qui, il container finirebbe aperto a chiunque lo raggiunga.
    #[test]
    fn dietro_il_gateway_decide_il_gateway() {
        // Qualunque combinazione: la delega passa davanti.
        for ide in [true, false] {
            for utenti in [true, false] {
                for identita in [true, false] {
                    for senza in [true, false] {
                        assert_eq!(
                            fonte_autenticazione(ide, utenti, identita, senza, true),
                            F::Delegata,
                            "ide={ide} utenti={utenti} identita={identita} senza={senza}"
                        );
                    }
                }
            }
        }
        // E senza delega niente cambia rispetto a prima.
        assert_eq!(
            fonte_autenticazione(true, true, true, false, false),
            F::Installazione
        );
    }

    /// Il segreto si confronta a tempo costante, e uno sbagliato non passa.
    ///
    /// Su un'intestazione che decide **chi sei**, un confronto che esce al
    /// primo byte diverso si puo misurare: si prova un carattere alla volta
    /// e in poche migliaia di tentativi si ricostruisce il segreto.
    #[test]
    fn il_segreto_del_gateway_si_confronta_tutto() {
        assert!(confronto_costante(b"abcdef0123456789", b"abcdef0123456789"));
        assert!(!confronto_costante(
            b"abcdef0123456789",
            b"abcdef012345678X"
        ));
        // Lunghezze diverse: no, e senza leggere oltre.
        assert!(!confronto_costante(b"abc", b"abcd"));
        assert!(!confronto_costante(b"", b"x"));
        // Due vuoti sono uguali, ma `utente_dal_gateway` non ci arriva mai:
        // `main.rs` rifiuta di partire con un segreto piu corto di 16.
        assert!(confronto_costante(b"", b""));
    }

    #[test]
    fn un_ide_usa_gli_utenti_dell_installazione() {
        // Dal 06-10-2026. Prima qui si tornava «nessuna autenticazione» in
        // tutti e due i casi, ed era il prezzo dichiarato di Q56: un IDE
        // raggiungibile in rete senza password. Il guasto che quella scelta
        // curava — scrivere `users.yaml` e chiudersi fuori dal proprio editor —
        // resta curato, perché l'IDE non guarda più quell'elenco.
        assert_eq!(
            fonte_autenticazione(true, true, true, false, false),
            F::Installazione
        );
        assert_eq!(
            fonte_autenticazione(true, false, true, false, false),
            F::Installazione
        );
    }

    #[test]
    fn un_ide_non_torna_aperto_se_l_archivio_manca() {
        // Se per qualunque ragione l'archivio delle identità non c'è, si chiude
        // invece di aprire: un guasto non deve diventare una porta.
        assert_eq!(
            fonte_autenticazione(true, true, false, false, false),
            F::Installazione
        );
    }

    #[test]
    fn la_scorciatoia_di_sviluppo_vince_su_tutto() {
        // `--senza-autenticazione`, which `main.rs` refuses only on a machine
        // with a public address.
        assert_eq!(
            fonte_autenticazione(true, true, true, true, false),
            F::Nessuna
        );
        assert_eq!(
            fonte_autenticazione(false, true, false, true, false),
            F::Nessuna
        );
    }

    #[test]
    fn un_dispositivo_con_utenti_usa_quelli_del_progetto() {
        assert_eq!(
            fonte_autenticazione(false, true, false, false, false),
            F::Progetto
        );
    }

    #[test]
    fn un_dispositivo_senza_utenti_aspetta_l_abbinamento() {
        // Dall'11-10-2026 (decisione CRA 4): fino al giorno prima qui c'era
        // `Nessuna`, cioè un pannello appena installato aperto a tutti da
        // Admin. Ora è chiuso e mostra il codice di abbinamento.
        assert_eq!(
            fonte_autenticazione(false, false, false, false, false),
            F::InAttesa
        );
        // La scorciatoia di sviluppo resta la sola via per un Admin sintetico.
        assert_eq!(
            fonte_autenticazione(false, false, false, true, false),
            F::Nessuna
        );
    }

    #[test]
    fn sul_dispositivo_il_primo_utente_deve_essere_admin() {
        assert!(primo_utente_non_amministratore(
            false,
            false,
            Role::Operator
        ));
        assert!(primo_utente_non_amministratore(false, false, Role::Viewer));
        assert!(primo_utente_non_amministratore(
            false,
            false,
            Role::Supervisor
        ));
        assert!(!primo_utente_non_amministratore(false, false, Role::Admin));
    }

    #[test]
    fn con_un_admin_gia_presente_i_ruoli_sono_liberi() {
        // La guardia protegge solo il *primo* account: dopo, chi amministra
        // c'è già e può creare quello che vuole.
        assert!(!primo_utente_non_amministratore(
            false,
            true,
            Role::Operator
        ));
    }

    #[test]
    fn sull_ide_la_guardia_non_scatta() {
        // Sull'IDE quegli utenti governano il dispositivo, non l'editor:
        // obbligare a creare prima un Admin sarebbe una regola senza scopo, e
        // l'ordine in cui il maintainer compila la scheda Utenti è affar suo.
        assert!(!primo_utente_non_amministratore(
            true,
            false,
            Role::Operator
        ));
    }
}

#[cfg(test)]
mod csv_tag_tests {
    use super::*;

    fn m(campi: &[(&str, &str)]) -> Modifiche {
        Modifiche {
            campi: campi
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// L'esportazione mette fra virgolette i campi con una virgola dentro; la
    /// lettura le ignorava, e la descrizione tornava indietro spezzata in due
    /// colonne — spostando di uno tutte quelle dopo.
    #[test]
    fn le_virgolette_tengono_insieme_virgole_e_a_capo() {
        let r =
            righe_csv("id,description,unit\nt1,\"pompa 1, mandata\",bar\nt2,\"riga\nsotto\",°C\n");
        assert_eq!(r.len(), 3);
        assert_eq!(r[1], ["t1", "pompa 1, mandata", "bar"]);
        assert_eq!(r[2], ["t2", "riga\nsotto", "°C"]);
    }

    #[test]
    fn le_virgolette_doppie_dentro_un_campo_tornano_singole() {
        let r = righe_csv("id,description\nt1,\"il \"\"grande\"\" motore\"");
        assert_eq!(r[1][1], "il \"grande\" motore");
    }

    /// Le dimensioni si scrivono con la «x» per non costringere alle
    /// virgolette ogni riga di un array.
    #[test]
    fn le_dimensioni_si_leggono_con_la_x() {
        assert_eq!(dimensioni_csv("4"), Some(vec![4]));
        assert_eq!(dimensioni_csv(" 2x3 "), Some(vec![2, 3]));
        assert_eq!(dimensioni_csv(""), None);
        assert_eq!(dimensioni_csv("  "), None);
        assert_eq!(dimensioni_csv("pippo"), None);
    }

    /// Il cuore della correzione del 22-09-2026: una colonna che il file non
    /// ha non azzera niente. Prima la riga sostituiva il tag intero, quindi
    /// reimportare un `tags.csv` esportato buttava via scala, limiti e — dalla
    /// Fase 2 — `type_ref`, trasformando una struttura in uno scalare mentre
    /// le pagine restavano legate alle sue foglie.
    #[test]
    fn una_colonna_assente_lascia_il_campo_comera() {
        let mut t = TagDef::nuovo("motore1", "bool");
        t.type_ref = Some("Motore".into());
        t.unit = Some("rpm".into());
        t.eng_max = Some(100.0);

        m(&[("description", "Motore principale")]).applica(&mut t);

        assert_eq!(t.description, "Motore principale");
        assert_eq!(t.type_ref.as_deref(), Some("Motore"));
        assert_eq!(t.unit.as_deref(), Some("rpm"));
        assert_eq!(t.eng_max, Some(100.0));
        assert_eq!(t.data_type, "bool");
    }

    /// Una cella vuota su una colonna **presente** svuota: è l'unico modo, da
    /// un foglio di calcolo, di dire «questa espressione toglila».
    #[test]
    fn una_cella_vuota_su_una_colonna_presente_svuota() {
        let mut t = TagDef::nuovo("t1", "float");
        t.expression = Some("{a}+1".into());
        t.unit = Some("bar".into());
        t.eng_max = Some(10.0);
        m(&[("expression", ""), ("unit", ""), ("eng_max", "")]).applica(&mut t);
        assert_eq!(t.expression, None);
        assert_eq!(t.unit, None);
        assert_eq!(t.eng_max, None);
    }

    /// Scala e limiti passano dal CSV: sono i campi che l'esportazione non
    /// aveva mai portato, e che l'import azzerava.
    #[test]
    fn scala_limiti_e_decimali_arrivano_dal_file() {
        let mut t = TagDef::nuovo("t1", "f32");
        m(&[
            ("raw_min", "0"),
            ("raw_max", "27648"),
            ("eng_min", "-50"),
            ("eng_max", "150.5"),
            ("limit_hi_hi", "140"),
            ("decimals", "2"),
            ("history_min_interval_ms", "5000"),
            ("write_min_role", "Operator"),
        ])
        .applica(&mut t);
        assert_eq!(t.raw_max, Some(27648.0));
        assert_eq!(t.eng_max, Some(150.5));
        assert_eq!(t.limit_hi_hi, Some(140.0));
        assert_eq!(t.decimals, Some(2));
        assert_eq!(t.history_min_interval_ms, Some(5000));
        assert_eq!(t.write_min_role.as_deref(), Some("Operator"));
    }

    /// The history choice per leaf travels in one cell (phase C2), and an
    /// empty cell removes it.
    #[test]
    fn member_history_comes_from_one_cell() {
        let mut t = TagDef::nuovo("t1", "float");
        m(&[(
            "member_history",
            "phase1.voltage=true; phase2.voltage=false;junk",
        )])
        .applica(&mut t);
        let map = t.member_history.clone().unwrap();
        assert_eq!(map.get("phase1.voltage"), Some(&true));
        assert_eq!(map.get("phase2.voltage"), Some(&false));
        assert_eq!(map.len(), 2);
        m(&[("member_history", "")]).applica(&mut t);
        assert_eq!(t.member_history, None);
    }

    /// Phase C3: the write role per leaf, in the same form.
    #[test]
    fn member_write_roles_come_from_one_cell() {
        let mut t = TagDef::nuovo("t1", "float");
        m(&[("member_write_roles", "comando=Viewer;portata=Admin")]).applica(&mut t);
        let map = t.member_write_roles.clone().unwrap();
        assert_eq!(map.get("comando").map(String::as_str), Some("Viewer"));
        assert_eq!(map.len(), 2);
    }

    /// Un numero illeggibile non fa fallire l'import di tutto il file: quella
    /// cella si ignora e il resto passa.
    #[test]
    fn un_numero_storto_si_ignora_invece_di_buttare_il_file() {
        let mut t = TagDef::nuovo("t1", "f32");
        t.eng_max = Some(7.0);
        m(&[("eng_max", "centocinquanta"), ("unit", "bar")]).applica(&mut t);
        assert_eq!(t.eng_max, Some(7.0));
        assert_eq!(t.unit.as_deref(), Some("bar"));
    }

    /// Un membro nuovo nasce con lo storico **acceso**, come il default di
    /// serde: un `Default` derivato lo farebbe nascere spento, e il membro
    /// sparirebbe dallo storico senza che il file lo dica.
    #[test]
    fn un_membro_nuovo_nasce_con_lo_storico_acceso() {
        let mut x = Membro::nuovo("velocita");
        assert!(x.history);
        m(&[("data_type", "f32"), ("unit", "rpm")]).applica_membro(&mut x);
        assert_eq!(x.data_type.as_deref(), Some("f32"));
        assert_eq!(x.unit.as_deref(), Some("rpm"));
        assert!(x.history);
        m(&[("history", "false")]).applica_membro(&mut x);
        assert!(!x.history);
    }

    fn progetto(json: serde_json::Value) -> Project {
        serde_json::from_value(json).unwrap()
    }

    /// L'import intero, dal testo al progetto: è il giro che fa il maintainer.
    fn importa(p: &mut Project, csv: &str) {
        let righe = righe_csv(csv);
        let cols: Vec<String> = righe[0].iter().map(|c| c.trim().to_string()).collect();
        let col = |n: &str| cols.iter().position(|c| c == n);
        let id_col = col("id").unwrap();
        let kind_col = col("kind");
        let owner_col = col("owner");
        let dati: Vec<(usize, String)> = cols
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                Some(*i) != Some(id_col)
                    && Some(*i) != kind_col
                    && Some(*i) != owner_col
                    && !c.is_empty()
            })
            .map(|(i, c)| (i, c.clone()))
            .collect();
        let mut righe_csv_out = Vec::new();
        for f in righe.iter().skip(1) {
            let get = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("").to_string();
            let id = get(id_col);
            if id.is_empty() {
                continue;
            }
            let mods = Modifiche {
                campi: dati.iter().map(|(i, n)| (n.clone(), get(*i))).collect(),
            };
            let kind = kind_col.map(&get).unwrap_or_default();
            righe_csv_out.push(match kind.as_str() {
                "type" => RigaCsv::Tipo { id, m: mods },
                "member" => RigaCsv::Membro {
                    owner: owner_col.map(&get).unwrap_or_default(),
                    m: Modifiche {
                        campi: [vec![("name".to_string(), id)], mods.campi].concat(),
                    },
                },
                _ => RigaCsv::Variabile { id, m: mods },
            });
        }
        applica_csv(p, &righe_csv_out);
    }

    /// Il file porta variabili **e** tipi: esportare le prime senza i secondi
    /// dava un'istanza di un tipo inesistente, cioè un file che non si può
    /// reimportare da nessuna parte (segnalato dal maintainer il 22-09-2026).
    #[test]
    fn un_file_solo_porta_tipi_membri_e_variabili() {
        let mut p = progetto(serde_json::json!({ "meta": { "name": "t", "version": "1" } }));
        importa(
            &mut p,
            "kind,owner,id,data_type,type_ref,array,description,unit,history\n\
             type,,Motore,,,,Motore asincrono,,\n\
             member,Motore,velocita,f32,,,,rpm,true\n\
             member,Motore,marcia,bool,,,,,false\n\
             tag,,motore1,bool,Motore,,Il primo,,true\n\
             tag,,zone,f32,,2x3,,°C,true\n",
        );
        assert_eq!(p.types.len(), 1);
        assert_eq!(p.types[0].description, "Motore asincrono");
        assert_eq!(
            p.types[0]
                .members
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            ["velocita", "marcia"]
        );
        assert!(!p.types[0].members[1].history);
        assert_eq!(p.tags.len(), 2);
        assert_eq!(p.tags[0].type_ref.as_deref(), Some("Motore"));
        assert_eq!(p.tags[1].array, Some(vec![2, 3]));
    }

    /// I membri di un tipo che il file nomina prendono **l'ordine del file**:
    /// l'ordine dei membri è l'ordine delle foglie, quindi riordinarlo è una
    /// modifica vera. Ma i campi che il file non dichiara restano quelli di
    /// prima, membro per membro.
    #[test]
    fn i_membri_prendono_l_ordine_del_file_e_tengono_il_resto() {
        let mut p = progetto(serde_json::json!({
            "meta": { "name": "t", "version": "1" },
            "types": [{ "id": "Motore", "members": [
                { "name": "velocita", "data_type": "f32", "unit": "rpm", "eng_max": 3000.0 },
                { "name": "marcia", "data_type": "bool" }] }],
        }));
        // Ordine invertito, un membro nuovo in fondo, e nessuna colonna unità.
        importa(
            &mut p,
            "kind,owner,id,data_type\n\
             member,Motore,marcia,bool\n\
             member,Motore,velocita,f32\n\
             member,Motore,corrente,f32\n",
        );
        let m = &p.types[0].members;
        assert_eq!(
            m.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
            ["marcia", "velocita", "corrente"]
        );
        // `velocita` ha cambiato posto ma non ha perso unità e scala.
        assert_eq!(m[1].unit.as_deref(), Some("rpm"));
        assert_eq!(m[1].eng_max, Some(3000.0));
        assert_eq!(m[2].data_type.as_deref(), Some("f32"));
    }

    /// Un tipo che il file **non nomina** non si tocca: l'import è una fusione,
    /// non una sostituzione del progetto.
    #[test]
    fn un_tipo_che_il_file_non_nomina_resta_dov_era() {
        let mut p = progetto(serde_json::json!({
            "meta": { "name": "t", "version": "1" },
            "types": [
                { "id": "Motore", "members": [{ "name": "velocita", "data_type": "f32" }] },
                { "id": "Valvola", "members": [{ "name": "aperta", "data_type": "bool" }] }],
        }));
        importa(
            &mut p,
            "kind,owner,id,data_type\nmember,Motore,velocita,f64\n",
        );
        assert_eq!(p.types.len(), 2);
        assert_eq!(p.types[0].members[0].data_type.as_deref(), Some("f64"));
        assert_eq!(p.types[1].members.len(), 1);
        assert_eq!(p.types[1].members[0].name, "aperta");
    }

    /// Un `tags.csv` esportato prima del 22-09-2026 non ha la colonna `kind`:
    /// si reimporta come sempre, tutte righe variabili.
    #[test]
    fn un_file_vecchio_senza_kind_e_tutto_variabili() {
        let mut p = progetto(serde_json::json!({ "meta": { "name": "t", "version": "1" } }));
        importa(
            &mut p,
            "id,data_type,description,history,expression\nt1,f32,Primo,true,\nt2,bool,,false,\n",
        );
        assert_eq!(p.types.len(), 0);
        assert_eq!(p.tags.len(), 2);
        assert_eq!(p.tags[0].data_type, "f32");
        assert!(p.tags[0].history);
    }

    /// Andata e ritorno di una struttura: quello che l'IDE esporta, riletto.
    #[test]
    fn andata_e_ritorno_di_una_variabile_composita() {
        let esportato = "kind,owner,id,data_type,type_ref,array,description,unit,history\n\
                         type,,Motore,,,,\"Motore, asincrono\",,\n\
                         member,Motore,velocita,f32,,,,rpm,true\n\
                         member,Motore,marcia,bool,,,,,false\n\
                         tag,,motore1,bool,Motore,,Motore 1,,true\n\
                         tag,,zone,f32,,2x3,Zone,°C,true\n";
        let righe = righe_csv(esportato);
        assert_eq!(righe.len(), 6);
        assert_eq!(righe[1][6], "Motore, asincrono");

        // La forma della riga: kind in prima colonna, owner in seconda.
        let intestazione: Vec<&str> = righe[0].iter().map(|c| c.trim()).collect();
        assert_eq!(&intestazione[..3], ["kind", "owner", "id"]);

        // I membri, applicati in ordine a un tipo vuoto.
        let mut td = TypeDef {
            id: "Motore".into(),
            description: String::new(),
            members: vec![],
        };
        for r in &righe[2..4] {
            let mut x = Membro::nuovo(&r[2]);
            m(&[("data_type", &r[3]), ("unit", &r[7]), ("history", &r[8])]).applica_membro(&mut x);
            td.members.push(x);
        }
        assert_eq!(td.members.len(), 2);
        assert_eq!(td.members[0].name, "velocita");
        assert_eq!(td.members[0].unit.as_deref(), Some("rpm"));
        assert!(!td.members[1].history);

        // Le variabili.
        let mut m1 = TagDef::nuovo("motore1", "float");
        m(&[
            ("data_type", &righe[4][3]),
            ("type_ref", &righe[4][4]),
            ("array", &righe[4][5]),
        ])
        .applica(&mut m1);
        assert_eq!(m1.type_ref.as_deref(), Some("Motore"));
        assert_eq!(m1.array, None);
        assert_eq!(m1.data_type, "bool");

        let mut z = TagDef::nuovo("zone", "float");
        m(&[("array", &righe[5][5]), ("unit", &righe[5][7])]).applica(&mut z);
        assert_eq!(z.array, Some(vec![2, 3]));
        assert_eq!(z.unit.as_deref(), Some("°C"));
    }
}

#[cfg(test)]
mod rotte_del_dispositivo {
    //! Ogni rotta che l'IDE chiama su un dispositivo deve esistere in
    //! `deploy_only_app`, il router della porta di gestione dei container
    //! (`--no-admin`). Lo stack di sviluppo serve invece il router completo,
    //! quindi una rotta dimenticata lì funziona in casa e dà 404 sul campo.
    //! È successo tre volte: i flussi `/ws/*` (08-09), `whoami` (11-09) e
    //! `clean-history` (27-09, trovato installando la dev.2 sul TC620).

    /// I percorsi `{base}/api/...` di `remote.rs`, con `{}` al posto dei parametri.
    fn chiamate_dell_ide() -> Vec<String> {
        let src = include_str!("remote.rs");
        let mut v: Vec<String> = src
            .match_indices("{base}/api/")
            .map(|(i, _)| {
                let resto = &src[i + "{base}".len()..];
                let fine = resto.find(['"', '?']).unwrap_or(resto.len());
                resto[..fine].to_string()
            })
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Le rotte di `deploy_only_app`, con `{}` al posto di `:parametro`.
    fn rotte_di_gestione() -> Vec<String> {
        let src = include_str!("router.rs");
        let inizio = src.find("fn deploy_only_app(").expect("deploy_only_app");
        let fine = inizio
            + src[inizio..]
                .find("\nfn ")
                .expect("fine di deploy_only_app");
        src[inizio..fine]
            .split('"')
            .filter(|p| p.starts_with("/api/"))
            .map(|p| {
                p.split('/')
                    .map(|seg| if seg.starts_with(':') { "{}" } else { seg })
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .collect()
    }

    /// Le chiamate che il **viewer** (la porta 7443) fa per l'avviso di
    /// versione nuova: la Fase 1b le aveva messe altrove, e l'avviso non
    /// poteva comparire (404 sul TC620, 28-09-2026).
    #[test]
    fn l_avviso_del_viewer_ha_le_sue_rotte_sulla_porta_del_viewer() {
        let src = include_str!("router.rs");
        let inizio = src
            .find("fn build_runtime_inner(")
            .expect("build_runtime_inner");
        let fine = inizio
            + src[inizio..]
                .find("\nfn ")
                .expect("fine di build_runtime_inner");
        let corpo = &src[inizio..fine];
        for rotta in ["\"/api/update/status\"", "\"/api/update/apply\""] {
            assert!(
                corpo.contains(rotta),
                "la porta del viewer non ha {rotta}: l'avviso sul pannello prende 404"
            );
        }
        let avviso = include_str!("../../../../editor/src/runtime-view/AvvisoAggiornamento.tsx");
        assert!(
            avviso.contains("statoAggiornamento") && avviso.contains("avviaAggiornamento"),
            "l'avviso non usa più queste chiamate: aggiornare il test"
        );
    }

    fn blocco<'a>(src: &'a str, da: &str, a: &str) -> &'a str {
        let i = src.find(da).unwrap_or_else(|| panic!("non trovo {da}"));
        let j = i + src[i..]
            .find(a)
            .unwrap_or_else(|| panic!("non trovo {a} dopo {da}"));
        &src[i..j]
    }

    /// Ramo 6 della chiusura dei residui (20-10-2026): le **letture** dell'avviso si
    /// aprono sulla porta del viewer, le **scritture** no. Prima nessun test fissava
    /// quelle guardie: spostare una riga nel gruppo sbagliato avrebbe dato a chiunque
    /// in rete il pulsante «aggiorna e riavvia».
    /// «Chiunque, anche senza login» (25-10-2026): la luce della stanza si
    /// comanda dal viewer anonimo se il **tag** lo permette. La rotta di
    /// scrittura non sta più sotto `require_operator` — né sul viewer né
    /// sull'IDE — e il WebSocket non ha più il suo `role < Operator`: decide
    /// solo `tag_write_allowed`.
    #[test]
    fn la_scrittura_di_un_tag_la_decide_il_tag() {
        let src = include_str!("router.rs");
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        let operatore = blocco(viewer, "let operator_routes", ";\n");
        assert!(
            !operatore.contains("put(write_tag)"),
            "la PUT del tag è tornata sotto require_operator sul viewer"
        );
        let letture = blocco(viewer, "let read_routes", ";\n");
        assert!(
            letture.contains("get(get_tag).put(write_tag)"),
            "la PUT del tag non sta con le letture del viewer"
        );
        let ide = blocco(src, "pub fn build(", "\nfn ");
        let operatore = blocco(ide, "let operator_routes", ";\n");
        assert!(
            !operatore.contains("put(write_tag)"),
            "la PUT del tag è tornata sotto require_operator sull'IDE"
        );
        let ws = blocco(
            src,
            "InboundMsg::Write { tag, value, req_id } => {",
            "coerce_for_write",
        );
        assert!(
            !ws.contains("Role::Operator"),
            "il WebSocket ha di nuovo un blocco Operator prima della soglia del tag"
        );
        assert!(ws.contains("tag_write_allowed"));
    }

    /// La tabella del piano 2026-10-25: l'anonimo (che è Viewer) scrive solo un
    /// tag aperto a «Chiunque»; un tag senza soglia resta Operator.
    #[tokio::test]
    async fn la_soglia_del_tag_vale_anche_per_l_anonimo() {
        let db = hmi_core::TagDb::new(16);
        db.set_write_roles(std::collections::HashMap::from([
            ("luce_stanza".to_string(), "Viewer".to_string()),
            ("forno".to_string(), "Supervisor".to_string()),
        ]))
        .await;
        assert!(
            super::tag_write_allowed(&db, "luce_stanza", hmi_auth::Role::Viewer).await,
            "Chiunque: anche l'anonimo"
        );
        assert!(
            !super::tag_write_allowed(&db, "pompa", hmi_auth::Role::Viewer).await,
            "senza soglia: Operator, l'anonimo no"
        );
        assert!(super::tag_write_allowed(&db, "pompa", hmi_auth::Role::Operator).await);
        assert!(!super::tag_write_allowed(&db, "forno", hmi_auth::Role::Operator).await);
        assert!(super::tag_write_allowed(&db, "forno", hmi_auth::Role::Supervisor).await);
    }

    /// The firewall (26-11-2026) is Admin on both management routers, and
    /// never on the viewer: a rule closes or opens the device to the network.
    #[test]
    fn the_firewall_routes_stay_admin() {
        let src = include_str!("router.rs");
        let device = blocco(src, "fn deploy_only_app(", "let flussi");
        let device = blocco(device, "let gestione", "require_admin))");
        let ide = blocco(src, "let system_ctrl_routes", "require_admin));");
        for route in [
            "\"/api/firewall\"",
            "\"/api/firewall/apply\"",
            "\"/api/firewall/confirm\"",
            "\"/api/firewall/rollback\"",
        ] {
            assert!(
                device.contains(route),
                "{route} is not Admin on the management port"
            );
            assert!(
                ide.contains(route),
                "{route} is not Admin in the full router"
            );
        }
        assert!(ide.contains("\"/api/remote/firewall\""));
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        assert!(
            !viewer.contains("/api/firewall"),
            "the viewer must not reach the firewall"
        );
    }

    /// «Applica ora» (17-12-2026) writes to a real module: Admin on both
    /// management routers, never in the Operator group, never on the viewer.
    #[test]
    fn the_modbus_setup_routes_stay_admin() {
        let src = include_str!("router.rs");
        let device = blocco(src, "fn deploy_only_app(", "let flussi");
        let device = blocco(device, "let gestione", "require_admin))");
        let ide = blocco(src, "let system_ctrl_routes", "require_admin));");
        assert!(
            device.contains("\"/api/sources/modbus/setup\""),
            "the setup is not Admin on the management port"
        );
        assert!(
            ide.contains("\"/api/sources/modbus/setup\""),
            "the setup is not Admin in the full router"
        );
        assert!(ide.contains("\"/api/remote/sources/modbus/setup\""));
        let full = blocco(src, "pub fn build(", "\nfn ");
        let operator = blocco(full, "let operator_routes", ";\n");
        assert!(
            !operator.contains("/api/sources/modbus/setup"),
            "the setup must not be Operator"
        );
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        assert!(
            !viewer.contains("/api/sources/modbus/setup"),
            "the viewer must not write a module"
        );
    }

    /// The commissioning (17-12-2026) writes address, baud and parity into a
    /// real module: Admin on both management routers, never Operator, never
    /// on the viewer.
    #[test]
    fn the_modbus_commissioning_routes_stay_admin() {
        let src = include_str!("router.rs");
        let device = blocco(src, "fn deploy_only_app(", "let flussi");
        let device = blocco(device, "let gestione", "require_admin))");
        let ide = blocco(src, "let system_ctrl_routes", "require_admin));");
        let route = "\"/api/sources/modbus/messa-in-servizio\"";
        assert!(
            device.contains(route),
            "the commissioning is not Admin on the management port"
        );
        assert!(
            ide.contains(route),
            "the commissioning is not Admin in the full router"
        );
        assert!(ide.contains("\"/api/remote/sources/modbus/messa-in-servizio\""));
        let full = blocco(src, "pub fn build(", "\nfn ");
        let operator = blocco(full, "let operator_routes", ";\n");
        assert!(
            !operator.contains("/api/sources/modbus/messa-in-servizio"),
            "the commissioning must not be Operator"
        );
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        assert!(
            !viewer.contains("/api/sources/modbus/messa-in-servizio"),
            "the viewer must not commission a module"
        );
    }

    /// The version pin and cap (26-11-2026). The console route is only for
    /// the platform administrator; the panel's cap route is outside
    /// `require_auth` (the gateway's signature protects it, 404 without), and
    /// never on the viewer; the versions list is Admin like the channel.
    #[test]
    fn the_version_cap_and_pin_routes_have_their_guards() {
        let src = include_str!("router.rs");
        let platform = blocco(
            src,
            "// Elenco e ban: solo chi amministra la piattaforma.",
            "require_amministratore_piattaforma))",
        );
        assert!(platform.contains("\"/api/amministrazione/pannelli/:nome/blocco\""));
        assert!(platform.contains("\"/api/amministrazione/versioni\""));
        assert_eq!(
            src.matches("\"/api/amministrazione/pannelli/:nome/blocco\"")
                .count(),
            1,
            "the cap route of the console is registered once"
        );
        // The cap: next to the rename from the cloud, on both management routers.
        let open = blocco(src, "let open = Router::new()", "let protected");
        assert!(open.contains("post(crate::update_cap::from_gateway)"));
        let device = blocco(src, "fn deploy_only_app(", "\nfn ");
        let open_device = blocco(device, "let aperte", ";\n");
        assert!(open_device.contains("post(crate::update_cap::from_gateway)"));
        let gestione = blocco(device, "let gestione", "require_admin))");
        assert!(!gestione.contains("/api/update/cap"));
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        assert!(
            !viewer.contains("/api/update/cap"),
            "the viewer must not take a cap"
        );
        // The versions: Admin, where the channel is.
        let ide = blocco(src, "let system_ctrl_routes", "require_admin));");
        assert!(ide.contains("\"/api/update/versions\""));
        assert!(ide.contains("\"/api/remote/update/versions\""));
        assert!(gestione.contains("\"/api/update/versions\""));
        let writes = blocco(viewer, "let aggiornamento_routes", "require_admin));");
        assert!(writes.contains("\"/api/update/versions\""));
    }

    #[test]
    fn le_scritture_dell_aggiornamento_restano_admin_sul_viewer() {
        let src = include_str!("router.rs");
        let viewer = blocco(src, "fn build_runtime_inner(", "\nfn ");
        let scritture = blocco(viewer, "let aggiornamento_routes", "require_admin));");
        for rotta in [
            "\"/api/update/apply\"",
            "\"/api/quadlet/aggiorna\"",
            "\"/api/aggiornamento/conferma\"",
            "\"/api/aggiornamento/istantanea\"",
            "\"/api/update/ignora\"",
        ] {
            assert!(
                scritture.contains(rotta),
                "{rotta} non sta più nel gruppo require_admin del viewer"
            );
            assert_eq!(
                viewer.matches(rotta).count(),
                1,
                "{rotta} compare due volte sul viewer"
            );
        }
        let letture = blocco(viewer, "let read_routes", ";\n");
        for rotta in [
            "\"/api/system\"",
            "\"/api/update/status\"",
            "\"/api/update/esito/:id/visto\"",
        ] {
            assert!(
                letture.contains(rotta),
                "{rotta} deve stare fra le letture del viewer"
            );
        }
        assert!(!scritture.contains("\"/api/update/status\""));
    }

    /// La card «Certificato TLS» deve parlare col **dispositivo** quando ce n'è
    /// uno connesso, come tutto il resto della scheda Device.
    ///
    /// Fino al 23-10-2026 era l'unica a non farlo: con un pannello collegato,
    /// «Genera», «Carica» e «Disabilita» agivano sul PC su cui gira l'IDE,
    /// mentre lo schermo accanto diceva «dispositivo connesso». Nessuna rotta
    /// remota esisteva, quindi non era nemmeno un errore di chiamata: era una
    /// funzione mancante. Il test tiene fermo che le quattro chiamate locali
    /// restino dietro il ramo `remoteConnected`.
    #[test]
    fn la_card_tls_segue_il_dispositivo_connesso() {
        let card = include_str!("../../../../editor/src/config/schede/SystemTab.tsx");
        for (locale, remota) in [
            ("api.getTlsStatus()", "api.remoteGetTlsStatus()"),
            ("api.generateTlsCert()", "api.remoteGenerateTlsCert()"),
            ("api.uploadTlsCert(", "api.remoteUploadTlsCert("),
            ("api.removeTlsCert()", "api.remoteRemoveTlsCert()"),
        ] {
            assert!(card.contains(remota), "la card non chiama più {remota}: con un pannello connesso governa il PC dell'editor");
            let i = card
                .find(locale)
                .unwrap_or_else(|| panic!("{locale} sparita: aggiornare il test"));
            let riga_prima = &card[i.saturating_sub(200)..i];
            assert!(
                riga_prima.contains("remoteConnected"),
                "{locale} non è dietro il ramo remoteConnected"
            );
        }
        // E le quattro rotte remote devono esistere davvero su questo router,
        // altrimenti la card chiama 404 e l'errore sembra del dispositivo.
        // Senza spazi né a capo: rustfmt spezza una `.route(...)` lunga su più
        // righe, e il test deve guardare le rotte, non l'impaginazione.
        let src: String = include_str!("router.rs")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        for r in [
            "/api/remote/system/tls\",get(",
            "/api/remote/system/tls/generate\",post(",
            "/api/remote/system/tls\",put(",
            "/api/remote/system/tls\",delete(",
        ] {
            assert!(src.contains(r), "manca la rotta: {r}");
        }
    }

    #[test]
    fn ogni_chiamata_dell_ide_ha_la_sua_rotta_sul_dispositivo() {
        let chiamate = chiamate_dell_ide();
        assert!(
            chiamate.len() >= 10,
            "lettura di remote.rs fallita: {chiamate:?}"
        );
        let rotte = rotte_di_gestione();
        let mancanti: Vec<_> = chiamate.iter().filter(|c| !rotte.contains(c)).collect();
        assert!(
            mancanti.is_empty(),
            "l'IDE chiama sul dispositivo rotte che la porta di gestione non ha \
             (404 su ogni container): {mancanti:?}"
        );
    }
}

#[cfg(test)]
mod tests_log_dispositivo {
    /// Il log del dispositivo verso l'IDE (18-10-2026): da INFO in su.
    #[test]
    fn il_log_del_dispositivo_va_da_info_in_su() {
        for l in ["INFO", "WARN", "ERROR", "info"] {
            assert!(super::da_info_in_su(l), "{l}");
        }
        for l in ["DEBUG", "TRACE", "debug"] {
            assert!(!super::da_info_in_su(l), "{l}");
        }
    }

    /// E sta sulla porta di gestione del dispositivo, nel gruppo Admin.
    #[test]
    fn il_log_sta_nella_gestione_del_dispositivo() {
        let src = include_str!("router.rs");
        let inizio = src.find("fn deploy_only_app(").unwrap();
        let fine = inizio + src[inizio..].find("\nfn ").unwrap();
        let corpo = &src[inizio..fine];
        let gestione = &corpo[..corpo.find("let flussi").unwrap()];
        assert!(gestione.contains("\"/ws/logs\", get(ws_logs_dispositivo)"));
    }
}

#[cfg(test)]
mod tests_metriche {
    use super::token_metriche_valido;
    use axum::http::{header, HeaderMap, HeaderValue};

    fn con(v: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, HeaderValue::from_str(v).unwrap());
        h
    }

    #[test]
    fn il_token_delle_metriche_vale_solo_se_configurato_e_uguale() {
        assert!(token_metriche_valido(
            &con("Bearer segreto-lungo"),
            "segreto-lungo"
        ));
        assert!(!token_metriche_valido(
            &con("Bearer segreto-lung"),
            "segreto-lungo"
        ));
        assert!(
            !token_metriche_valido(&con("Bearer "), ""),
            "non configurato: mai valido"
        );
        assert!(!token_metriche_valido(&HeaderMap::new(), "segreto-lungo"));
        assert!(!token_metriche_valido(
            &con("Basic segreto-lungo"),
            "segreto-lungo"
        ));
    }
}

#[cfg(test)]
mod tests_ripiego_spa {
    use axum::http::{HeaderMap, HeaderValue};

    /// Il 404 su ogni rotta della SPA, misurato su sws.soligo.net il
    /// 28-10-2026: `HTTP/2 404` con 5 838 byte di pagina buona dentro.
    ///
    /// Si prova `e_navigazione`, che e' la riga che decide — l'altra meta'
    /// (leggere il file) e' `tokio::fs::read`, che non ha bisogno di una prova.
    #[test]
    fn una_rotta_della_spa_non_e_una_risorsa_mancante() {
        let mut navigazione = HeaderMap::new();
        navigazione.insert("sec-fetch-mode", HeaderValue::from_static("navigate"));
        assert!(super::e_navigazione(&navigazione, "/"));
        assert!(super::e_navigazione(&navigazione, "/p/-/CasaDemo/"));

        // Lo stesso browser che chiede un pezzo: niente pagina, 404 vero.
        let mut risorsa = HeaderMap::new();
        risorsa.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
        assert!(!super::e_navigazione(&risorsa, "/assets/manca.js"));
        let mut incorporato = HeaderMap::new();
        incorporato.insert("sec-fetch-mode", HeaderValue::from_static("no-cors"));
        assert!(
            !super::e_navigazione(&incorporato, "/"),
            "il browser dice che non sta aprendo una pagina: gli si crede"
        );
    }

    /// Il `buildWatcher` dell'IDE (29-10-2026): una `fetch` che chiede HTML
    /// rilegge la pagina d'ingresso. Col 404 la barra «nuova versione» non
    /// compariva più; una `fetch` qualunque (`*/*`) resta un 404.
    #[test]
    fn una_fetch_che_chiede_html_vuole_la_pagina() {
        let mut watcher = HeaderMap::new();
        watcher.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
        watcher.insert(
            axum::http::header::ACCEPT,
            HeaderValue::from_static("text/html"),
        );
        assert!(super::e_navigazione(&watcher, "/"));
        assert!(super::e_navigazione(&watcher, "/p/-/CasaDemo/"));

        let mut api = HeaderMap::new();
        api.insert("sec-fetch-mode", HeaderValue::from_static("cors"));
        api.insert(axum::http::header::ACCEPT, HeaderValue::from_static("*/*"));
        assert!(!super::e_navigazione(&api, "/assets/manca.js"));

        let mut immagine = HeaderMap::new();
        immagine.insert("sec-fetch-mode", HeaderValue::from_static("no-cors"));
        immagine.insert(
            axum::http::header::ACCEPT,
            HeaderValue::from_static("text/html,*/*"),
        );
        assert!(
            !super::e_navigazione(&immagine, "/"),
            "incorporata: non è una pagina anche se accetta HTML"
        );
    }

    /// Browser vecchi e sonde: nessun `Sec-Fetch-Mode`.
    #[test]
    fn senza_sec_fetch_mode_decidono_accept_e_l_estensione() {
        let mut html = HeaderMap::new();
        html.insert(
            axum::http::header::ACCEPT,
            HeaderValue::from_static("text/html,application/xhtml+xml"),
        );
        assert!(
            super::e_navigazione(&html, "/qualunque/cosa.js"),
            "lo ha chiesto come pagina"
        );

        // `curl https://sws.soligo.net/` — Accept: */*, nessuna estensione.
        // E' il caso che ha fatto nascere la correzione: un controllo di
        // salute sulla radice leggeva 404.
        let mut sonda = HeaderMap::new();
        sonda.insert(axum::http::header::ACCEPT, HeaderValue::from_static("*/*"));
        assert!(super::e_navigazione(&sonda, "/"));
        assert!(super::e_navigazione(&sonda, "/p/-/CasaDemo"));
        assert!(!super::e_navigazione(&sonda, "/assets/indice-a1b2c3.js"));
        assert!(!super::e_navigazione(&sonda, "/vite.svg"));

        // Nessuna intestazione affatto.
        let vuote = HeaderMap::new();
        assert!(super::e_navigazione(&vuote, "/"));
        assert!(!super::e_navigazione(&vuote, "/favicon.ico"));
    }
}

/// Un `AppState` vero, costruito da [`build`] con pezzi vuoti, per i test che
/// devono passare dalle funzioni che lo vogliono (29-10-2026). Fino ad allora
/// nessun test di hmi-web poteva costruirlo, e il socket dei tag — l'unica
/// riconvalida di sicurezza della serie del 22-10 — restava senza prova: chi
/// ci avesse rimesso il ruolo dell'handshake non se ne sarebbe accorto.
#[cfg(test)]
pub(crate) async fn stato_di_prova(dir: &std::path::Path) -> AppState {
    build_di_prova(dir, None, None).await.2
}

/// `build` con i valori di prova di `stato_di_prova`, più la cartella della
/// SPA e la regia del gateway quando una prova le vuole.
#[cfg(test)]
pub(crate) async fn build_di_prova(
    dir: &std::path::Path,
    www_dir: Option<std::path::PathBuf>,
    regia: Option<Arc<crate::gateway::progetti::Regia>>,
) -> (Router, Router, AppState) {
    let db = Arc::new(TagDb::new(64));
    let bus = Arc::new(TagWriteBus::new());
    let certificati = Arc::new(hmi_core::pin_tls::ImprontaStore::in_config(
        dir,
        "mqtt_broker_conosciuti.yaml",
    ));
    let supervisor = SourceSupervisor::new(db.clone(), bus.clone(), certificati);
    build(
        db.clone(),
        bus.clone(),
        Arc::new(AlarmDb::new(16)),
        Arc::new(Historian::new(100)),
        Arc::new(tokio::sync::RwLock::new(None)),
        PyEngine::new(db, bus),
        hmi_auth::AuthState::empty(
            std::time::Duration::from_secs(3600),
            100,
            std::time::Duration::from_secs(60),
        ),
        supervisor,
        Arc::new(tokio::sync::RwLock::new(None)),
        Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
        Arc::new(tokio::sync::RwLock::new(Vec::new())),
        Arc::new(tokio::sync::RwLock::new(Vec::new())),
        Arc::new(tokio::sync::RwLock::new(None)),
        Arc::new(dir.to_path_buf()),
        Arc::new(dir.join("templates")),
        Arc::new(dir.join("catalogo")),
        Arc::new(hmi_core::logbus::LogBus::new(16)),
        Arc::new(dir.join("logs")),
        std::time::Instant::now(),
        Arc::new(Vec::new()),
        Arc::new(dir.to_path_buf()),
        None,
        www_dir,
        false,
        false,
        Arc::new(hmi_audit::AuditLog::open(dir.join("audit.jsonl"), None)),
        Arc::new(crate::project_registry::ProjectRegistry::load(dir, dir).await),
        Arc::new("prova".to_string()),
        None,
        false,
        None,
        None,
        regia,
        None,
    )
}

#[cfg(test)]
mod history_measures_route {
    use super::*;
    use serde_json::Value;

    async fn ask(s: &AppState, tags: &str, from_ms: u64, to_ms: u64) -> (StatusCode, Value) {
        let r = history_measures(
            State(s.clone()),
            Query(MeasuresQuery {
                tags: tags.into(),
                from_ms,
                to_ms,
            }),
        )
        .await
        .into_response();
        let status = r.status();
        let body = axum::body::to_bytes(r.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    /// `GET /api/history/measures`: 1200 W for 30 minutes give 600 Wh, and a
    /// tag without history has no values.
    #[tokio::test]
    async fn the_measures_come_from_the_samples_of_the_interval() {
        let dir = tempfile::tempdir().unwrap();
        let s = stato_di_prova(dir.path()).await;
        let t0 = hmi_core::now_ms() - 7_200_000;
        for k in 0..4 {
            s.historian
                .record(
                    "power",
                    &TagState {
                        value: TagValue::Float(1200.0),
                        quality: TagQuality::Good,
                        timestamp_ms: t0 + k * 600_000,
                    },
                )
                .await;
        }
        let (status, body) = ask(&s, "power, nothing", t0, t0 + 1_800_000).await;
        assert_eq!(status, StatusCode::OK);
        let m = &body["measures"];
        assert_eq!(m[0]["tag"], "power");
        assert_eq!(m[0]["integral_h"], 600.0);
        assert_eq!(m[0]["value_from"], 1200.0);
        assert_eq!(m[1]["tag"], "nothing");
        assert_eq!(m[1]["samples"], 0);
        assert!(m[1]["value_from"].is_null());
    }

    #[tokio::test]
    async fn an_empty_interval_or_no_tags_is_a_bad_request() {
        let dir = tempfile::tempdir().unwrap();
        let s = stato_di_prova(dir.path()).await;
        assert_eq!(ask(&s, "a", 5000, 5000).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(ask(&s, " , ", 0, 5000).await.0, StatusCode::BAD_REQUEST);
        let many = vec!["t"; MAX_MEASURE_TAGS + 1].join(",");
        assert_eq!(ask(&s, &many, 0, 5000).await.0, StatusCode::BAD_REQUEST);
    }
}

#[cfg(test)]
mod tag_renames_route {
    use super::*;

    /// `POST /api/project/tag-renames`: the entry goes into `project.yaml`
    /// with an id, and the history of the active project follows at once.
    #[tokio::test]
    async fn the_entry_is_saved_and_the_history_follows() {
        let dir = tempfile::tempdir().unwrap();
        let s = stato_di_prova(dir.path()).await;
        let pdir = dir.path().join("p");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("project.yaml"),
            "meta: { name: p, version: \"1\" }\n\
             tags:\n  - { id: b, data_type: f64, history: true }\n\
             datastores:\n  - { id: default, label: d, backend: { kind: sqlite, path: h.db } }\n",
        )
        .unwrap();
        let project = Project::load(&pdir).unwrap();
        let reg = DatastoreRegistry::from_project(&project, &pdir)
            .await
            .unwrap()
            .unwrap();
        let store = reg.primary_sqlite_store().unwrap();
        store
            .append(
                "a",
                &hmi_historian::Sample {
                    ts_ms: 1,
                    value: hmi_core::TagValue::Float(1.0),
                    quality: hmi_core::TagQuality::Good,
                },
            )
            .await;
        store.svuota().await;
        *s.registry.write().await = Some(reg);
        *s.project_dir.write().await = Some(pdir.clone());
        let user = AuthUser {
            username: "admin".into(),
            role: Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        };
        let body: TagRenameBody =
            serde_json::from_value(serde_json::json!({"from": "a", "to": "b"})).unwrap();
        let r = add_tag_rename(State(s.clone()), Extension(user.clone()), Json(body)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(r.headers().get(header::ETAG).is_some(), "the new version");
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["applied"], 1);
        let saved = Project::load(&pdir).unwrap();
        assert_eq!(saved.tag_renames.len(), 1);
        assert_eq!(saved.tag_renames[0].from, "a");
        assert_eq!(saved.tag_renames[0].to, "b");
        assert_eq!(saved.tag_renames[0].id, v["rename"]["id"]);
        assert_eq!(store.distinct_tags().await.unwrap(), ["b"]);
        // A rename to the same name is refused.
        let body: TagRenameBody =
            serde_json::from_value(serde_json::json!({"from": "b", "to": "b"})).unwrap();
        let r = add_tag_rename(State(s.clone()), Extension(user), Json(body)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }
}

#[cfg(test)]
mod password_change_on_the_viewer {
    use super::*;

    /// rc.30 (collaudo on the PLX800): a project user's session ends with the
    /// close a deploy starts with, so the deploy must stop before it; not with
    /// the development shortcut, nor without a session.
    #[tokio::test]
    async fn closing_the_project_locks_out_a_project_users_session() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, s) = build_di_prova(dir.path(), None, None).await;
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: "admin".into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Admin,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let ok = s
            .auth
            .login(&hmi_auth::Credentials {
                username: "admin".into(),
                password: "a-password-1".into(),
            })
            .await
            .unwrap();
        let mut h = axum::http::HeaderMap::new();
        h.insert(
            header::AUTHORIZATION,
            format!("Bearer {}", ok.token).parse().unwrap(),
        );
        assert!(close_locks_out(&s, &h).await);
        assert!(!close_locks_out(&s, &axum::http::HeaderMap::new()).await);
        let mut open = s.clone();
        open.senza_auth_sviluppo = true;
        assert!(!close_locks_out(&open, &h).await);
    }

    /// A tag never received is not repeated at the start of a trend window
    /// (review of the rc.30): it was drawn as a flat line at 0.
    #[tokio::test]
    async fn a_never_received_tag_is_not_anchored() {
        use axum::extract::{Path as P, Query as Q, State as St};
        let dir = tempfile::tempdir().unwrap();
        let (_, _, s) = build_di_prova(dir.path(), None, None).await;
        s.db.semina("mai".into(), hmi_core::TagValue::Float(0.0))
            .await;
        let now = hmi_core::now_ms();
        let q: HistoryQuery = serde_json::from_value(serde_json::json!({
            "from": now - 60_000, "to": now, "ancora": true }))
        .unwrap();
        let r = get_history(St(s), P("mai".into()), Q(q)).await;
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v, serde_json::json!([]), "nothing to draw");
    }

    /// rc.30 (collaudo on the PLX800, 23-11-2026): a write from the viewer's
    /// tag socket ends up in the audit log like the REST one, with the user's
    /// name and `via: ws`. Until rc.29 only the REST write wrote a row.
    #[tokio::test]
    async fn a_write_from_the_tag_socket_is_in_the_audit_log() {
        use futures_util::{SinkExt, StreamExt};
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = build_di_prova(dir.path(), None, None).await;
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: "op".into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Operator,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        // From the loopback, with the address of the connection like the
        // runtime's server: inside the panel's networks (phase L1).
        tokio::spawn(async move {
            axum::serve(
                l,
                viewer.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let login: serde_json::Value = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{port}/api/auth/login"))
            .json(&serde_json::json!({"username": "op", "password": "a-password-1"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = login["token"].as_str().unwrap().to_string();
        let (mut ws, _) = tokio_tungstenite::connect_async(format!(
            "ws://127.0.0.1:{port}/ws/tags?token={token}"
        ))
        .await
        .expect("socket");
        use tokio_tungstenite::tungstenite::Message as T;
        ws.send(T::Text(
            r#"{"type":"write","tag":"light","value":true,"req_id":"1"}"#.into(),
        ))
        .await
        .unwrap();
        // The ack comes after the audit row is asked for.
        let ack = loop {
            let m = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
                .await
                .expect("an answer within 5 s")
                .unwrap()
                .unwrap();
            let v: serde_json::Value =
                serde_json::from_str(&m.into_text().unwrap_or_default()).unwrap_or_default();
            if v["type"] == "ack" {
                break v;
            }
        };
        assert_eq!(ack["ok"], true);
        let log = dir.path().join("audit.jsonl");
        let mut row = None;
        for _ in 0..50 {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            row = text
                .lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find(|v| v["action"] == "tag.write");
            if row.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let row = row.expect("a tag.write row in the audit log");
        assert_eq!(row["actor"], "op");
        assert_eq!(row["detail"]["tag"], "light");
        assert_eq!(row["detail"]["via"], "ws");
        // T-69 on the socket (review of the rc.30): a computed tag is refused,
        // with the reason, as on the PUT.
        s.db.set_computed_tags(["calc".to_string()].into_iter().collect())
            .await;
        ws.send(T::Text(
            r#"{"type":"write","tag":"calc","value":1,"req_id":"2"}"#.into(),
        ))
        .await
        .unwrap();
        let ack = loop {
            let m = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
                .await
                .expect("an answer within 5 s")
                .unwrap()
                .unwrap();
            let v: serde_json::Value =
                serde_json::from_str(&m.into_text().unwrap_or_default()).unwrap_or_default();
            if v["type"] == "ack" && v["req_id"] == "2" {
                break v;
            }
        };
        assert_eq!(ack["ok"], false);
        assert!(
            ack["error"].as_str().unwrap().contains("calcolato"),
            "{ack}"
        );
    }

    /// D17 (18-11-2026): on the viewer port a user who must change the
    /// password reads, but writes nothing until the change or «Later».
    #[tokio::test]
    async fn the_viewer_waits_for_the_password_change_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = build_di_prova(dir.path(), None, None).await;
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: "op".into(),
                password: "old-password-1".into(),
                role: hmi_auth::Role::Operator,
                must_change_password: true,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        // From the loopback, with the address of the connection like the
        // runtime's server: inside the panel's networks (phase L1).
        tokio::spawn(async move {
            axum::serve(
                l,
                viewer.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let c = reqwest::Client::new();
        let login: serde_json::Value = c
            .post(format!("{base}/api/auth/login"))
            .json(&serde_json::json!({"username": "op", "password": "old-password-1"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = login["token"].as_str().unwrap().to_string();
        assert_eq!(login["must_change_password"], true);

        let read = c
            .get(format!("{base}/api/tags"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(read.status(), 200);
        let write = || {
            c.put(format!("{base}/api/tags/light"))
                .bearer_auth(&token)
                .json(&serde_json::json!({"value": true}))
                .send()
        };
        let refused = write().await.unwrap();
        assert_eq!(refused.status(), 403);
        assert_eq!(
            refused.json::<serde_json::Value>().await.unwrap()["error"],
            "password_change_required"
        );
        let ack = c
            .post(format!("{base}/api/alarms/a1/ack"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(ack.status(), 403);

        // «Later» lifts it for this session.
        let later = c
            .post(format!("{base}/api/auth/rimanda-cambio-password"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert!(later.status().is_success(), "{}", later.status());
        assert_ne!(write().await.unwrap().status(), 403);
    }
}

#[cfg(test)]
mod remote_access_from_outside {
    //! Phase L1 of the remote link (18-12-2026): from outside the panel's
    //! networks the viewer asks for a login, and only a user with «Remote
    //! access» gets in. The address of the connection is put by hand on the
    //! request, as `main` does on each connection.
    use super::*;

    /// An address on the Internet: never in a subnet of a test machine.
    const FUORI: &str = "198.51.100.4:40000";

    /// Serves `router` as if every connection came from `peer`.
    async fn servi_da(router: Router, peer: &str) -> String {
        let peer: std::net::SocketAddr = peer.parse().unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let app = router.layer(axum::Extension(peer));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        base
    }

    async fn utente(s: &AppState, nome: &str, remote_access: bool) {
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: nome.into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Operator,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access,
            })
            .await
            .unwrap();
    }

    /// A panel with two project users: `op` without the flag, `remoto` with it.
    async fn pannello(dir: &std::path::Path) -> (Router, Router, AppState) {
        let (viewer, admin, s) = build_di_prova(dir, None, None).await;
        s.auth
            .swap_store(dir.join("users.yaml"), Vec::new())
            .await
            .unwrap();
        utente(&s, "op", false).await;
        utente(&s, "remoto", true).await;
        (viewer, admin, s)
    }

    async fn login(c: &reqwest::Client, base: &str, nome: &str) -> reqwest::Response {
        c.post(format!("{base}/api/auth/login"))
            .json(&serde_json::json!({"username": nome, "password": "a-password-1"}))
            .send()
            .await
            .unwrap()
    }

    async fn token(c: &reqwest::Client, base: &str, nome: &str) -> String {
        let r = login(c, base, nome).await;
        assert_eq!(r.status(), 200, "login of {nome}");
        r.json::<serde_json::Value>().await.unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn from_outside_without_a_token_the_api_and_the_sockets_answer_401() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, _s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        for path in [
            "/api/tags",
            "/api/project",
            "/api/auth/whoami",
            "/ws/tags",
            "/ws/alarms",
        ] {
            let r = c.get(format!("{fuori}{path}")).send().await.unwrap();
            assert_eq!(r.status(), 401, "{path}");
        }
        // A token that is not a session is not a login either.
        let r = c
            .get(format!("{fuori}/api/tags"))
            .bearer_auth("not-a-session")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        assert_eq!(
            r.json::<serde_json::Value>().await.unwrap()["error"],
            "login_richiesto"
        );
        // The page and the login stay open: the login screen must load.
        assert_eq!(
            c.get(format!("{fuori}/health"))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(login(&c, &fuori, "remoto").await.status(), 200);
    }

    #[tokio::test]
    async fn from_outside_a_user_without_remote_access_gets_403_and_with_it_200() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, _s) = pannello(dir.path()).await;
        let dentro = servi_da(viewer.clone(), "127.0.0.1:40000").await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();

        // A token taken on the loopback and carried outside.
        let op = token(&c, &dentro, "op").await;
        let r = c
            .get(format!("{fuori}/api/tags"))
            .bearer_auth(&op)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        assert_eq!(
            r.json::<serde_json::Value>().await.unwrap()["error"],
            ACCESSO_REMOTO_NEGATO
        );
        let r = c
            .get(format!("{fuori}/ws/tags?token={op}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "the socket too");

        let remoto = token(&c, &fuori, "remoto").await;
        for path in ["/api/tags", "/api/auth/whoami"] {
            let r = c
                .get(format!("{fuori}{path}"))
                .bearer_auth(&remoto)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200, "{path}");
        }
        let me: serde_json::Value = c
            .get(format!("{fuori}/api/auth/whoami"))
            .bearer_auth(&remoto)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(me["username"], "remoto");
        assert_eq!(me["role"], "Operator");
    }

    /// The flag is read at each request: turning it off stops the next one.
    #[tokio::test]
    async fn turning_the_flag_off_stops_the_next_request_from_outside() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        let remoto = token(&c, &fuori, "remoto").await;
        let leggi = || {
            c.get(format!("{fuori}/api/tags"))
                .bearer_auth(&remoto)
                .send()
        };
        assert_eq!(leggi().await.unwrap().status(), 200);
        s.auth
            .update_user(
                "remoto",
                hmi_auth::UserPatch {
                    remote_access: Some(false),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(leggi().await.unwrap().status(), 403);
    }

    #[tokio::test]
    async fn the_login_from_outside_refuses_a_user_without_remote_access() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        let sessioni_prima = s.auth.session_count().await;
        let r = login(&c, &fuori, "op").await;
        assert_eq!(r.status(), 403);
        let corpo: serde_json::Value = r.json().await.unwrap();
        assert_eq!(corpo["error"], ACCESSO_REMOTO_NEGATO);
        assert!(corpo.get("token").is_none(), "no token goes out");
        assert_eq!(
            s.auth.session_count().await,
            sessioni_prima,
            "the session born with the login is closed"
        );
        // A wrong password says only that, as for everybody: the refusal
        // above is for who knows the password.
        let r = c
            .post(format!("{fuori}/api/auth/login"))
            .json(&serde_json::json!({"username": "op", "password": "wrong-password"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        // The user with the flag enters.
        assert_eq!(login(&c, &fuori, "remoto").await.status(), 200);
    }

    /// The Admin of the pairing enters from outside too: the maintainer's
    /// decision, written in the manual.
    #[tokio::test]
    async fn the_admin_of_the_pairing_enters_from_outside() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = pannello(dir.path()).await;
        // An Admin of the device's own store, as an old pairing left it:
        // without the flag in its file.
        s.auth_dispositivo
            .create_user(hmi_auth::CreateUser {
                username: "installatore".into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Admin,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        let t = token(&c, &fuori, "installatore").await;
        let r = c
            .get(format!("{fuori}/api/tags"))
            .bearer_auth(&t)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
    }

    /// The loopback (the kiosk, the LVGL viewer, the page of the remote
    /// screen) and the panel's own networks: anonymous Viewer as before.
    #[tokio::test]
    async fn inside_the_viewer_stays_anonymous_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, _s) = pannello(dir.path()).await;
        let mut dentro = vec!["127.0.0.1:40000".to_string(), "[::1]:40000".to_string()];
        // An address in a subnet of this machine, when it has one: a PC of
        // the plant network.
        match crate::netif::reti_per_l_accesso().first() {
            Some(n) => dentro.push(format!("{}:40000", n.addr)),
            None => eprintln!("no network on this machine: only the loopback is tried"),
        }
        let c = reqwest::Client::new();
        for peer in dentro {
            let base = servi_da(viewer.clone(), &peer).await;
            let r = c.get(format!("{base}/api/tags")).send().await.unwrap();
            assert_eq!(r.status(), 200, "{peer}");
            let me: serde_json::Value = c
                .get(format!("{base}/api/auth/whoami"))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(me["username"], "", "{peer}: anonymous");
            assert_eq!(me["role"], "Viewer", "{peer}");
            // `/api/project` is not refused for the login: without a project
            // it says so (503), as before.
            let r = c.get(format!("{base}/api/project")).send().await.unwrap();
            assert_ne!(r.status(), 401, "{peer}");
            // And the login of a user without the flag works inside.
            assert_eq!(login(&c, &base, "op").await.status(), 200, "{peer}");
        }
    }

    /// The management port follows the same rule: a token without the flag,
    /// carried outside, is refused there too.
    #[tokio::test]
    async fn the_management_port_refuses_a_token_without_the_flag_from_outside() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, admin, _s) = pannello(dir.path()).await;
        let dentro = servi_da(viewer, "127.0.0.1:40000").await;
        let fuori = servi_da(admin, FUORI).await;
        let c = reqwest::Client::new();
        let op = token(&c, &dentro, "op").await;
        let r = c
            .get(format!("{fuori}/api/auth/whoami"))
            .bearer_auth(&op)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        let r = c
            .get(format!("{fuori}/api/auth/whoami"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        let remoto = token(&c, &fuori, "remoto").await;
        let r = c
            .get(format!("{fuori}/api/auth/whoami"))
            .bearer_auth(&remoto)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
    }

    /// An answer of a live socket after a write: the ack, or the close of a
    /// socket whose access from outside ended (`None` = closed with 4403).
    async fn ack_o_chiusura<S>(ws: &mut S, id: Option<&str>) -> Option<serde_json::Value>
    where
        S: futures_util::Stream<
                Item = Result<
                    tokio_tungstenite::tungstenite::Message,
                    tokio_tungstenite::tungstenite::Error,
                >,
            > + Unpin,
    {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message as T;
        loop {
            let m = tokio::time::timeout(std::time::Duration::from_secs(8), ws.next())
                .await
                .expect("an answer within 8 s")
                .expect("the socket does not end without a close frame")
                .expect("a frame");
            match m {
                T::Close(Some(f)) => {
                    assert_eq!(u16::from(f.code), CHIUSURA_ACCESSO_DA_FUORI_FINITO);
                    assert_eq!(f.reason, ACCESSO_REMOTO_NEGATO);
                    return None;
                }
                T::Close(None) => panic!("a close without its reason"),
                T::Text(t) => {
                    let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
                    if let Some(id) = id {
                        if v["type"] == "ack" && v["req_id"] == id {
                            return Some(v);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// An open tag socket from outside: the flag is read at every write, and
    /// turning it off stops the commands at once.
    #[tokio::test]
    async fn the_tag_socket_from_outside_stops_writing_when_the_flag_goes_off() {
        use futures_util::SinkExt;
        use tokio_tungstenite::tungstenite::Message as T;
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        let remoto = token(&c, &fuori, "remoto").await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!(
            "{}/ws/tags?token={remoto}",
            fuori.replace("http://", "ws://")
        ))
        .await
        .expect("socket");
        let scrivi = |id: &str| {
            T::Text(format!(
                r#"{{"type":"write","tag":"light","value":true,"req_id":"{id}"}}"#
            ))
        };
        ws.send(scrivi("1")).await.unwrap();
        let ack = ack_o_chiusura(&mut ws, Some("1")).await.expect("open");
        assert_eq!(ack["ok"], true, "{ack}");
        s.auth
            .update_user(
                "remoto",
                hmi_auth::UserPatch {
                    remote_access: Some(false),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        // The write is refused; the guard of the socket may close it first.
        ws.send(scrivi("2")).await.unwrap();
        if let Some(ack) = ack_o_chiusura(&mut ws, Some("2")).await {
            assert_eq!(ack["ok"], false, "{ack}");
            assert!(
                ack["error"]
                    .as_str()
                    .unwrap()
                    .contains(ACCESSO_REMOTO_NEGATO),
                "{ack}"
            );
        }
    }

    /// The values stop too (review of phase L1): an open socket from outside
    /// closes with 4403 when the flag goes off or the session ends. Before,
    /// it kept sending the plant's values until the client closed it.
    #[tokio::test]
    async fn the_live_sockets_from_outside_close_when_the_access_ends() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let c = reqwest::Client::new();
        let remoto = token(&c, &fuori, "remoto").await;
        let ws_base = fuori.replace("http://", "ws://");
        let (mut tags, _) =
            tokio_tungstenite::connect_async(format!("{ws_base}/ws/tags?token={remoto}"))
                .await
                .expect("tag socket");
        let (mut allarmi, _) =
            tokio_tungstenite::connect_async(format!("{ws_base}/ws/alarms?token={remoto}"))
                .await
                .expect("alarm socket");
        // The flag goes off: both close with their reason.
        s.auth
            .update_user(
                "remoto",
                hmi_auth::UserPatch {
                    remote_access: Some(false),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert!(ack_o_chiusura(&mut tags, None).await.is_none());
        assert!(ack_o_chiusura(&mut allarmi, None).await.is_none());

        // The session that ends closes it too.
        s.auth
            .update_user(
                "remoto",
                hmi_auth::UserPatch {
                    remote_access: Some(true),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let t = token(&c, &fuori, "remoto").await;
        let (mut tags, _) =
            tokio_tungstenite::connect_async(format!("{ws_base}/ws/tags?token={t}"))
                .await
                .expect("tag socket");
        s.auth.logout(&t).await;
        assert!(ack_o_chiusura(&mut tags, None).await.is_none());
    }

    /// Inside the panel's networks the guard does nothing: an anonymous
    /// socket stays open as before.
    #[tokio::test]
    async fn inside_the_live_sockets_have_no_guard() {
        use futures_util::StreamExt;
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, _s) = pannello(dir.path()).await;
        let dentro = servi_da(viewer, "127.0.0.1:40000").await;
        let (mut tags, _) = tokio_tungstenite::connect_async(format!(
            "{}/ws/tags",
            dentro.replace("http://", "ws://")
        ))
        .await
        .expect("tag socket");
        // Two beats of the socket (2 s each) and no close.
        let fine = tokio::time::Instant::now() + std::time::Duration::from_millis(4500);
        while let Ok(Some(m)) = tokio::time::timeout_at(fine, tags.next()).await {
            assert!(!m.unwrap().is_close(), "inside, the socket stays open");
        }
    }

    /// A header written by the client does not move the request inside: the
    /// rule reads only the address of the connection.
    #[tokio::test]
    async fn x_forwarded_for_is_never_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, _s) = pannello(dir.path()).await;
        let fuori = servi_da(viewer, FUORI).await;
        let r = reqwest::Client::new()
            .get(format!("{fuori}/api/tags"))
            .header("x-forwarded-for", "127.0.0.1")
            .header("x-real-ip", "127.0.0.1")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
    }
}

#[cfg(test)]
mod remote_screen_identity_from_the_cloud {
    //! Phase L2 of the remote link (18-12-2026): the viewer believes the
    //! `x-sws-remote-*` headers only with the internal secret and from the
    //! loopback. Then the cloud user is `cloud:<name>` with the role of its
    //! company, and the remote screen counts as «from outside» for the panel
    //! users. The requests are written here as `dal_gateway` writes them.
    use super::*;
    use crate::control_panel::{
        REMOTE_ROLE_HEADER, REMOTE_SCREEN_HEADER, REMOTE_SECRET_HEADER, REMOTE_USER_HEADER,
    };

    const LOOPBACK: &str = "127.0.0.1:40000";
    const FUORI: &str = "198.51.100.4:40000";

    async fn servi_da(router: Router, peer: &str) -> String {
        let peer: std::net::SocketAddr = peer.parse().unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let app = router.layer(axum::Extension(peer));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        base
    }

    async fn utente(s: &AppState, nome: &str, remote_access: bool) {
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: nome.into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Operator,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access,
            })
            .await
            .unwrap();
    }

    /// A panel with two project users (`op` without «Remote access», `remoto`
    /// with it) and two tags: `pompa` without threshold (Operator) and
    /// `forno` for the Admin only.
    async fn pannello(dir: &std::path::Path) -> (Router, AppState) {
        let (viewer, _, s) = build_di_prova(dir, None, None).await;
        s.auth
            .swap_store(dir.join("users.yaml"), Vec::new())
            .await
            .unwrap();
        utente(&s, "op", false).await;
        utente(&s, "remoto", true).await;
        s.db.set_write_roles(std::collections::HashMap::from([(
            "forno".to_string(),
            "Admin".to_string(),
        )]))
        .await;
        (viewer, s)
    }

    /// What the remote screen's request carries: the marker, the secret (the
    /// right one or not), and the cloud user with its role.
    fn dallo_schermo(
        r: reqwest::RequestBuilder,
        segreto: &str,
        cloud: Option<(&str, &str)>,
    ) -> reqwest::RequestBuilder {
        let r = r
            .header(REMOTE_SCREEN_HEADER, "1")
            .header(REMOTE_SECRET_HEADER, segreto);
        match cloud {
            Some((u, ruolo)) => r
                .header(REMOTE_USER_HEADER, u)
                .header(REMOTE_ROLE_HEADER, ruolo),
            None => r,
        }
    }

    fn segreto() -> &'static str {
        crate::schermo::segreto_interno()
    }

    async fn whoami(r: reqwest::RequestBuilder) -> (u16, serde_json::Value) {
        let r = r.send().await.unwrap();
        let st = r.status().as_u16();
        (st, r.json().await.unwrap_or_default())
    }

    /// The audit row of `azione` on `tag`, waiting for the writer.
    async fn riga_audit(dir: &std::path::Path, azione: &str, tag: &str) -> serde_json::Value {
        let log = dir.join("audit.jsonl");
        for _ in 0..60 {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if let Some(v) = text
                .lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find(|v| v["action"] == azione && v["detail"]["tag"] == tag)
            {
                return v;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("no {azione} row for {tag} in the audit log");
    }

    #[tokio::test]
    async fn the_signed_cloud_user_writes_with_the_role_of_its_company() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _s) = pannello(dir.path()).await;
        let base = servi_da(viewer, LOOPBACK).await;
        let c = reqwest::Client::new();
        let operatore = Some(("mauro@example.com", "Operator"));

        let (st, me) = whoami(dallo_schermo(
            c.get(format!("{base}/api/auth/whoami")),
            segreto(),
            operatore,
        ))
        .await;
        assert_eq!(st, 200);
        assert_eq!(me["username"], "cloud:mauro@example.com");
        assert_eq!(me["role"], "Operator");
        assert_eq!(me["dal_cloud"], true);

        // A tag without threshold: the Operator writes, and the audit says
        // who, with the reason of the confirmation.
        let r = dallo_schermo(
            c.put(format!("{base}/api/tags/pompa")),
            segreto(),
            operatore,
        )
        .json(&serde_json::json!({"value": true, "reason": "prova da remoto"}))
        .send()
        .await
        .unwrap();
        assert_ne!(
            r.status(),
            403,
            "the Operator writes a tag without threshold"
        );
        let riga = riga_audit(dir.path(), "tag.write", "pompa").await;
        assert_eq!(riga["actor"], "cloud:mauro@example.com");
        assert_eq!(riga["detail"]["reason"], "prova da remoto");

        // A tag for the Admin only: the Developer of the company does not
        // write it, the Administrator does.
        let r = dallo_schermo(
            c.put(format!("{base}/api/tags/forno")),
            segreto(),
            operatore,
        )
        .json(&serde_json::json!({"value": true}))
        .send()
        .await
        .unwrap();
        assert_eq!(r.status(), 403);
        let riga = riga_audit(dir.path(), "tag.write_denied", "forno").await;
        assert_eq!(riga["actor"], "cloud:mauro@example.com");
        let r = dallo_schermo(
            c.put(format!("{base}/api/tags/forno")),
            segreto(),
            Some(("mauro@example.com", "Admin")),
        )
        .json(&serde_json::json!({"value": true}))
        .send()
        .await
        .unwrap();
        assert_ne!(r.status(), 403, "the company's Administrator is Admin");
    }

    /// Decision 17 of 18-12-2026, phase D10: from the remote screen the
    /// Developer of the company (Operator) does not shelve an alarm; the
    /// Administrator of the company (Admin) does.
    #[tokio::test]
    async fn from_the_remote_screen_only_the_company_admin_shelves() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, s) = pannello(dir.path()).await;
        let def: hmi_core::AlarmDef = serde_yaml::from_str(
            "id: a1\ntag: t\nlevels:\n- condition: {kind: above, threshold: 1.0}\n  severity: Warning\n  message: high\n",
        )
        .unwrap();
        s.alarms.load(vec![def]).await;
        let base = servi_da(viewer, LOOPBACK).await;
        let c = reqwest::Client::new();
        let shelve = |ruolo: &'static str| {
            dallo_schermo(
                c.post(format!("{base}/api/alarms/a1/shelve")),
                segreto(),
                Some(("mauro@example.com", ruolo)),
            )
            .json(&serde_json::json!({"reason": "maintenance", "duration_ms": 60_000}))
        };
        let r = shelve("Operator").send().await.unwrap();
        assert_eq!(r.status(), 403, "the Developer of the company");
        assert!(!s.alarms.snapshot().await[0].shelved);
        let r = shelve("Admin").send().await.unwrap();
        assert_eq!(r.status(), 204, "the Administrator of the company");
        assert!(s.alarms.snapshot().await[0].shelved);
    }

    /// The test the plan asks for: the viewer port is open on the LAN, and
    /// the headers sent from there, or from outside, or from the loopback
    /// without the secret, count for nothing.
    #[tokio::test]
    async fn the_headers_without_the_secret_or_from_the_lan_count_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _s) = pannello(dir.path()).await;
        let c = reqwest::Client::new();
        let admin = Some(("mauro@example.com", "Admin"));

        // From a PC of the plant network, even with the right secret: the
        // anonymous Viewer of the LAN, as before.
        match crate::netif::reti_per_l_accesso().first() {
            Some(n) => {
                let lan = servi_da(viewer.clone(), &format!("{}:40000", n.addr)).await;
                let (st, me) = whoami(dallo_schermo(
                    c.get(format!("{lan}/api/auth/whoami")),
                    segreto(),
                    admin,
                ))
                .await;
                assert_eq!(st, 200);
                assert_eq!(me["username"], "", "LAN: anonymous");
                assert_eq!(me["role"], "Viewer");
                let r = dallo_schermo(c.put(format!("{lan}/api/tags/pompa")), segreto(), admin)
                    .json(&serde_json::json!({"value": true}))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(r.status(), 403, "LAN: no command");
            }
            None => eprintln!("no network on this machine: the LAN case is not tried"),
        }

        // From outside, even with the right secret: the login of L1.
        let fuori = servi_da(viewer.clone(), FUORI).await;
        let (st, me) = whoami(dallo_schermo(
            c.get(format!("{fuori}/api/auth/whoami")),
            segreto(),
            admin,
        ))
        .await;
        assert_eq!(st, 401);
        assert_eq!(me["error"], "login_richiesto");

        // From the loopback with a wrong secret, or none: nobody from the
        // cloud.
        let dentro = servi_da(viewer, LOOPBACK).await;
        for sbagliato in ["", "0000", "not-the-secret"] {
            let (st, me) = whoami(dallo_schermo(
                c.get(format!("{dentro}/api/auth/whoami")),
                sbagliato,
                admin,
            ))
            .await;
            assert_eq!(st, 200, "{sbagliato:?}");
            assert_eq!(me["username"], "", "{sbagliato:?}: anonymous");
            assert_eq!(me["role"], "Viewer", "{sbagliato:?}");
        }
        let r = c
            .put(format!("{dentro}/api/tags/pompa"))
            .header(REMOTE_USER_HEADER, "mauro@example.com")
            .header(REMOTE_ROLE_HEADER, "Admin")
            .json(&serde_json::json!({"value": true}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "without the secret no command");
    }

    /// The remote screen is always «from outside» for the panel: without the
    /// cloud user the login is needed, and a panel user needs «Remote
    /// access», in the login and with a token taken elsewhere.
    #[tokio::test]
    async fn the_remote_screen_counts_as_outside_for_the_panel_users() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _s) = pannello(dir.path()).await;
        let base = servi_da(viewer, LOOPBACK).await;
        let c = reqwest::Client::new();

        // No cloud user (a gateway of an older version): the login.
        for path in ["/api/tags", "/api/project", "/api/auth/whoami"] {
            let r = dallo_schermo(c.get(format!("{base}{path}")), segreto(), None)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 401, "{path}");
        }

        let accedi = |nome: &str| {
            dallo_schermo(c.post(format!("{base}/api/auth/login")), segreto(), None)
                .json(&serde_json::json!({"username": nome, "password": "a-password-1"}))
                .send()
        };
        let r = accedi("op").await.unwrap();
        assert_eq!(r.status(), 403);
        assert_eq!(
            r.json::<serde_json::Value>().await.unwrap()["error"],
            ACCESSO_REMOTO_NEGATO
        );
        let r = accedi("remoto").await.unwrap();
        assert_eq!(r.status(), 200);
        // Phase L3: the answer says the rule «from outside» counted, so the
        // gateway may open the screen of the link.
        assert_eq!(
            r.headers()
                .get(crate::schermo::INTESTAZIONE_ACCESSO_REMOTO)
                .map(|v| v.to_str().unwrap()),
            Some("1")
        );
        let remoto = r.json::<serde_json::Value>().await.unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

        // The token of `op`, taken in front of the panel (or kept by the
        // browser of the remote screen from before L2): in the remote screen
        // it is not `op`. Without the cloud user 403; with it, the cloud user
        // and nothing of `op`, on the REST routes and on the tag socket.
        let r = c
            .post(format!("{base}/api/auth/login"))
            .json(&serde_json::json!({"username": "op", "password": "a-password-1"}))
            .send()
            .await
            .unwrap();
        assert!(
            !r.headers()
                .contains_key(crate::schermo::INTESTAZIONE_ACCESSO_REMOTO),
            "inside the panel's network the login is not «from outside»"
        );
        let op: serde_json::Value = r.json().await.unwrap();
        let op = op["token"].as_str().unwrap();
        let (st, me) = whoami(
            dallo_schermo(c.get(format!("{base}/api/auth/whoami")), segreto(), None)
                .bearer_auth(op),
        )
        .await;
        assert_eq!(st, 403);
        assert_eq!(me["error"], ACCESSO_REMOTO_NEGATO);
        let cloud = Some(("mauro@example.com", "Operator"));
        let (st, me) = whoami(
            dallo_schermo(c.get(format!("{base}/api/auth/whoami")), segreto(), cloud)
                .bearer_auth(op),
        )
        .await;
        assert_eq!(st, 200, "{me}");
        assert_eq!(me["username"], "cloud:mauro@example.com");
        assert_eq!(me["dal_cloud"], true);
        let r = dallo_schermo(c.put(format!("{base}/api/tags/forno")), segreto(), cloud)
            .bearer_auth(op)
            .json(&serde_json::json!({"value": true}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            r.status(),
            403,
            "Admin threshold, the cloud user's Operator"
        );
        let riga = riga_audit(dir.path(), "tag.write_denied", "forno").await;
        assert_eq!(riga["actor"], "cloud:mauro@example.com", "not `op`");

        // A panel user with the flag wins over the cloud user.
        let (st, me) = whoami(
            dallo_schermo(c.get(format!("{base}/api/auth/whoami")), segreto(), cloud)
                .bearer_auth(&remoto),
        )
        .await;
        assert_eq!(st, 200);
        assert_eq!(me["username"], "remoto");
        assert!(me.get("dal_cloud").is_none(), "{me}");

        // A token that is no session (a panel login kept and expired): the
        // cloud user still counts.
        let (st, me) = whoami(
            dallo_schermo(c.get(format!("{base}/api/auth/whoami")), segreto(), cloud)
                .bearer_auth("not-a-session"),
        )
        .await;
        assert_eq!(st, 200);
        assert_eq!(me["username"], "cloud:mauro@example.com");
        assert_eq!(me["dal_cloud"], true);
    }

    /// The ack of the write `id` on a tag socket that must stay open.
    async fn ack_di<S>(ws: &mut S, id: &str) -> serde_json::Value
    where
        S: futures_util::Stream<
                Item = Result<
                    tokio_tungstenite::tungstenite::Message,
                    tokio_tungstenite::tungstenite::Error,
                >,
            > + Unpin,
    {
        use futures_util::StreamExt;
        loop {
            let m = tokio::time::timeout(std::time::Duration::from_secs(8), ws.next())
                .await
                .expect("an answer within 8 s")
                .expect("open")
                .expect("a frame");
            assert!(!m.is_close(), "the cloud user's socket stays open");
            let v: serde_json::Value =
                serde_json::from_str(&m.into_text().unwrap_or_default()).unwrap_or_default();
            if v["type"] == "ack" && v["req_id"] == id {
                return v;
            }
        }
    }

    /// The tag socket of the remote screen: the cloud user writes as
    /// `cloud:<name>`, the audit says so, and a token the browser kept does
    /// not make it anonymous.
    #[tokio::test]
    async fn the_tag_socket_writes_as_the_cloud_user() {
        use futures_util::SinkExt;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::Message as T;
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _s) = pannello(dir.path()).await;
        let base = servi_da(viewer, LOOPBACK).await;
        let mut req = format!(
            "{}/ws/tags?token=not-a-session",
            base.replace("http://", "ws://")
        )
        .into_client_request()
        .unwrap();
        for (k, v) in [
            (REMOTE_SCREEN_HEADER, "1"),
            (REMOTE_SECRET_HEADER, segreto()),
            (REMOTE_USER_HEADER, "mauro@example.com"),
            (REMOTE_ROLE_HEADER, "Operator"),
        ] {
            req.headers_mut().insert(k, v.parse().unwrap());
        }
        let (mut ws, _) = tokio_tungstenite::connect_async(req).await.expect("socket");
        let scrivi = |tag: &str, id: &str| {
            T::Text(format!(
                r#"{{"type":"write","tag":"{tag}","value":true,"req_id":"{id}"}}"#
            ))
        };
        ws.send(scrivi("pompa", "1")).await.unwrap();
        let a = ack_di(&mut ws, "1").await;
        assert_eq!(a["ok"], true, "{a}");
        let riga = riga_audit(dir.path(), "tag.write", "pompa").await;
        assert_eq!(riga["actor"], "cloud:mauro@example.com");
        assert_eq!(riga["detail"]["via"], "ws");
        ws.send(scrivi("forno", "2")).await.unwrap();
        let a = ack_di(&mut ws, "2").await;
        assert_eq!(a["ok"], false, "Admin threshold, Operator role: {a}");
    }

    /// Phase L3: the screen of a panel user who entered from the link. The
    /// viewer has no session of its own and opens the socket with the
    /// sentinel `?token=no-auth`; the gateway puts the panel session in
    /// `Authorization`. The socket must use that session: it stays open
    /// and the user writes with its own name.
    #[tokio::test]
    async fn the_tag_socket_of_the_link_uses_the_panel_session_of_the_gateway() {
        use futures_util::SinkExt;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::Message as T;
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _s) = pannello(dir.path()).await;
        let base = servi_da(viewer, LOOPBACK).await;
        let c = reqwest::Client::new();
        let r = dallo_schermo(c.post(format!("{base}/api/auth/login")), segreto(), None)
            .json(&serde_json::json!({"username": "remoto", "password": "a-password-1"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let remoto = r.json::<serde_json::Value>().await.unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

        let mut req = format!("{}/ws/tags?token=no-auth", base.replace("http://", "ws://"))
            .into_client_request()
            .unwrap();
        for (k, v) in [
            (REMOTE_SCREEN_HEADER, "1".to_string()),
            (REMOTE_SECRET_HEADER, segreto().to_string()),
            ("authorization", format!("Bearer {remoto}")),
        ] {
            req.headers_mut().insert(k, v.parse().unwrap());
        }
        let (mut ws, _) = tokio_tungstenite::connect_async(req).await.expect("socket");
        ws.send(T::Text(
            r#"{"type":"write","tag":"pompa","value":true,"req_id":"1"}"#.into(),
        ))
        .await
        .unwrap();
        let a = ack_di(&mut ws, "1").await;
        assert_eq!(a["ok"], true, "{a}");
        let riga = riga_audit(dir.path(), "tag.write", "pompa").await;
        assert_eq!(riga["actor"], "remoto");
    }

    /// The control panel still sees the remote screen as the cloud: the full
    /// reset stays refused (`from_the_cloud`), and the device's PIN does not
    /// count there.
    #[tokio::test]
    async fn the_control_panel_still_sees_the_cloud() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, s) = pannello(dir.path()).await;
        assert!(s.is_device(), "the control panel exists only on a device");
        let base = servi_da(viewer, LOOPBACK).await;
        let c = reqwest::Client::new();
        let origine = |segreto: &'static str| {
            dallo_schermo(
                c.get(format!("{base}/api/control-panel")),
                segreto,
                Some(("mauro@example.com", "Admin")),
            )
            .send()
        };
        for segreto in [segreto(), "wrong"] {
            let v: serde_json::Value = origine(segreto).await.unwrap().json().await.unwrap();
            assert_eq!(v["origin"], "remote_screen", "secret {segreto:?}");
        }
    }
}

#[cfg(test)]
mod factory_password_not_postponed {
    use super::*;

    /// D18: admin/admin cannot use «Later»: whoever tries it would be Admin
    /// until the next restart.
    #[tokio::test]
    async fn the_factory_password_cannot_be_postponed() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, _, s) = build_di_prova(dir.path(), None, None).await;
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        for (name, password) in [("admin", "admin"), ("op", "old-password-1")] {
            s.auth
                .create_user(hmi_auth::CreateUser {
                    username: name.into(),
                    password: password.into(),
                    role: hmi_auth::Role::Admin,
                    must_change_password: true,
                    allowed_zones: vec![],
                    display_name: None,
                    remote_access: false,
                })
                .await
                .unwrap();
        }
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        // From the loopback, with the address of the connection like the
        // runtime's server: inside the panel's networks (phase L1).
        tokio::spawn(async move {
            axum::serve(
                l,
                viewer.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let c = reqwest::Client::new();
        for (name, password, expected) in
            [("admin", "admin", 403u16), ("op", "old-password-1", 204)]
        {
            let login: serde_json::Value = c
                .post(format!("{base}/api/auth/login"))
                .json(&serde_json::json!({"username": name, "password": password}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let later = c
                .post(format!("{base}/api/auth/rimanda-cambio-password"))
                .bearer_auth(login["token"].as_str().unwrap())
                .send()
                .await
                .unwrap();
            assert_eq!(later.status().as_u16(), expected, "{name}");
            if expected == 403 {
                assert_eq!(
                    later.json::<serde_json::Value>().await.unwrap()["error"],
                    "factory_password"
                );
            }
        }
    }
}

#[cfg(test)]
mod control_panel_only_on_a_device {
    use super::*;
    use crate::gateway::podman::Podman;
    use crate::gateway::progetti::{ComeRaggiungere, Regia};

    async fn status_of(admin: Router, path: &'static str) -> u16 {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, admin).await.unwrap() });
        reqwest::get(format!("http://127.0.0.1:{porta}{path}"))
            .await
            .unwrap()
            .status()
            .as_u16()
    }

    /// On a device the control panel answers; on the cloud gateway it does not
    /// exist (D9, 18-11-2026): there it faced the Internet.
    #[tokio::test]
    async fn the_gateway_has_no_control_panel_and_a_device_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let (_, device, s) = build_di_prova(dir.path(), None, None).await;
        assert!(s.is_device());
        assert_eq!(status_of(device, "/api/control-panel").await, 200);

        let dir = tempfile::tempdir().unwrap();
        let regia = Regia::nuova(
            Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        let (_, gateway, s) = build_di_prova(dir.path(), None, Some(Arc::new(regia))).await;
        assert!(!s.is_device());
        assert_eq!(status_of(gateway.clone(), "/api/control-panel").await, 404);
        assert_eq!(status_of(gateway, "/api/control-panel/session").await, 404);
    }

    /// An IDE instance and a project container are not devices either.
    #[tokio::test]
    async fn an_ide_and_a_project_container_are_not_devices() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = stato_di_prova(dir.path()).await;
        assert!(s.is_device());
        s.ide_only = true;
        assert!(!s.is_device());
        s.ide_only = false;
        s.segreto_gateway = Some(Arc::new("x".repeat(32)));
        assert!(!s.is_device());
    }
}

#[cfg(test)]
mod legal_links_in_the_login_state {
    use super::*;
    use crate::gateway::podman::Podman;
    use crate::gateway::progetti::{ComeRaggiungere, Regia};

    async fn testi_legali(s: &AppState) -> serde_json::Value {
        let r = identita_stato(State(s.clone())).await;
        let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&corpo).unwrap()["testi_legali"].clone()
    }

    /// The login screen links `/privacy` and `/condizioni` only where the
    /// gateway serves them (17-12-2026).
    #[tokio::test]
    async fn the_state_says_where_the_legal_texts_exist() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = stato_di_prova(dir.path()).await;
        assert_eq!(testi_legali(&s).await, serde_json::json!(false));
        let regia = || {
            Regia::nuova(
                Podman::nuovo(dir.path().join("podman.sock")),
                "immagine-di-prova",
                dir.path(),
                ComeRaggiungere::PortaPubblicata,
                "segretolungoabbastanza0123",
                "test-container-key",
            )
        };
        s.regia = Some(Arc::new(regia()));
        assert_eq!(testi_legali(&s).await, serde_json::json!(false));
        s.regia = Some(Arc::new(regia().con_testi_legali(true)));
        assert_eq!(testi_legali(&s).await, serde_json::json!(true));
        s.identita = Some(
            hmi_identita::Identita::apri(dir.path().join("identita.db"))
                .await
                .unwrap(),
        );
        assert_eq!(testi_legali(&s).await, serde_json::json!(true));
    }

    /// The home page (`presentazione.js`) reads the same state, pre-auth, from
    /// the root of the gateway, and hides its Privacy and Condizioni links on
    /// `false` (decision of the maintainer, 18-12-2026). Open registration
    /// alone turns the texts on (decision 2 of the same day).
    #[tokio::test]
    async fn the_home_page_reads_the_state_from_the_gateway_without_a_token() {
        let fuori: std::net::SocketAddr = "198.51.100.4:40000".parse().unwrap();
        for (testi, registrazione, atteso) in [
            (false, false, false),
            (true, false, true),
            (false, true, true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let www = dir.path().join("www");
            std::fs::create_dir_all(&www).unwrap();
            std::fs::write(
                www.join(crate::gateway::rotte::PRESENTAZIONE),
                "<html>home</html>",
            )
            .unwrap();
            let regia = Regia::nuova(
                Podman::nuovo(dir.path().join("podman.sock")),
                "immagine-di-prova",
                dir.path(),
                ComeRaggiungere::PortaPubblicata,
                "segretolungoabbastanza0123",
                "test-container-key",
            )
            .con_testi_legali(testi)
            .con_registrazione(registrazione);
            let (_, admin, _s) = build_di_prova(dir.path(), Some(www), Some(Arc::new(regia))).await;
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
            let app = admin.layer(axum::Extension(fuori));
            tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
            let c = reqwest::Client::new();

            let home = c.get(format!("{base}/")).send().await.unwrap();
            assert_eq!(home.status(), 200);
            assert_eq!(home.text().await.unwrap(), "<html>home</html>");

            let r = c
                .get(format!("{base}/api/identita/stato"))
                .send()
                .await
                .unwrap();
            assert_eq!(
                r.status(),
                200,
                "testi={testi} registrazione={registrazione}"
            );
            let v: serde_json::Value = r.json().await.unwrap();
            assert_eq!(
                v["testi_legali"],
                serde_json::json!(atteso),
                "testi={testi} registrazione={registrazione}"
            );

            // The value the home page reads says the truth about the links:
            // `/privacy` and `/condizioni` open exactly when it is `true`.
            for testo in ["/privacy", "/condizioni"] {
                let r = c.get(format!("{base}{testo}")).send().await.unwrap();
                let previsto = if atteso { 200 } else { 404 };
                assert_eq!(
                    r.status(),
                    previsto,
                    "{testo} testi={testi} registrazione={registrazione}"
                );
            }
        }
    }
}

#[cfg(test)]
mod login_page_of_the_cloud {
    use super::*;
    use crate::gateway::podman::Podman;
    use crate::gateway::progetti::{ComeRaggiungere, Regia};

    /// Phase D9 (decision 16 of 18-12-2026): `/login` serves the IDE
    /// document, pre-auth; the old `/accedi` answers with a 308 to `/login`
    /// with the query, on this host, and serves nothing itself.
    #[tokio::test]
    async fn login_serves_the_ide_and_the_old_path_redirects_with_the_query() {
        let dir = tempfile::tempdir().unwrap();
        let www = dir.path().join("www");
        std::fs::create_dir_all(&www).unwrap();
        std::fs::write(www.join(crate::gateway::rotte::IDE), "<html>ide</html>").unwrap();
        std::fs::write(
            www.join(crate::gateway::rotte::PRESENTAZIONE),
            "<html>home</html>",
        )
        .unwrap();
        let regia = Regia::nuova(
            Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        let (_, admin, _s) = build_di_prova(dir.path(), Some(www), Some(Arc::new(regia))).await;
        let fuori: std::net::SocketAddr = "198.51.100.4:40000".parse().unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let app = admin.layer(axum::Extension(fuori));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let c = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();

        // The new page: the IDE document, with no token.
        for percorso in ["/login", "/login/", "/login?registrati"] {
            let r = c.get(format!("{base}{percorso}")).send().await.unwrap();
            assert_eq!(r.status(), 200, "{percorso}");
            assert_eq!(r.text().await.unwrap(), "<html>ide</html>", "{percorso}");
        }
        // The root stays the presentation page.
        let r = c.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(r.text().await.unwrap(), "<html>home</html>");

        // The old page: a permanent redirect, the query kept, a fixed path.
        for (vecchio, nuovo) in [
            ("/accedi", "/login"),
            ("/accedi/", "/login/"),
            ("/accedi?registrati", "/login?registrati"),
            (
                "/accedi?x=1&y=%2F%2Fevil.example",
                "/login?x=1&y=%2F%2Fevil.example",
            ),
        ] {
            for metodo in [reqwest::Method::GET, reqwest::Method::HEAD] {
                let r = c
                    .request(metodo.clone(), format!("{base}{vecchio}"))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(r.status(), 308, "{metodo} {vecchio}");
                assert_eq!(
                    r.headers().get("location").unwrap(),
                    nuovo,
                    "{metodo} {vecchio}"
                );
                assert_eq!(r.headers().get("cache-control").unwrap(), "no-store");
                if metodo == reqwest::Method::GET {
                    assert_eq!(r.text().await.unwrap(), "", "{vecchio}");
                }
            }
        }
        // Only the page moved: a write to the old path is not redirected.
        let r = c.post(format!("{base}/accedi")).send().await.unwrap();
        assert_eq!(r.status(), 405);
    }
}

#[cfg(test)]
mod prove_socket_riconvalida {
    use super::*;

    /// Il socket dei tag rilegge il ruolo **a ogni scrittura** (22-10-2026):
    /// un token invalidato dopo l'apertura del socket non deve più scrivere
    /// con i privilegi dell'handshake.
    #[tokio::test]
    async fn un_token_invalidato_non_scrive_piu_coi_privilegi_di_prima() {
        let dir = std::env::temp_dir().join(format!("sws-prova-socket-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = stato_di_prova(&dir).await;
        s.auth
            .swap_store(
                dir.join("users.yaml"),
                vec![(
                    "operatore".into(),
                    Role::Operator,
                    "segreto-di-prova".into(),
                )],
            )
            .await
            .unwrap();
        let ok = s
            .auth
            .login(&hmi_auth::Credentials {
                username: "operatore".into(),
                password: "segreto-di-prova".into(),
            })
            .await
            .unwrap_or_else(|_| panic!("login di prova fallito"));
        let token = ok.token.clone();

        // Con la sessione viva vale il ruolo vero, qualunque fosse all'handshake.
        assert_eq!(
            ruolo_adesso(&s, Some(&token), Role::Viewer).await,
            Role::Operator
        );

        // La sessione finisce (logout, o un deploy che cambia gli utenti): il
        // socket è ancora aperto, ma da qui il ruolo è quello di un anonimo.
        assert!(s.auth.logout(&token).await);
        assert_eq!(
            ruolo_adesso(&s, Some(&token), Role::Operator).await,
            Role::Viewer,
            "il ruolo dell'handshake non deve sopravvivere al token"
        );

        // Chi deve cambiare la password è Viewer finché non la cambia (03-11-2026).
        let ok = s
            .auth
            .login(&hmi_auth::Credentials {
                username: "operatore".into(),
                password: "segreto-di-prova".into(),
            })
            .await
            .unwrap_or_else(|_| panic!("login di prova fallito"));
        s.auth
            .update_user(
                "operatore",
                hmi_auth::UserPatch {
                    must_change_password: Some(true),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(
            ruolo_adesso(&s, Some(&ok.token), Role::Operator).await,
            Role::Viewer,
            "prima il cambio password"
        );

        // Senza token (runtime senza utenti) resta quello dell'handshake.
        assert_eq!(ruolo_adesso(&s, None, Role::Admin).await, Role::Admin);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Il rinnovo della sessione e il rientro dal modale «Sessione scaduta»
/// (30-10-2026): il rinnovo cercava il token solo fra gli utenti del progetto,
/// e un token dell'IDE prendeva 401 — subito, con «ricordami».
#[cfg(test)]
mod prove_sessione_ide {
    use super::*;
    use axum::body::to_bytes;

    async fn stato(nome: &str) -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sws-prova-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = stato_di_prova(&dir).await;
        let id = hmi_identita::Identita::apri(dir.join("identita.db"))
            .await
            .unwrap();
        for email in ["anna@sws.it", "bruno@sws.it"] {
            id.crea_utente(
                email,
                email,
                "password-lunga",
                hmi_identita::Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        }
        s.identita = Some(id);
        (s, dir)
    }

    async fn rinnova(s: &AppState, token: &str) -> (StatusCode, Option<u64>) {
        let req = Request::builder()
            .method("POST")
            .uri("/api/auth/refresh")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .unwrap();
        let r = refresh_session(State(s.clone()), req).await;
        let codice = r.status();
        let corpo = to_bytes(r.into_body(), 1 << 16).await.unwrap();
        let ms = serde_json::from_slice::<serde_json::Value>(&corpo)
            .ok()
            .and_then(|v| v["expires_at_ms"].as_u64());
        (codice, ms)
    }

    fn ora() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    #[tokio::test]
    async fn un_token_dell_ide_si_rinnova() {
        let (s, dir) = stato("rinnovo-ide").await;
        let id = s.identita.clone().unwrap();
        let normale = id.accedi("anna@sws.it", "password-lunga").await.unwrap();
        let (codice, ms) = rinnova(&s, &normale.token).await;
        assert_eq!(codice, StatusCode::OK);
        let ms = ms.expect("la scadenza nuova");
        assert!(
            ms > ora() + 7 * 3600 * 1000 && ms <= ora() + 8 * 3600 * 1000 + 1000,
            "8 ore: {ms}"
        );

        let lunga = id
            .accedi_per(
                "anna@sws.it",
                "password-lunga",
                Some(hmi_identita::DURATA_RICORDAMI),
            )
            .await
            .unwrap();
        let (codice, ms) = rinnova(&s, &lunga.token).await;
        assert_eq!(codice, StatusCode::OK);
        assert!(
            ms.unwrap() > ora() + 29 * 24 * 3600 * 1000,
            "«ricordami» resta di 30 giorni"
        );

        let (codice, _) = rinnova(&s, "inventato").await;
        assert_eq!(codice, StatusCode::UNAUTHORIZED);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Simula un progetto aperto da `chi`, senza passare da un progetto vero:
    /// a `entra` interessano solo i due campi.
    async fn apri_come(s: &AppState, dir: &std::path::Path, chi: &str) {
        *s.project_dir.write().await = Some(dir.to_path_buf());
        *s.aperto_da.lock().unwrap() = Some(chi.to_string());
    }

    #[tokio::test]
    async fn rientra_nel_suo_progetto_solo_chi_l_ha_aperto() {
        let (s, dir) = stato("rientro").await;
        let id = s.identita.clone().unwrap();

        // Dal modale, la stessa persona: il progetto resta aperto.
        apri_come(&s, &dir, "anna@sws.it").await;
        let a = id.accedi("anna@sws.it", "password-lunga").await.unwrap();
        let _ = entra(&s, a, "password", true).await;
        assert!(
            s.project_dir.read().await.is_some(),
            "chi l'ha aperto lo ritrova"
        );

        // Dal modale, un'altra persona: si chiude, come sempre.
        let b = id.accedi("bruno@sws.it", "password-lunga").await.unwrap();
        let _ = entra(&s, b, "password", true).await;
        assert!(
            s.project_dir.read().await.is_none(),
            "un altro non eredita il progetto"
        );
        assert!(s.aperto_da.lock().unwrap().is_none());

        // Dalla schermata d'accesso, anche la stessa persona: si chiude.
        apri_come(&s, &dir, "anna@sws.it").await;
        let a = id.accedi("anna@sws.it", "password-lunga").await.unwrap();
        let _ = entra(&s, a, "password", false).await;
        assert!(
            s.project_dir.read().await.is_none(),
            "il login normale chiude, come dal 07-10"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Le due finestre staccate di un progetto nel cloud — la chat e il registro —
/// si aprono con una navigazione sotto `/p/<azienda>/<progetto>/`, che non
/// porta il token: il gateway le serve da sé, come il guscio dell'IDE. Dietro
/// `require_auth` rispondevano 401 (collaudo della 2.25.1, 05-11-2026).
#[cfg(test)]
mod prove_finestre_staccate {
    use super::*;
    use crate::gateway::{
        podman::Podman,
        progetti::{ComeRaggiungere, Regia},
    };

    #[tokio::test]
    async fn la_chat_e_il_registro_si_aprono_senza_token() {
        let dir = std::env::temp_dir().join(format!("sws-finestre-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let www = dir.join("www");
        std::fs::create_dir_all(&www).unwrap();
        for f in [
            "index-admin.html",
            "index-chat.html",
            "index-log.html",
            "index-symbols.html",
        ] {
            std::fs::write(www.join(f), f).unwrap();
        }
        // La regia non tocca podman finché nessuno apre un progetto.
        let regia = Regia::nuova(
            Podman::nuovo(dir.join("podman.sock")),
            "immagine-di-prova",
            &dir,
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        let (_, admin, _) = build_di_prova(&dir, Some(www), Some(Arc::new(regia))).await;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, admin).await.unwrap() });

        let chiedi = |percorso: &'static str| async move {
            let r = reqwest::get(format!("http://127.0.0.1:{porta}{percorso}"))
                .await
                .unwrap();
            (r.status().as_u16(), r.text().await.unwrap())
        };
        assert_eq!(
            chiedi("/p/-/Prova/index-chat.html").await,
            (200, "index-chat.html".into())
        );
        assert_eq!(
            chiedi("/p/-/Prova/index-log.html").await,
            (200, "index-log.html".into())
        );
        assert_eq!(
            chiedi("/p/-/Prova/index-symbols.html").await,
            (200, "index-symbols.html".into())
        );
        assert_eq!(
            chiedi("/p/-/Prova/").await,
            (200, "index-admin.html".into())
        );
        // Il resto sotto il prefisso è del progetto, e senza token resta chiuso.
        assert_eq!(chiedi("/p/-/Prova/api/project").await.0, 401);
        assert_eq!(chiedi("/p/-/Prova/index-admin.html").await.0, 401);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Phase L3 of the remote link: the link `/open/<panel>` (decision 15, phase
/// D8; `/apri/<panel>` before, now a 308) is the IDE document
/// with no session and nothing else; the panel login of the link is reachable
/// without a token; a saved address of the screen with no session goes to the
/// link.
#[cfg(test)]
mod prove_link_dello_schermo {
    use super::*;
    use crate::gateway::{
        podman::Podman,
        progetti::{ComeRaggiungere, Regia},
    };

    #[tokio::test]
    async fn il_link_e_pubblico_e_senza_segreti() {
        let dir = tempfile::tempdir().unwrap();
        let www = dir.path().join("www");
        std::fs::create_dir_all(&www).unwrap();
        std::fs::write(www.join("index-admin.html"), "index-admin.html").unwrap();
        let regia = Regia::nuova(
            Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        let (_, admin, _) = build_di_prova(dir.path(), Some(www), Some(Arc::new(regia))).await;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(
                l,
                admin.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let c = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let base = format!("http://127.0.0.1:{porta}");

        for percorso in ["/open/tc620", "/open/tc620/"] {
            let r = c.get(format!("{base}{percorso}")).send().await.unwrap();
            assert_eq!(r.status(), 200, "{percorso}");
            assert!(
                r.headers().get(header::SET_COOKIE).is_none(),
                "{percorso}: no cookie, no session"
            );
            assert_eq!(r.text().await.unwrap(), "index-admin.html", "{percorso}");
        }

        // The old link (decision 15, phase D8): a 308 to the new one, with
        // the query; nothing else.
        for (vecchio, nuovo) in [
            ("/apri/tc620", "/open/tc620"),
            ("/apri/tc620/?x=1", "/open/tc620/?x=1"),
        ] {
            let r = c.get(format!("{base}{vecchio}")).send().await.unwrap();
            assert_eq!(r.status(), 308, "{vecchio}");
            assert_eq!(r.headers().get(header::LOCATION).unwrap(), nuovo);
            assert!(r.headers().get(header::SET_COOKIE).is_none(), "{vecchio}");
        }

        // The panel login of the link: no token needed (the answer is the
        // handler's: no panel paired with that name), and a JSON code. With
        // no cloud session it is the one answer of decision 13 (phase D7).
        let r = c
            .post(format!("{base}/api/pannelli/tc620/schermo/accesso"))
            .json(&serde_json::json!({"username": "op", "password": "x"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        assert_eq!(
            r.json::<serde_json::Value>().await.unwrap()["error"],
            crate::schermo::NON_RAGGIUNGIBILE_O_CREDENZIALI
        );
        // The ticket of a cloud user stays behind the login.
        let r = c
            .post(format!("{base}/api/pannelli/tc620/schermo"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);

        // A saved address of the screen, with no session: the page goes to
        // the link; a call of the page keeps the 401.
        let r = c
            .get(format!("{base}/screen/tc620/"))
            .header("sec-fetch-mode", "navigate")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 303);
        assert_eq!(r.headers().get(header::LOCATION).unwrap(), "/open/tc620");
        let r = c
            .get(format!("{base}/screen/tc620/api/project"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        // A saved address on the old path (phase D8): a 308 to the new one,
        // with the rest of the path and the query, not kept by the browser.
        let r = c
            .get(format!("{base}/schermo/tc620/api/project?a=1"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 308);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "/screen/tc620/api/project?a=1"
        );
        assert_eq!(r.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");
    }

    /// Phase L5: with `--gateway-schermo-host` the whole gateway sorts by
    /// host. The layer sits inside the security headers, so a redirect gets
    /// them too; an expired screen goes back to the link on the main host.
    #[tokio::test]
    async fn lo_schermo_sul_suo_host_attraverso_il_router() {
        let dir = tempfile::tempdir().unwrap();
        let www = dir.path().join("www");
        std::fs::create_dir_all(&www).unwrap();
        std::fs::write(www.join("index-admin.html"), "index-admin.html").unwrap();
        let regia = Regia::nuova(
            Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )
        .with_approval_notice(None, Some("https://sws.example.net".into()))
        .con_schermo_host(Some("hmi.example.net".into()));
        let (_, admin, _) = build_di_prova(dir.path(), Some(www), Some(Arc::new(regia))).await;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(
                l,
                admin.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let c = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let base = format!("http://127.0.0.1:{porta}");

        // The main host: the IDE as before, the screen goes to its host.
        let r = c
            .get(format!("{base}/open/tc620"))
            .header("host", "sws.example.net")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let r = c
            .get(format!("{base}/screen/tc620/?biglietto=xyz"))
            .header("host", "sws.example.net")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 307);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "https://hmi.example.net/screen/tc620/?biglietto=xyz"
        );
        assert!(r.headers().contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(
            r.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );

        // The screens' host: an expired screen goes to the link on the main
        // host; the IDE and its API are not there.
        let r = c
            .get(format!("{base}/screen/tc620/"))
            .header("host", "hmi.example.net")
            .header("sec-fetch-mode", "navigate")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 303);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "https://sws.example.net/open/tc620"
        );
        let r = c
            .get(format!("{base}/open/tc620"))
            .header("host", "hmi.example.net")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 307);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "https://sws.example.net/open/tc620"
        );
        let r = c
            .post(format!("{base}/api/auth/login"))
            .header("host", "hmi.example.net")
            .json(&serde_json::json!({"username": "a", "password": "b"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
    }
}

#[cfg(test)]
mod prove_run_function {
    use super::*;

    /// Un pulsante chiama la funzione senza argomenti (`on_press_args ?? {}`):
    /// il default del parametro deve arrivare lo stesso (L0, 05-11-2026). Prima
    /// la funzione finiva in `NameError`.
    #[tokio::test]
    async fn senza_argomenti_la_funzione_riceve_i_default() {
        let dir = std::env::temp_dir().join(format!("sws-prova-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = stato_di_prova(&dir).await;
        s.functions.write().await.insert(
            "saluta".into(),
            hmi_core::FunctionDef {
                id: "f1".into(),
                name: "saluta".into(),
                description: None,
                code: "tags.write('chi', chi)\nprint('ciao', chi)\n".into(),
                params: vec![hmi_core::FunctionParam {
                    name: "chi".into(),
                    default: Some("operatore".into()),
                }],
                min_role: None,
            },
        );
        let utente = AuthUser {
            username: "op".into(),
            role: Role::Operator,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        };
        let r = run_function(
            State(s.clone()),
            Extension(utente),
            Path("saluta".into()),
            axum::http::HeaderMap::new(),
            None,
        )
        .await;
        let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&corpo).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(
            v["stdout"], "ciao operatore\n",
            "il print torna a «Prova»: {v}"
        );
        let dopo = s.db.snapshot().await;
        assert_eq!(
            dopo.get("chi").map(|x| x.value.clone()),
            Some(TagValue::Str("operatore".into()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 22-11-2026: a function says who may run it, and knows who did.
    #[tokio::test]
    async fn a_function_has_its_role_and_knows_its_caller() {
        let dir = std::env::temp_dir().join(format!("sws-prova-ruolo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = stato_di_prova(&dir).await;
        let def = |name: &str, role: Option<&str>| hmi_core::FunctionDef {
            id: name.into(),
            name: name.into(),
            description: None,
            code: "print(user.username if user else 'nessuno', user.role if user else '-')\n"
                .into(),
            params: vec![],
            min_role: role.map(str::to_string),
        };
        s.functions
            .write()
            .await
            .insert("chiudi".into(), def("chiudi", Some("Viewer")));
        s.functions
            .write()
            .await
            .insert("reset".into(), def("reset", None));
        let chi = |name: &str, role: Role| AuthUser {
            username: name.into(),
            role,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        };
        let run = |u: AuthUser, f: &str, args: serde_json::Value| {
            let s = s.clone();
            let f = f.to_string();
            async move {
                let body: RunBody =
                    serde_json::from_value(serde_json::json!({ "args": args })).unwrap();
                run_function(
                    State(s),
                    Extension(u),
                    Path(f),
                    axum::http::HeaderMap::new(),
                    Some(Json(body)),
                )
                .await
            }
        };
        // Nobody signed in, a function open to Viewers: it runs, `user` is None.
        let r = run(chi("", Role::Viewer), "chiudi", serde_json::json!({})).await;
        let v: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap())
                .unwrap();
        assert_eq!(v["stdout"], "nessuno -\n", "{v}");
        // The default threshold stays Operator: 403 with a code the IDE translates.
        let r = run(chi("", Role::Viewer), "reset", serde_json::json!({})).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        let v: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap())
                .unwrap();
        assert_eq!(v["code"], "function_role");
        assert_eq!(v["role"], "Operator");
        // An operator runs it, and the function knows who; a forged caller is dropped.
        let r = run(
            chi("mario", Role::Operator),
            "reset",
            serde_json::json!({ "__sws_caller__": { "username": "admin", "role": "Admin" } }),
        )
        .await;
        let v: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap())
                .unwrap();
        assert_eq!(v["stdout"], "mario Operator\n", "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// La rotta per l'IDE dà l'elenco unico, con la firma e senza la
    /// spiegazione per l'assistente (quella è in italiano, l'IDE ha la sua).
    #[tokio::test]
    async fn la_rotta_dei_nomi_da_l_elenco_unico() {
        let dir = std::env::temp_dir().join(format!("sws-prova-nomi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = stato_di_prova(&dir).await;
        let Json(v) = nomi_script(State(s)).await;
        let forniti = v["forniti"].as_array().unwrap();
        assert_eq!(forniti.len(), hmi_pyscript::NOMI_FORNITI.len());
        for atteso in ["tags", "print", "functions", "tr"] {
            assert!(
                forniti.iter().any(|n| n["nome"] == atteso),
                "{atteso} manca: {v}"
            );
        }
        assert!(
            forniti
                .iter()
                .all(|n| n["uso"].is_string() && n.get("cosa").is_none()),
            "{v}"
        );
        assert!(v["builtin_aggiunti"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b == "enumerate"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod riga_schermo_tests {
    use super::*;

    /// Il tetto delle righe dallo schermo: 60 in un minuto, poi no, e alla
    /// finestra dopo si riparte.
    #[test]
    fn le_righe_dallo_schermo_hanno_un_tetto_al_minuto() {
        let t0 = std::time::Instant::now();
        let ammesse = (0..100).filter(|_| riga_schermo_ammessa(t0)).count();
        assert_eq!(ammesse, RIGHE_SCHERMO_AL_MINUTO as usize);
        assert!(riga_schermo_ammessa(
            t0 + std::time::Duration::from_secs(61)
        ));
    }

    /// La rotta c'è su tutte e due le porte, nel gruppo self-service: anche chi
    /// ha il cambio password in sospeso deve poter lasciare traccia di cosa vede.
    #[test]
    fn la_riga_dallo_schermo_e_su_tutte_e_due_le_porte() {
        let src = include_str!("router.rs");
        assert_eq!(
            src.matches(".route(\"/api/registro/schermo\", post(riga_dallo_schermo))")
                .count(),
            2
        );
    }
}

/// La prova delle Notifiche senza un server del progetto (10-11-2026): nel
/// cloud usa la posta che il gateway ha consegnato al container.
#[cfg(test)]
mod prove_email_di_ripiego {
    use super::*;

    fn richiesta() -> TestEmailRequest {
        TestEmailRequest {
            smtp: hmi_core::project::SmtpConfig {
                host: String::new(),
                port: None,
                from: String::new(),
                username: None,
                password: None,
                starttls: None,
            },
            to: vec!["anna@acme.it".into()],
        }
    }

    #[tokio::test]
    async fn senza_posta_del_progetto_si_prova_quella_di_ripiego() {
        let dir = tempfile::tempdir().unwrap();
        let s = stato_di_prova(dir.path()).await;

        // Niente di niente: il 400 di sempre.
        let r = test_email(State(s.clone()), Json(richiesta())).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);

        // Con la posta di ripiego si prova quella. Il server non risponde (la
        // porta 9 è chiusa): l'errore viene da lettre, non dalla richiesta.
        std::fs::write(
            s.config_dir.join("smtp.yaml"),
            "host: 127.0.0.1\nport: 9\nfrom: sws@prova.it\nstarttls: false\n",
        )
        .unwrap();
        let r = test_email(State(s.clone()), Json(richiesta())).await;
        assert_ne!(r.status(), StatusCode::BAD_REQUEST);
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY);
    }
}

/// Il file di una pagina tiene il suo nome (12-11-2026).
#[cfg(test)]
mod prove_file_della_pagina {
    use super::file_della_pagina;

    #[tokio::test]
    async fn stesso_nome_stesso_file_rinomina_file_nuovo() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("Impianto.yaml"),
            "id: p1\nname: '{{t0001}}'\nobjects: []\n",
        )
        .unwrap();
        // Il template salvato: stesso id, stesso nome (il token) → lo stesso file.
        assert_eq!(
            file_della_pagina(d.path(), "p1", "{{t0001}}")
                .await
                .as_deref(),
            Some("Impianto.yaml")
        );
        // Rinominata dall'utente: il file seguirà il nome nuovo.
        assert_eq!(file_della_pagina(d.path(), "p1", "Quadro").await, None);
        // Una pagina nuova: nessun file suo.
        assert_eq!(file_della_pagina(d.path(), "p2", "{{t0001}}").await, None);
    }
}

/// The images of the project (19-11-2026, plan 2026-11-19-libreria-immagini):
/// no silent overwrite, the rename, the sizes in the list.
#[cfg(test)]
mod prove_immagini_progetto {
    use super::*;

    async fn with_project() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let s = stato_di_prova(dir.path()).await;
        let proj = dir.path().join("progetto");
        std::fs::create_dir_all(&proj).unwrap();
        *s.project_dir.write().await = Some(proj);
        (dir, s)
    }

    fn png(w: u32, h: u32) -> Bytes {
        let img = image::RgbaImage::new(w, h);
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        Bytes::from(out.into_inner())
    }

    async fn upload(s: &AppState, name: &str, replace: Option<&str>, body: Bytes) -> StatusCode {
        upload_project_image(
            State(s.clone()),
            Extension(admin_sintetico()),
            Path(name.to_string()),
            Query(UploadOptions {
                replace: replace.map(str::to_string),
            }),
            body,
        )
        .await
        .status()
    }

    #[test]
    fn the_names_and_extensions_an_image_may_have() {
        assert_eq!(image_content_type("foto-1.jpg"), Some("image/jpeg"));
        assert_eq!(image_content_type("logo.SVG"), Some("image/svg+xml"));
        assert_eq!(image_content_type("a.webp"), Some("image/webp"));
        for bad in [
            "",
            ".png",
            "a..png",
            "a b.png",
            "pagina.html",
            "x/y.png",
            &"a".repeat(130),
        ] {
            assert_eq!(image_content_type(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_size_of_an_svg_from_its_attributes_or_its_view_box() {
        assert_eq!(
            svg_dimensions(r#"<svg xmlns="x" width="64" height="32px">"#),
            Some((64, 32))
        );
        assert_eq!(
            svg_dimensions(r#"<?xml?><svg viewBox="0 0 24 12">"#),
            Some((24, 12))
        );
        assert_eq!(
            svg_dimensions(r#"<svg width="100%" viewBox="0,0,10,20">"#),
            Some((10, 20))
        );
        assert_eq!(svg_dimensions("<svg>"), None);
    }

    #[tokio::test]
    async fn an_image_with_the_same_name_is_replaced_only_when_asked() {
        let (_dir, s) = with_project().await;
        assert_eq!(
            upload(&s, "foto.png", None, png(4, 2)).await,
            StatusCode::OK
        );
        assert_eq!(
            upload(&s, "foto.png", None, png(8, 8)).await,
            StatusCode::CONFLICT
        );
        assert_eq!(
            upload(&s, "foto.png", Some("1"), png(8, 8)).await,
            StatusCode::OK
        );
        let list = list_project_images(State(s.clone())).await;
        let body = axum::body::to_bytes(list.into_body(), 1 << 20)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v[0]["name"], "foto.png");
        assert_eq!(
            (v[0]["width"].as_u64(), v[0]["height"].as_u64()),
            (Some(8), Some(8))
        );
    }

    #[tokio::test]
    async fn the_rename_moves_the_file_and_refuses_a_name_taken() {
        let (_dir, s) = with_project().await;
        upload(&s, "a.png", None, png(2, 2)).await;
        upload(&s, "b.png", None, png(2, 2)).await;
        let rename = |from: &str, to: &str| {
            rename_project_image(
                State(s.clone()),
                Extension(admin_sintetico()),
                Path(from.to_string()),
                Json(RenameImage { to: to.to_string() }),
            )
        };
        assert_eq!(
            rename("a.png", "b.png").await.status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            rename("a.png", "c.html").await.status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            rename("nope.png", "d.png").await.status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(rename("a.png", "c.png").await.status(), StatusCode::OK);
        let dir = s.project_dir.read().await.clone().unwrap();
        assert!(!images_dir_at(&dir).join("a.png").exists());
        assert!(images_dir_at(&dir).join("c.png").exists());
    }
}

#[cfg(test)]
mod project_lock_on_the_router {
    use super::*;

    /// 21-11-2026: the lock through the real IDE router — claim, refuse a
    /// write from the other tab, let a request without a tab pass, take
    /// control.
    #[tokio::test]
    async fn a_tab_without_the_lock_cannot_write_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let progetto = dir.path().join("prova");
        std::fs::create_dir_all(&progetto).unwrap();
        std::fs::write(
            progetto.join("project.yaml"),
            "meta:\n  name: prova\n  version: \"1\"\ntags: []\n",
        )
        .unwrap();
        let (_, ide, s) = build_di_prova(dir.path(), None, None).await;
        *s.project_dir.write().await = Some(progetto.clone());
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: "mauro".into(),
                password: "a-long-password-1".into(),
                role: hmi_auth::Role::Admin,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        // From the loopback, with the address of the connection like the
        // runtime's server: inside the panel's networks (phase L1).
        tokio::spawn(async move {
            axum::serve(
                l,
                ide.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        let c = reqwest::Client::new();
        let login: serde_json::Value = c
            .post(format!("{base}/api/auth/login"))
            .json(&serde_json::json!({"username": "mauro", "password": "a-long-password-1"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = login["token"].as_str().unwrap().to_string();
        let claim = |tab: &'static str, take: bool| {
            c.post(format!("{base}/api/project/lock"))
                .bearer_auth(&token)
                .json(&serde_json::json!({ "tab": tab, "take": take }))
                .send()
        };
        let save = |tab: Option<&'static str>| {
            let mut r = c
                .put(format!("{base}/api/project/tags"))
                .bearer_auth(&token)
                .json(&serde_json::json!([]));
            if let Some(t) = tab {
                r = r.header(crate::project_lock::TAB_HEADER, t);
            }
            r.send()
        };

        let r = claim("tab-a", false).await.unwrap();
        let st = r.status();
        let a: serde_json::Value =
            serde_json::from_str(&r.text().await.unwrap()).unwrap_or_else(|e| panic!("{st}: {e}"));
        assert_eq!(a["held"], true, "{st}: {a}");
        let b: serde_json::Value = claim("tab-b", false).await.unwrap().json().await.unwrap();
        assert_eq!(b["held"], false);
        assert!(b["holder"]["since_ms"].as_u64().is_some(), "{b}");

        let refused = save(Some("tab-b")).await.unwrap();
        assert_eq!(refused.status(), StatusCode::LOCKED);
        assert_eq!(refused.headers()["x-sws-conflitto"], "lock");
        assert!(save(Some("tab-a")).await.unwrap().status().is_success());
        assert!(
            save(None).await.unwrap().status().is_success(),
            "no tab header: as before"
        );

        let taken: serde_json::Value = claim("tab-b", true).await.unwrap().json().await.unwrap();
        assert_eq!(taken["held"], true);
        assert_eq!(
            save(Some("tab-a")).await.unwrap().status(),
            StatusCode::LOCKED
        );
        let a: serde_json::Value = claim("tab-a", false).await.unwrap().json().await.unwrap();
        assert_eq!(
            a["held"], false,
            "the old holder learns it at its heartbeat"
        );
    }
}

#[cfg(test)]
mod login_allowlist_tests {
    use super::login_address_allowed;
    use std::net::IpAddr;

    #[test]
    fn only_the_connection_address_decides() {
        let lan: IpAddr = "10.0.1.0".parse().unwrap();
        let list = [(lan, 24)];
        assert!(login_address_allowed(&[], None));
        assert!(login_address_allowed(&list, "10.0.1.20".parse().ok()));
        assert!(!login_address_allowed(&list, "203.0.113.7".parse().ok()));
        assert!(!login_address_allowed(&list, None));
    }
}

/// The third-party notices (17-12-2026): `editor/public/THIRD-PARTY-NOTICES.txt`
/// reaches `www/` through Vite, and `ServeDir` serves it at
/// `/THIRD-PARTY-NOTICES.txt` with no login, on both ports and on the cloud
/// gateway. MIT, BSD, Apache and MPL ask to give the licence text to whoever
/// receives the software: the login page is enough to receive the SPA.
///
/// `ServeDir` sends `text/plain` with no charset. The file starts with a UTF-8
/// BOM, and in the WHATWG Encoding Standard («decode») the BOM wins over the
/// Content-Type, so the browser reads the accents of the Italian header right
/// without a route of its own. These tests keep the three facts together: the
/// file is served, with no session, and byte for byte with its BOM.
#[cfg(test)]
mod third_party_notices_are_public {
    use super::*;
    use crate::gateway::podman::Podman;
    use crate::gateway::progetti::{ComeRaggiungere, Regia};

    const BOM: &[u8] = b"\xEF\xBB\xBF";

    /// The committed file, the same one the build scripts ship.
    fn notices() -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../editor/public/THIRD-PARTY-NOTICES.txt");
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// A `www/` like the one of an installation: the notices and the two pages.
    fn www(dir: &std::path::Path, file: &[u8]) -> std::path::PathBuf {
        let www = dir.join("www");
        std::fs::create_dir_all(&www).unwrap();
        std::fs::write(www.join("THIRD-PARTY-NOTICES.txt"), file).unwrap();
        std::fs::write(www.join("index.html"), "<!doctype html><title>v</title>").unwrap();
        std::fs::write(
            www.join("index-admin.html"),
            "<!doctype html><title>a</title>",
        )
        .unwrap();
        www
    }

    /// GET with no token, like a browser that has never logged in.
    async fn get(app: Router) -> (u16, Option<String>, Vec<u8>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let r = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/THIRD-PARTY-NOTICES.txt"))
            .header("sec-fetch-mode", "navigate")
            .send()
            .await
            .unwrap();
        let status = r.status().as_u16();
        let tipo = r
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        (status, tipo, r.bytes().await.unwrap().to_vec())
    }

    fn assert_readable(
        name: &str,
        (status, tipo, body): (u16, Option<String>, Vec<u8>),
        file: &[u8],
    ) {
        assert_eq!(status, 200, "{name}: the notices need no login");
        let tipo = tipo.unwrap_or_default();
        assert!(
            tipo.starts_with("text/plain"),
            "{name}: content-type {tipo}"
        );
        assert!(
            body == file,
            "{name}: the served bytes are the file's bytes"
        );
        assert!(
            body.starts_with(BOM),
            "{name}: the BOM is what makes the accents right"
        );
        let text = std::str::from_utf8(&body[BOM.len()..]).expect("UTF-8 after the BOM");
        assert!(
            text.starts_with("ClearHMI — Licenze dei componenti di terze parti"),
            "{name}"
        );
    }

    #[test]
    fn the_committed_file_starts_with_a_bom_and_is_utf8() {
        let file = notices();
        assert!(
            file.starts_with(BOM),
            "regenerate it: scripts/licenze_terze_parti.py --scrivi"
        );
        let text = std::str::from_utf8(&file[BOM.len()..]).unwrap();
        assert!(text.contains("ClearHMI — Third-party licences"));
        assert!(!text.contains('\r'), "LF only, as the generator writes it");
    }

    /// The panel: the operator page (7443) and the IDE port (7444).
    #[tokio::test]
    async fn a_device_serves_them_on_both_ports_with_no_session() {
        let file = notices();
        let dir = tempfile::tempdir().unwrap();
        let www = www(dir.path(), &file);
        let (viewer, admin, s) = build_di_prova(dir.path(), Some(www), None).await;
        assert!(s.is_device());
        assert_readable("viewer 7443", get(viewer).await, &file);
        assert_readable("admin 7444", get(admin).await, &file);
    }

    /// The cloud gateway, where the login page faces the Internet.
    #[tokio::test]
    async fn the_cloud_gateway_serves_them_with_no_session() {
        let file = notices();
        let dir = tempfile::tempdir().unwrap();
        let www = www(dir.path(), &file);
        let regia = Regia::nuova(
            Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        let (_, gateway, s) = build_di_prova(dir.path(), Some(www), Some(Arc::new(regia))).await;
        assert!(!s.is_device());
        assert_readable("gateway", get(gateway).await, &file);
    }
}

#[cfg(test)]
mod shelve_audit_tests {
    //! Shelving as ISA-18.2 (decision 8 of 18-12-2026, phase D4): the shelve
    //! and the unshelve are commands of a Supervisor (decision 17, phase
    //! D10), and the audit log keeps who, why and for how long.
    use super::*;

    async fn entries(s: &AppState, n: usize) -> Vec<hmi_audit::AuditEntry> {
        for _ in 0..100 {
            let tail = s.audit.tail(50).await;
            if tail.len() >= n {
                return tail;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        s.audit.tail(50).await
    }

    #[tokio::test]
    async fn the_shelve_and_the_unshelve_go_in_the_audit_log() {
        let tmp = tempfile::tempdir().unwrap();
        let s = stato_di_prova(tmp.path()).await;
        let def: hmi_core::AlarmDef = serde_yaml::from_str(
            "id: a1\ntag: t\nlevels:\n- condition: {kind: above, threshold: 1.0}\n  severity: Warning\n  message: high\n",
        )
        .unwrap();
        s.alarms.load(vec![def]).await;

        let status = shelve_alarm(
            State(s.clone()),
            Path("a1".to_string()),
            None,
            Json(ShelveRequest {
                reason: "maintenance".into(),
                duration_ms: 60_000,
                shelved_by: "op".into(),
            }),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(s.alarms.snapshot().await[0].shelved);
        let status = unshelve_alarm(State(s.clone()), Path("a1".to_string()), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(!s.alarms.snapshot().await[0].shelved);
        // An unshelve of an alarm that is not shelved writes nothing.
        unshelve_alarm(State(s.clone()), Path("a1".to_string()), None).await;

        let tail = entries(&s, 2).await;
        let shelve = tail
            .iter()
            .find(|e| e.action == "alarm.shelve")
            .expect("alarm.shelve");
        assert_eq!(shelve.actor.as_deref(), Some("op"));
        assert_eq!(shelve.detail["reason"], "maintenance");
        assert_eq!(shelve.detail["duration_ms"], 60_000);
        assert_eq!(
            tail.iter().filter(|e| e.action == "alarm.unshelve").count(),
            1
        );

        let missing = shelve_alarm(
            State(s.clone()),
            Path("nope".to_string()),
            None,
            Json(ShelveRequest {
                reason: "x".into(),
                duration_ms: 0,
                shelved_by: String::new(),
            }),
        )
        .await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
        // The 404 writes nothing: the audit has one shelve, of `a1`.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let shelves: Vec<_> = s
            .audit
            .tail(50)
            .await
            .into_iter()
            .filter(|e| e.action == "alarm.shelve")
            .collect();
        assert_eq!(shelves.len(), 1, "{shelves:?}");
        assert_eq!(shelves[0].detail["alarm"], "a1");
    }

    /// Serves `router` on the loopback, with the address of the connection
    /// like the runtime's server: inside the panel's networks (phase L1).
    async fn serve(router: Router) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        tokio::spawn(async move {
            axum::serve(
                l,
                router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        base
    }

    /// Decision 17 of 18-12-2026, phase D10: the shelve and the unshelve need
    /// the Supervisor role, as the manual says (chapters 09 and 13), on the
    /// viewer port and on the management port. An Operator gets 403, and
    /// still reads the list of the shelved alarms.
    #[tokio::test]
    async fn the_shelve_needs_a_supervisor_on_both_ports() {
        let dir = tempfile::tempdir().unwrap();
        let (viewer, admin, s) = build_di_prova(dir.path(), None, None).await;
        s.auth
            .swap_store(dir.path().join("users.yaml"), Vec::new())
            .await
            .unwrap();
        for (name, role) in [
            ("op", hmi_auth::Role::Operator),
            ("sup", hmi_auth::Role::Supervisor),
        ] {
            s.auth
                .create_user(hmi_auth::CreateUser {
                    username: name.into(),
                    password: "a-password-1".into(),
                    role,
                    must_change_password: false,
                    allowed_zones: vec![],
                    display_name: None,
                    remote_access: false,
                })
                .await
                .unwrap();
        }
        let def: hmi_core::AlarmDef = serde_yaml::from_str(
            "id: a1\ntag: t\nlevels:\n- condition: {kind: above, threshold: 1.0}\n  severity: Warning\n  message: high\n",
        )
        .unwrap();
        s.alarms.load(vec![def]).await;
        let c = reqwest::Client::new();
        for (port, router) in [("viewer", viewer), ("management", admin)] {
            let base = serve(router).await;
            let token = |name: &'static str| {
                let c = c.clone();
                let base = base.clone();
                async move {
                    let r = c
                        .post(format!("{base}/api/auth/login"))
                        .json(&serde_json::json!({"username": name, "password": "a-password-1"}))
                        .send()
                        .await
                        .unwrap();
                    assert_eq!(r.status(), 200, "login of {name} on the {port} port");
                    r.json::<serde_json::Value>().await.unwrap()["token"]
                        .as_str()
                        .unwrap()
                        .to_string()
                }
            };
            let shelve = format!("{base}/api/alarms/a1/shelve");
            let body = serde_json::json!({"reason": "maintenance", "duration_ms": 60_000});

            let op = token("op").await;
            let r = c
                .post(&shelve)
                .bearer_auth(&op)
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 403, "Operator shelve, {port} port");
            assert!(!s.alarms.snapshot().await[0].shelved);
            let r = c.delete(&shelve).bearer_auth(&op).send().await.unwrap();
            assert_eq!(r.status(), 403, "Operator unshelve, {port} port");
            let r = c
                .get(format!("{base}/api/alarms/shelved"))
                .bearer_auth(&op)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 200, "Operator reads the list, {port} port");

            let sup = token("sup").await;
            let r = c
                .post(&shelve)
                .bearer_auth(&sup)
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 204, "Supervisor shelve, {port} port");
            assert!(s.alarms.snapshot().await[0].shelved);
            // An Operator does not take the shelve away either.
            let r = c.delete(&shelve).bearer_auth(&op).send().await.unwrap();
            assert_eq!(r.status(), 403, "Operator unshelve, {port} port");
            assert!(s.alarms.snapshot().await[0].shelved);
            let r = c.delete(&shelve).bearer_auth(&sup).send().await.unwrap();
            assert_eq!(r.status(), 204, "Supervisor unshelve, {port} port");
            assert!(!s.alarms.snapshot().await[0].shelved);
        }
    }
}
