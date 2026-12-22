//! Multi-project endpoints — list / create / open / close / upload-zip.
//!
//! Dal 06-10-2026 stanno **tutti dietro `require_auth`** (Fase 2 del tronco
//! cloud): la WelcomeScreen arriva dopo il login, non prima. Prima questo
//! commento li diceva pre-auth, ed era falso da allora — `check_rotte_preauth.sh`
//! verifica il contrario a ogni giro (corretto il 29-10-2026).

use crate::global_scripts::GlobalScriptSupervisor;
use crate::notifications::NotificationSupervisor;
use crate::router::{
    active_dir, AppState, AuthUser, DerivedTagsRegistry, FunctionsRegistry, GeneratorTagsRegistry,
    RegistryCell,
};
use crate::source_supervisor::SourceSupervisor;
use crate::templates::copy_dir_all;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use hmi_core::{
    AffixPosition, AlarmDb, DatastoreBackendConfig, DatastoreConfig, GlobalScriptDef,
    NotificationConfig, Project, ProjectMeta, ProjectTarget, SourceDef, TagDb,
};
use hmi_historian::{DatastoreRegistry, Historian};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Path as StdPath, PathBuf},
    sync::Arc,
};
use tracing::{info, warn};

/// Avvia i servizi che vivono quanto il progetto aperto: canale Telegram, script
/// globali, supervisore delle notifiche.
///
/// Esiste come funzione condivisa perché **tre** percorsi aprono un progetto —
/// `open_project` (dall'IDE), `system_start` (presa in carico dall'operatore) e
/// l'auto-apertura al boot in `main.rs` — e quest'ultimo se l'era dimenticata.
/// Effetto sul dispositivo: dopo ogni riavvio gli allarmi non mandavano né email
/// né Telegram e gli script globali non partivano, finché qualcuno non riapriva
/// il progetto dall'IDE. Il sintomo riportato dal maintainer era proprio "la
/// notifica di test mi arriva ma il messaggio dell'allarme no": il test invia da
/// sé, l'allarme dipende da questo supervisore.
///
/// Va chiamata **dopo** `supervisor.reload(sources)`, così gli script globali
/// trovano i valori dei tag già popolati.
pub async fn start_project_services(
    s: &AppState,
    notifications: Option<hmi_core::NotificationConfig>,
    global_scripts: Vec<hmi_core::GlobalScriptDef>,
    // La tabella lingue del progetto che si sta aprendo: le notifiche la
    // usano per risolvere i token nel messaggio d'allarme. Fotografata qui,
    // come `notifications`, perché il supervisore vive quanto il progetto.
    languages: hmi_core::LanguageTable,
) {
    // I report programmati (P3, 26-10-2026): un compito solo per tutta la vita
    // del processo, che rilegge il progetto aperto a ogni minuto.
    crate::report::avvia_una_volta(s);
    // SMS e chiamate ai reperibili (P4, 26-10-2026): stesso schema.
    crate::telefono::avvia_una_volta(s);
    // Ferma quello che sta già girando, PRIMA di sostituirlo.
    //
    // Più sotto il supervisore nuovo viene assegnato con `= Some(sc)`, che
    // sovrascrive il riferimento senza cancellare il task precedente: quello
    // resta vivo e continua a eseguire il proprio codice a tempo, per sempre.
    // I chiamanti che fermavano da soli erano quattro su cinque —
    // `system_start` (POST /api/system/start) no, e bastava premere "Avvia" due
    // volte per ritrovarsi con due supervisori attivi.
    //
    // Misurato sul WP630 il 2026-08-25: dopo aver sostituito il progetto e
    // premuto Avvia, il log mostrava 10 esecuzioni riuscite e 10 fallite ogni
    // 10 secondi — lo script nuovo e quello del progetto precedente, entrambi
    // a 1 Hz, sugli stessi tag. Su un impianto vero significa codice che
    // l'operatore crede sostituito e che invece continua a scrivere.
    //
    // La guardia sta qui e non nei chiamanti apposta: così vale anche per chi
    // verrà aggiunto domani.
    if let Some(old) = s.script_supervisor.write().await.take() {
        tracing::debug!("global script supervisor precedente fermato prima di riavviare");
        old.stop();
    }
    if let Some(old) = s.notification_supervisor.write().await.take() {
        old.stop();
    }

    // Q33: a impianto disarmato non si riavvia niente, e per la stessa ragione
    // per cui la guardia sopra sta qui — vale anche per i chiamanti di domani.
    //
    // Lo Stop dell'operatore spegne sorgenti, script globali, notifiche e
    // Telegram: `SourceSupervisor::reload` copre le prime, questo copre le
    // altre tre. Coprire solo le sorgenti avrebbe lasciato in piedi metà del
    // difetto, e la metà peggiore: uno script globale che scrive tag
    // ripartirebbe su un impianto che l'operatore crede fermo.
    //
    // Lo stop di ciò che gira sta **sopra** questo controllo e non sotto, di
    // proposito: un `start_project_services` a impianto fermo deve comunque
    // spegnere quello che trova, altrimenti un salvataggio lascerebbe vivi i
    // servizi del progetto precedente.
    if !s.supervisor.is_armed() {
        info!(
            "acquisizione ferma dall'operatore: script globali, notifiche e Telegram \
               NON riavviati (premi Avvia)"
        );
        s.py.set_telegram_sink(None);
        return;
    }

    // Il canale Telegram si crea prima dei due supervisori, così condividono
    // lo stesso sink e una riconfigurazione a caldo li aggiorna entrambi.
    let sinks = crate::telegram::restart_sender(
        s,
        notifications.as_ref().and_then(|n| n.telegram.clone()),
        (
            languages.clone(),
            // La lingua DEL CANALE Telegram (Q57): la risoluzione sta in un
            // punto solo, `lingua_per`, non ripetuta qui.
            notifications
                .as_ref()
                .map(|n| n.lingua_per(hmi_core::CanaleNotifica::Telegram, &languages.default))
                .unwrap_or_else(|| languages.default.clone()),
        ),
    )
    .await;
    // Il send_telegram delle FUNZIONI passa dall'engine condiviso s.py.
    s.py.set_telegram_sink(sinks.as_ref().map(|k| k.text.clone()));
    // Le chiavi della tabella lingue, per `tr()` negli script. Qui e non
    // altrove: è lo stesso punto in cui il motore riceve il canale Telegram,
    // cioè l'unico che sa che il progetto è cambiato.
    s.py.set_chiavi_lingua(languages.entries.iter().map(|e| e.key.clone()).collect());
    if !global_scripts.is_empty() {
        let n = global_scripts.len();
        let sc = GlobalScriptSupervisor::start(
            global_scripts,
            s.db.clone(),
            s.bus.clone(),
            sinks.as_ref().map(|k| k.text.clone()),
            s.functions.clone(),
            s.py.clone(),
        );
        info!(scripts = n, "global script supervisor started");
        *s.script_supervisor.write().await = Some(sc);
    }
    // Nell'IDE niente supervisore delle notifiche: niente email, niente
    // escalation, niente Telegram — l'editor non è l'impianto (26-09-2026).
    if s.ide_only {
        info!("istanza IDE: notifiche (Telegram, email, escalation) NON avviate");
    } else if let Some(mut notif) = notifications {
        // Senza una posta del progetto, quella dell'istanza (10-11-2026).
        notif.smtp = crate::notifications::smtp_effettivo(s, notif.smtp.as_ref()).await;
        let ns = NotificationSupervisor::start(
            s.alarms.clone(),
            notif,
            sinks.map(|k| k.messages),
            languages,
        );
        info!("notification supervisor started");
        *s.notification_supervisor.write().await = Some(ns);
    }
}

// ── DTOs ─────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct ProjectListEntry {
    pub name: String,
    /// Archiviato (18-10-2026): l'elenco lo mostra a parte, e non si apre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archiviato: Option<crate::archivio::Archiviato>,
    /// In the trash (13-11-2026): shown in its own section with the days left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cestino: Option<crate::trash::Trashed>,
    /// `<azienda>/<nome>`, con `-` per l'azienda implicita: è **l'indirizzo**
    /// del progetto, quello che va nelle rotte. Il nome da solo non basta più
    /// da quando due aziende possono avere un «impianto» ciascuna.
    pub riferimento: String,
    /// Il nome dell'azienda a cui appartiene, quando non e quella implicita.
    /// `None` = l'azienda implicita, cioe «questa installazione»: la
    /// schermata non deve nominarla, perche chi ha un impianto solo non ha
    /// motivo di sapere che esiste il concetto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub azienda: Option<String>,
    /// Vero quando il progetto sta in un'azienda a cui chi guarda **non**
    /// appartiene. Puo capitare solo a un amministratore di piattaforma: a
    /// tutti gli altri questi progetti non arrivano proprio.
    ///
    /// Serve alla schermata per tenerli in una sezione a parte e contrassegnarli
    /// (scelta del maintainer, 07-10-2026): vederli e utile per l'assistenza,
    /// confonderli con i propri no.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub altra_azienda: bool,
    pub has_project_yaml: bool,
    pub last_modified_ms: Option<u64>,
    /// Absolute path on the server's filesystem — lets the UI disambiguate
    /// projects living outside the default `projects_root`.
    pub path: String,
    /// When this project was last created/opened (registry-tracked). `None`
    /// for a legacy root-scoped project never touched by the new code path
    /// yet — sorts after every timestamped entry.
    pub last_opened_ms: Option<u64>,
    /// True when the project's path is NOT a direct child of `projects_root`
    /// (i.e. a custom parent_path was chosen at creation). Drives softer
    /// rename/delete semantics in the UI (never touches the maintainer's own
    /// folder on disk).
    pub external: bool,
    /// Quanto pesa lo storico (`history/`) del progetto, in byte (03-10-2026):
    /// l'IDE lo dice prima di un deploy che sostituirebbe questo progetto.
    /// Assente da un runtime più vecchio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storico_byte: Option<u64>,
    /// `"web"` o `"lvgl"`: il motore a cui il progetto è destinato.
    ///
    /// Serve a **scegliere prima di aprire** (richiesta del maintainer,
    /// 12-10-2026): un progetto LVGL e uno web si somigliano nell'elenco e si
    /// scoprono diversi solo dentro. I due LVGL (framebuffer e Wayland) qui
    /// diventano uno solo: la domanda che si fa guardando l'elenco è «con che
    /// motore si disegna», non «con che backend».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motore: Option<String>,
    /// La misura dichiarata dal progetto: `"1024×600"`, oppure il rapporto
    /// (`"16:9"`) quando il progetto ragiona per proporzione invece che per
    /// pixel. `None` quando non ne dichiara nessuna (pagine fluide, o un
    /// progetto che non ha ancora scelto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risoluzione: Option<String>,
    /// Quando è stata scritta la miniatura della pagina iniziale
    /// (`anteprima.png`, 29-10-2026), se c'è: l'elenco la chiede con questo
    /// numero, così una nuova si vede subito e la stessa resta in cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anteprima_ms: Option<u64>,
    /// `meta.plant_id` of the project (27-11-2026): the deploy of a project
    /// with another name compares it with its own to know if it is the same
    /// plant. Absent on a project made before, and from an older runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant_id: Option<String>,
    /// `meta.version` of the project (07-12-2026): the version the author gave
    /// it, shown in the project list. Absent when the file does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Number of tags declared in `project.yaml` (a structured variable is one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_count: Option<usize>,
    /// Number of sources (drivers) declared in `project.yaml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_count: Option<usize>,
    /// Size of the project folder in bytes, history included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
}

/// I pochi campi di `project.yaml` che servono all'elenco.
///
/// Una struct apposta invece di leggere `hmi_core::Project`: quella porta
/// dentro tag, tipi, sorgenti e allarmi di ogni progetto a ogni elenco, e si
/// rifiuta di leggere un file che non torna. Qui tutto è `default`, quindi un
/// progetto a metà o scritto da una versione più nuova non fa sparire la sua
/// riga — perde solo le due etichette.
#[derive(Deserialize, Default)]
struct SchedaTecnica {
    #[serde(default)]
    target: Option<TargetSoloTipo>,
    #[serde(default)]
    page_layout: Option<LayoutSoloMisure>,
}

#[derive(Deserialize, Default)]
struct TargetSoloTipo {
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Deserialize, Default)]
struct LayoutSoloMisure {
    #[serde(default)]
    size_mode: Option<String>,
    #[serde(default)]
    aspect_ratio: Option<String>,
    #[serde(default)]
    default_width: Option<f64>,
    #[serde(default)]
    default_height: Option<f64>,
}

#[derive(Deserialize, Default)]
struct SummaryYaml {
    #[serde(default)]
    meta: Option<SummaryMeta>,
    #[serde(default)]
    tags: Option<Vec<serde::de::IgnoredAny>>,
    #[serde(default)]
    sources: Option<Vec<serde::de::IgnoredAny>>,
}

#[derive(Deserialize, Default)]
struct SummaryMeta {
    #[serde(default)]
    version: Option<String>,
}

#[derive(Default)]
struct ProjectSummary {
    version: Option<String>,
    tag_count: Option<usize>,
    source_count: Option<usize>,
}

/// Version, number of tags and number of sources, read from `project.yaml`.
/// Every field is `None` when the file is missing or does not parse: the row
/// loses its numbers, it does not disappear.
fn project_summary(dir: &StdPath) -> ProjectSummary {
    let Ok(text) = std::fs::read_to_string(dir.join("project.yaml")) else {
        return ProjectSummary::default();
    };
    let Ok(y) = serde_yaml::from_str::<SummaryYaml>(&text) else {
        return ProjectSummary::default();
    };
    ProjectSummary {
        version: y
            .meta
            .and_then(|m| m.version)
            .filter(|v| !v.trim().is_empty()),
        tag_count: Some(y.tags.map_or(0, |t| t.len())),
        source_count: Some(y.sources.map_or(0, |t| t.len())),
    }
}

/// Bytes of all the files under the project folder. Symbolic links are not
/// followed, so a link cannot make the walk loop or leave the folder.
fn folder_size(dir: &StdPath) -> Option<u64> {
    let mut total = 0;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            total += folder_size(&entry.path()).unwrap_or(0);
        } else if kind.is_file() {
            total += entry.metadata().map_or(0, |m| m.len());
        }
    }
    Some(total)
}

/// Motore e misura di un progetto, lette dal suo `project.yaml`.
fn scheda_tecnica(progetto: &StdPath) -> (Option<String>, Option<String>) {
    let Ok(testo) = std::fs::read_to_string(progetto.join("project.yaml")) else {
        return (None, None);
    };
    let sch: SchedaTecnica = serde_yaml::from_str(&testo).unwrap_or_default();
    let motore = match sch.target.and_then(|t| t.kind).as_deref() {
        // `web` è il target di sempre: un progetto che non dichiara niente è
        // web, e dirlo è più utile che lasciare la casella vuota.
        None | Some("web") => Some("web".to_string()),
        Some(_) => Some("lvgl".to_string()),
    };
    let risoluzione = sch
        .page_layout
        .and_then(|l| match (l.default_width, l.default_height) {
            (Some(w), Some(h)) if w > 0.0 && h > 0.0 => {
                Some(format!("{}×{}", w.round() as i64, h.round() as i64))
            }
            // Niente pixel: se il progetto ragiona per proporzione, quella è la
            // sua misura. Le pagine fluide non ne hanno, ed è giusto che la
            // casella resti vuota invece di inventare un numero.
            _ => (l.size_mode.as_deref() == Some("ratio"))
                .then_some(l.aspect_ratio)
                .flatten(),
        });
    (motore, risoluzione)
}

/// La somma dei file in `<progetto>/history/` (un livello: lì ci sono solo i
/// database e le loro copie). `None` se la cartella non c'è.
fn peso_storico(progetto: &StdPath) -> Option<u64> {
    let rd = std::fs::read_dir(progetto.join("history")).ok()?;
    Some(
        rd.flatten()
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum(),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct CreateProjectRequest {
    pub name: String,
    /// La lingua principale del progetto nuovo: quella dell'IDE di chi lo crea.
    ///
    /// Fino al 18-09-2026 un progetto vuoto nasceva con `languages.default: ''`
    /// e nessuna lingua: il maintainer, creando un allarme prima di aver
    /// aperto la scheda Lingue, non trovava poi il messaggio in tabella — e
    /// ogni `select` che offre le lingue del progetto era vuoto. Un progetto
    /// che nasce senza lingua è un progetto che non può ancora dire niente.
    #[serde(default)]
    pub lang: Option<String>,
    /// Optional template id (subfolder under `templates_root`).
    /// When None, a minimal `project.yaml` is written instead.
    #[serde(default)]
    pub template: Option<String>,
    /// Optional absolute parent directory to create the project under, instead
    /// of the default `projects_root`. Must be an absolute path that already
    /// exists **inside** `projects_root` (Q46), and inside the chosen company's
    /// folder (22-10-2026). When absent, the company's folder.
    #[serde(default)]
    pub parent_path: Option<String>,
    /// L'azienda a cui il progetto appartiene. Il server ne ricava la
    /// cartella: il client non manda mai un percorso per questa strada, cosi
    /// non c'e un secondo modo di dire dove va un progetto.
    #[serde(default)]
    pub azienda_id: Option<i64>,
    /// Target di rendering scelto nel wizard (Web/LVGL). `None` = Web,
    /// comportamento invariato. Solo per progetti vuoti (`template: None`) —
    /// i progetti da template restano sempre Web per ora, vedi ADR 0002.
    #[serde(default)]
    pub target: Option<ProjectTarget>,
    /// Lo manda solo «Nuovo progetto» dell'IDE, per un progetto vuoto: accende
    /// `Project::impostazione_iniziale`, così all'apertura l'IDE chiede misura,
    /// sfondi, motore e cornice; e le pagine nascono coi nomi nella lingua
    /// principale (08-11-2026). Chi crea via API senza dirlo non lo trova.
    #[serde(default)]
    pub impostazione_iniziale: bool,
}

#[derive(Serialize)]
pub struct OpenProjectResponse {
    pub name: String,
    /// Vero solo se le credenziali sono quelle del **progetto**: aprirne uno
    /// ne cambia l'elenco degli utenti e azzera quelle sessioni. Per chi usa
    /// le credenziali dell'**installazione** non cambia niente, e dirgli di
    /// riautenticarsi sarebbe falso.
    pub must_login: bool,
}

// ── safe_project_name ────────────────────────────────────────────────────────

/// `p` sta dentro `radice`? Restituisce il percorso **canonico** di `p`, o il
/// motivo del rifiuto.
///
/// Q46 (2026-09-09): il selettore di cartelle della WelcomeScreen e `parent_path`
/// non escono più dalla cartella dei progetti. Prima `browse-dirs` partiva da
/// `$HOME` e accettava qualunque percorso assoluto — pre-auth, sul router
/// completo: chiunque raggiungesse la porta poteva elencare il disco.
///
/// Si confronta dopo `canonicalize`, non sulle stringhe: `radice/../etc` è una
/// stringa che «comincia con» la radice e un percorso che ne esce; un link
/// simbolico dentro la radice che punta fuori idem. Il percorso deve esistere
/// per essere canonicalizzato — è voluto: qui si elencano e si scelgono cartelle
/// che ci sono, e chi ne crea una passa da `dentro_radice_nuovo`.
pub(crate) fn dentro_radice(
    radice: &std::path::Path,
    p: &std::path::Path,
) -> Result<PathBuf, &'static str> {
    let radice_c = radice
        .canonicalize()
        .map_err(|_| "la cartella dei progetti non esiste")?;
    let p_c = p.canonicalize().map_err(|_| "la cartella non esiste")?;
    if p_c == radice_c || p_c.starts_with(&radice_c) {
        Ok(p_c)
    } else {
        Err("fuori dalla cartella dei progetti")
    }
}

/// Come `dentro_radice`, per un percorso che **non esiste ancora**: si
/// canonicalizza il genitore (che deve esistere) e si riattacca l'ultimo
/// segmento, che deve essere un nome semplice.
pub(crate) fn dentro_radice_nuovo(
    radice: &std::path::Path,
    p: &std::path::Path,
) -> Result<PathBuf, &'static str> {
    let nome = p.file_name().ok_or("nome della cartella mancante")?;
    if nome == ".." || nome == "." {
        return Err("nome della cartella non valido");
    }
    let genitore = p.parent().ok_or("percorso senza genitore")?;
    let genitore_c = dentro_radice(radice, genitore)?;
    Ok(genitore_c.join(nome))
}

/// Sanitize a user-supplied project name into a safe folder name.
/// Rejects empty / dot-prefixed / parent-traversal / slash-bearing inputs.
/// Also used to validate plain folder names (see `POST /api/fs/mkdir`) — the
/// rules are exactly the same.
pub fn safe_project_name(name: &str) -> Result<String, &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("project name is empty");
    }
    if trimmed.starts_with('.') {
        return Err("project name cannot start with '.'");
    }
    if trimmed.len() > 64 {
        return Err("project name is too long (max 64 chars)");
    }
    for c in trimmed.chars() {
        if matches!(
            c,
            '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
        ) {
            return Err("project name contains an invalid character");
        }
    }
    if trimmed == "." || trimmed == ".." {
        return Err("invalid project name");
    }
    Ok(trimmed.to_string())
}

// ── Handlers ─────────────────────────────────────────────────────────────────

/// `GET /api/projects` — list subfolders of `projects_root` that contain a
/// `project.yaml`, filtered by the caller's companies. Behind `require_auth`
/// like the rest of this module.
pub async fn list_projects(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
) -> Response {
    let root: &StdPath = s.projects_root.as_path();
    // Indicizzata per **riferimento**, non per nome: con le cartelle per
    // azienda due progetti possono chiamarsi uguale, e una mappa per nome ne
    // perderebbe uno in silenzio — che è esattamente il guasto da chiudere.
    let mut per_riferimento: std::collections::HashMap<String, ProjectListEntry> =
        std::collections::HashMap::new();

    // 1. Legacy scan of projects_root — finds pre-existing root-scoped
    //    projects that predate the registry and were never create/open'd
    //    through the new code path yet.
    match tokio::fs::read_dir(root).await {
        Ok(mut dir) => {
            while let Ok(Some(entry)) = dir.next_entry().await {
                let path = entry.path();
                let name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(n) => n.to_string(),
                    None => continue,
                };
                if name.starts_with('.') {
                    continue;
                }
                let meta = match tokio::fs::metadata(&path).await {
                    Ok(m) if m.is_dir() => m,
                    _ => continue,
                };
                let yaml_path = path.join("project.yaml");
                // Skip directories that don't look like projects (e.g. the
                // `logs/` subdirectory the runtime creates by default).
                if !tokio::fs::try_exists(&yaml_path).await.unwrap_or(false) {
                    continue;
                }
                let last_modified_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64);
                let riferimento = crate::project_registry::riferimento(
                    crate::project_registry::AZIENDA_IMPLICITA,
                    &name,
                );
                per_riferimento.insert(
                    riferimento.clone(),
                    ProjectListEntry {
                        name,
                        riferimento,
                        azienda: None,
                        altra_azienda: false,
                        has_project_yaml: true,
                        last_modified_ms,
                        path: path.to_string_lossy().to_string(),
                        last_opened_ms: None,
                        external: false,
                        storico_byte: None,
                        motore: None,
                        risoluzione: None,
                        anteprima_ms: None,
                        archiviato: None,
                        cestino: None,
                        plant_id: None,
                        version: None,
                        tag_count: None,
                        source_count: None,
                        size_bytes: None,
                    },
                );
            }
        }
        Err(e) => warn!("list_projects: cannot read {}: {e}", root.display()),
    }

    // 1b. Le cartelle delle aziende, un livello piu sotto.
    //
    // L'azienda IMPLICITA ha la cartella vuota, cioe la radice stessa: i suoi
    // progetti li ha gia trovati la scansione qui sopra, e non si sposta
    // niente su un'installazione che esisteva gia. Le altre aziende hanno una
    // sottocartella, e si scandisce quella.
    if let Some(identita) = s.identita.as_ref() {
        for azienda in identita.elenca_aziende().await.unwrap_or_default() {
            if azienda.cartella.is_empty() {
                continue; // implicita: e la radice, gia fatta
            }
            let dir_azienda = root.join(&azienda.cartella);
            let Ok(mut dir) = tokio::fs::read_dir(&dir_azienda).await else {
                continue; // nessun progetto ancora: la cartella puo non esserci
            };
            while let Ok(Some(entry)) = dir.next_entry().await {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                let Ok(meta) = tokio::fs::metadata(&path).await else {
                    continue;
                };
                if !meta.is_dir() {
                    continue;
                }
                if !tokio::fs::try_exists(path.join("project.yaml"))
                    .await
                    .unwrap_or(false)
                {
                    continue;
                }
                let last_modified_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64);
                let riferimento = crate::project_registry::riferimento(&azienda.cartella, &name);
                per_riferimento.insert(
                    riferimento.clone(),
                    ProjectListEntry {
                        name,
                        riferimento,
                        azienda: Some(azienda.nome.clone()),
                        altra_azienda: false,
                        has_project_yaml: true,
                        last_modified_ms,
                        path: path.to_string_lossy().to_string(),
                        last_opened_ms: None,
                        external: false,
                        storico_byte: None,
                        motore: None,
                        risoluzione: None,
                        anteprima_ms: None,
                        archiviato: None,
                        cestino: None,
                        plant_id: None,
                        version: None,
                        tag_count: None,
                        source_count: None,
                        size_bytes: None,
                    },
                );
            }
        }
    }

    // 2. Registry entries — covers projects created/opened at a custom
    //    parent_path (never found by the scan above), and refreshes
    //    last_opened_ms/path for anything the scan already picked up.
    for (rif, reg_entry) in s.known_projects.snapshot().await {
        let yaml_path = reg_entry.path.join("project.yaml");
        if !tokio::fs::try_exists(&yaml_path).await.unwrap_or(false) {
            // Stale entry (folder moved/deleted outside SWS) — skip rather
            // than show a dead link in the welcome list.
            continue;
        }
        // Stessa regola di `is_external`, non una seconda copia: prima qui
        // c'era `parent() != Some(root)` ripetuto a mano, e con le cartelle
        // per azienda avrebbe detto «esterno» per ogni progetto d'azienda.
        let external = is_external(&reg_entry.path, root);
        // L'azienda si ricava dalla cartella: il percorso E il fatto, quindi
        // non c'e un secondo posto da tenere allineato.
        let azienda_reg = per_riferimento.get(&rif).and_then(|e| e.azienda.clone());
        // Il nome e la coda del riferimento. Una chiave senza barra non
        // dovrebbe esistere dopo la migrazione del registro: se c'e, la si
        // tratta come implicita invece di lasciare una voce senza nome.
        let name = match rif.split_once('/') {
            Some((_, n)) => n.to_string(),
            None => rif.clone(),
        };
        let last_modified_ms = tokio::fs::metadata(&reg_entry.path)
            .await
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        per_riferimento.insert(
            rif.clone(),
            ProjectListEntry {
                name,
                riferimento: rif,
                azienda: azienda_reg,
                altra_azienda: false,
                has_project_yaml: true,
                last_modified_ms,
                path: reg_entry.path.to_string_lossy().to_string(),
                // 0 = never opened (a copy, `register_unopened`).
                last_opened_ms: (reg_entry.last_opened_ms > 0).then_some(reg_entry.last_opened_ms),
                external,
                storico_byte: None,
                motore: None,
                risoluzione: None,
                anteprima_ms: None,
                archiviato: None,
                cestino: None,
                plant_id: None,
                version: None,
                tag_count: None,
                source_count: None,
                size_bytes: None,
            },
        );
    }

    let mut entries: Vec<ProjectListEntry> = per_riferimento.into_values().collect();
    marca_e_filtra_per_appartenenza(&s, chi.map(|e| e.0), &mut entries).await;
    for e in &mut entries {
        let dir = StdPath::new(&e.path);
        e.storico_byte = peso_storico(dir);
        // Una lettura per progetto, qui e non nei tre punti in cui le voci
        // nascono: un posto solo da guardare quando una delle due etichette
        // non torna.
        let (motore, risoluzione) = scheda_tecnica(dir);
        e.archiviato = crate::archivio::leggi(dir);
        e.cestino = crate::trash::read(dir);
        e.motore = motore;
        e.risoluzione = risoluzione;
        e.anteprima_ms = crate::anteprima::scritta_ms(dir);
        e.plant_id = read_plant_id(dir);
        let summary = project_summary(dir);
        e.version = summary.version;
        e.tag_count = summary.tag_count;
        e.source_count = summary.source_count;
        e.size_bytes = folder_size(dir);
    }
    // Most recently opened first; untouched legacy entries (no registry
    // timestamp) sort after every timestamped one, alphabetically among
    // themselves.
    entries.sort_by(|a, b| {
        b.last_opened_ms
            .unwrap_or(0)
            .cmp(&a.last_opened_ms.unwrap_or(0))
            .then_with(|| a.name.cmp(&b.name))
    });
    Json(entries).into_response()
}

#[cfg(test)]
mod scheda_tests {
    use super::{folder_size, project_summary, scheda_tecnica};

    #[test]
    fn the_list_reads_version_tags_sources_and_size() {
        let d = tempfile::tempdir().unwrap();
        let yaml =
            "meta:\n  name: x\n  version: 1.2.0\ntags:\n- id: a\n- id: b\nsources:\n- id: s\n";
        std::fs::write(d.path().join("project.yaml"), yaml).unwrap();
        std::fs::create_dir(d.path().join("history")).unwrap();
        std::fs::write(d.path().join("history/h.db"), [0u8; 100]).unwrap();
        let s = project_summary(d.path());
        assert_eq!(s.version.as_deref(), Some("1.2.0"));
        assert_eq!((s.tag_count, s.source_count), (Some(2), Some(1)));
        assert_eq!(folder_size(d.path()), Some(yaml.len() as u64 + 100));
        std::fs::write(d.path().join("project.yaml"), "not: [valid").unwrap();
        assert_eq!(project_summary(d.path()).tag_count, None);
    }

    fn con(yaml: &str) -> (Option<String>, Option<String>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("project.yaml"), yaml).unwrap();
        scheda_tecnica(d.path())
    }

    #[test]
    fn senza_target_e_web() {
        // Un progetto che non dichiara niente e' web: e' il target di sempre.
        let (m, _) = con("meta:\n  name: p\n  version: '1'\n");
        assert_eq!(m.as_deref(), Some("web"));
    }

    #[test]
    fn i_due_lvgl_diventano_uno() {
        for k in ["lvgl_framebuffer", "lvgl_wayland"] {
            let (m, _) = con(&format!("target:\n  kind: {k}\n"));
            assert_eq!(m.as_deref(), Some("lvgl"), "{k}");
        }
    }

    #[test]
    fn la_misura_in_pixel_vince_sul_rapporto() {
        let (_, r) = con("page_layout:\n  size_mode: ratio\n  aspect_ratio: '16:9'\n  default_width: 1024\n  default_height: 600\n");
        assert_eq!(r.as_deref(), Some("1024×600"));
    }

    #[test]
    fn senza_pixel_vale_il_rapporto() {
        let (_, r) = con("page_layout:\n  size_mode: ratio\n  aspect_ratio: '16:9'\n");
        assert_eq!(r.as_deref(), Some("16:9"));
    }

    #[test]
    fn le_pagine_fluide_non_hanno_misura() {
        // Meglio una casella vuota che un numero inventato.
        let (_, r) = con("page_layout:\n  size_mode: fluid\n");
        assert_eq!(r, None);
    }

    #[test]
    fn un_progetto_illeggibile_perde_le_etichette_non_la_riga() {
        // `deny_unknown_fields` o un parse severo avrebbero fatto sparire il
        // progetto dall'elenco: qui si perdono solo le due etichette.
        let (m, r) = con("questo: non e' un project.yaml\n  rotto: [");
        assert_eq!((m.as_deref(), r), (Some("web"), None));
    }

    #[test]
    fn senza_file_non_si_inventa_niente() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(scheda_tecnica(d.path()), (None, None));
    }
}

/// Le aziende di chi sta guardando, lette una volta sola.
///
/// Nomi **e** cartelle insieme: l'elenco ragiona per nome (e quello che si
/// mostra), l'indirizzo di un progetto ragiona per cartella (e quello che sta
/// sul disco). Due chiavi diverse della stessa cosa, prese dalla stessa
/// lettura — perche prenderle da due letture e il modo in cui iniziano a non
/// combaciare.
#[derive(Default)]
pub struct Appartenenze {
    pub nomi: Vec<String>,
    pub cartelle: Vec<String>,
    /// Gli id di **tutte** le aziende di cui fa parte, con qualunque ruolo.
    pub ids: Vec<i64>,
    /// Gli id di quelle che **amministra**. Sottoinsieme di `ids`.
    ///
    /// E questo, non `ids`, a decidere chi entra nella console e cosa ci
    /// vede: essere sviluppatore di un'azienda non da' nessun titolo ad
    /// amministrarla.
    pub amministrate: Vec<i64>,
    /// Se fa parte dell'azienda implicita, cioe della radice.
    pub implicita: bool,
    /// The folders of the companies it **administers** (`amministrate` by
    /// folder): the role of a cloud user on a panel's remote screen comes from
    /// the role in the panel's company (phase L2 of the remote link).
    pub cartelle_amministrate: Vec<String>,
    /// It administers the implicit company.
    pub implicita_amministrata: bool,
    /// Se non c'e `identita`, o se chi guarda non e un utente
    /// dell'installazione (admin sintetico, utente di progetto): allora non
    /// si filtra e non si nega niente, come e sempre stato sul dispositivo.
    pub fuori_dal_modello: bool,
}

pub async fn appartenenze_di(s: &AppState, chi: Option<&crate::router::AuthUser>) -> Appartenenze {
    let fuori = Appartenenze {
        fuori_dal_modello: true,
        ..Default::default()
    };
    let (Some(identita), Some(chi)) = (s.identita.as_ref(), chi) else {
        return fuori;
    };
    let Ok(utenti) = identita.elenca().await else {
        return fuori;
    };
    let Some(io) = utenti.iter().find(|u| u.email == chi.username) else {
        return fuori;
    };
    let tutte = identita.elenca_aziende().await.unwrap_or_default();
    // A company in the trash is not one of the user's any more (11-12-2026):
    // its projects, panels and console are out of reach for its members. The
    // platform still sees it, as it sees every company.
    let trashed = identita.trashed_companies().await.unwrap_or_default();
    let mut a = Appartenenze::default();
    for (aid, ruolo) in identita.aziende_di(io.id).await.unwrap_or_default() {
        if trashed.contains_key(&aid) {
            continue;
        }
        if let Some(az) = tutte.iter().find(|x| x.id == aid) {
            let amministra = ruolo == hmi_identita::Ruolo::Amministratore;
            if az.cartella.is_empty() {
                a.implicita = true;
                a.implicita_amministrata |= amministra;
            } else {
                a.cartelle.push(az.cartella.clone());
                if amministra {
                    a.cartelle_amministrate.push(az.cartella.clone());
                }
            }
            a.nomi.push(az.nome.clone());
            a.ids.push(az.id);
            if amministra {
                a.amministrate.push(az.id);
            }
        }
    }
    a
}

/// Un progetto risolto da un riferimento `<azienda>/<nome>`.
pub struct Progetto {
    /// La chiave con cui lo conosce il registro: `<azienda>/<nome>`.
    pub chiave: String,
    pub nome: String,
    pub dir: PathBuf,
}

/// Dall'indirizzo al progetto, **passando dall'autorizzazione**.
///
/// È l'unico punto da cui si risale da un riferimento a una cartella, e lo è
/// di proposito. Prima ogni rotta prendeva un nome e lo risolveva da sé:
/// l'appartenenza non la guardava nessuna, il filtro viveva solo
/// nell'**elenco**, e un elenco non è una guardia — chi conosceva il nome di
/// un progetto di un'altra azienda lo apriva lo stesso.
///
/// **404 e non 403** quando l'azienda non è tua: un 403 confermerebbe che quel
/// progetto esiste, che è precisamente la cosa che non deve sapere. Chi
/// amministra la piattaforma passa comunque, come nell'elenco.
pub async fn risolvi_progetto(
    s: &AppState,
    chi: Option<&crate::router::AuthUser>,
    azienda: &str,
    nome: &str,
) -> Result<Progetto, Response> {
    let nome = safe_project_name(nome).map_err(|m| (StatusCode::BAD_REQUEST, m).into_response())?;
    // Il segmento dell'azienda passa dallo stesso setaccio del nome: è un
    // pezzo di percorso quanto l'altro, e `..` qui varrebbe `..` lì.
    if azienda != crate::project_registry::AZIENDA_IMPLICITA {
        safe_project_name(azienda)
            .map_err(|m| (StatusCode::BAD_REQUEST, format!("azienda: {m}")).into_response())?;
    }
    let chiave = crate::project_registry::riferimento(azienda, &nome);

    let app = appartenenze_di(s, chi).await;
    if !app.fuori_dal_modello {
        // **La stessa funzione dell'elenco**, con la chiave che serve qui.
        // `visibilita` non sa se le stai dando nomi o cartelle: sa dire se
        // quell'azienda è tua. Scriverne una seconda versione per le cartelle
        // vorrebbe dire due regole da tenere d'accordo, e una delle due
        // prima o poi resterebbe indietro — che è esattamente come è nato il
        // buco che questo risolutore chiude.
        let segmento = (azienda != crate::project_registry::AZIENDA_IMPLICITA).then_some(azienda);
        let piattaforma = chi.is_some_and(|c| c.amministratore_piattaforma);
        if visibilita(segmento, &app.cartelle, app.implicita, piattaforma).is_none() {
            return Err((StatusCode::NOT_FOUND, "project not found").into_response());
        }
    }

    // Il registro per primo: copre i progetti «esterni», che stanno fuori
    // dalla radice e che nessuna scansione troverebbe.
    let dir = match s.known_projects.get_path(&chiave).await {
        Some(p) => p,
        None if azienda == crate::project_registry::AZIENDA_IMPLICITA => {
            s.projects_root.join(&nome)
        }
        None => s.projects_root.join(azienda).join(&nome),
    };
    Ok(Progetto { chiave, nome, dir })
}

// ── Le forme a UN segmento: `/api/projects/<nome>/...` ───────────────────────
//
// Restano, e non per nostalgia. L'IDE distribuisce su **dispositivi**, e un
// dispositivo con un runtime più vecchio conosce solo questa forma: è quella
// che `remote.rs` gli manda. Toglierla qui romperebbe il deploy verso ogni
// pannello non ancora aggiornato — e su un pannello le aziende non esistono
// comunque, c'è un progetto solo.
//
// **Non è una scorciatoia che salta i controlli**: un segmento solo vuol dire
// azienda implicita, e da lì in poi è la stessa strada, stesso risolutore,
// stessa verifica di appartenenza.

/// Avvisa quando la forma vecchia arriva dove non dovrebbe più arrivare.
///
/// Su un **dispositivo** è normale: aziende non ce ne sono, e `remote.rs`
/// manda esattamente questo. Su un'istanza **IDE** no — lì l'elenco porta il
/// riferimento di ogni progetto, quindi un indirizzo a un segmento solo è un
/// chiamante che non è stato aggiornato. Il guaio è che non fallisce: si
/// risolve sull'azienda implicita, e se per caso esiste un omonimo in radice
/// l'operazione riesce **sul progetto sbagliato**. Un `rename` sarebbe un
/// errore visibile, un `delete` no.
///
/// Successo il 07-10-2026 con «rinomina» dal menu dell'editor, che mandava
/// `meta.name` e basta.
fn avvisa_se_indirizzo_vecchio(s: &AppState, nome: &str) {
    if s.identita.is_some() {
        warn!(
            progetto = %nome,
            "indirizzo di progetto a un segmento su un'istanza IDE: \
             risolto sull'azienda implicita. Il chiamante dovrebbe mandare \
             «<azienda>/<nome>» — «-» per l'implicita."
        );
    }
}

pub async fn open_project_implicito(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path(nome): Path<String>,
) -> Response {
    avvisa_se_indirizzo_vecchio(&s, &nome);
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    open_project(State(s), chi, Path((implicita, nome))).await
}

pub async fn delete_project_implicito(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path(nome): Path<String>,
    q: Query<DeleteQuery>,
) -> Response {
    avvisa_se_indirizzo_vecchio(&s, &nome);
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    delete_project(State(s), chi, Path((implicita, nome)), q).await
}

pub async fn rename_project_implicito(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path(nome): Path<String>,
    req: Json<RenameRequest>,
) -> Response {
    avvisa_se_indirizzo_vecchio(&s, &nome);
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    rename_project(State(s), chi, Path((implicita, nome)), req).await
}

pub async fn duplicate_project_implicito(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path(nome): Path<String>,
    req: Json<RenameRequest>,
) -> Response {
    avvisa_se_indirizzo_vecchio(&s, &nome);
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    duplicate_project(State(s), chi, Path((implicita, nome)), req).await
}

/// Toglie dall'elenco i progetti delle aziende altrui, e contrassegna quelli
/// che restano a chi puo vederli comunque.
///
/// **Prima non c'era nessun filtro**: la scansione trovava le cartelle di
/// tutte le aziende e le serviva a chiunque fosse collegato, cioe uno
/// sviluppatore dell'azienda A vedeva — e poteva aprire — i progetti
/// dell'azienda B. Le cartelle per azienda sono nate il 07-10-2026 e il filtro
/// e nato lo stesso giorno: una separazione che si vede solo nel percorso non
/// e una separazione.
///
/// L'amministratore di piattaforma li vede **tutti**, contrassegnati
/// (decisione del maintainer, 07-10-2026): e il mestiere di chi fa assistenza,
/// e nasconderglieli lo costringerebbe a iscriversi ovunque.
///
/// Su un dispositivo non c'e `identita` e non ci sono aziende: li non si filtra
/// niente, come e sempre stato.
async fn marca_e_filtra_per_appartenenza(
    s: &AppState,
    chi: Option<crate::router::AuthUser>,
    entries: &mut Vec<ProjectListEntry>,
) {
    let piattaforma = chi.as_ref().is_some_and(|c| c.amministratore_piattaforma);
    let app = appartenenze_di(s, chi.as_ref()).await;
    if app.fuori_dal_modello {
        return; // dispositivo o admin sintetico: nessun filtro, come sempre
    }
    entries.retain_mut(|e| {
        match visibilita(e.azienda.as_deref(), &app.nomi, app.implicita, piattaforma) {
            Some(altra) => {
                e.altra_azienda = altra;
                true
            }
            None => false,
        }
    });
}

/// La regola, da sola: `None` = non si vede, `Some(altra)` = si vede, e
/// `altra` dice se va contrassegnato come di un'azienda non tua.
///
/// Funzione pura, cosi si prova senza alzare un server — stessa scelta di
/// `router::fonte_autenticazione`. Una regola di visibilita sepolta dentro un
/// handler e una regola che nessun test puo guardare.
/// `azienda` e `mie` vanno nella **stessa chiave**, e quale sia la sceglie il
/// chiamante: l'elenco ragiona per nome d'azienda (è quello che mostra),
/// l'indirizzo di un progetto per cartella (è quello che sta sul disco).
/// `None` è sempre l'azienda implicita.
pub fn visibilita(
    azienda: Option<&str>,
    mie: &[String],
    membro_implicita: bool,
    amministratore_piattaforma: bool,
) -> Option<bool> {
    let mia = match azienda {
        // Nessuna azienda = l'azienda implicita, cioe la radice stessa.
        None => membro_implicita,
        Some(nome) => mie.iter().any(|n| n == nome),
    };
    if mia {
        Some(false)
    } else if amministratore_piattaforma {
        Some(true)
    } else {
        None
    }
}

/// `POST /api/projects` — create a new project folder under `projects_root`,
/// optionally seeded from a template. Returns 409 if the folder exists.
pub async fn create_project(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Json(req): Json<CreateProjectRequest>,
) -> Response {
    let safe_name = match safe_project_name(&req.name) {
        Ok(n) => n,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };

    // Resolve the parent directory: the company's folder, or a chosen
    // absolute path that must stay inside `projects_root` (Q46).
    let parent_dir: PathBuf = match req.parent_path.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            let parent = PathBuf::from(p);
            if !parent.is_absolute() {
                return (
                    StatusCode::BAD_REQUEST,
                    "parent_path must be an absolute path",
                )
                    .into_response();
            }
            // Q46: il genitore deve ESISTERE e stare nella cartella dei progetti.
            // Prima qui c'era un `create_dir_all` su qualunque percorso assoluto:
            // un caller senza sessione poteva materializzare alberi di directory
            // ovunque il processo potesse scrivere.
            match dentro_radice(s.projects_root.as_ref(), &parent) {
                Ok(c) => c,
                Err(m) => {
                    return (StatusCode::BAD_REQUEST, format!("parent_path: {m}")).into_response()
                }
            }
        }
        None => match cartella_dell_azienda(&s, req.azienda_id).await {
            Ok(p) => p,
            Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
        },
    };

    // Il riferimento del progetto nuovo, **dal percorso vero** e non
    // dall'azienda che il richiedente ha nominato (22-10-2026).
    //
    // Prima un `parent_path` scritto a mano forzava il segmento a implicito
    // (`-`), e le tre conseguenze erano tutte sbagliate insieme:
    //
    // 1. il progetto nasceva **fisicamente nella cartella di un'altra
    //    azienda** — il controllo guardava solo la radice;
    // 2. il registro lo chiamava `-/<nome>` mentre `segmento_da_percorso`,
    //    guardando lo stesso percorso, avrebbe detto l'altra azienda: è
    //    esattamente il disallineamento chiave/percorso che `migra_chiavi`
    //    esiste per evitare, «un doppione nell'elenco e un indirizzo che non
    //    apre niente»;
    // 3. la quota veniva addebitata all'azienda **scelta** mentre lo spazio,
    //    che `spazio_di_azienda` conta per percorso, pesava su quella
    //    **proprietaria della cartella** — che non aveva chiesto niente.
    //
    // Il rimedio è un vincolo solo, e le chiude tutte e tre: la destinazione
    // deve stare dentro la cartella dell'azienda scelta. Allora segmento del
    // percorso e segmento dell'azienda coincidono **per costruzione**, e non
    // c'è più niente da tenere d'accordo.
    let segmento_azienda = segmento_dell_azienda(&s, req.azienda_id).await;
    let segmento = segmento_da_percorso(s.projects_root.as_ref(), &parent_dir.join(&safe_name));
    if segmento != segmento_azienda {
        return (
            StatusCode::BAD_REQUEST,
            format!(
                "parent_path: la destinazione sta in «{segmento}», l'azienda scelta è «{segmento_azienda}» —                  un progetto non può nascere nella cartella di un'altra azienda"
            ),
        )
            .into_response();
    }
    // **Si crea solo nella propria azienda** (28-10-2026).
    //
    // Questa rotta sta dietro `require_auth`, ma fino a oggi non guardava
    // **nessuna appartenenza**: chiunque fosse entrato poteva creare un
    // progetto in qualunque azienda nominasse. Con un'installazione a un
    // cliente non si vedeva; su un'istanza aperta a sconosciuti è il primo
    // gesto di un curioso, ed era anche l'unico modo di farsi un progetto
    // invisibile a sé stessi — `visibilita` poi lo nascondeva al suo stesso
    // autore.
    //
    // **404 e non 403**, come `risolvi_progetto` e per la stessa ragione: un
    // 403 confermerebbe che quell'azienda esiste. E con la **stessa
    // funzione**, non con una regola gemella: due regole da tenere d'accordo
    // è esattamente come è nato il buco che questa chiude.
    let chi = chi.map(|c| c.0);
    let appartenenze = appartenenze_di(&s, chi.as_ref()).await;
    if !appartenenze.fuori_dal_modello {
        let scelta = (segmento_azienda != crate::project_registry::AZIENDA_IMPLICITA)
            .then_some(segmento_azienda.as_str());
        let piattaforma = chi.as_ref().is_some_and(|c| c.amministratore_piattaforma);
        if visibilita(
            scelta,
            &appartenenze.cartelle,
            appartenenze.implicita,
            piattaforma,
        )
        .is_none()
        {
            return (StatusCode::NOT_FOUND, "project not found").into_response();
        }
    }

    let chiave = crate::project_registry::riferimento(&segmento, &safe_name);

    // **Quanti progetti in tutto**, prima dello spazio: è il tetto che una
    // persona sola incontra per primo (tre, su un'azienda personale), e
    // rifiutare per spazio quando il limite è il numero direbbe la cosa
    // sbagliata.
    if let Some(rifiuto) = rifiuta_se_troppi(&s, req.azienda_id).await {
        return rifiuto;
    }

    // **La quota, prima di scrivere.** Si rifiuta al limite, dopo aver
    // avvisato sopra la soglia: un progetto nuovo e cio che fa crescere lo
    // spazio, quindi e qui che si ferma. Quello che gia gira non si tocca —
    // lo storico continua a scrivere, perche fermarlo perderebbe dati
    // d'impianto (decisione del maintainer, 08-10-2026).
    if let Some(rifiuto) = rifiuta_se_piena(&s, req.azienda_id).await {
        return rifiuto;
    }

    // L'unicità vale **dentro l'azienda**, non in tutta l'installazione: due
    // aziende possono avere un «impianto» ciascuna, ed è tutto il punto delle
    // cartelle per azienda. Prima la chiave era il nome nudo e la seconda
    // azienda si sentiva dire «esiste già» per un progetto che non vedeva.
    if s.known_projects.get_path(&chiave).await.is_some() {
        return (StatusCode::CONFLICT, "project already exists").into_response();
    }
    let target = parent_dir.join(&safe_name);
    if tokio::fs::try_exists(&target).await.unwrap_or(false) {
        return (StatusCode::CONFLICT, "project already exists").into_response();
    }

    if let Err(e) = tokio::fs::create_dir_all(&target).await {
        warn!("create_project: mkdir {}: {e}", target.display());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot create project dir",
        )
            .into_response();
    }

    match req.template.as_deref().filter(|t| !t.is_empty()) {
        Some(template_id) => {
            let source = s.templates_root.join(template_id);
            if !tokio::fs::try_exists(&source).await.unwrap_or(false) {
                let _ = tokio::fs::remove_dir_all(&target).await;
                return (StatusCode::NOT_FOUND, "template not found").into_response();
            }
            // Recursive copy, skipping `template.yaml` (metadata-only).
            if let Err(e) = copy_dir_all(&source, &target, &["template.yaml"]).await {
                warn!("create_project: copy template: {e}");
                let _ = tokio::fs::remove_dir_all(&target).await;
                return (StatusCode::INTERNAL_SERVER_ERROR, "copy template failed").into_response();
            }
            // Update meta.name in the copied project.yaml to match the user's
            // chosen name instead of the template's internal id.
            let yaml_path = target.join("project.yaml");
            // Q30: due leggi-modifica-scrivi **consecutivi** sullo stesso file,
            // il nome e poi il timbro. Il lock sta attorno a entrambi, non
            // dentro ciascuno.
            //
            // Detto onestamente: qui una corsa non è stata misurata, e non è
            // nemmeno facile — `target` è una directory appena creata, di cui
            // nessun altro conosce il percorso. Il lock c'è perché la regola
            // «ogni leggi-modifica-scrivi su un project.yaml passa da
            // project_write_lock» non abbia eccezioni da ricordare: una
            // invariante con eccezioni non la verifica nessuno.
            let _scrittura = s.project_write_lock.lock().await;
            match patch_project_name(&yaml_path, &safe_name).await {
                Ok(()) => {}
                Err(e) => {
                    warn!("create_project: patch meta.name: {e}");
                    // Non-fatal — project is usable, name just stays as template id.
                }
            }
            // A project made from a template is a new plant: the template's
            // own id (if it has one) must never travel to two projects.
            if let Err(e) = patch_plant_id(&yaml_path, Some(&new_plant_id())).await {
                warn!("create_project: patch meta.plant_id: {e}");
            }
            // Il progetto lo produce questo runtime, adesso: senza il timbro
            // l'IDE lo segnalerebbe «da aggiornare» appena creato. Non fatale
            // per lo stesso motivo del nome: un avviso di troppo è meglio di un
            // progetto non creato.
            if let Err(e) = stamp_saved_by(&yaml_path).await {
                warn!("create_project: timbro saved_by: {e}");
            }
            // Q58: gli indirizzi sono quelli dell'esempio. Il runtime non li
            // userà finché l'utente non conferma dalla scheda Sorgenti.
            if let Err(e) = segna_sorgenti_da_rivedere(&yaml_path).await {
                warn!("create_project: flag sorgenti_da_rivedere: {e}");
            }
            info!(name = %safe_name, template = template_id, "project created from template");
            // T-72: ogni progetto nasce con una pagina di boot, anche da template
            // (i template nel repo non la portano: la mette il runtime).
            if let Err(e) = crate::boot::semina(&target, false).await {
                warn!("create_project: pagina di boot: {e}");
            }
        }
        None => {
            // Write a minimal project.yaml so the welcome list sees it.
            let mut project = Project {
                meta: ProjectMeta {
                    name: safe_name.clone(),
                    version: "0.1.0".into(),
                    // A new project is a new plant (27-11-2026).
                    plant_id: Some(new_plant_id()),
                },
                types: vec![],
                tags: vec![],
                // Progetto vuoto: sorgenti non ce ne sono, niente da rivedere.
                sorgenti_da_rivedere: false,
                impostazione_iniziale: req.impostazione_iniziale,
                sources: vec![],
                alarms: vec![],
                functions: vec![],
                custom_symbols: vec![],
                simboli: vec![],
                datastores: vec![default_datastore()],
                global_scripts: vec![],
                notifications: None,
                ldap: None,
                reports: Vec::new(),
                energy: None,
                saved_by: None,
                languages: lingua_iniziale(req.lang.as_deref()),
                page_layout: None,
                pannello: None,
                control_panel: None,
                last_device: None,
                symbol_style: None,
                object_style: None,
                ai: None,
                target: req.target.clone(),
                auto_backup_interval_minutes: None,
                auto_backup_retention: None,
                ritenzione_ora: None,
                tag_renames: Vec::new(),
            };
            let yaml = match project.stamp_and_serialize() {
                Ok(y) => y,
                Err(e) => {
                    warn!("create_project: serialize: {e}");
                    return (StatusCode::INTERNAL_SERVER_ERROR, "serialize failed").into_response();
                }
            };
            if let Err(e) = tokio::fs::write(target.join("project.yaml"), yaml).await {
                warn!("create_project: write project.yaml: {e}");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "write project.yaml failed",
                )
                    .into_response();
            }
            info!(name = %safe_name, "project created (empty)");
            // T-72: una pagina di boot e una sinottica vuota, subito.
            let seminate = if req.impostazione_iniziale {
                crate::boot::semina_impostata(&target, &project.languages.default).await
            } else {
                crate::boot::semina(&target, true).await
            };
            if let Err(e) = seminate {
                warn!("create_project: pagine iniziali: {e}");
            }
        }
    }

    // Every created project — root-scoped or at a custom parent_path — enters
    // the known-projects registry, so the "recent projects" list picks it up
    // immediately (not just custom-path ones).
    s.known_projects.touch(&chiave, &target).await;

    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "name": safe_name, "riferimento": chiave })),
    )
        .into_response()
}

/// `POST /api/projects/:name/open` — switch the runtime's active project.
/// Loads `project.yaml`, populates TagDb (clear + populate), reloads
/// AlarmDb / supervisor / functions registry, swaps AuthState to the new
/// `users.yaml`. **Invalidates all current session tokens** — clients
/// must re-login.
/// Applies an already-loaded `Project` to the live runtime pieces: seeds
/// derived tags, populates `TagDb`, initialises the datastore registry,
/// swaps the historian to the project's SQLite store, loads alarms (with
/// the journal→SQLite wiring), resolves MQTT client ids
/// (`resolve_mqtt_client_ids`), reloads the source supervisor, and
/// populates the function registry.
///
/// Does **not** start notification/global-script services — those need an
/// `AppState` that doesn't exist yet at one of the two call sites (see
/// below) — so it returns `(notifications, global_scripts)` for the
/// caller to start once it can.
///
/// Shared by `open_project` (this file — HTTP handler, `AppState` already
/// built) and the boot-time project auto-open in `runtime/src/main.rs`
/// (runs *before* `AppState` exists, on the individual pieces that later
/// get assembled into it). Before this function existed the two paths
/// hand-copied each other, and a step added to one and not the other
/// stayed invisible until it was needed — the historian/notifications
/// wiring and, most recently, MQTT client id resolution all went missing
/// this way in turn. One function, one place to add the next step.
#[allow(clippy::too_many_arguments)]
/// Mappa tag→scaling lineare dai `TagDef` che definiscono tutti e quattro i
/// campi raw/eng (F1). Riusata da open/import/PUT-tags per tenere allineata
/// la mappa in `TagDb` a ogni modifica delle variabili.
pub(crate) fn build_tag_scales(
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> std::collections::HashMap<String, hmi_core::LinearScale> {
    let scala = |raw_min, raw_max, eng_min, eng_max| match (raw_min, raw_max, eng_min, eng_max) {
        (Some(raw_min), Some(raw_max), Some(eng_min), Some(eng_max)) if raw_max != raw_min => {
            Some(hmi_core::LinearScale {
                raw_min,
                raw_max,
                eng_min,
                eng_max,
            })
        }
        _ => None,
    };
    let mut out = std::collections::HashMap::new();
    for t in tags {
        // Fase 1b: per un'istanza la scala è **della foglia**, e viene dal
        // membro del tipo — così due istanze dello stesso tipo la ereditano
        // senza ripeterla.
        for f in foglie_di(t, types) {
            if let Some(m) = &f.membro {
                if let Some(s) = scala(m.raw_min, m.raw_max, m.eng_min, m.eng_max) {
                    out.insert(f.percorso.clone(), s);
                }
            }
        }
        if let Some(s) = scala(t.raw_min, t.raw_max, t.eng_min, t.eng_max) {
            out.insert(t.id.clone(), s);
        }
    }
    out
}

/// Le foglie di un tag: vuoto per un tag piatto, l'albero del tipo per
/// un'istanza. Un tipo malformato non blocca il runtime (lo dice il
/// validatore): si tratta il tag come se non avesse forma.
pub(crate) fn foglie_di(
    t: &hmi_core::TagDef,
    types: &[hmi_core::TypeDef],
) -> Vec<hmi_core::Foglia> {
    match hmi_core::Forma::da_tag(t, types) {
        Ok(Some(f)) => f.foglie(&t.id, types),
        _ => Vec::new(),
    }
}

/// Mappa tag→ruolo minimo di scrittura (F3.1), stessi punti di refresh
/// di `build_tag_scales`. La regola sta in `hmi_core` dal 04-11-2026, perché
/// la legge anche il pannello LVGL per il lucchetto.
pub(crate) fn build_tag_write_roles(
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> std::collections::HashMap<String, String> {
    hmi_core::soglie_di_scrittura(tags, types)
}

/// Mappa tag→`data_type` dichiarato (Q27), stessi punti di refresh di
/// `build_tag_scales`. Tutti i tag ci finiscono: il default serde è "float".
pub(crate) fn build_tag_data_types(
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for t in tags {
        // Per un'istanza il tipo è quello **della foglia**: è la foglia che
        // si scrive, ed è il suo tipo a dover reggere la coercizione.
        let foglie = foglie_di(t, types);
        if foglie.is_empty() {
            out.insert(t.id.clone(), t.data_type.clone());
        } else {
            for f in foglie {
                out.insert(f.percorso, f.tipo.nome());
            }
        }
    }
    out
}

/// Le radici composite e la loro forma, per il `TagDb` (Fase 1b).
pub(crate) fn build_forme(
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> std::collections::HashMap<String, hmi_core::Forma> {
    let mut out = std::collections::HashMap::new();
    for t in tags {
        match hmi_core::Forma::da_tag(t, types) {
            Ok(Some(f)) => {
                out.insert(t.id.clone(), f);
            }
            Ok(None) => {}
            Err(e) => warn!(tag = %t.id, "forma non valida, il tag resta scalare: {e}"),
        }
    }
    out
}

/// Il nome del tipo di ogni radice **struttura** (Fase 4d): `motore1` →
/// `Motore`. Stessi punti di refresh di `build_forme`, con cui va a braccetto.
///
/// Solo le strutture: un `array:` di scalari è una radice composita ma non ha
/// un tipo da pubblicare, e un `type_ref` che `build_forme` ha scartato
/// (ciclo, tipo inesistente) non deve comparire qui — altrimenti il server
/// proverebbe a pubblicare il `DataType` di una forma che non esiste.
pub(crate) fn build_tipi_struttura(
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> std::collections::HashMap<String, String> {
    let forme = build_forme(tags, types);
    tags.iter()
        .filter(|t| matches!(forme.get(&t.id), Some(hmi_core::Forma::Struttura(_))))
        .filter_map(|t| t.type_ref.clone().map(|r| (t.id.clone(), r)))
        .collect()
}

/// Insieme dei tag calcolati (`TagDef::is_computed`, T-69), stessi punti di
/// refresh di `build_tag_scales`. `write_tag` li rifiuta in scrittura.
pub(crate) fn build_computed_tags(tags: &[hmi_core::TagDef]) -> std::collections::HashSet<String> {
    tags.iter()
        .filter(|t| t.is_computed())
        .map(|t| t.id.clone())
        .collect()
}

/// Coppie `(tag_id, GeneratorSpec)` dei generatori attivi, stessi punti di
/// refresh di `build_tag_scales`. Letta dal supervisor a tick fisso in
/// `hmi-runtime::main`.
pub(crate) fn build_generator_tags(
    tags: &[hmi_core::TagDef],
) -> Vec<(String, hmi_core::GeneratorSpec)> {
    tags.iter()
        .filter_map(|t| {
            t.generator
                .as_ref()
                .filter(|g| g.enabled)
                .map(|g| (t.id.clone(), g.clone()))
        })
        .collect()
}

/// Installa nel `TagDb` e nei registri **tutto** ciò che deriva da
/// `project.tags`, in un posto solo (Fase 0d del piano tag).
///
/// Fino al 22-09-2026 lo facevano sei siti a mano — apertura del progetto,
/// `PUT /api/project/tags`, import CSV, import zip, ricarica da git, chiusura
/// — e divergevano: la ricarica da git non aggiornava scale, tipi e ruoli di
/// scrittura e non toglieva i tag spariti; l'import CSV non aggiornava scale,
/// tipi e ruoli. Un progetto deployato via git con una scala nuova continuava
/// a mostrare il valore grezzo finché qualcuno non riavviava.
///
/// Cosa fa, sempre nello stesso ordine: semina i tag nuovi (valore iniziale
/// del tipo, qualità Uncertain — «non ancora letto»), toglie quelli che non
/// esistono più, poi tag calcolati, generatori, scale, ruoli di scrittura,
/// tipi e insieme dei tag calcolati. Con `tags` vuoto azzera tutto: è la
/// chiusura del progetto. Ritorna (seminati, tolti).
pub async fn apply_tags(
    db: &TagDb,
    derived_tags: &DerivedTagsRegistry,
    generator_tags: &GeneratorTagsRegistry,
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) -> (usize, usize) {
    let prima = db.snapshot().await;
    let attuali: std::collections::HashSet<String> = prima.keys().cloned().collect();
    let nuovi: std::collections::HashSet<&str> = tags.iter().map(|t| t.id.as_str()).collect();
    // Le forme PRIMA della semina (Fase 1b): un'istanza nasce col valore
    // composito, e `set` deve già sapere che `motore1` è una radice.
    let forme = build_forme(tags, types);
    db.set_forme(forme.clone()).await;
    db.set_tipi_struttura(build_tipi_struttura(tags, types))
        .await;
    let mut seminati = 0;
    for t in tags.iter().filter(|t| !attuali.contains(&t.id)) {
        let iniziale = match forme.get(&t.id) {
            Some(f) => f.valore_iniziale(),
            None => t.initial_value(),
        };
        db.semina(t.id.clone(), iniziale).await;
        seminati += 1;
    }
    // Un'istanza che c'era GIÀ ma la cui forma è cambiata: aggiungere un
    // membro a un tipo deve far comparire la foglia nuova su tutte le
    // istanze, senza azzerare quelle che un PLC sta scrivendo. Senza questo
    // la foglia restava invisibile fino al riavvio — misurato il 22-09-2026
    // con un import CSV che aggiungeva un membro a `Motore`.
    for t in tags.iter().filter(|t| attuali.contains(&t.id)) {
        let (Some(forma), Some(stato)) = (forme.get(&t.id), prima.get(&t.id)) else {
            continue;
        };
        let riconciliato = forma.riconcilia(&stato.value);
        // Solo se cambia davvero: `apply_tags` gira a ogni salvataggio, e un
        // `set` inutile è un aggiornamento WebSocket a tutti i client.
        if riconciliato != stato.value {
            db.set(t.id.clone(), riconciliato, stato.quality.clone())
                .await;
        }
    }
    let mut tolti = 0;
    for id in attuali.iter().filter(|id| !nuovi.contains(id.as_str())) {
        db.remove(id).await;
        tolti += 1;
    }
    *derived_tags.write().await = tags
        .iter()
        .filter_map(|t| t.expression.as_ref().map(|e| (t.id.clone(), e.clone())))
        .collect();
    *generator_tags.write().await = build_generator_tags(tags);
    db.set_scales(build_tag_scales(tags, types)).await;
    db.set_write_roles(build_tag_write_roles(tags, types)).await;
    db.set_data_types(build_tag_data_types(tags, types)).await;
    db.set_computed_tags(build_computed_tags(tags)).await;
    crate::persistent_values::set_tags(tags).await;
    (seminati, tolti)
}

/// Retires the history registry of the project that goes: it writes the
/// samples that wait in the queue, then it stops the recorder. The queue
/// lives in the store of the project that goes, and after this nobody looks
/// at it (27-10-2026 for the change of project, 13-12-2026 for the close).
async fn retire_registry(registry: &RegistryCell) {
    if let Some(vecchio) = registry.read().await.as_ref() {
        let quanti = vecchio.svuota().await;
        if quanti > 0 {
            info!(
                samples = quanti,
                "history: queue written before the registry stops"
            );
        }
        vecchio.chiudi();
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn apply_loaded_project(
    project_dir: &StdPath,
    mut project: Project,
    db: &Arc<TagDb>,
    registry: &RegistryCell,
    historian: &Arc<Historian>,
    alarms: &Arc<AlarmDb>,
    supervisor: &Arc<SourceSupervisor>,
    derived_tags: &DerivedTagsRegistry,
    generator_tags: &GeneratorTagsRegistry,
    functions: &FunctionsRegistry,
    config_dir: &StdPath,
    instance_id: &str,
    // Un'istanza IDE non registra dati (26-09-2026, maintainer: «perché l'IDE
    // debba registrare dati? è solo un IDE»): niente campioni e niente
    // eventi d'allarme sul disco del progetto. Il buffer in RAM dei grafici
    // dal vivo resta.
    ide_only: bool,
) -> (Option<NotificationConfig>, Vec<GlobalScriptDef>) {
    info!(
        name = %project.meta.name,
        tags = project.tags.len(),
        alarms = project.alarms.len(),
        functions = project.functions.len(),
        "project opened",
    );
    apply_tags(
        db,
        derived_tags,
        generator_tags,
        &project.tags,
        &project.types,
    )
    .await;
    // The persistent tags get their saved values back, before sources and
    // scripts start (05-12-2026). Not on an IDE instance: there the project is
    // the design, and the values live on the device.
    if !ide_only {
        crate::persistent_values::start(
            db.clone(),
            project_dir,
            &project.tags,
            &project.tag_renames,
        )
        .await;
        // The energy of the plant (05-12-2026): after the persistent values, so
        // the first totals read the tags as they are.
        crate::energy::start(db.clone(), project_dir, &project).await;
    }
    // Init datastore registry before consuming the project fields.
    // Il registro di prima si ferma: senza, il suo registratore restava vivo e
    // i registratori si accumulavano a ogni apertura.
    retire_registry(registry).await;
    match DatastoreRegistry::from_project(&project, project_dir).await {
        Ok(Some(reg)) => {
            // The history follows the tag renames before the first sample
            // and before the RAM ring loads from it (plan
            // `2026-11-27-cambio-di-nome-del-progetto`, part C).
            reg.apply_tag_renames(&project.tag_renames).await;
            if !ide_only {
                reg.clone().spawn_recorder(db.clone());
            }
            info!(
                backends = project.datastores.len(),
                "datastore registry initialised"
            );
            *registry.write().await = Some(reg);
        }
        Ok(None) => {
            *registry.write().await = None;
        }
        Err(e) => {
            warn!("apply_loaded_project: datastore registry init failed: {e:#}");
            *registry.write().await = None;
        }
    }
    // Swap the global historian's SQLite to this project's primary store.
    // All history reads/writes now go to <project>/history/historian.db.
    {
        let hist_store = registry
            .read()
            .await
            .as_ref()
            .and_then(|r| r.primary_sqlite_store());
        historian.swap_store(hist_store).await;
    }
    // `load` chiude come interrotte le righe ancora aperte e le passa al
    // callback attuale, cioè allo store del progetto a cui appartenevano: va
    // chiamato **prima** di agganciare quello nuovo.
    alarms
        .carica(project.alarms, Some(project_dir.to_path_buf()))
        .await;
    // Lo storico allarmi → SQLite, se c'è uno store.
    //
    // **Uno scrittore solo** (25-09-2026): dalla stessa data ogni scatto
    // riscrive la sua riga più volte (scatto, conferma, rientro), e con un
    // `tokio::spawn` per riga l'aggiornamento poteva arrivare prima
    // dell'inserimento. Un canale e un task ne tengono l'ordine; sostituendo
    // il callback il canale si chiude e il task finisce dopo aver scritto
    // ciò che aveva in coda.
    if ide_only {
        // Nell'IDE gli allarmi si valutano (li mostra l'editor), ma il loro
        // storico non si scrive: non sono eventi d'impianto.
        alarms.clear_journal_callback().await;
    } else if let Some(store) = historian.sqlite_store().await {
        // The rows a previous run left open are resumed first, in silence
        // (30-11-2026, plan `2026-11-30-allarmi-che-sopravvivono-al-riavvio.md`):
        // an alarm still active after a restart keeps its row and sends no new
        // notification. `carica` has already resumed what it kept in memory.
        let resumed = alarms
            .resume_from_journal(store.open_alarm_events().await)
            .await;
        if !resumed.is_empty() {
            info!(
                count = resumed.len(),
                "alarm history: open rows resumed from the previous run"
            );
        }
        // Ciò che una caduta ha lasciato aperto si chiude come interrotto,
        // prima che gli allarmi di questo giro comincino a scrivere — tranne
        // gli scatti che `carica` ha appena ripreso, ancora in corso.
        let vive = alarms.eventi_aperti().await;
        let chiuse = store
            .chiudi_eventi_interrotti(hmi_core::now_ms(), &vive)
            .await;
        if chiuse > 0 {
            info!(
                chiuse,
                "storico allarmi: righe rimaste aperte chiuse come interrotte"
            );
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<hmi_core::AlarmEvent>();
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                store.upsert_alarm_event(&ev).await;
            }
        });
        alarms
            .set_journal_callback(move |ev| {
                let _ = tx.send(ev);
            })
            .await;
    } else {
        alarms.clear_journal_callback().await;
    }
    // The inhibit tags as they are now (18-12-2026): `carica` emptied their
    // cache. After the resume and the journal callback, so a suppression
    // closes its row in the store.
    alarms.seed_inhibit_values(db).await;
    resolve_mqtt_client_ids(
        &project.meta.name,
        &mut project.sources,
        config_dir,
        instance_id,
    );
    // Q58: un progetto nato da un template porta gli indirizzi dell'esempio.
    // Finché una persona non li ha guardati, non ci si collega — e lo si dice,
    // perché un silenzio qui sembrerebbe un guasto.
    if project.sorgenti_da_rivedere {
        let quante = project.sources.len();
        supervisor.reload(vec![]).await;
        info!(
            progetto = %project.meta.name,
            sorgenti = quante,
            "sorgenti NON avviate: il progetto viene da un template e gli indirizzi \
             non li ha ancora confermati nessuno — nell'IDE, Comunicazione: controllarli, \
             «Salva», e deploy"
        );
    } else {
        supervisor.reload(project.sources).await;
    }
    {
        let mut map = functions.write().await;
        for f in project.functions {
            map.insert(f.name.clone(), f);
        }
    }
    (project.notifications, project.global_scripts)
}

pub async fn open_project(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path((azienda, nome)): Path<(String, String)>,
) -> Response {
    // Un solo cambio-progetto alla volta: vedi `AppState::project_switch_lock`.
    let _switch = s.project_switch_lock.lock().await;
    let p = match risolvi_progetto(&s, chi.as_ref().map(|e| &e.0), &azienda, &nome).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (safe_name, chiave, project_dir) = (p.nome, p.chiave, p.dir);
    if !tokio::fs::try_exists(&project_dir).await.unwrap_or(false) {
        return (StatusCode::NOT_FOUND, "project not found").into_response();
    }
    if crate::archivio::e_archiviato(&project_dir) {
        return (
            StatusCode::CONFLICT,
            "il progetto è archiviato: ripristinalo per aprirlo",
        )
            .into_response();
    }
    if crate::trash::is_trashed(&project_dir) {
        return (
            StatusCode::CONFLICT,
            "the project is in the trash: restore it to open it",
        )
            .into_response();
    }
    crate::remote::drop_on_project_change(&s).await;
    {
        // Q30: la migrazione riscrive project.yaml (il percorso SQLite di
        // default) con un leggi-modifica-scrivi. Tiene già
        // `project_switch_lock`: l'ordine è switch → write, ed è quello
        // giusto — vedi `AppState::project_write_lock`.
        let _scrittura = s.project_write_lock.lock().await;
        migrate_legacy_project_dirs(&project_dir);
        if let Some(n) = migra_segreti_se_serve(&project_dir) {
            s.audit.log(
                "project.change",
                None,
                serde_json::json!({"what": "secrets_migrated", "count": n}),
            );
        }
    }

    // Read seed from env so newly-opened projects without a users.yaml
    // get bootstrapped with admin/etc. — same flow as the legacy
    // single-project boot.
    let seed = build_seed_accounts();

    // 1. Load the new project FIRST — if it's invalid, leave the current
    //    state untouched and return an error without disrupting the operator.
    let mut project = match Project::load(&project_dir) {
        Ok(p) => p,
        Err(e) => {
            warn!("open_project: project.yaml missing or invalid: {e:#}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project parse error: {e:#}"),
            )
                .into_response();
        }
    };
    // Il registro riparte da qui (07-11-2026, collaudo sul TC620): dopo un
    // deploy le righe del progetto vecchio e del nuovo erano mescolate. Solo
    // dopo che il progetto nuovo si è caricato: un deploy rifiutato lascia il
    // registro com'era, con l'errore che spiega perché.
    s.logs.svuota();
    // `registro_riparte`: l'IDE che segue questo registro, vedendolo, svuota il
    // suo elenco (`ws/versaLog.ts`).
    info!(
        progetto = %project.meta.name,
        registro_riparte = true,
        "— progetto aperto: il registro riparte da qui —"
    );
    // Retroactively add the per-project default datastore for legacy projects
    // that were created before this field existed (datastores: []).
    // This ensures every project records history into its own history/
    // directory instead of the shared global historian.
    if project.datastores.is_empty() {
        project.datastores.push(default_datastore());
        // Solo in memoria: **aprire un progetto non deve modificarlo.**
        //
        // Prima qui si riscriveva `project.yaml`, e quella riscrittura passava
        // fuori da `patch_project`: si portava via le sorgenti che questa versione
        // non sa leggere e le chiavi di primo livello sconosciute, all'apertura e
        // senza che nessuno avesse chiesto un salvataggio. Verificato con
        // `scripts/check_project_write_safety.sh`, che ha colto proprio questo.
        //
        // Il runtime funziona identico: la registry dei datastore si costruisce
        // dal progetto in memoria. Il file si aggiorna al primo salvataggio vero,
        // che è il momento in cui l'utente si aspetta che cambi.
        info!(name = %project.meta.name, "default datastore iniettato in memoria (file non modificato)");
    }

    // 2. Project is valid — clear the current runtime state.
    // Stop sources FIRST so no plugin can write to TagDb after we clear it.
    // reload(vec![]) waits up to 2 s per source for clean shutdown.
    s.supervisor.reload(vec![]).await;
    // Stop any running global scripts before clearing tag state.
    if let Some(sc) = s.script_supervisor.write().await.take() {
        sc.stop();
    }
    if let Some(ns) = s.notification_supervisor.write().await.take() {
        ns.stop();
    }
    crate::telegram::stop_sender(&s).await;
    // The last values of the persistent tags, before the tags go (05-12-2026).
    crate::persistent_values::stop().await;
    crate::energy::stop().await;
    s.db.clear().await;
    s.historian.clear().await;
    // Messo da parte, non buttato: se si riapre lo stesso progetto (un deploy
    // fa chiudi → sostituisci → riapri) gli allarmi riprendono il loro stato.
    s.alarms.chiudi().await;
    s.functions.write().await.clear();
    s.derived_tags.write().await.clear();
    s.generator_tags.write().await.clear();
    s.recipe_log.write().await.clear();

    // Point the OPC-UA plugin at this project's PKI dir so cert + key
    // travel with the project (back up + restore included).
    s.supervisor
        .set_pki_root(project_dir.join("opcua-pki"))
        .await;

    // 3. Apply the new project.
    // La tabella lingue serve alle notifiche e `apply_loaded_project` consuma
    // `project`: si copia prima.
    let languages = project.languages.clone();
    let (notifications, global_scripts) = apply_loaded_project(
        &project_dir,
        project,
        &s.db,
        &s.registry,
        &s.historian,
        &s.alarms,
        &s.supervisor,
        &s.derived_tags,
        &s.generator_tags,
        &s.functions,
        &s.config_dir,
        &s.instance_id,
        s.ide_only,
    )
    .await;
    start_project_services(&s, notifications, global_scripts, languages).await;

    // 4. Swap auth store. Drops all sessions → forces re-login.
    if let Err(e) = s
        .auth
        .swap_store(project_dir.join("users.yaml"), seed)
        .await
    {
        warn!("open_project: swap_store failed: {e:#}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("auth swap failed: {e}"),
        )
            .into_response();
    }

    // 4. Mark the project as active and persist the choice so the runtime
    //    reopens it after a plain restart (single-project model).
    let marker = s.projects_root.join(".active-project");
    if let Err(e) = tokio::fs::write(&marker, project_dir.to_string_lossy().as_bytes()).await {
        warn!("open_project: could not write .active-project marker: {e}");
    }
    *s.project_dir.write().await = Some(project_dir.clone());
    *s.aperto_da.lock().unwrap() = chi
        .as_ref()
        .map(|e| e.0.username.clone())
        .filter(|u| !u.is_empty());

    // Progetto diverso da quello di prima: chi ne sta disegnando una pagina
    // deve ricominciare da capo (Q20).
    //
    // **Dopo** la riga qui sopra, non prima. Il segnale non si limita a
    // svegliare i viewer: pubblica anche quale motore il progetto vuole a
    // schermo (Q25), e per farlo legge `project_dir`. Segnalando prima, quel
    // pezzo leggeva la directory *precedente* — su un dispositivo appena
    // installato `None`, e non pubblicava niente.
    //
    // Effetto misurato sul WP630 il 2026-08-28: si caricava un progetto LVGL e
    // il pannello restava sulla schermata di prima. Nessun errore: il file
    // la commutazione dello schermo semplicemente non partiva.
    crate::router::signal_project_changed(&s, "open");

    // Every successful open — not just creation — refreshes last_opened_ms,
    // which is what makes this a "recent projects" list rather than just a
    // "created projects" list.
    s.known_projects.touch(&chiave, &project_dir).await;

    // `must_login` solo quando le credenziali sono quelle del PROGETTO.
    //
    // Aprire un progetto fa `swap_store`, che azzera le sessioni di
    // `hmi-auth` — ed e giusto, perche cambiando progetto cambia l'elenco di
    // chi puo entrare. Ma la sessione di chi usa l'IDE vive nell'archivio
    // dell'INSTALLAZIONE, che con il progetto non c'entra: dichiararla
    // scaduta era falso, e il maintainer si e trovato a riautenticarsi
    // all'apertura di ogni progetto, con una sessione appena creata
    // (07-10-2026).
    let deve_riautenticarsi = crate::router::fonte_auth_corrente(&s).await
        == crate::router::FonteAutenticazione::Progetto;

    Json(OpenProjectResponse {
        name: safe_name,
        must_login: deve_riautenticarsi,
    })
    .into_response()
}

/// `POST /api/projects/close` — close the active project.
/// Drops TagDb / AlarmDb / supervisor sources / functions / auth.
///
/// **A progetto chiuso nessun token vale e nessun login riesce.** Ma dal
/// 22-10-2026 utenti e sessioni sono *messi da parte*, non buttati: se si
/// riapre lo **stesso** progetto — che è ciò che fa ogni deploy — chi non è
/// cambiato ritrova la sua sessione. Prima no, e il filtro di `swap_store`
/// non entrava mai in funzione perché non c'era più niente da filtrare: si
/// restava scollegati dopo ogni deploy, con l'interfaccia che non lo diceva.
pub async fn close_project(State(s): State<AppState>) -> Response {
    // **Dietro il gateway un progetto non si chiude.**
    //
    // Il container *e'* il progetto: nasce con `--project /progetto` e non ne
    // apre mai un altro. Chiuderlo lo lascia acceso e **vuoto**, e chi rientra
    // su quell'indirizzo trova «nessun progetto» su un progetto che esiste
    // benissimo — succedeva dopo un logout, visto il 12-10-2026 su
    // `/p/-/CasaDemo/`. Non c'e' nemmeno niente da guadagnare: per
    // lasciare un progetto nel cloud si va via dall'indirizzo, e il container
    // si spegne da se' quando non lo guarda piu' nessuno.
    //
    // Qui e non solo nel browser perche' il browser non e' l'unico che puo'
    // chiamare: un 409 che spiega e' meglio di un container che resta buono a
    // niente finche' qualcuno non lo spegne a mano.
    if s.segreto_gateway.is_some() {
        return (
            StatusCode::CONFLICT,
            "questo processo serve un progetto solo: chiuderlo lo lascerebbe acceso e vuoto",
        )
            .into_response();
    }
    let _switch = s.project_switch_lock.lock().await;
    crate::remote::drop_on_project_change(&s).await;
    // Check there's something to close.
    if active_dir(&s).await.is_err() {
        return (StatusCode::NO_CONTENT, ()).into_response();
    }
    s.supervisor.reload(vec![]).await;
    if let Some(sc) = s.script_supervisor.write().await.take() {
        sc.stop();
    }
    if let Some(ns) = s.notification_supervisor.write().await.take() {
        ns.stop();
    }
    crate::telegram::stop_sender(&s).await;
    // The last values of the persistent tags, before the tags go (05-12-2026).
    crate::persistent_values::stop().await;
    crate::energy::stop().await;
    s.db.clear().await;
    // Nessun tag: azzera scale, ruoli, tipi, calcolati, derivati e generatori.
    apply_tags(&s.db, &s.derived_tags, &s.generator_tags, &[], &[]).await;
    s.historian.swap_store(None).await; // RAM-only between projects
                                        // Messo da parte, non buttato: se si riapre lo stesso progetto (un deploy
                                        // fa chiudi → sostituisci → riapri) gli allarmi riprendono il loro stato.
    s.alarms.chiudi().await;
    s.functions.write().await.clear();
    s.recipe_log.write().await.clear();
    // The queue first, then the stop (13-12-2026): until then the close
    // stopped the registry only, and lost the samples of the last seconds.
    retire_registry(&s.registry).await;
    *s.registry.write().await = None;
    // `chiudi()` e non `clear()`: stesso idioma di `s.alarms.chiudi()` qui
    // sopra — «messo da parte, non buttato».
    s.auth.chiudi().await;
    *s.project_dir.write().await = None;
    *s.aperto_da.lock().unwrap() = None;
    info!("project closed");
    StatusCode::NO_CONTENT.into_response()
}

// ── Delete / Rename / Duplicate ───────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct RenameRequest {
    pub new_name: String,
    /// Duplicating only: what to do with the repository of a project that is
    /// one (21-11-2026). Absent on a repository = a new repository, the safe
    /// one: the copy can no longer push to the original's remote.
    #[serde(default)]
    pub git: Option<crate::git_deploy::CopyRepository>,
    /// Duplicating only (27-11-2026): the copy is another plant. It gets a
    /// new `meta.plant_id`, and `history/` and `backups/` are not copied.
    /// Absent or false = a copy of the same plant: the id stays the same, so
    /// a deploy of the copy over the original keeps history and users.
    #[serde(default)]
    pub new_plant: bool,
}

/// What «Save as» does not copy when the copy is another plant: the data of
/// the plant, not of the project. The legacy hidden names are here too.
const PLANT_DATA_DIRS: &[&str] = &["history", "backups", ".history", ".bak"];

/// A project's directory is "external" when it doesn't live directly under
/// `projects_root` (i.e. it was created at a maintainer-chosen custom
/// `parent_path`). Derived from the path rather than stored, so there's
/// nothing to keep in sync.
fn is_external(dir: &StdPath, root: &StdPath) -> bool {
    // `starts_with` e non «il genitore e la radice», dal 07-10-2026: con i
    // progetti sotto la cartella dell'azienda — `<radice>/<azienda>/<nome>` —
    // il genitore non e piu la radice, e la vecchia regola avrebbe dichiarato
    // **esterni tutti i progetti di ogni azienda**. Non un errore cosmetico:
    // «esterno» governa la cancellazione (toglie solo dal registro e lascia i
    // file), la rinomina (non muove la cartella) e la duplicazione (accanto
    // all'originale). Tutti e tre avrebbero cambiato comportamento in silenzio.
    //
    // Esterno resta quello che e sempre stato: un progetto registrato che vive
    // FUORI dalla radice dei progetti, creato prima che Q46 lo impedisse.
    !dir.starts_with(root)
}

/// La cartella in cui va un progetto di quell'azienda, creandola se manca.
///
/// L'azienda **implicita** ha la cartella vuota, cioe la radice stessa: su
/// un'installazione che esisteva gia i progetti restano dove sono, e le
/// aziende nuove nascono in sottocartelle accanto a loro. Una migrazione che
/// non muove dati e una migrazione che non puo perderli.
///
/// Senza `azienda_id` si usa la radice, che e il comportamento di sempre.
/// Lo spazio di una cartella, diviso fra **storico** e tutto il resto.
///
/// Ricorsiva e sincrona: va chiamata in `spawn_blocking`, perché su un disco
/// lento e con molti progetti non deve tenere occupato l'esecutore asincrono.
///
/// **Conta i byte dei file, non lo spazio occupato sul disco.** Non è lo
/// stesso numero: il filesystem assegna blocchi interi e ogni cartella costa
/// un inode, quindi `du` dà sempre di più. Misurato il 09-10-2026:
///
/// | progetto | byte dei file | sul disco | scarto |
/// |---|---|---|---|
/// | con storico vero, 84 MB | 84,2 MB | 84,3 MB | **0%** |
/// | quasi vuoto | 0,04 MB | 0,07 MB | 47% |
///
/// Lo scarto conta solo sui progetti praticamente vuoti, che non si avvicinano
/// a una quota in gigabyte. Su un progetto vero i due numeri coincidono, e
/// contare i byte è più semplice e non dipende dal filesystem.
///
/// Lo si scrive perché inganna: provando le quote con progetti da pochi
/// kilobyte, una soglia calcolata con `du` non scatta mai — e sembra un
/// difetto del controllo.
///
/// Lo spacco non è un vezzo: chi arriva al limite ci arriva quasi sempre per
/// lo storico, che cresce da solo nel tempo mentre i sinottici no. Dire «sei
/// pieno» senza dire di cosa non aiuta a decidere cosa cancellare.
pub fn pesa_cartella(dir: &StdPath) -> (u64, u64) {
    let (mut progetti, mut storico) = (0u64, 0u64);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for e in rd.flatten() {
        let Ok(tipo) = e.file_type() else { continue };
        if tipo.is_dir() {
            // `history/` è lo storico, ovunque si trovi nell'albero: è il
            // nome che il runtime usa per i suoi database.
            let (p, st) = pesa_cartella(&e.path());
            if e.file_name() == "history" {
                storico += p + st;
            } else {
                progetti += p;
                storico += st;
            }
        } else if let Ok(m) = e.metadata() {
            progetti += m.len();
        }
    }
    (progetti, storico)
}

/// Lo spazio occupato da un'azienda: `(progetti, storico)`.
///
/// L'azienda **implicita** è la radice stessa, quindi le sue sottocartelle
/// che appartengono ad altre aziende vanno saltate — altrimenti il suo totale
/// conterrebbe anche quello di tutte le altre, e la sua quota scatterebbe per
/// colpa dei vicini.
pub fn spazio_di_azienda(
    radice: &StdPath,
    azienda: &hmi_identita::Azienda,
    tutte: &[hmi_identita::Azienda],
) -> (u64, u64) {
    if !azienda.cartella.is_empty() {
        return pesa_cartella(&radice.join(&azienda.cartella));
    }
    let (mut p, mut st) = (0u64, 0u64);
    let Ok(rd) = std::fs::read_dir(radice) else {
        return (0, 0);
    };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let nome = e.file_name().to_string_lossy().to_string();
        if tutte
            .iter()
            .any(|x| !x.cartella.is_empty() && x.cartella == nome)
        {
            continue;
        }
        let (pp, ss) = pesa_cartella(&e.path());
        p += pp;
        st += ss;
    }
    (p, st)
}

/// Quanti progetti ha un'azienda — **contati come lo spazio**.
///
/// Gemella di [`spazio_di_azienda`], e deliberatamente della stessa forma: il
/// numero mostrato e il numero applicato devono venire dallo stesso posto,
/// altrimenti si arriva al caso in cui la console dice «2 di 3» e la creazione
/// rifiuta. Per l'azienda con una cartella sua si contano le sottocartelle di
/// quella; per l'implicita, che vive nella radice, si contano quelle della
/// radice saltando le cartelle delle altre aziende.
pub fn quanti_progetti(
    radice: &StdPath,
    azienda: &hmi_identita::Azienda,
    tutte: &[hmi_identita::Azienda],
) -> usize {
    let conta = |dir: &StdPath, salta_aziende: bool| {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return 0usize;
        };
        rd.flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            // A folder that starts with a dot is a service folder, not a
            // project: `.ambiente` holds the company's symbol library
            // (18-12-2026). The list of projects skips them the same way, and
            // the number refused must be the number shown.
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter(|e| {
                if !salta_aziende {
                    return true;
                }
                let nome = e.file_name().to_string_lossy().to_string();
                !tutte
                    .iter()
                    .any(|x| !x.cartella.is_empty() && x.cartella == nome)
            })
            .count()
    };
    if !azienda.cartella.is_empty() {
        conta(&radice.join(&azienda.cartella), false)
    } else {
        conta(radice, true)
    }
}

/// Sopra quale frazione della quota si **avvisa**, prima di rifiutare.
///
/// Decisione del maintainer dell'08-10-2026: avvisa prima, rifiuta al limite.
/// Un limite che arriva addosso senza che nessuno l'abbia visto avvicinarsi
/// arriva sempre mentre si sta facendo altro.
pub const SOGLIA_AVVISO: f64 = 0.85;

/// Lo stato della quota di spazio di un'azienda, per chi deve decidere.
pub struct StatoQuota {
    pub usato: u64,
    pub massimo: Option<u64>,
}

impl StatoQuota {
    /// **Assente = nessun limite, zero = niente spazio.**
    ///
    /// Sono due cose diverse e vanno lette diverse. Fino al 09-10-2026 qui
    /// `0` valeva «nessun limite», con la scusa che un'azienda a cui si
    /// concede zero spazio non puo' esistere e quindi era un errore di
    /// battitura. Ma la stessa colonna, sui **progetti aperti**, ha `0` come
    /// stato legittimo — un'azienda sospesa — e due letture opposte dello
    /// stesso valore sono il modo in cui una delle due, un giorno, viene
    /// applicata al posto sbagliato. Se ne tiene una sola: `NULL` non limita,
    /// `0` non concede.
    pub fn frazione(&self) -> Option<f64> {
        match self.massimo {
            None => None,
            // Con tetto zero qualunque uso e' oltre: si evita la divisione
            // per zero e si dice la cosa vera.
            Some(0) => Some(1.0),
            Some(m) => Some(self.usato as f64 / m as f64),
        }
    }
    pub fn piena(&self) -> bool {
        self.frazione().is_some_and(|f| f >= 1.0)
    }
    pub fn vicina(&self) -> bool {
        self.frazione().is_some_and(|f| f >= SOGLIA_AVVISO)
    }
}

/// Lo spazio di un'azienda **adesso**, misurato sul momento.
///
/// Non si usa la misura in cache della console: quella vale un minuto, ed è
/// giusta per un cruscotto che si guarda. Qui si sta decidendo se **rifiutare
/// qualcosa a qualcuno**, e un rifiuto basato su un dato vecchio è sbagliato
/// in tutte e due le direzioni — nega a chi ha appena liberato spazio, e
/// concede a chi l'ha appena riempito.
pub async fn quota_spazio(s: &AppState, azienda_id: Option<i64>) -> Option<StatoQuota> {
    let identita = s.identita.as_ref()?;
    let tutte = identita.elenca_aziende().await.ok()?;
    // Senza azienda indicata si guarda l'implicita: è lì che nasce un
    // progetto creato senza sceglierne una.
    let azienda = match azienda_id {
        Some(id) => tutte.iter().find(|a| a.id == id)?.clone(),
        None => tutte.iter().find(|a| a.implicita)?.clone(),
    };
    let massimo = azienda.max_byte.and_then(|v| u64::try_from(v).ok());
    // Nessun tetto: non c'è niente da misurare, e misurare costa. Un tetto a
    // **zero** invece e' un tetto, e il piu' stretto che ci sia.
    massimo?;
    let radice = s.projects_root.as_ref().clone();
    let tutte2 = tutte.clone();
    let id = azienda.id;
    let (p, st) =
        tokio::task::spawn_blocking(move || spazio_di_azienda(&radice, &azienda, &tutte2))
            .await
            .ok()?;
    // The measure serves the writes that come next (`quota::rifiuta_scrittura_se_piena`).
    crate::quota::ricorda(&s.projects_root, id, p + st);
    Some(StatoQuota {
        usato: p + st,
        massimo,
    })
}

/// Il rifiuto, se la quota è piena. `None` = si può procedere.
///
/// **Un posto solo.** Sono tre le strade che fanno nascere un progetto —
/// `create_project`, `upload_project_zip` e, dal 18-12-2026,
/// `duplicate_project` — e le prime due sono esattamente la coppia su cui Q46
/// aveva corretto una e dimenticato l'altra per un mese. La regola sta qui, e
/// `check_quota_progetti.sh` verifica che le attraversino tutte.
///
/// Si misura **sul momento** (`quota_spazio`): creare un progetto è raro, e
/// un rifiuto qui non deve mai venire da un numero vecchio. I salvataggi
/// dentro un progetto passano da `quota::rifiuta_scrittura_se_piena`.
pub async fn rifiuta_se_piena(s: &AppState, azienda_id: Option<i64>) -> Option<Response> {
    // The switch of the gateway (`--gateway-quota-spazio`, 18-12-2026): off,
    // the space is measured and shown, and nothing is refused.
    if !crate::quota::applicata(s) {
        return None;
    }
    let stato = quota_spazio(s, azienda_id).await?;
    if !stato.piena() {
        // A project is about to be born, of a size nobody counts: the measure
        // just remembered is too low as soon as it lands, and the saves after
        // it must measure again (`quota::dimentica`).
        crate::quota::dimentica(&s.projects_root);
        return None;
    }
    Some(risposta_spazio_pieno(&stato))
}

/// Una misura che si legge: l'unità segue il numero.
///
/// Con «0.0 GB di 0.0 GB» il rifiuto non dice niente, e un rifiuto è fatto del
/// suo messaggio: è l'unica cosa che chi lo riceve può usare per decidere cosa
/// fare.
pub fn misura_leggibile(b: u64) -> String {
    const U: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} B");
    }
    let mut v = b as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v < 10.0 {
        format!("{v:.1} {}", U[i])
    } else {
        format!("{} {}", v.round(), U[i])
    }
}

/// The refusal of a full space: 409 with `code` and the two sizes, which the
/// IDE translates (`apiError.quota_spazio`), and the Italian `detail` for
/// whoever reads the raw answer. **One shape for every refusal**: the creation
/// of a project and the save of a page say the same thing.
pub fn risposta_spazio_pieno(stato: &StatoQuota) -> Response {
    let usato = misura_leggibile(stato.usato);
    let massimo = misura_leggibile(stato.massimo.unwrap_or(0));
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "quota_spazio",
            "code": "quota_spazio",
            "usato": usato,
            "massimo": massimo,
            "detail": format!(
                "lo spazio dell'azienda è esaurito: {usato} di {massimo}. \
                 Libera spazio — spesso è lo storico — o chiedi un aumento."
            ),
        })),
    )
        .into_response()
}

/// Il segmento dell'azienda ricavato da **dove sta** il progetto.
///
/// Serve dove l'azienda non arriva come id ma come posizione sul disco —
/// l'upload, per esempio. Un progetto subito sotto la radice, o fuori dalla
/// radice del tutto, è dell'azienda implicita; uno un livello più sotto
/// appartiene alla cartella che lo contiene. Il percorso è il fatto.
pub fn segmento_da_percorso(radice: &StdPath, dir: &StdPath) -> String {
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    let Some(genitore) = dir.parent() else {
        return implicita;
    };
    if genitore == radice {
        return implicita;
    }
    match genitore.strip_prefix(radice) {
        // Esattamente un livello: `<radice>/<azienda>/<progetto>`.
        Ok(resto) if resto.components().count() == 1 => resto.to_string_lossy().to_string(),
        _ => implicita,
    }
}

/// Il **segmento** dell'azienda per un riferimento: la sua cartella, o `-`.
///
/// Gemello di [`cartella_dell_azienda`], che dà la directory: l'uno serve a
/// scrivere l'indirizzo, l'altro a scrivere sul disco, e vengono dalla stessa
/// riga del database perché siano sempre d'accordo.
/// **Quanti progetti in tutto** può tenere un'azienda (28-10-2026).
///
/// Diverso da `max_progetti_aperti`, che conta i container accesi insieme, e
/// diverso da `max_byte`, che conta lo spazio. Su un'istanza aperta a
/// sconosciuti è il tetto che si incontra per primo: tre progetti a testa.
///
/// Stessa semantica delle altre quote: `NULL` non limita, `0` non concede.
/// Si contano i progetti con [`quanti_progetti`], gemella di
/// `spazio_di_azienda`: il numero mostrato e il numero applicato vengono dallo
/// stesso posto.
async fn rifiuta_se_troppi(s: &AppState, azienda_id: Option<i64>) -> Option<Response> {
    let identita = s.identita.as_ref()?;
    let aziende = identita.elenca_aziende().await.ok()?;
    // Senza azienda indicata si guarda l'implicita: e li che nasce un progetto
    // creato senza sceglierne una. Stessa regola di `quota_spazio`, scritta
    // allo stesso modo perche le due quote devono rispondere alla stessa
    // domanda — «di chi e questo progetto?» — nello stesso modo.
    let mia = match azienda_id {
        Some(id) => aziende.iter().find(|a| a.id == id)?,
        None => aziende.iter().find(|a| a.implicita)?,
    };
    let massimo = mia.max_progetti_totali?;
    let quanti = quanti_progetti(s.projects_root.as_ref(), mia, &aziende);
    if (quanti as i64) < massimo {
        return None;
    }
    Some(
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "quota_progetti",
                "code": "quota_progetti",
                "quanti": quanti.to_string(),
                "massimo": massimo.to_string(),
                "detail": format!(
                    "hai già {quanti} progetti e il limite è {massimo}. \
                     Cancellane uno, oppure chiedi un aumento."
                ),
            })),
        )
            .into_response(),
    )
}

async fn segmento_dell_azienda(s: &AppState, azienda_id: Option<i64>) -> String {
    let implicita = crate::project_registry::AZIENDA_IMPLICITA.to_string();
    let (Some(id), Some(identita)) = (azienda_id, s.identita.as_ref()) else {
        return implicita;
    };
    let Ok(aziende) = identita.elenca_aziende().await else {
        return implicita;
    };
    match aziende.iter().find(|a| a.id == id) {
        Some(a) if !a.cartella.is_empty() => a.cartella.clone(),
        _ => implicita,
    }
}

/// The id of the company of a URL segment (`-` or its folder), for the quotas:
/// `None` is the implicit company, as `rifiuta_se_piena` reads it. Twin of
/// [`segmento_dell_azienda`], the other way round.
pub(crate) async fn azienda_del_segmento(s: &AppState, segmento: &str) -> Option<i64> {
    if segmento == crate::project_registry::AZIENDA_IMPLICITA {
        return None;
    }
    let aziende = s.identita.as_ref()?.elenca_aziende().await.ok()?;
    aziende
        .iter()
        .find(|a| !a.implicita && a.cartella == segmento)
        .map(|a| a.id)
}

/// L'azienda **proprietaria** di una cartella di destinazione, dal percorso
/// (22-10-2026).
///
/// Gemello rovesciato di [`cartella_dell_azienda`]: quella va dall'azienda al
/// percorso, questa dal percorso all'azienda. Serve dove il percorso lo sceglie
/// chi chiama e la quota va addebitata a chi quello spazio lo possiede davvero
/// — `spazio_di_azienda` lo conta per percorso, quindi addebitarlo a un'altra
/// manderebbe il conto a chi non ha chiesto niente.
async fn azienda_di_destinazione(s: &AppState, parent: Option<&str>) -> Option<i64> {
    let parent = parent.map(str::trim).filter(|p| !p.is_empty())?;
    let radice = s.projects_root.as_ref();
    // `join("_")`: `segmento_da_percorso` vuole la cartella del PROGETTO e
    // guarda il suo genitore, qui invece il genitore ce l'abbiamo già.
    let segmento = segmento_da_percorso(radice, &PathBuf::from(parent).join("_"));
    if segmento == crate::project_registry::AZIENDA_IMPLICITA {
        return None;
    }
    let identita = s.identita.as_ref()?;
    let aziende = identita.elenca_aziende().await.ok()?;
    aziende
        .iter()
        .find(|a| a.cartella == segmento)
        .map(|a| a.id)
}

async fn cartella_dell_azienda(s: &AppState, azienda_id: Option<i64>) -> Result<PathBuf, String> {
    let radice = s.projects_root.as_ref().clone();
    let (Some(id), Some(identita)) = (azienda_id, s.identita.as_ref()) else {
        return Ok(radice);
    };
    let aziende = identita
        .elenca_aziende()
        .await
        .map_err(|e| format!("aziende: {e}"))?;
    let Some(a) = aziende.iter().find(|a| a.id == id) else {
        return Err(format!("nessuna azienda con id {id}"));
    };
    if a.cartella.is_empty() {
        return Ok(radice);
    }
    let dir = radice.join(&a.cartella);
    // Anche qui il confinamento, benche la cartella venga dal nostro
    // database e non da fuori: e una riga, e rende la regola vera senza
    // eccezioni — le eccezioni sono il modo in cui queste cose si riaprono.
    let dir = dentro_radice_nuovo(&radice, &dir).map_err(|m| format!("cartella azienda: {m}"))?;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("creazione cartella azienda: {e}"))?;
    Ok(dir)
}

/// Resolve a project name to its directory: registry first (covers external
/// and any previously-touched root project), falling back to the legacy
/// `projects_root/<name>` location.
/// `DELETE /api/projects/:name` — remove a project. For a root-scoped project
/// this deletes the folder on disk (today's behavior); for an external
/// project — registered before Q46 (09-09-2026), when a parent path could be
/// anywhere — it only de-registers it from the known-projects list: files
/// placed outside the projects folder are never touched.
/// Query params for `DELETE /api/projects/:name`.
#[derive(Deserialize, Default)]
pub struct DeleteQuery {
    /// `true` → rimuovi solo gli artefatti di **progettazione** (`project.yaml`,
    /// `synoptics/`) e lascia intatto tutto lo stato locale del dispositivo.
    ///
    /// Serve al deploy remoto, che prima di caricare il progetto nuovo cancellava
    /// la cartella intera — portandosi via `history/`, cioè il database storico.
    /// Lo storico è l'unica cosa in un progetto che **non si può ricreare**: le
    /// pagine si riesportano dall'IDE, i mesi di campioni no.
    ///
    /// Il default (nessun parametro) resta distruttivo: è il pulsante "Elimina"
    /// della WelcomeScreen, dove cancellare tutto è la richiesta esplicita.
    #[serde(default)]
    pub preserve_state: bool,
    /// `users` → remove everything in the folder except `users.yaml`
    /// (27-11-2026). The deploy of another plant that keeps the users of the
    /// panel: history, backups and secrets go, the accounts stay.
    #[serde(default)]
    pub keep: Option<String>,
}

/// The only file that `DELETE …?keep=users` leaves in the folder.
const KEPT_WITH_USERS: &str = "users.yaml";

/// Remove every entry of `dir` except `users.yaml`. The folder itself stays.
pub(crate) async fn clear_all_but_users(dir: &StdPath) -> std::io::Result<()> {
    let mut rd = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = rd.next_entry().await? {
        if entry.file_name() == KEPT_WITH_USERS {
            continue;
        }
        let path = entry.path();
        if entry.file_type().await?.is_dir() {
            tokio::fs::remove_dir_all(&path).await?;
        } else {
            tokio::fs::remove_file(&path).await?;
        }
    }
    Ok(())
}

/// Ciò che il deploy sovrascrive: artefatti di progettazione, prodotti dall'IDE
/// e riesportabili in qualsiasi momento.
// `images` è qui perché viaggia nel bundle: senza rimozione preventiva, le
// immagini eliminate nell'IDE resterebbero per sempre sul device dopo un
// deploy (il bundle le riporta tutte, ma non cancella quelle orfane).
// `boot` idem (T-72): le pagine di boot e i loro PNG viaggiano nel bundle, e una
// pagina eliminata nell'IDE non deve restare sul device.
const DESIGN_ARTIFACTS: &[&str] = &["project.yaml", "synoptics", "images", "boot"];

/// Removes the [`DESIGN_ARTIFACTS`] of a project folder: the state of the
/// device (history, backups, recipes, certificates) stays. Shared by the
/// deploy with a restart and the hot deploy (13-12-2026).
pub(crate) async fn clear_design_artifacts(target: &StdPath) -> std::io::Result<()> {
    for name in DESIGN_ARTIFACTS {
        let path = target.join(name);
        let res = if tokio::fs::metadata(&path)
            .await
            .map(|m| m.is_dir())
            .unwrap_or(false)
        {
            tokio::fs::remove_dir_all(&path).await
        } else {
            match tokio::fs::remove_file(&path).await {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        };
        res.map_err(|e| std::io::Error::new(e.kind(), format!("remove {}: {e}", path.display())))?;
    }
    Ok(())
}

/// L'entry `users.yaml` del bundle va ignorata in estrazione?
///
/// Solo quando il chiamante l'ha chiesto esplicitamente. `None` (import) e
/// `Some(true)` (deploy che sostituisce) la scrivono entrambi.
pub(crate) fn salta_users_yaml(replace_users: Option<bool>) -> bool {
    replace_users == Some(false)
}

/// Il deploy deve **togliere** `users.yaml` dal dispositivo?
///
/// `build_export_zip` scrive l'entry solo se il file esiste (`router.rs`),
/// quindi il bundle di un progetto senza utenti non ne ha nessuna: l'estrazione
/// non può togliere niente, e senza questo passo il dispositivo terrebbe per
/// sempre gli account di un progetto precedente. «Il progetto non ha utenti» è
/// un fatto da propagare, non un'assenza da ignorare.
pub(crate) fn deve_svuotare_utenti(replace_users: Option<bool>, bundle_ha_utenti: bool) -> bool {
    replace_users == Some(true) && !bundle_ha_utenti
}

/// **Spegne il container del progetto prima di toccarne la cartella.**
///
/// Difetto misurato sul VPS il 26-10-2026, non dedotto. Il maintainer ha
/// cancellato `CasaDemo_WP630` e poi ci ha salvato sopra un altro progetto
/// con lo stesso nome. Da quel momento l'IDE rispondeva `500 — project parse
/// error: reading /progetto/project.yaml`. Sul disco il file c'era, 18 KB,
/// leggibile da tutti; **dentro il container `ls /progetto` dava `total 0`**.
///
/// Il mount di podman e legato all'**inode**: cancellata la cartella, il
/// container resta attaccato a quella vecchia — che esiste ancora solo per
/// lui — e la nuova non la vede mai. Il container era nato alle 11:12:40, la
/// cartella ricreata alle 11:14.
///
/// **E l'autospegnimento dei venti minuti non ripara.** La condizione e
/// `collegati == 0 && fermo da >= limite`: ogni ricarica della pagina riapre
/// un WebSocket, `collegati` torna a 1 e il cronometro riparte. Piu si
/// riprova, meno si ripara — quel container e rimasto in piedi due ore.
///
/// Fino al 28-10-2026 `regia.chiudi()` era chiamata da **un solo punto in
/// tutto il repo**, la chiusura a mano della console: un rimedio che un utente
/// esterno non ha, visto che la console non gli e data.
///
/// Silenziosa di proposito: su un'installazione locale non c'e nessuna regia,
/// e un progetto non aperto non e un errore da riportare a chi sta cancellando.
async fn spegni_container(s: &AppState, chiave: &str) {
    let Some(regia) = s.regia.as_ref() else {
        return;
    };
    if let Err(e) = regia.chiudi(chiave).await {
        // Vale la pena saperlo: se il container resta su, la cartella nuova
        // non la vedra. Ma non ferma la cancellazione — il progetto se ne va
        // comunque, e il container si spegne da se quando nessuno lo usa.
        tracing::warn!(progetto = %chiave, "non sono riuscito a spegnere il container: {e}");
    }
}

pub async fn delete_project(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path((azienda, nome)): Path<(String, String)>,
    Query(q): Query<DeleteQuery>,
) -> Response {
    let _switch = s.project_switch_lock.lock().await;
    let p = match risolvi_progetto(&s, chi.as_ref().map(|e| &e.0), &azienda, &nome).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (safe_name, chiave, target) = (p.nome, p.chiave, p.dir);
    if !tokio::fs::try_exists(&target).await.unwrap_or(false) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Reject if the project is currently open.
    if let Ok(active) = active_dir(&s).await {
        if active == target {
            return (
                StatusCode::CONFLICT,
                "project is currently open — close it first",
            )
                .into_response();
        }
    }

    if is_external(&target, s.projects_root.as_path()) {
        s.known_projects.remove(&chiave).await;
        info!(name = %safe_name, path = %target.display(), "external project removed from list (files untouched)");
        return StatusCode::NO_CONTENT.into_response();
    }

    // Deploy: si rimuovono solo gli artefatti di progettazione. `history/` (il
    // database), `backups/`, `recipes/` e `opcua-pki/` restano dove sono: sono
    // stato del dispositivo, non del progetto che stai distribuendo.
    //
    // `users.yaml` non si tocca **qui** (dall'11-09-2026 non è più stato locale:
    // gli utenti appartengono al progetto). A deciderne è l'upload, con
    // `replace_users`, così fra la cancellazione e la scrittura il dispositivo
    // non resta mai senza account.
    // Il progetto NON viene rimosso da `known_projects`: la cartella esiste
    // ancora e sta per ricevere i file nuovi.
    match q.keep.as_deref() {
        None => {}
        Some("users") => {
            // The container first, as for a full delete: it must not keep
            // the database open while its files go.
            spegni_container(&s, &chiave).await;
            if let Err(e) = clear_all_but_users(&target).await {
                warn!("delete_project(keep=users): {}: {e}", target.display());
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "cannot clear the project folder",
                )
                    .into_response();
            }
            s.audit.log(
                "project.delete",
                chi.as_ref().map(|e| e.0.username.clone()),
                serde_json::json!({ "progetto": chiave, "keep": "users" }),
            );
            info!(name = %safe_name, "project cleared, users kept (deploy)");
            return StatusCode::NO_CONTENT.into_response();
        }
        Some(_) => {
            return (StatusCode::BAD_REQUEST, "keep: the only value is «users»").into_response()
        }
    }
    if q.preserve_state {
        if let Err(e) = clear_design_artifacts(&target).await {
            warn!("delete_project(preserve_state): {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "cannot clear design files",
            )
                .into_response();
        }
        info!(name = %safe_name, "design files cleared, local state preserved (deploy)");
        return StatusCode::NO_CONTENT.into_response();
    }

    // **Prima il container, poi la cartella.** Al contrario non servirebbe a
    // niente: podman tiene il mount per inode, e un container gia attaccato
    // alla cartella vecchia ci resta anche dopo che il nome e stato riusato.
    if let Err(e) = remove_project_dir(&s, &chiave, &target).await {
        warn!("delete_project: remove {}: {e}", target.display());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot delete project dir",
        )
            .into_response();
    }
    s.audit.log(
        "project.delete",
        chi.as_ref().map(|e| e.0.username.clone()),
        serde_json::json!({ "progetto": chiave }),
    );
    info!(name = %safe_name, "project deleted");
    StatusCode::NO_CONTENT.into_response()
}

/// Deletes a project folder for good: the container first, then the folder,
/// the registry entry and the auto-open marker. Shared by `delete_project` and
/// the trash purge (`trash.rs`), so there is one way to delete a project.
pub(crate) async fn remove_project_dir(
    s: &AppState,
    chiave: &str,
    target: &std::path::Path,
) -> std::io::Result<()> {
    spegni_container(s, chiave).await;
    tokio::fs::remove_dir_all(target).await?;
    s.known_projects.remove(chiave).await;
    // Clear the auto-open marker if it pointed at the deleted project, so the
    // runtime doesn't try to reopen a missing directory on next restart.
    let marker = s.projects_root.join(".active-project");
    if let Ok(txt) = tokio::fs::read_to_string(&marker).await {
        if std::path::Path::new(txt.trim()) == target {
            let _ = tokio::fs::remove_file(&marker).await;
        }
    }
    Ok(())
}

/// `POST /api/projects/:name/rename` — rename a project.
/// Body: `{ "new_name": "..." }`.
/// Root-scoped: renames the physical folder under `projects_root` (today's
/// behavior). External (custom parent_path): the folder is left exactly
/// where the maintainer put it — only `meta.name` and the registry key
/// change.
pub async fn rename_project(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path((azienda, nome)): Path<(String, String)>,
    Json(req): Json<RenameRequest>,
) -> Response {
    let p = match risolvi_progetto(&s, chi.as_ref().map(|e| &e.0), &azienda, &nome).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (old_name, chiave_vecchia) = (p.nome, p.chiave);
    let new_name = match safe_project_name(&req.new_name) {
        Ok(n) => n,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };
    // Rinominare non cambia azienda: la chiave nuova sta nello stesso
    // segmento di quella vecchia.
    let chiave_nuova = crate::project_registry::riferimento(&azienda, &new_name);
    if old_name == new_name {
        return (
            StatusCode::BAD_REQUEST,
            "new name is the same as the current name",
        )
            .into_response();
    }
    let old_dir = p.dir;
    if !tokio::fs::try_exists(&old_dir).await.unwrap_or(false) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // The new name must be free both in the registry and in projects_root.
    if s.known_projects.get_path(&chiave_nuova).await.is_some() {
        return (
            StatusCode::CONFLICT,
            "a project with the new name already exists",
        )
            .into_response();
    }

    if is_external(&old_dir, s.projects_root.as_path()) {
        let yaml_path = old_dir.join("project.yaml");
        // Q30: qui la corsa è vera, non teorica — rinominare il progetto
        // **aperto** mentre qualcuno salva i tag mette due leggi-modifica-scrivi
        // sullo stesso file.
        let _scrittura = s.project_write_lock.lock().await;
        if let Err(e) = patch_project_name(&yaml_path, &new_name).await {
            warn!(
                "rename_project: patch meta.name {}: {e}",
                yaml_path.display()
            );
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "cannot update project.yaml",
            )
                .into_response();
        }
        s.known_projects
            .rename_key(&chiave_vecchia, &chiave_nuova)
            .await;
        audit_rename(&s, chi.as_ref(), &chiave_vecchia, &chiave_nuova);
        info!(old = %old_name, new = %new_name, path = %old_dir.display(), "external project renamed (folder unchanged)");
        return Json(serde_json::json!({ "name": new_name })).into_response();
    }

    // **Accanto alla cartella di prima**, non nella radice. Con `projects_root`
    // un progetto di un'azienda cambiava nome e usciva dalla sua cartella,
    // finendo fra quelli di tutti: la rinomina diventava un trasloco che
    // nessuno aveva chiesto.
    let new_dir = match old_dir.parent() {
        Some(genitore) => genitore.join(&new_name),
        None => s.projects_root.join(&new_name),
    };
    if tokio::fs::try_exists(&new_dir).await.unwrap_or(false) {
        return (
            StatusCode::CONFLICT,
            "a project with the new name already exists",
        )
            .into_response();
    }
    // Q30: il lock parte **prima** dello spostamento della cartella, non solo
    // attorno al `patch_project_name` che segue. Un salvataggio in volo scrive
    // in `old_dir`: se lo spostamento gli capita in mezzo, quella scrittura
    // finisce in una directory che non esiste più. Tenerlo da qui non risolve
    // il caso in cui il salvataggio ha già risolto il percorso (quello è il
    // difetto separato annotato in Q30: `rename_project` non prende
    // `project_switch_lock`), ma serializza tutto ciò che tocca i file.
    let _scrittura = s.project_write_lock.lock().await;
    // Anche qui il container va spento prima (28-10-2026). `segui_rinomina`
    // qui sotto sposta la **configurazione** del progetto, non il container:
    // quello resterebbe registrato col riferimento vecchio e attaccato alla
    // cartella, e al primo accesso col nome nuovo il gateway ne avvierebbe un
    // secondo sulla stessa directory.
    spegni_container(&s, &chiave_vecchia).await;
    if let Err(e) = tokio::fs::rename(&old_dir, &new_dir).await {
        warn!("rename_project: rename {old_name} → {new_name}: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot rename project dir",
        )
            .into_response();
    }
    crate::gateway::progetti::segui_rinomina(&s.projects_root, &old_dir, &new_dir).await;
    // The alarm state follows the folder (30-11-2026): the deploy renames the
    // panel project between the close and the reopen.
    s.alarms.project_moved(&old_dir, &new_dir).await;
    // Keep meta.name in sync with the folder/registry name — otherwise a
    // project renamed while open would keep showing its old name in the UI
    // (GET /api/project serves project.yaml as-is, never reconciled against
    // the folder it lives in).
    let yaml_path = new_dir.join("project.yaml");
    if let Err(e) = patch_project_name(&yaml_path, &new_name).await {
        warn!(
            "rename_project: patch meta.name {}: {e}",
            yaml_path.display()
        );
    }
    // If the renamed project was open, update the active pointer.
    {
        let mut lock = s.project_dir.write().await;
        if lock.as_deref() == Some(old_dir.as_path()) {
            *lock = Some(new_dir.clone());
        }
    }
    // A rename keeps the date of the last opening (13-12-2026): it is not an
    // opening, and the project must not jump to the top of «Opened».
    s.known_projects
        .move_entry(&chiave_vecchia, &chiave_nuova, &new_dir)
        .await;
    audit_rename(&s, chi.as_ref(), &chiave_vecchia, &chiave_nuova);
    info!(old = %chiave_vecchia, new = %chiave_nuova, "project renamed");
    Json(serde_json::json!({ "name": new_name })).into_response()
}

/// The audit row of a rename. The deploy renames the panel project before it
/// clears or replaces it (plan 2026-11-27): without this row the audit log of
/// the panel showed the delete of a project name that never existed there.
fn audit_rename(
    s: &AppState,
    chi: Option<&axum::Extension<crate::router::AuthUser>>,
    old: &str,
    new: &str,
) {
    s.audit.log(
        "project.rename",
        chi.map(|e| e.0.username.clone()),
        serde_json::json!({ "from": old, "to": new }),
    );
}

/// Dove nasce un progetto copiato da `src_dir` con il nome `dst_name`:
/// accanto all'originale se è esterno a `projects_root`, dentro altrimenti.
/// 409 se il nome è già preso, nel registro o sul disco. In comune fra
/// «Duplica» e il fork da un commit (`POST /api/project/git/fork`).
pub(crate) async fn cartella_nuovo_progetto(
    s: &AppState,
    src_dir: &std::path::Path,
    dst_name: &str,
) -> Result<PathBuf, Response> {
    let conflitto = || {
        (
            StatusCode::CONFLICT,
            "a project with the new name already exists",
        )
            .into_response()
    };
    // **Accanto all'originale, sempre.** Prima il ramo non-esterno diceva
    // `projects_root.join(dst_name)`: la copia di un progetto d'azienda
    // nasceva nella radice, cioe fuori dall'azienda, e l'originale e la copia
    // finivano in due posti diversi. Il genitore vale per tutti e due i casi,
    // ed e anche quello che tiene il duplicato nella stessa azienda.
    let Some(genitore) = src_dir.parent() else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "source project has no parent directory",
        )
            .into_response());
    };
    let dst_dir = genitore.join(dst_name);
    let chiave = crate::project_registry::riferimento(
        &segmento_da_percorso(s.projects_root.as_path(), &dst_dir),
        dst_name,
    );
    if s.known_projects.get_path(&chiave).await.is_some() {
        return Err(conflitto());
    }
    if tokio::fs::try_exists(&dst_dir).await.unwrap_or(false) {
        return Err(conflitto());
    }
    Ok(dst_dir)
}

/// `POST /api/projects/:name/duplicate` — copy a project to a new folder.
/// Body: `{ "new_name": "..." }`.
/// External projects are duplicated as a sibling folder next to the
/// original (same custom parent), not pulled into `projects_root`.
pub async fn duplicate_project(
    State(s): State<AppState>,
    chi: Option<axum::Extension<crate::router::AuthUser>>,
    Path((azienda, nome)): Path<(String, String)>,
    Json(req): Json<RenameRequest>,
) -> Response {
    let p = match risolvi_progetto(&s, chi.as_ref().map(|e| &e.0), &azienda, &nome).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (src_name, src_dir) = (p.nome, p.dir);
    let dst_name = match safe_project_name(&req.new_name) {
        Ok(n) => n,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };
    // La copia nasce **nella stessa azienda** dell'originale: duplicare non e
    // un modo di spostare un progetto da un'azienda all'altra.
    let chiave_dst = crate::project_registry::riferimento(&azienda, &dst_name);
    if !tokio::fs::try_exists(&src_dir).await.unwrap_or(false) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // **The two quotas, like the other doors that make a project** (18-12-2026):
    // until then a copy got past both the 3 projects and the space, and three
    // copies of a full project were a way to grow without limit. The copy is
    // born next to the original, so it is charged to the company of the
    // original — the folder it lives in, as `spazio_di_azienda` counts.
    let addebito = azienda_del_segmento(
        &s,
        &segmento_da_percorso(s.projects_root.as_ref(), &src_dir),
    )
    .await;
    if let Some(rifiuto) = rifiuta_se_troppi(&s, addebito).await {
        return rifiuto;
    }
    if let Some(rifiuto) = rifiuta_se_piena(&s, addebito).await {
        return rifiuto;
    }
    let dst_dir = match cartella_nuovo_progetto(&s, &src_dir, &dst_name).await {
        Ok(d) => d,
        Err(r) => return r,
    };
    // Q30: come `create_backup_handler`, qui il lock protegge un **lettore** —
    // duplicare mentre un salvataggio è a metà produrrebbe una copia con un
    // project.yaml troncato, e il difetto si scoprirebbe aprendo il duplicato.
    let _scrittura = s.project_write_lock.lock().await;
    // The repository (21-11-2026): a copy that kept `origin` pushed to the
    // original's remote. Asked by the IDE; absent, a new repository.
    let sorgente_git = crate::git_deploy::GitDeploy::new(src_dir.clone());
    let scelta_git = sorgente_git.is_git_repo().then(|| {
        req.git
            .clone()
            .unwrap_or(crate::git_deploy::CopyRepository::NewRepository)
    });
    let chiave_progetto =
        sorgente_git.chiave_ssh().as_deref() == Some(crate::git_deploy::CHIAVE_PROGETTO);
    let mut salta = vec![crate::archivio::SEGNO, crate::trash::MARK];
    if scelta_git == Some(crate::git_deploy::CopyRepository::NoRepository) {
        salta.push(".git");
    }
    if req.new_plant {
        salta.extend_from_slice(PLANT_DATA_DIRS);
    }
    // Il segno dell'archivio non si copia: la copia nasce viva (18-10-2026).
    if let Err(e) = copy_dir_all(&src_dir, &dst_dir, &salta).await {
        warn!("duplicate_project: copy {src_name} → {dst_name}: {e}");
        let _ = tokio::fs::remove_dir_all(&dst_dir).await;
        return (StatusCode::INTERNAL_SERVER_ERROR, "copy failed").into_response();
    }
    if let Some(scelta) = scelta_git {
        let copia = crate::git_deploy::GitDeploy::new(dst_dir.clone());
        let esito =
            tokio::task::spawn_blocking(move || copia.adapt_copy(&scelta, chiave_progetto)).await;
        let errore = match esito {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = errore {
            warn!("duplicate_project: repository of {dst_name}: {e}");
            let _ = tokio::fs::remove_dir_all(&dst_dir).await;
            return (StatusCode::BAD_REQUEST, e).into_response();
        }
    }
    // The copy carries its own name (27-11-2026): before, `meta.name` stayed
    // the original's, and a deploy of the copy arrived on the panel with the
    // name of the original.
    let yaml_dst = dst_dir.join("project.yaml");
    if let Err(e) = patch_project_name(&yaml_dst, &dst_name).await {
        warn!("duplicate_project: patch meta.name of {dst_name}: {e}");
    }
    if req.new_plant {
        // Another plant must never keep the id of the original: then the
        // deploy would take it for the same plant and keep its history.
        if let Err(e) = patch_another_plant(&yaml_dst, &new_plant_id()).await {
            warn!("duplicate_project: new plant_id for {dst_name}: {e}");
            let _ = tokio::fs::remove_dir_all(&dst_dir).await;
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "cannot give the copy a new plant identity",
            )
                .into_response();
        }
    }
    // The copy is born never opened (13-12-2026): it goes to the bottom of
    // «Opened» until someone opens it. The entry is for a copy made next to an
    // external project, which no scan finds.
    s.known_projects
        .register_unopened(&chiave_dst, &dst_dir)
        .await;
    crate::gateway::progetti::segui_duplicazione(&s.projects_root, &src_dir, &dst_dir).await;
    info!(src = %src_name, dst = %dst_name, new_plant = req.new_plant, "project duplicated");
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "name": dst_name })),
    )
        .into_response()
}

// ── Mini file-browser (choose a project parent directory) ────────────────────

#[derive(Deserialize)]
pub struct BrowseDirsQuery {
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Serialize)]
pub struct BrowseDirEntry {
    pub name: String,
    pub path: String,
}

#[derive(Serialize)]
pub struct BrowseDirsResponse {
    pub path: String,
    pub parent: Option<String>,
    pub dirs: Vec<BrowseDirEntry>,
}

/// `GET /api/fs/browse-dirs?path=<abs|absent>` — backend for the "choose a
/// destination folder" UI shown when creating a project. Lists only the
/// subdirectories of `path` (or `projects_root` itself when absent). Behind
/// `require_auth` (06-10-2026), and since Q46 (2026-09-09) navigation is
/// clamped to `projects_root` via `dentro_radice` below.
pub async fn browse_dirs(State(s): State<AppState>, Query(q): Query<BrowseDirsQuery>) -> Response {
    let radice: &std::path::Path = s.projects_root.as_ref();
    let richiesto: PathBuf = match q.path.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            let p = PathBuf::from(p);
            if !p.is_absolute() {
                return (StatusCode::BAD_REQUEST, "path must be absolute").into_response();
            }
            p
        }
        None => radice.to_path_buf(),
    };
    // Q46: non si esce dalla cartella dei progetti. Il rifiuto è un 400 che dice
    // il perché, non un elenco vuoto che sembra una cartella vuota.
    let current = match dentro_radice(radice, &richiesto) {
        Ok(c) => c,
        Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
    };
    let radice_c = radice
        .canonicalize()
        .unwrap_or_else(|_| radice.to_path_buf());

    let mut dir = match tokio::fs::read_dir(&current).await {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                format!("cannot list {}: {e}", current.display()),
            )
                .into_response();
        }
    };

    let mut dirs = Vec::new();
    while let Ok(Some(entry)) = dir.next_entry().await {
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if name.starts_with('.') {
            continue;
        }
        match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_dir() => {}
            _ => continue,
        }
        dirs.push(BrowseDirEntry {
            name,
            path: path.to_string_lossy().to_string(),
        });
    }
    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    // Alla radice niente «su»: la UI nasconde il pulsante quando è None.
    let parent = if current == radice_c {
        None
    } else {
        current.parent().map(|p| p.to_string_lossy().to_string())
    };
    Json(BrowseDirsResponse {
        path: current.to_string_lossy().to_string(),
        parent,
        dirs,
    })
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct CreateDirRequest {
    /// Absolute path of the (already existing) parent directory.
    pub parent: String,
    /// Name of the folder to create inside `parent`.
    pub name: String,
}

#[derive(Serialize)]
pub struct CreateDirResponse {
    pub path: String,
}

/// Pure part of `POST /api/fs/mkdir`: validate the inputs and build the target
/// path. Split out from the handler so it can be unit-tested without an
/// `AppState` or a filesystem.
fn resolve_new_dir(parent: &str, name: &str) -> Result<PathBuf, &'static str> {
    let trimmed = parent.trim();
    let p = PathBuf::from(trimmed);
    if trimmed.is_empty() || !p.is_absolute() {
        return Err("parent must be an absolute path");
    }
    // A folder name has the same constraints as a project name.
    let safe = safe_project_name(name)?;
    Ok(p.join(safe))
}

/// `POST /api/fs/mkdir` — create one directory, for the "new folder" button in
/// the destination picker. Behind `require_auth` like `browse_dirs`
/// (06-10-2026). Da Q46 (2026-09-09) né questa né `parent_path` escono dalla
/// cartella dei progetti.
pub async fn create_dir(State(s): State<AppState>, Json(req): Json<CreateDirRequest>) -> Response {
    let target = match resolve_new_dir(&req.parent, &req.name) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, e).into_response(),
    };
    // Q46: la nuova cartella deve nascere dentro la cartella dei progetti.
    let target = match dentro_radice_nuovo(s.projects_root.as_ref(), &target) {
        Ok(p) => p,
        Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
    };

    // The parent must already exist: `create_dir` (not `create_dir_all`) so a
    // typo in `parent` can't silently produce a whole tree.
    match tokio::fs::metadata(target.parent().unwrap_or(&target)).await {
        Ok(m) if m.is_dir() => {}
        _ => return (StatusCode::BAD_REQUEST, "parent directory does not exist").into_response(),
    }

    match tokio::fs::create_dir(&target).await {
        Ok(()) => {
            info!(path = %target.display(), "directory created");
            (
                StatusCode::CREATED,
                Json(CreateDirResponse {
                    path: target.to_string_lossy().to_string(),
                }),
            )
                .into_response()
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            (StatusCode::CONFLICT, "directory already exists").into_response()
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => (
            StatusCode::FORBIDDEN,
            format!("cannot create {}: {e}", target.display()),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            format!("cannot create {}: {e}", target.display()),
        )
            .into_response(),
    }
}

// ── Upload from ZIP ───────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
pub struct UploadQuery {
    /// Optional project name override. When absent the name is read from the
    /// ZIP's `manifest.json`; if `manifest.json` is missing the upload is
    /// rejected with 400.
    #[serde(default)]
    pub name: Option<String>,
    /// Optional absolute parent directory to create the project under,
    /// mirroring `CreateProjectRequest::parent_path`. Absent = projects_root
    /// (unchanged behavior).
    #[serde(default)]
    pub parent_path: Option<String>,
    /// L'azienda scelta in «Nuovo progetto» → «Da ZIP», come
    /// `CreateProjectRequest::azienda_id`: senza `parent_path` il progetto va
    /// nella sua cartella. Fino all'08-11-2026 lo ZIP la ignorava e il progetto
    /// finiva sempre nell'azienda implicita.
    #[serde(default)]
    pub azienda_id: Option<i64>,
    /// `true` → questa è la seconda metà di un deploy: la cartella target
    /// **esiste già** (l'ha appena svuotata dei soli file di progettazione
    /// `DELETE …?preserve_state=true`) e va riempita senza rifiutare il conflitto.
    ///
    /// Cambia tre comportamenti, tutti necessari perché lo stato locale sopravviva:
    ///   - i due controlli di conflitto (progetto già noto / cartella esistente)
    ///     non si applicano;
    ///   - in caso di errore **non** si fa `remove_dir_all` della cartella —
    ///     il rollback distruttivo cancellerebbe proprio il database che stiamo
    ///     cercando di preservare.
    ///
    /// Degli utenti non decide più questo flag: vedi `replace_users`.
    #[serde(default)]
    pub deploy: bool,

    /// Che fare di `users.yaml` del bundle. Dall'11-09-2026 **gli utenti
    /// appartengono al progetto**: il deploy li porta sul dispositivo come porta
    /// i sinottici (rovescia la decisione del 2026-07-30, che li dichiarava
    /// stato locale del dispositivo).
    ///
    ///   - **assente** → import normale: il bundle arriva com'è, `users.yaml`
    ///     compreso. È la WelcomeScreen che importa uno ZIP, non un deploy.
    ///   - **`Some(true)`** → sostituisci: il file del bundle vince e, se il
    ///     bundle **non** ha l'entry (progetto senza utenti), quello del
    ///     dispositivo va **rimosso** — vedi `deve_svuotare_utenti`.
    ///   - **`Some(false)`** → casella «Sostituisci anche gli utenti» spenta:
    ///     gli account del dispositivo restano intatti. Serve al caso futuro in
    ///     cui è una vista del progetto a creare utenti sul dispositivo (Q54).
    ///
    /// Il parametro sta qui e non sulla `DELETE …?preserve_state=true` di
    /// proposito: se la cancellazione togliesse `users.yaml` e poi l'upload
    /// fallisse, il pannello resterebbe senza account per un errore invece che
    /// per una scelta. Così gli account vecchi ci sono fino all'istante in cui
    /// arrivano i nuovi.
    #[serde(default)]
    pub replace_users: Option<bool>,

    /// With `replace_users=true`: the users that the panel already has keep
    /// their password (19-12-2026, see `UsersFileQuery`). A panel older than
    /// this ignores it, so the IDE asks first with `/api/auth/users-file/compare`.
    #[serde(default)]
    pub keep_passwords: Option<bool>,
}

// Minimal manifest — we only need `name` to derive the folder name.
#[derive(serde::Deserialize)]
struct UploadManifest {
    name: String,
}

/// `POST /api/projects/upload` — create a new project by uploading an SWS
/// export ZIP (same format as `GET /api/project/export`).
///
/// - Body: raw `application/zip` bytes.
/// - Query param `?name=<override>` is optional; falls back to `manifest.json`.
/// - Returns 201 `{"name": "..."}` on success, 409 if the folder exists.
/// - Behind `require_auth`, like the rest of this module (06-10-2026).
pub async fn upload_project_zip(
    State(s): State<AppState>,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> Response {
    let _switch = s.project_switch_lock.lock().await;

    // **La quota per prima, prima ancora di guardare lo zip.** L'upload e
    // l'altra strada che fa nascere un progetto, e rifiutare dopo aver letto
    // un archivio da cento megabyte e un rifiuto che costa quanto
    // l'accettazione.
    //
    // In **deploy** non si ferma: li il progetto sta sostituendo se stesso su
    // un dispositivo, non sta aggiungendo niente, e rifiutarlo lascerebbe un
    // impianto a meta.
    //
    // L'azienda a cui addebitare viene dal **percorso di destinazione**, non
    // dall'azienda implicita (22-10-2026): `parent_path` può nominare la
    // cartella di un'azienda, e `spazio_di_azienda` lo spazio lo conta per
    // percorso. Addebitare sempre all'implicita voleva dire che un upload
    // dentro una cartella d'azienda non toccava mai la sua quota.
    if !q.deploy {
        let addebito = match q.parent_path.as_deref().filter(|p| !p.trim().is_empty()) {
            Some(p) => azienda_di_destinazione(&s, Some(p)).await,
            None => q.azienda_id,
        };
        // **Tutte e due le quote, da tutte e due le porte.** Il numero di
        // progetti ha la stessa forma dello spazio, e la stessa ragione per
        // stare qui: un limite che si aggira caricando uno zip non e un
        // limite. E la lezione di Q46, che `check_quota_progetti.sh` sorveglia.
        if let Some(rifiuto) = rifiuta_se_troppi(&s, addebito).await {
            return rifiuto;
        }
        if let Some(rifiuto) = rifiuta_se_piena(&s, addebito).await {
            return rifiuto;
        }
    }

    // 1. Parse the ZIP.
    let mut archive = match crate::zip_limits::open(body.as_ref()) {
        Ok(a) => a,
        Err(e) => return (StatusCode::BAD_REQUEST, e).into_response(),
    };

    // 2. Determine the project name.
    //
    // Se il nome arriva dal chiamante e non dal manifest, alla fine va scritto
    // anche DENTRO `project.yaml`: la lista progetti mostra il nome della
    // cartella, l'intestazione dell'editor mostra `meta.name`, e senza questo
    // allineamento lo stesso progetto compare con due nomi diversi nei due
    // punti. Si vede appena si importa un bundle scegliendo un nome — cioè
    // sempre, nel pull da un dispositivo.
    let name_was_explicit = q.name.as_deref().is_some_and(|n| !n.trim().is_empty());
    let raw_name = match q.name.filter(|n| !n.trim().is_empty()) {
        Some(n) => n,
        None => {
            // Read manifest.json from the archive.
            match read_zip_entry(&mut archive, "manifest.json") {
                Ok(Some(bytes)) => match serde_json::from_slice::<UploadManifest>(&bytes) {
                    Ok(m) => m.name,
                    Err(e) => {
                        return (
                            StatusCode::BAD_REQUEST,
                            format!("manifest.json parse error: {e}"),
                        )
                            .into_response()
                    }
                },
                Ok(None) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        "ZIP has no manifest.json — supply ?name= query param",
                    )
                        .into_response()
                }
                Err(e) => {
                    return (StatusCode::BAD_REQUEST, format!("zip read error: {e}"))
                        .into_response()
                }
            }
        }
    };

    let safe_name = match safe_project_name(&raw_name) {
        Ok(n) => n,
        Err(msg) => return (StatusCode::BAD_REQUEST, msg).into_response(),
    };

    // 3. Resolve the parent directory (default projects_root, or a chosen
    //    absolute path inside it — Q46), then reject if the folder already
    //    exists — include the real name so the client can display a
    //    confirmation dialog before deleting + re-uploading.
    let parent_dir: PathBuf = match q.parent_path.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(p) => {
            let parent = PathBuf::from(p);
            if !parent.is_absolute() {
                return (
                    StatusCode::BAD_REQUEST,
                    "parent_path must be an absolute path",
                )
                    .into_response();
            }
            // Q46 anche qui, dal 07-10-2026. Prima questo ramo faceva un
            // `create_dir_all` su **qualunque** percorso assoluto, senza
            // passare dal confinamento: un chiamante poteva materializzare
            // alberi di directory ovunque il processo potesse scrivere, e
            // depositarci dentro un progetto. `create_project` era stato
            // corretto il 09-09; questo no, ed è rimasto aperto un mese.
            //
            // Si usa `dentro_radice_nuovo` e non `dentro_radice` perché qui
            // una cartella nuova ci vuole davvero: è il caso «primo progetto
            // di un'azienda», cioè `<radice>/<azienda>` che ancora non esiste.
            // Quella funzione ne concede **una sola**, sotto un genitore che
            // esiste già ed è dentro la radice: una risalita o un percorso
            // profondo inventato vengono rifiutati.
            let parent = match dentro_radice_nuovo(s.projects_root.as_ref(), &parent) {
                Ok(c) => c,
                Err(m) => {
                    return (StatusCode::BAD_REQUEST, format!("parent_path: {m}")).into_response()
                }
            };
            if let Err(e) = tokio::fs::create_dir_all(&parent).await {
                warn!("upload_project_zip: mkdir parent {}: {e}", parent.display());
                return (
                    StatusCode::BAD_REQUEST,
                    format!("cannot create/access parent_path: {e}"),
                )
                    .into_response();
            }
            parent
        }
        None => match cartella_dell_azienda(&s, q.azienda_id).await {
            Ok(p) => p,
            Err(m) => return (StatusCode::BAD_REQUEST, m).into_response(),
        },
    };
    // In deploy la cartella DEVE esistere già: il conflitto non è un errore.
    let chiave_caricato = crate::project_registry::riferimento(
        &segmento_da_percorso(s.projects_root.as_path(), &parent_dir.join(&safe_name)),
        &safe_name,
    );
    if !q.deploy && s.known_projects.get_path(&chiave_caricato).await.is_some() {
        return (
            StatusCode::CONFLICT,
            axum::Json(serde_json::json!({ "name": safe_name })),
        )
            .into_response();
    }
    let target = parent_dir.join(&safe_name);
    if !q.deploy && tokio::fs::try_exists(&target).await.unwrap_or(false) {
        return (
            StatusCode::CONFLICT,
            axum::Json(serde_json::json!({ "name": safe_name })),
        )
            .into_response();
    }
    if let Err(e) = tokio::fs::create_dir_all(&target).await {
        warn!("upload_project_zip: mkdir {}: {e}", target.display());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot create project dir",
        )
            .into_response();
    }

    // 4. Extract every file from the ZIP into the project folder.
    //    Rollback: solo per una cartella creata da noi adesso. In deploy la
    //    cartella conteneva già `history/` & co. e cancellarla vanificherebbe
    //    tutto il fix.
    // The users of the panel before the bundle arrives, for `keep_passwords`.
    let keep_passwords = q.replace_users == Some(true) && q.keep_passwords == Some(true);
    let users_before = if keep_passwords {
        users_file_on_disk(&target).await
    } else {
        String::new()
    };
    let file_names = match extract_bundle_into(&mut archive, &target, q.replace_users).await {
        Ok(n) => n,
        Err((code, msg)) => {
            if !q.deploy {
                let _ = tokio::fs::remove_dir_all(&target).await;
            }
            return (code, msg).into_response();
        }
    };
    if keep_passwords && file_names.iter().any(|n| n == "users.yaml") {
        keep_panel_passwords_in(&target, &users_before).await;
    }

    // 4b. Progetto senza utenti ⇒ dispositivo senza utenti: il pannello
    //     rispecchia il progetto (decisione del maintainer, 2026-09-11).
    //     Conseguenza dichiarata: senza nemmeno un account di recupero da
    //     variabili d'ambiente il runtime riparte in no-auth, cioè accessibile
    //     senza password. L'editor lo fa confermare prima di arrivare qui.
    if deve_svuotare_utenti(
        q.replace_users,
        file_names.iter().any(|n| n == "users.yaml"),
    ) {
        let path = target.join("users.yaml");
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {
                info!("deploy: il progetto non ha utenti — users.yaml rimosso dal dispositivo")
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // Non fatale: il progetto è già arrivato tutto. Fallire qui
            // lascerebbe il dispositivo con le pagine nuove e nessun modo di
            // saperlo; l'incoerenza si vede dal log e dagli account rimasti.
            Err(e) => warn!("upload_project_zip: remove {}: {e}", path.display()),
        }
    }

    // 5. Allinea `meta.name` alla cartella quando il nome l'ha scelto il
    //    chiamante. Si passa da `serde_yaml::Value` e non dalla struct
    //    `Project` di proposito: il giro dalla struct tipizzata perderebbe le
    //    chiavi che questo binario non conosce (bundle scritto da una versione
    //    più nuova), stesso motivo per cui l'import usa `merge_preserved`.
    //
    //    In deploy è un no-op: `remote_deploy` passa il nome letto dal manifest,
    //    quindi coincide già con quello dentro project.yaml.
    if name_was_explicit {
        let yaml_path = target.join("project.yaml");
        // Q30: leggi-modifica-scrivi su project.yaml. Come sopra tiene già
        // `project_switch_lock`, quindi switch → write.
        let _scrittura = s.project_write_lock.lock().await;
        if let Ok(text) = tokio::fs::read_to_string(&yaml_path).await {
            match serde_yaml::from_str::<serde_yaml::Value>(&text) {
                Ok(mut doc) => {
                    let differs = doc.get("meta").and_then(|m| m.get("name")).and_then(|n| n.as_str())
                        != Some(safe_name.as_str());
                    if differs {
                        if let Some(meta) = doc.get_mut("meta").and_then(|m| m.as_mapping_mut()) {
                            meta.insert(
                                serde_yaml::Value::String("name".into()),
                                serde_yaml::Value::String(safe_name.clone()),
                            );
                            match serde_yaml::to_string(&doc) {
                                Ok(out) => {
                                    if let Err(e) = crate::router::scrivi_atomico(&yaml_path, out.as_bytes()).await {
                                        warn!("upload_project_zip: rewrite meta.name: {e}");
                                    } else {
                                        info!(name = %safe_name, "meta.name allineato al nome scelto");
                                    }
                                }
                                Err(e) => warn!("upload_project_zip: serialize project.yaml: {e}"),
                            }
                        }
                    }
                }
                // Un project.yaml illeggibile è un problema che si manifesterà
                // all'apertura con un messaggio molto più chiaro di qualunque
                // cosa potremmo dire qui: non è questo il punto in cui fermarsi.
                Err(e) => warn!("upload_project_zip: project.yaml non interpretabile, meta.name lasciato com'è: {e}"),
            }
        }
    }

    s.known_projects.touch(&chiave_caricato, &target).await;
    // Se lo ZIP ha sostituito il progetto **aperto**, i viewer lo devono sapere da
    // qui: prima il segnale arrivava solo dall'«apri» che il deploy remoto fa
    // subito dopo, e se quello falliva i file erano nuovi e nessuno ricaricava
    // (piano docs/archive/2026-10-14-revisione-ide-collaudo-wp630.md).
    if s.project_dir.read().await.as_deref() == Some(target.as_path()) {
        crate::router::signal_project_changed(&s, "import");
    }
    info!(name = %safe_name, "project created from uploaded ZIP");
    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "name": safe_name, "riferimento": chiave_caricato })),
    )
        .into_response()
}

/// Extracts every entry of a project bundle into `target` (the upload and the
/// hot deploy, 13-12-2026). `manifest.json` stays out; `users.yaml` stays out
/// when the caller asked so ([`salta_users_yaml`]); a path with `..` or a
/// leading `/` is skipped. `secrets.yaml` gets mode 0600. Returns the names of
/// the entries in the bundle.
pub(crate) async fn extract_bundle_into<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    target: &StdPath,
    replace_users: Option<bool>,
) -> Result<Vec<String>, (StatusCode, &'static str)> {
    let file_names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    for entry_name in &file_names {
        if entry_name == "manifest.json" {
            continue; // metadata only — not needed on disk
        }
        // Gli utenti arrivano col progetto, salvo richiesta contraria.
        if entry_name == "users.yaml" && salta_users_yaml(replace_users) {
            info!("deploy: users.yaml dello ZIP ignorato — «Sostituisci anche gli utenti» spenta");
            continue;
        }
        // Safety: reject traversal paths.
        if entry_name.contains("..") || entry_name.starts_with('/') {
            warn!("extract_bundle_into: skipping suspicious entry '{entry_name}'");
            continue;
        }
        let dest = target.join(entry_name);
        // Ensure parent dirs exist (e.g. synoptics/).
        if let Some(parent) = dest.parent() {
            if let Err(e) = tokio::fs::create_dir_all(parent).await {
                warn!("extract_bundle_into: mkdir {}: {e}", parent.display());
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "cannot create subdirectory",
                ));
            }
        }
        match read_zip_entry(archive, entry_name) {
            Ok(Some(bytes)) => {
                if let Err(e) = tokio::fs::write(&dest, bytes).await {
                    warn!("extract_bundle_into: write {entry_name}: {e}");
                    return Err((StatusCode::INTERNAL_SERVER_ERROR, "write failed"));
                }
                // Passo 2, 2d: secrets.yaml è 0600 dovunque venga scritto, non
                // solo da segreti::scrivi_segreti. L'estrazione generica sopra
                // usa i permessi di default (umask): qui si stringono. Assente
                // dallo ZIP → il dispositivo tiene il suo secrets.yaml, che
                // questo ciclo non tocca affatto (conferma 2 del maintainer).
                if entry_name == "secrets.yaml" {
                    use std::os::unix::fs::PermissionsExt;
                    if let Err(e) =
                        tokio::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o600))
                            .await
                    {
                        warn!("extract_bundle_into: chmod secrets.yaml: {e}");
                    }
                }
            }
            Ok(None) => { /* entry disappeared between listing and reading — skip */ }
            Err(e) => {
                warn!("extract_bundle_into: read {entry_name}: {e}");
                return Err((StatusCode::INTERNAL_SERVER_ERROR, "zip read failed"));
            }
        }
    }
    Ok(file_names)
}

/// Read a named entry from a ZipArchive into a byte vector.
/// Returns `Ok(None)` if the entry does not exist.
fn read_zip_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> zip::result::ZipResult<Option<Vec<u8>>> {
    match archive.by_name(name) {
        // No longer than it declares: `zip_limits::check` added those up.
        Ok(mut entry) => Ok(Some(
            crate::zip_limits::read_entry(&mut entry).map_err(zip::result::ZipError::Io)?,
        )),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(e),
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// `PUT /api/auth/users-file` — sostituisce `users.yaml` del progetto attivo con
/// il corpo della richiesta (YAML), poi ricarica lo store di autenticazione.
///
/// È il lato ricevente di "Aggiorna utenti sul dispositivo". Dall'11-09-2026 gli
/// utenti viaggiano già col deploy (appartengono al progetto); questa resta la
/// via per mandarli **da soli**, senza ridistribuire il progetto — utile quando
/// sul dispositivo gira lo stesso progetto e sono cambiate solo le password. Si
/// trasferisce il file, che contiene gli hash Argon2: le password restano ignote
/// a chi lo spedisce.
///
/// Due rifiuti deliberati, entrambi perché il danno sarebbe irreversibile e
/// scoperto tardi (nessuno riesce più a entrare nel pannello):
///   - YAML non valido o senza la chiave `users`;
///   - lista **vuota**, che lascerebbe il dispositivo senza account.
///
/// Ricaricare lo store invalida tutte le sessioni: chi era collegato rifà il
/// login. È inevitabile — le credenziali sono cambiate — e va detto al chiamante.
/// `?keep_passwords=true` (19-12-2026): the users that the panel already has
/// keep the password and the «change password» flag of the panel. Absent =
/// the file arrives as it is, as before.
#[derive(Debug, Default, serde::Deserialize)]
pub struct UsersFileQuery {
    #[serde(default)]
    pub keep_passwords: Option<bool>,
}

/// The `users.yaml` of the open project on this panel; empty when there is
/// none.
pub(crate) async fn users_file_on_disk(dir: &StdPath) -> String {
    tokio::fs::read_to_string(dir.join("users.yaml"))
        .await
        .unwrap_or_default()
}

/// The incoming `users.yaml` with the passwords of `device_text`, or the
/// incoming text when it does not parse (the caller then refuses or writes it
/// as before).
pub(crate) fn with_device_passwords(device_text: &str, incoming: String) -> String {
    match hmi_auth::user_files::keep_device_passwords(device_text, &incoming) {
        Ok(merged) => merged,
        Err(e) => {
            warn!("keep_passwords: {e:#}");
            incoming
        }
    }
}

/// After a bundle wrote `users.yaml` in `dir`: the users that were already in
/// `before` get their password back. Not fatal: on an error the file of the
/// bundle stays, as before this option.
pub(crate) async fn keep_panel_passwords_in(dir: &StdPath, before: &str) {
    if before.trim().is_empty() {
        return;
    }
    let path = dir.join("users.yaml");
    let incoming = users_file_on_disk(dir).await;
    let merged = with_device_passwords(before, incoming);
    match tokio::fs::write(&path, merged.as_bytes()).await {
        Ok(()) => info!("deploy: users of the project, passwords of the panel kept"),
        Err(e) => warn!("deploy: keep_passwords: write {}: {e}", path.display()),
    }
}

/// `POST /api/auth/users-file/compare` — what would change if `body` replaced
/// the users of the panel (plan `2026-12-19-utenti-password-del-pannello`).
/// Changes nothing, and never answers a password hash.
pub async fn compare_users_file(State(s): State<AppState>, body: String) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let device = users_file_on_disk(&dir).await;
    match hmi_auth::user_files::compare_user_files(&device, &body) {
        Ok(users) => Json(serde_json::json!({ "users": users })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            format!("users.yaml non valido: {e}"),
        )
            .into_response(),
    }
}

pub async fn replace_users_file(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<UsersFileQuery>,
    body: String,
) -> Response {
    let names = crate::remote::read_usernames(&body);
    if names.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            "users.yaml non valido o senza utenti: rifiutato per non lasciare il dispositivo senza account.",
        ).into_response();
    }
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let path = dir.join("users.yaml");
    let keep = q.keep_passwords == Some(true);
    let body = if keep {
        with_device_passwords(&users_file_on_disk(&dir).await, body)
    } else {
        body
    };
    if let Err(e) = tokio::fs::write(&path, body.as_bytes()).await {
        warn!("replace_users_file: write {}: {e}", path.display());
        return (StatusCode::INTERNAL_SERVER_ERROR, "cannot write users.yaml").into_response();
    }
    s.audit.log(
        "auth.users_replaced",
        Some(user.username),
        serde_json::json!({
            "count": names.len(), "users": names.clone(), "keep_passwords": keep,
        }),
    );
    if let Err(e) = s.auth.swap_store(path, build_seed_accounts()).await {
        warn!("replace_users_file: swap_store: {e:#}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("utenti scritti ma non ricaricati: {e}"),
        )
            .into_response();
    }
    info!(
        count = names.len(),
        "users.yaml replaced from remote — all sessions invalidated"
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({ "users": names.len() })),
    )
        .into_response()
}

// ── MQTT client_id resolution ───────────────────────────────────────────────
//
// `client_id` in project.yaml is a literal string, identical on every
// instance that opens the project — IDE included. Deploying the same
// project to several devices (or testing from the IDE while a device is
// live) makes them all connect to the broker with the exact same
// client_id, and the broker (standard MQTT behaviour: a new connection
// with an already-connected client_id evicts the old session) keeps
// kicking whichever side is older. Two independent opt-in mitigations,
// applied in `resolve_mqtt_client_ids` right before sources start:
//   - `random_client_id` (in project.yaml, travels with the project):
//     glues this instance's persisted `instance_id` to `client_id` as a
//     prefix/suffix, so every instance — IDE and every device — gets a
//     distinct-but-recognizable id automatically.
//   - a manual per-device override (NOT in project.yaml, see
//     `set_mqtt_client_id_override` below): lets an operator pin an exact
//     client_id on one specific device, e.g. to match a broker ACL.
// The two are mutually exclusive per source: Random wins if enabled, the
// override endpoint refuses to write one while it's on.

fn client_id_overrides_path(config_dir: &StdPath) -> PathBuf {
    config_dir.join("mqtt_client_id_overrides.yaml")
}

fn load_client_id_overrides(config_dir: &StdPath) -> std::collections::HashMap<String, String> {
    std::fs::read_to_string(client_id_overrides_path(config_dir))
        .ok()
        .and_then(|text| serde_yaml::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_client_id_overrides(
    config_dir: &StdPath,
    overrides: &std::collections::HashMap<String, String>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let yaml = serde_yaml::to_string(overrides).unwrap_or_default();
    std::fs::write(client_id_overrides_path(config_dir), yaml)
}

/// Applies, in place, the effective wire `client_id` of every MQTT source in
/// `sources`. Called once, right before the resolved list reaches
/// `SourceSupervisor::reload` — the supervisor itself stays generic and
/// never sees the literal project.yaml value.
pub(crate) fn resolve_mqtt_client_ids(
    project_name: &str,
    sources: &mut [SourceDef],
    config_dir: &StdPath,
    instance_id: &str,
) {
    let overrides = load_client_id_overrides(config_dir);
    for src in sources.iter_mut() {
        let SourceDef::Mqtt(cfg) = src else { continue };
        if cfg.random_client_id.as_ref().is_some_and(|r| r.enabled) {
            let position = cfg.random_client_id.as_ref().unwrap().position;
            cfg.client_id = match position {
                AffixPosition::Suffix => format!("{}-{instance_id}", cfg.client_id),
                AffixPosition::Prefix => format!("{instance_id}-{}", cfg.client_id),
            };
            continue;
        }
        if let Some(over) = overrides.get(&format!("{project_name}/{}", cfg.id)) {
            cfg.client_id = over.clone();
        }
    }
}

#[derive(Deserialize)]
pub struct ClientIdOverrideBody {
    #[serde(default)]
    pub client_id: Option<String>,
}

/// `PUT /api/mqtt/source/:id/client-id-override` — force a specific wire
/// `client_id` for one MQTT source, on **this device only**, without
/// touching `project.yaml`. Persisted in
/// `config_dir/mqtt_client_id_overrides.yaml` — external to the project, so
/// a redeploy doesn't silently erase it. Send `client_id: null` (or an
/// empty string) to clear a previously-set override.
///
/// Refuses (400) if the source has `random_client_id` enabled: the two
/// mechanisms are alternatives, not layered — overriding a value the
/// device already derives on its own would be confusing state to reason
/// about ("what is this device's client_id right now?" should have exactly
/// one answer).
pub async fn set_mqtt_client_id_override(
    State(s): State<AppState>,
    Path(source_id): Path<String>,
    Json(body): Json<ClientIdOverrideBody>,
) -> Response {
    let dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(c) => return c.into_response(),
    };
    let mut project = match Project::load(&dir) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project parse error: {e:#}"),
            )
                .into_response();
        }
    };

    let mqtt_cfg = project.sources.iter().find_map(|src| match src {
        SourceDef::Mqtt(cfg) if cfg.id == source_id => Some(cfg),
        _ => None,
    });
    let Some(cfg) = mqtt_cfg else {
        return (StatusCode::NOT_FOUND, "nessuna sorgente MQTT con questo id").into_response();
    };
    if cfg.random_client_id.as_ref().is_some_and(|r| r.enabled) {
        return (
            StatusCode::BAD_REQUEST,
            "questa sorgente ha \"Random Client ID\" attivo: disattivalo prima di impostare un override manuale",
        ).into_response();
    }

    let key = format!("{}/{source_id}", project.meta.name);
    let mut overrides = load_client_id_overrides(&s.config_dir);
    match body.client_id.as_deref().map(str::trim) {
        Some(v) if !v.is_empty() => {
            overrides.insert(key, v.to_string());
        }
        _ => {
            overrides.remove(&key);
        }
    }
    if let Err(e) = save_client_id_overrides(&s.config_dir, &overrides) {
        warn!("set_mqtt_client_id_override: write failed: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "impossibile salvare l'override",
        )
            .into_response();
    }

    resolve_mqtt_client_ids(
        &project.meta.name,
        &mut project.sources,
        &s.config_dir,
        &s.instance_id,
    );
    let (started, stopped, replaced) = s.supervisor.reload(project.sources).await;
    info!(source = %source_id, started, stopped, replaced, "mqtt client_id override applied");
    (StatusCode::OK, Json(serde_json::json!({ "applied": true }))).into_response()
}

/// Default per-project SQLite datastore injected when a project has none.
/// Stores history inside the project directory so it travels with backups.
///
/// `pub` (not `pub(crate)`): also called from `sws-runtime`'s boot-time
/// auto-open path (`main.rs`), a different crate — see the injection there
/// for why it needs to run in both places.
pub fn default_datastore() -> DatastoreConfig {
    DatastoreConfig {
        id: "default".into(),
        label: "Storico locale".into(),
        backend: DatastoreBackendConfig::Sqlite {
            path: "history/historian.db".into(),
        },
        retention_rows: None,
        retention_days: None,
    }
}

/// Re-read HMI_ADMIN_PASSWORD etc. from env so a freshly-opened project
/// without a `users.yaml` gets seeded. Mirrors main.rs bootstrap.
pub(crate) fn build_seed_accounts() -> Vec<(String, hmi_auth::Role, String)> {
    use hmi_auth::Role;
    let mut accounts: Vec<(String, Role, String)> = Vec::new();
    let admin_user = std::env::var("HMI_ADMIN_USER").unwrap_or_else(|_| "admin".into());
    if let Ok(pwd) = std::env::var("HMI_ADMIN_PASSWORD") {
        accounts.push((admin_user, Role::Admin, pwd));
    }
    if let Ok(pwd) = std::env::var("HMI_SUPERVISOR_PASSWORD") {
        let user = std::env::var("HMI_SUPERVISOR_USER").unwrap_or_else(|_| "supervisor".into());
        accounts.push((user, Role::Supervisor, pwd));
    }
    if let Ok(pwd) = std::env::var("HMI_OPERATOR_PASSWORD") {
        let user = std::env::var("HMI_OPERATOR_USER").unwrap_or_else(|_| "operator".into());
        accounts.push((user, Role::Operator, pwd));
    }
    if let Ok(pwd) = std::env::var("HMI_VIEWER_PASSWORD") {
        let user = std::env::var("HMI_VIEWER_USER").unwrap_or_else(|_| "viewer".into());
        accounts.push((user, Role::Viewer, pwd));
    }
    accounts
}

/// Rewrite `meta.name` in a copied `project.yaml` to match the user-chosen
/// project folder name, so the ConfigView title reflects the real project
/// name instead of the template's internal id. Used by create (template),
/// rename and duplicate (since 27-11-2026: before, duplicate did not call it).
async fn patch_project_name(yaml_path: &StdPath, name: &str) -> anyhow::Result<()> {
    let raw = tokio::fs::read_to_string(yaml_path).await?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)?;
    if let Some(meta) = doc.get_mut("meta") {
        meta["name"] = serde_yaml::Value::String(name.to_string());
    }
    let updated = serde_yaml::to_string(&doc)?;
    crate::router::scrivi_atomico(yaml_path, updated.as_bytes()).await?;
    Ok(())
}

/// A new plant identity for `meta.plant_id` (27-11-2026): a random UUID v4.
pub(crate) fn new_plant_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Write `meta.plant_id` in a `project.yaml`, or remove it with `None`.
///
/// It works on the raw YAML, as `patch_project_name` does: the typed struct
/// would drop the fields that this build does not know (Q10).
/// The caller holds `project_write_lock`.
pub(crate) async fn patch_plant_id(yaml_path: &StdPath, id: Option<&str>) -> anyhow::Result<()> {
    let raw = tokio::fs::read_to_string(yaml_path).await?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)?;
    if let Some(meta) = doc.get_mut("meta").and_then(|m| m.as_mapping_mut()) {
        let key = serde_yaml::Value::from("plant_id");
        match id {
            Some(id) => {
                meta.insert(key, serde_yaml::Value::from(id));
            }
            None => {
                meta.remove(&key);
            }
        }
    } else {
        anyhow::bail!("project.yaml has no meta section");
    }
    let updated = serde_yaml::to_string(&doc)?;
    crate::router::scrivi_atomico(yaml_path, updated.as_bytes()).await?;
    Ok(())
}

/// A copy becomes another plant: a new `meta.plant_id`, and no `tag_renames`.
/// The renames move the samples of the original's history, and another plant
/// starts without that history (collaudo of 27-11-2026 on the PLX800).
async fn patch_another_plant(yaml_path: &StdPath, id: &str) -> anyhow::Result<()> {
    patch_plant_id(yaml_path, Some(id)).await?;
    let raw = tokio::fs::read_to_string(yaml_path).await?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)?;
    let removed = doc
        .as_mapping_mut()
        .and_then(|m| m.remove(serde_yaml::Value::from("tag_renames")))
        .is_some();
    if removed {
        let updated = serde_yaml::to_string(&doc)?;
        crate::router::scrivi_atomico(yaml_path, updated.as_bytes()).await?;
    }
    Ok(())
}

/// The `meta.plant_id` of a project folder, if its `project.yaml` has one.
/// Every field is optional: a broken file gives `None`, not an error.
pub(crate) fn read_plant_id(dir: &StdPath) -> Option<String> {
    #[derive(Deserialize, Default)]
    struct OnlyMeta {
        #[serde(default)]
        meta: Option<OnlyPlant>,
    }
    #[derive(Deserialize, Default)]
    struct OnlyPlant {
        #[serde(default)]
        plant_id: Option<String>,
    }
    let text = std::fs::read_to_string(dir.join("project.yaml")).ok()?;
    let m: OnlyMeta = serde_yaml::from_str(&text).unwrap_or_default();
    m.meta
        .and_then(|m| m.plant_id)
        .filter(|id| !id.trim().is_empty())
}

/// La tabella lingue con cui nasce un progetto vuoto: **una** lingua, quella di
/// chi lo crea, principale e unica. Nessuna voce — le voci arrivano quando
/// l'autore scrive il primo testo.
///
/// `lang` vuota o assente → `it`, che è la lingua in cui è scritto questo
/// progetto e l'unica scelta che non finge di sapere qualcosa che non sa.
pub(crate) fn lingua_iniziale(lang: Option<&str>) -> hmi_core::LanguageTable {
    let codice = lang
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| l.chars().take(2).collect::<String>().to_lowercase())
        .unwrap_or_else(|| "it".to_string());
    hmi_core::LanguageTable {
        default: codice.clone(),
        langs: vec![codice],
        entries: vec![],
    }
}

/// Le sorgenti che non hanno indirizzi da rivedere: leggono la macchina su cui
/// gira il runtime. Un template fatto solo di queste (03-10-2026, `tc620-sistema`)
/// non deve partire con le sorgenti ferme: non c'è niente dell'esempio da
/// correggere, e il pannello mostrava tutto «Uncertain» senza dire perché.
/// `plx800_io` reads the PLX800 I/O module of the same machine through its
/// fixed shared-memory segment: there is no address to review (23-11-2026,
/// found on the PLX800 with the `plx800-io` template).
/// `logiclab` reads the PLC of the same machine through the plugin inside
/// LLExec (30-11-2026): no address either.
const SORGENTI_LOCALI: &[&str] = &["host", "plx800_io", "logiclab"];

/// Il progetto ha almeno una sorgente che parla con qualcun altro (un PLC, un
/// broker, un server): solo allora gli indirizzi dell'esempio vanno rivisti.
fn ha_sorgenti_con_indirizzi(doc: &serde_yaml::Value) -> bool {
    doc.get("sources")
        .and_then(|s| s.as_sequence())
        .is_some_and(|v| {
            v.iter().any(|s| {
                s.get("kind")
                    .and_then(|k| k.as_str())
                    .is_none_or(|k| !SORGENTI_LOCALI.contains(&k))
            })
        })
}

/// Accende `sorgenti_da_rivedere` sul progetto appena copiato da un template.
///
/// Sta qui e non dentro `patch_project_name` per la stessa ragione di
/// `stamp_saved_by`: quella funzione la usa anche il rinomina, e un rinomina
/// non deve rimettere in discussione sorgenti che l'utente ha già confermato.
async fn segna_sorgenti_da_rivedere(yaml_path: &StdPath) -> anyhow::Result<()> {
    let raw = tokio::fs::read_to_string(yaml_path).await?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)?;
    if !ha_sorgenti_con_indirizzi(&doc) {
        return Ok(());
    }
    if let Some(m) = doc.as_mapping_mut() {
        m.insert(
            serde_yaml::Value::String("sorgenti_da_rivedere".into()),
            serde_yaml::Value::Bool(true),
        );
    }
    crate::router::scrivi_atomico(yaml_path, serde_yaml::to_string(&doc)?.as_bytes()).await?;
    Ok(())
}

/// Scrive `saved_by` con la versione di questo runtime.
///
/// Serve al progetto creato **da template**: i file del template si copiano
/// così come sono, e i template non hanno `saved_by` — giustamente, perché un
/// template non è "stato salvato da" una versione. Il progetto però sì: è
/// prodotto adesso, da questo runtime. Senza il timbro, `needs_update()` lo
/// confronta con `None` e l'IDE lo segnala «da aggiornare» al primo minuto di
/// vita, per una deriva che non esiste.
///
/// **Deliberatamente separata da `patch_project_name`**, che è usata anche da
/// `rename_project` e `duplicate_project`: lì il timbro sarebbe sbagliato. Un
/// progetto salvato dalla 2.1.0 e rinominato oggi *è ancora* della 2.1.0, e
/// azzerarne l'avviso nasconderebbe una deriva vera.
///
/// Lavora sullo YAML **grezzo** e non sulla struct tipizzata: passare di lì
/// farebbe cadere i campi che questo build non conosce, che è il difetto di Q10
/// per cui esiste `merge_preserved`.
async fn stamp_saved_by(yaml_path: &StdPath) -> anyhow::Result<()> {
    let raw = tokio::fs::read_to_string(yaml_path).await?;
    let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)?;
    if let Some(map) = doc.as_mapping_mut() {
        map.insert(
            serde_yaml::Value::from("saved_by"),
            serde_yaml::Value::from(hmi_core::project::runtime_version()),
        );
    }
    let updated = serde_yaml::to_string(&doc)?;
    crate::router::scrivi_atomico(yaml_path, updated.as_bytes()).await?;
    Ok(())
}

/// Dot-prefixed working directories this codebase used to create inside a
/// project, mapped to the visible name they migrate to. `.git` is
/// deliberately absent: it's not ours to rename — git itself hardcodes that
/// name, and a project versioned via "Versionamento progetto" needs it
/// exactly as-is.
const LEGACY_HIDDEN_DIRS: &[(&str, &str)] = &[
    (".history", "history"),
    (".bak", "backups"),
    (".opcua-pki", "opcua-pki"),
];

/// Passo 2, sotto-passo 2c: se `project.yaml` ha ancora uno o più dei sette
/// segreti in chiaro (`hmi_core::segreti::segreti_in_chiaro`), fa un backup
/// **prima** di toccare qualunque file — un progetto già migrato non ne
/// produce uno a ogni apertura, perché non c'è niente da migrare — poi sposta
/// i segreti in `secrets.yaml` (`hmi_core::segreti::migra`). Silenzioso e
/// senza effetto quando non c'è nulla da fare: la funzione è pensata per
/// essere chiamata a **ogni** apertura, non solo la prima.
///
/// Ritorna quanti campi ha spostato, per chi vuole scriverlo nell'audit
/// (`open_project`, con l'utente); il boot (`main.rs`, dove l'audit non
/// esiste ancora — nasce con `AppState` in `router::build()`) lo ignora e si
/// affida al solo `tracing::info!` qui sotto.
///
/// Se il backup fallisce, la migrazione **non parte**: spostare un segreto
/// senza una via per tornare indietro non è la garanzia che il maintainer ha
/// confermato (Passo 2, conferma 5 — i backup vecchi restano in chiaro e si
/// avverte soltanto, ma un backup che dovrebbe esserci e non c'è è un'altra
/// cosa: qui si può evitarlo, quindi si evita).
///
/// Stesso schema di [`migrate_legacy_project_dirs`] qui sotto (stessi due
/// chiamanti, stesso motivo per cui bastano loro due).
pub fn migra_segreti_se_serve(project_dir: &StdPath) -> Option<usize> {
    match hmi_core::segreti::segreti_in_chiaro(project_dir) {
        Ok(0) => return None,
        Ok(_) => {}
        Err(e) => {
            warn!("migra_segreti_se_serve: {e:#}");
            return None;
        }
    }
    if let Err(e) = crate::backups::backup_now(project_dir) {
        warn!("migra_segreti_se_serve: backup fallito, migrazione rimandata: {e}");
        return None;
    }
    match hmi_core::segreti::migra(project_dir) {
        Ok(n) => {
            info!(n, dir = %project_dir.display(), "segreti migrati in secrets.yaml");
            Some(n)
        }
        Err(e) => {
            warn!("migra_segreti_se_serve: migrazione fallita dopo il backup: {e:#}");
            None
        }
    }
}

/// Migrates a project's legacy dot-prefixed working directories (historian
/// DB, backup snapshots, OPC-UA PKI store) to their new visible names, and
/// keeps the SQLite datastore path in `project.yaml` in sync so it doesn't
/// keep pointing at a folder that no longer exists. Idempotent — a project
/// already migrated (or one that never had these directories) is untouched.
///
/// Called once whenever a project directory becomes the active one (runtime
/// boot auto-open in `main.rs`, and `open_project` here) — the only two
/// places that resolve the historian/PKI paths for a project, see their
/// call sites for why nothing else needs to run this.
pub fn migrate_legacy_project_dirs(project_dir: &StdPath) {
    for (old, new) in LEGACY_HIDDEN_DIRS {
        let old_path = project_dir.join(old);
        let new_path = project_dir.join(new);
        if !old_path.exists() || new_path.exists() {
            continue;
        }
        match std::fs::rename(&old_path, &new_path) {
            Ok(()) => {
                info!(project = %project_dir.display(), old, new, "migrated legacy hidden directory")
            }
            Err(e) => {
                warn!(project = %project_dir.display(), old, new, "migrate_legacy_project_dirs: rename failed: {e}")
            }
        }
    }
    migrate_legacy_sqlite_path(project_dir);
}

/// The `.history` → `history` rename above only moves the folder; if
/// `project.yaml` stores the exact legacy default path (`.history/historian.db`
/// — written whenever a project ever got the default datastore injected and
/// then saved), the datastore would keep looking for the old location.
/// Any other value (custom path, absolute path, non-SQLite backend) is left
/// untouched — this only follows the one rename this migration performs.
fn migrate_legacy_sqlite_path(project_dir: &StdPath) {
    let yaml_path = project_dir.join("project.yaml");
    let Ok(raw) = std::fs::read_to_string(&yaml_path) else {
        return;
    };
    let Ok(mut doc) = serde_yaml::from_str::<serde_yaml::Value>(&raw) else {
        return;
    };
    let Some(datastores) = doc.get_mut("datastores").and_then(|d| d.as_sequence_mut()) else {
        return;
    };
    let mut changed = false;
    for ds in datastores {
        let Some(backend) = ds.get_mut("backend") else {
            continue;
        };
        if backend.get("kind").and_then(|k| k.as_str()) != Some("sqlite") {
            continue;
        }
        if backend.get("path").and_then(|p| p.as_str()) == Some(".history/historian.db") {
            backend["path"] = serde_yaml::Value::String("history/historian.db".into());
            changed = true;
        }
    }
    if !changed {
        return;
    }
    match serde_yaml::to_string(&doc) {
        Ok(updated) => {
            if let Err(e) = crate::router::scrivi_atomico_sync(&yaml_path, updated.as_bytes()) {
                warn!(
                    "migrate_legacy_sqlite_path: write {}: {e}",
                    yaml_path.display()
                );
            }
        }
        Err(e) => warn!(
            "migrate_legacy_sqlite_path: serialize {}: {e}",
            yaml_path.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    /// Anomaly A1 on the TC620 (19-12-2026): a deploy with the users of the
    /// project, and «keep the passwords», gives the panel users back their
    /// password and keeps everything else of the project.
    #[tokio::test]
    async fn a_bundle_with_users_keeps_the_panel_passwords() {
        let d = tempfile::tempdir().unwrap();
        let before = "users:\n- username: admin\n  password_hash: PANEL\n  role: Admin\n";
        std::fs::write(
            d.path().join("users.yaml"),
            "users:\n- username: admin\n  password_hash: PROJECT\n  role: Admin\n  remote_access: true\n  must_change_password: true\n- username: op\n  password_hash: OP\n  role: Operator\n",
        )
        .unwrap();
        super::keep_panel_passwords_in(d.path(), before).await;
        let after = std::fs::read_to_string(d.path().join("users.yaml")).unwrap();
        assert!(
            after.contains("PANEL") && !after.contains("PROJECT"),
            "{after}"
        );
        assert!(after.contains("remote_access: true"), "{after}");
        assert!(
            after.contains("OP"),
            "a new user arrives with its password: {after}"
        );
        assert!(!after.contains("must_change_password: true"), "{after}");
    }

    /// A panel with no users file: the users of the bundle stay as they are.
    #[tokio::test]
    async fn no_users_on_the_panel_the_bundle_users_stay() {
        let d = tempfile::tempdir().unwrap();
        let incoming = "users:\n- username: admin\n  password_hash: PROJECT\n  role: Admin\n";
        std::fs::write(d.path().join("users.yaml"), incoming).unwrap();
        super::keep_panel_passwords_in(d.path(), "").await;
        assert_eq!(
            std::fs::read_to_string(d.path().join("users.yaml")).unwrap(),
            incoming
        );
    }

    /// Quanti progetti ha un'azienda, contati come lo spazio.
    ///
    /// Il caso che conta davvero e' l'azienda **implicita**, che vive nella
    /// radice: li' le cartelle delle altre aziende stanno accanto ai progetti,
    /// e contarle come progetti darebbe «3 di 3» a chi non ne ha nessuno.
    #[test]
    fn i_progetti_di_un_azienda_si_contano_come_lo_spazio() {
        fn azienda(id: i64, cartella: &str, implicita: bool) -> hmi_identita::Azienda {
            hmi_identita::Azienda {
                id,
                nome: format!("a{id}"),
                stato: hmi_identita::StatoAzienda::InProva,
                marchio: None,
                versione_predefinita: None,
                implicita,
                cartella: cartella.to_string(),
                max_progetti_aperti: None,
                max_progetti_totali: None,
                max_pannelli: None,
                max_byte: None,
                personale: false,
                smtp_host: None,
                smtp_porta: None,
                smtp_da: None,
                smtp_utente: None,
                smtp_password: None,
                smtp_password_impostata: false,
                smtp_starttls: None,
                creata_ms: 0,
            }
        }
        let d = tempfile::tempdir().unwrap();
        let radice = d.path();
        // Due progetti nella radice (dell'implicita), una cartella d'azienda
        // con tre progetti dentro, e un file sciolto che non e' un progetto.
        std::fs::create_dir_all(radice.join("impianto")).unwrap();
        std::fs::create_dir_all(radice.join("prova")).unwrap();
        std::fs::write(radice.join("non-una-cartella.txt"), b"x").unwrap();
        for n in ["uno", "due", "tre"] {
            std::fs::create_dir_all(radice.join("u7").join(n)).unwrap();
        }
        let implicita = azienda(1, "", true);
        let personale = azienda(2, "u7", false);
        let tutte = vec![implicita.clone(), personale.clone()];

        assert_eq!(
            super::quanti_progetti(radice, &personale, &tutte),
            3,
            "l'azienda con la sua cartella conta cio' che ci sta dentro"
        );
        assert_eq!(
            super::quanti_progetti(radice, &implicita, &tutte),
            2,
            "l'implicita conta la radice SALTANDO le cartelle delle altre aziende, \
             e i file sciolti non sono progetti"
        );

        // Una cartella d'azienda vuota: zero, non «la radice».
        let vuota = azienda(3, "u9", false);
        assert_eq!(super::quanti_progetti(radice, &vuota, &tutte), 0);
    }

    use super::*;

    /// Fase 4d: il **nome del tipo** di ogni istanza arriva fino al `TagDb`.
    ///
    /// Serve al server OPC-UA, che pubblica una struttura come `DataType`: due
    /// istanze dello stesso tipo devono dichiarare lo **stesso** tipo, e col
    /// solo id del tag ognuna ne genererebbe uno suo — il contrario del motivo
    /// per cui si pubblica una struttura.
    #[tokio::test]
    async fn il_nome_del_tipo_arriva_al_tagdb() {
        let db = TagDb::new(8);
        let derived: DerivedTagsRegistry = Default::default();
        let generators: GeneratorTagsRegistry = Default::default();
        let tag =
            |yaml: &str| -> hmi_core::TagDef { serde_yaml::from_str(yaml).expect("tag di prova") };
        let tipi: Vec<hmi_core::TypeDef> = serde_yaml::from_str(
            "- id: Motore\n  members:\n    - { name: velocita, data_type: f32 }\n    - { name: marcia, data_type: bool }\n",
        )
        .expect("tipi di prova");
        let tags = vec![
            tag("{ id: motore1, type_ref: Motore }"),
            tag("{ id: motore2, type_ref: Motore }"),
            tag("{ id: soglie, array: [4], data_type: u16 }"),
            tag("{ id: temperatura, data_type: f32 }"),
            tag("{ id: rotto, type_ref: TipoCheNonEsiste }"),
        ];
        apply_tags(&db, &derived, &generators, &tags, &tipi).await;

        assert_eq!(
            db.tipo_struttura("motore1").await.as_deref(),
            Some("Motore")
        );
        assert_eq!(
            db.tipo_struttura("motore2").await.as_deref(),
            Some("Motore"),
            "due istanze dello stesso tipo devono dire lo STESSO nome"
        );
        assert_eq!(
            db.tipo_struttura("soglie").await,
            None,
            "un array di scalari è una radice, ma non è una struttura da pubblicare"
        );
        assert_eq!(
            db.tipo_struttura("temperatura").await,
            None,
            "uno scalare non ha un tipo struttura"
        );
        assert_eq!(
            db.tipo_struttura("rotto").await,
            None,
            "un type_ref che build_forme ha scartato non deve comparire qui: il server proverebbe a \
             pubblicare il DataType di una forma che non esiste"
        );
    }

    /// Fase 0d: un posto solo installa i tag nel runtime, e fa sempre tutto.
    /// Prima la ricarica da git non aggiornava scale, tipi e ruoli e non
    /// toglieva i tag spariti; l'import CSV saltava scale, tipi e ruoli.
    #[tokio::test]
    async fn apply_tags_semina_toglie_e_aggiorna_tutto() {
        let db = TagDb::new(8);
        let derived: DerivedTagsRegistry = Default::default();
        let generators: GeneratorTagsRegistry = Default::default();
        // Dal YAML, com'è nel progetto: TagDef non ha un Default.
        let tag =
            |yaml: &str| -> hmi_core::TagDef { serde_yaml::from_str(yaml).expect("tag di prova") };
        let scalato =
            tag("id: a\ndata_type: float\nraw_min: 0\nraw_max: 100\neng_min: 0\neng_max: 1000");
        let calcolato = tag("id: c\ndata_type: float\nexpression: 'tags[\"a\"] * 2'");
        let b = tag("id: b\ndata_type: int");
        let a_senza_scala = tag("id: a\ndata_type: float");

        let (seminati, tolti) = apply_tags(
            &db,
            &derived,
            &generators,
            &[scalato.clone(), calcolato.clone(), b.clone()],
            &[],
        )
        .await;
        assert_eq!((seminati, tolti), (3, 0));
        let mut ids: Vec<String> = db.snapshot().await.into_keys().collect();
        ids.sort();
        assert_eq!(ids, ["a", "b", "c"]);
        assert!(
            db.is_computed("c").await,
            "il tag con espressione è calcolato"
        );
        assert_eq!(derived.read().await.len(), 1);
        // La scala c'è: 50 grezzi → 500 ingegneristici, e la coercizione
        // conosce il tipo di `b`.
        assert_eq!(
            db.scale_to_raw("a", hmi_core::TagValue::Float(500.0)).await,
            hmi_core::TagValue::Float(50.0)
        );
        assert_eq!(
            db.coerce_for_write("b", hmi_core::TagValue::Float(7.0))
                .await,
            Ok(hmi_core::TagValue::Int(7))
        );

        // Secondo giro: `c` sparisce, `a` perde la scala. Niente resta indietro.
        let (seminati, tolti) =
            apply_tags(&db, &derived, &generators, &[a_senza_scala, b], &[]).await;
        assert_eq!((seminati, tolti), (0, 1));
        assert!(db.get("c").await.is_none());
        assert!(!db.is_computed("c").await);
        assert!(derived.read().await.is_empty());
        assert_eq!(
            db.scale_to_raw("a", hmi_core::TagValue::Float(500.0)).await,
            hmi_core::TagValue::Float(500.0)
        );

        // Nessun tag = chiusura: tutto azzerato, senza toccare quel che il
        // chiamante ha già svuotato con `clear()`.
        db.clear().await;
        let (seminati, tolti) = apply_tags(&db, &derived, &generators, &[], &[]).await;
        assert_eq!((seminati, tolti), (0, 0));
        assert!(db.snapshot().await.is_empty());
    }

    #[test]
    fn il_deploy_sovrascrive_anche_le_pagine_di_boot() {
        // Senza `boot` qui, una pagina di boot eliminata nell'IDE resterebbe per
        // sempre sul dispositivo dopo un deploy.
        assert!(DESIGN_ARTIFACTS.contains(&"boot"));
    }

    #[test]
    fn un_progetto_vuoto_nasce_con_la_lingua_di_chi_lo_crea() {
        // Prima nasceva con `default: ''` e nessuna lingua: un allarme scritto
        // prima di aprire la scheda Lingue non finiva in tabella, e ogni select
        // delle lingue del progetto era vuoto.
        let t = lingua_iniziale(Some("en"));
        assert_eq!(t.default, "en");
        assert_eq!(t.langs, vec!["en".to_string()]);
        assert!(t.entries.is_empty());
        // `en-US` dal browser → `en`; vuoto o assente → `it`.
        assert_eq!(lingua_iniziale(Some("en-US")).default, "en");
        assert_eq!(lingua_iniziale(Some("  ")).default, "it");
        assert_eq!(lingua_iniziale(None).default, "it");
        assert!(
            !lingua_iniziale(None).default.is_empty(),
            "mai più una lingua principale vuota"
        );
    }

    /// Q58 — creare un progetto da un template accende `sorgenti_da_rivedere`.
    ///
    /// Si prova l'helper e non la rotta intera perché la rotta vuole uno stato
    /// applicativo completo; quello che può rompersi in silenzio è la scrittura
    /// nel YAML — un campo messo nel posto sbagliato, o un `project.yaml` che
    /// dopo non si rilegge più.
    #[test]
    fn solo_le_sorgenti_con_indirizzi_vanno_rivedute() {
        let y = |t: &str| serde_yaml::from_str::<serde_yaml::Value>(t).unwrap();
        assert!(!ha_sorgenti_con_indirizzi(&y(
            "sources:\n- kind: host\n  id: h\n"
        )));
        assert!(!ha_sorgenti_con_indirizzi(&y("meta: {name: x}\n")));
        // The PLX800 I/O module is on the same machine too (23-11-2026).
        assert!(!ha_sorgenti_con_indirizzi(&y(
            "sources:\n- kind: plx800_io\n  id: io\n- kind: host\n  id: h\n"
        )));
        assert!(ha_sorgenti_con_indirizzi(&y(
            "sources:\n- kind: host\n  id: h\n- kind: modbus\n  id: m\n"
        )));
        assert!(ha_sorgenti_con_indirizzi(&y(
            "sources:\n- id: senza_kind\n"
        )));
    }

    #[tokio::test]
    async fn il_flag_finisce_nel_project_yaml_e_il_file_resta_leggibile() {
        let dir = tempfile::tempdir().unwrap();
        let yaml = dir.path().join("project.yaml");
        tokio::fs::write(
            &yaml,
            // Una sorgente con indirizzi: è il caso per cui il flag esiste (dal
            // 03-10-2026 un progetto con sole sorgenti `host` non lo riceve).
            "meta:\n  name: pippo\n  version: 0.1.0\ntags: []\nsources:\n- kind: mqtt\n  id: m\n  host: mqtt.example.invalid\n  port: 1883\n  topics: []\n",
        )
        .await
        .unwrap();

        let prima = Project::load(dir.path()).unwrap();
        assert!(!prima.sorgenti_da_rivedere, "non doveva esserci già");

        segna_sorgenti_da_rivedere(&yaml).await.unwrap();

        let dopo = Project::load(dir.path()).unwrap();
        assert!(
            dopo.sorgenti_da_rivedere,
            "il flag non è arrivato sul disco"
        );
        // Il resto del progetto non si tocca: è un `insert` in una mappa, non
        // una riscrittura.
        assert_eq!(dopo.meta.name, "pippo");
    }

    // ── Uno ZIP fatto a mano (30-10-2026) ────────────────────────────────────
    //
    // Noi scriviamo `Stored`, ma un archivio fatto dal file manager, da `zip` o
    // da Windows è Deflate: senza il codec l'importazione lo rifiutava con
    // «Compression method not supported».

    #[test]
    fn uno_zip_compresso_si_legge() {
        use std::io::Write;
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            z.start_file("project.yaml", opts).unwrap();
            z.write_all("meta:\n  name: compresso\n".repeat(20).as_bytes())
                .unwrap();
            z.finish().unwrap();
        }
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(buf.as_slice())).unwrap();
        assert_eq!(
            a.by_index(0).unwrap().compression(),
            zip::CompressionMethod::Deflated
        );
        let letto = read_zip_entry(&mut a, "project.yaml").unwrap().unwrap();
        assert!(String::from_utf8(letto)
            .unwrap()
            .starts_with("meta:\n  name: compresso"));
    }

    // ── Chi decide di `users.yaml` in un upload (2026-09-11) ────────────────
    //
    // La matrice completa dei tre stati, perché è la regola su cui si regge
    // «gli utenti appartengono al progetto» e l'errore possibile è lasciare un
    // pannello senza account.

    #[test]
    fn import_normale_scrive_gli_utenti_del_bundle_e_non_svuota_mai() {
        // `None` = WelcomeScreen che importa uno ZIP: comportamento storico.
        assert!(!salta_users_yaml(None));
        assert!(!deve_svuotare_utenti(None, true));
        assert!(
            !deve_svuotare_utenti(None, false),
            "un import non deve poter svuotare"
        );
    }

    #[test]
    fn casella_spenta_non_tocca_gli_account_del_dispositivo() {
        assert!(salta_users_yaml(Some(false)));
        assert!(!deve_svuotare_utenti(Some(false), true));
        assert!(!deve_svuotare_utenti(Some(false), false));
    }

    #[test]
    fn casella_accesa_sostituisce_e_se_il_progetto_e_vuoto_svuota() {
        // Bundle con utenti: si estrae e basta, l'estrazione sovrascrive.
        assert!(!salta_users_yaml(Some(true)));
        assert!(!deve_svuotare_utenti(Some(true), true));
        // Bundle senza utenti: l'estrazione non può togliere niente, serve il
        // passo esplicito. È il caso che lascia il pannello senza password.
        assert!(deve_svuotare_utenti(Some(true), false));
    }

    #[test]
    fn safe_project_name_accepts_basic() {
        assert_eq!(safe_project_name("foo").unwrap(), "foo");
        assert_eq!(safe_project_name("foo-bar_2026").unwrap(), "foo-bar_2026");
        assert_eq!(safe_project_name("  foo  ").unwrap(), "foo");
    }

    #[test]
    fn safe_project_name_rejects_traversal_and_slashes() {
        assert!(safe_project_name("").is_err());
        assert!(safe_project_name(".hidden").is_err());
        assert!(safe_project_name("..").is_err());
        assert!(safe_project_name("foo/bar").is_err());
        assert!(safe_project_name("foo\\bar").is_err());
        assert!(safe_project_name("foo:bar").is_err());
        assert!(safe_project_name(&"x".repeat(100)).is_err());
    }

    #[test]
    fn resolve_new_dir_accepts_and_joins() {
        assert_eq!(
            resolve_new_dir("/tmp", "nuova").unwrap(),
            PathBuf::from("/tmp/nuova")
        );
        // both sides are trimmed
        assert_eq!(
            resolve_new_dir("  /tmp  ", " nuova ").unwrap(),
            PathBuf::from("/tmp/nuova")
        );
    }

    #[test]
    fn resolve_new_dir_rejects_relative_parent_and_bad_names() {
        assert!(resolve_new_dir("tmp", "x").is_err()); // not absolute
        assert!(resolve_new_dir("", "x").is_err());
        assert!(resolve_new_dir("/tmp", "").is_err());
        assert!(resolve_new_dir("/tmp", "..").is_err()); // traversal
        assert!(resolve_new_dir("/tmp", "a/b").is_err()); // no nesting
        assert!(resolve_new_dir("/tmp", ".hidden").is_err());
    }

    #[test]
    fn migrate_legacy_project_dirs_renames_old_dot_dirs() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path();
        std::fs::create_dir_all(project.join(".history")).unwrap();
        std::fs::write(project.join(".history/historian.db"), b"db").unwrap();
        std::fs::create_dir_all(project.join(".bak/2026-01-01T00-00-00Z")).unwrap();
        std::fs::create_dir_all(project.join(".opcua-pki/mysource")).unwrap();

        migrate_legacy_project_dirs(project);

        assert!(!project.join(".history").exists());
        assert!(!project.join(".bak").exists());
        assert!(!project.join(".opcua-pki").exists());
        assert_eq!(
            std::fs::read(project.join("history/historian.db")).unwrap(),
            b"db"
        );
        assert!(project.join("backups/2026-01-01T00-00-00Z").is_dir());
        assert!(project.join("opcua-pki/mysource").is_dir());
    }

    #[test]
    fn migrate_legacy_project_dirs_is_a_noop_once_migrated() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path();
        std::fs::create_dir_all(project.join("history")).unwrap();
        std::fs::write(project.join("history/historian.db"), b"already-migrated").unwrap();

        migrate_legacy_project_dirs(project); // must not touch anything or error
        migrate_legacy_project_dirs(project); // idempotent on a second run too

        assert!(!project.join(".history").exists());
        assert_eq!(
            std::fs::read(project.join("history/historian.db")).unwrap(),
            b"already-migrated"
        );
    }

    #[test]
    fn migrate_legacy_project_dirs_never_overwrites_an_existing_new_dir() {
        // A project that somehow ended up with both names (e.g. a manual
        // partial migration) must not lose data by having the rename clobber
        // the new directory — leave both exactly as found.
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path();
        std::fs::create_dir_all(project.join(".history")).unwrap();
        std::fs::write(project.join(".history/historian.db"), b"old").unwrap();
        std::fs::create_dir_all(project.join("history")).unwrap();
        std::fs::write(project.join("history/historian.db"), b"new").unwrap();

        migrate_legacy_project_dirs(project);

        assert_eq!(
            std::fs::read(project.join(".history/historian.db")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(project.join("history/historian.db")).unwrap(),
            b"new"
        );
    }

    #[test]
    fn migrate_legacy_project_dirs_rewrites_the_default_sqlite_path_in_project_yaml() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path();
        std::fs::write(
            project.join("project.yaml"),
            "\
meta:
  name: test
  version: \"0.1.0\"
datastores:
  - id: default
    label: Storico locale
    backend:
      kind: sqlite
      path: .history/historian.db
",
        )
        .unwrap();

        migrate_legacy_project_dirs(project);

        let raw = std::fs::read_to_string(project.join("project.yaml")).unwrap();
        let doc: serde_yaml::Value = serde_yaml::from_str(&raw).unwrap();
        let path = doc["datastores"][0]["backend"]["path"].as_str().unwrap();
        assert_eq!(path, "history/historian.db");
    }

    #[test]
    fn migrate_legacy_project_dirs_leaves_a_custom_sqlite_path_untouched() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path();
        std::fs::write(
            project.join("project.yaml"),
            "\
meta:
  name: test
  version: \"0.1.0\"
datastores:
  - id: default
    label: Storico locale
    backend:
      kind: sqlite
      path: /custom/altrove/storico.db
",
        )
        .unwrap();

        migrate_legacy_project_dirs(project);

        let raw = std::fs::read_to_string(project.join("project.yaml")).unwrap();
        let doc: serde_yaml::Value = serde_yaml::from_str(&raw).unwrap();
        let path = doc["datastores"][0]["backend"]["path"].as_str().unwrap();
        assert_eq!(path, "/custom/altrove/storico.db");
    }

    /// Un progetto creato da template è prodotto da QUESTO runtime: deve
    /// nascere col timbro, altrimenti l'IDE lo segnala «da aggiornare» al primo
    /// minuto per una deriva che non esiste.
    #[tokio::test]
    async fn il_timbro_marca_la_versione_corrente() {
        let dir = tempfile::tempdir().expect("tempdir");
        let yaml = dir.path().join("project.yaml");
        // Come un template: nessun `saved_by`.
        std::fs::write(
            &yaml,
            "meta:\n  name: da-template\n  version: '1'\ntags: []\n",
        )
        .unwrap();

        super::stamp_saved_by(&yaml).await.expect("timbro");

        let doc: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(&yaml).unwrap()).unwrap();
        assert_eq!(
            doc["saved_by"].as_str(),
            Some(hmi_core::project::runtime_version())
        );
        assert_eq!(
            doc["meta"]["name"].as_str(),
            Some("da-template"),
            "il resto non si tocca"
        );
    }

    /// Il timbro non deve cadere dentro `patch_project_name`: rinominare un
    /// progetto vecchio non lo rende nuovo, e azzerarne l'avviso nasconderebbe
    /// una deriva vera.
    #[tokio::test]
    async fn rinominare_non_cambia_il_timbro() {
        let dir = tempfile::tempdir().expect("tempdir");
        let yaml = dir.path().join("project.yaml");
        std::fs::write(
            &yaml,
            "meta:\n  name: vecchio\n  version: '1'\nsaved_by: 2.1.0\ntags: []\n",
        )
        .unwrap();

        super::patch_project_name(&yaml, "nuovo-nome")
            .await
            .expect("rinomina");

        let doc: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(&yaml).unwrap()).unwrap();
        assert_eq!(doc["meta"]["name"].as_str(), Some("nuovo-nome"));
        assert_eq!(
            doc["saved_by"].as_str(),
            Some("2.1.0"),
            "rinominare ha cancellato la provenienza: l'avviso di deriva sparirebbe"
        );
    }

    /// I campi che questo build non conosce devono sopravvivere al timbro —
    /// è il difetto di Q10, e il timbro lavora sullo YAML grezzo apposta.
    #[tokio::test]
    async fn il_timbro_non_perde_i_campi_sconosciuti() {
        let dir = tempfile::tempdir().expect("tempdir");
        let yaml = dir.path().join("project.yaml");
        std::fs::write(
            &yaml,
            "meta:\n  name: x\n  version: '1'\ntags: []\nroba_futura:\n  chiave: valore\n",
        )
        .unwrap();

        super::stamp_saved_by(&yaml).await.expect("timbro");

        let testo = std::fs::read_to_string(&yaml).unwrap();
        assert!(
            testo.contains("roba_futura"),
            "chiave sconosciuta persa:\n{testo}"
        );
        assert!(
            testo.contains("valore"),
            "contenuto della chiave sconosciuta perso:\n{testo}"
        );
    }

    /// **Il segmento viene dal percorso, non da chi chiama** (22-10-2026).
    ///
    /// È il vincolo che chiude il difetto trovato misurando il piano
    /// workspace: con un `parent_path` scritto a mano il progetto nasceva
    /// nella cartella di un'altra azienda, il registro lo chiamava `-/nome`
    /// mentre il percorso diceva l'altra, e la quota veniva addebitata
    /// all'azienda **scelta** mentre lo spazio pesava su quella
    /// **proprietaria della cartella**.
    ///
    /// `segmento_da_percorso` è la funzione che rende i tre d'accordo: se il
    /// segmento del percorso e quello dell'azienda scelta coincidono, non
    /// c'è più niente da tenere allineato.
    #[test]
    fn il_segmento_lo_decide_il_percorso() {
        let radice = std::path::Path::new("/p");
        let implicita = crate::project_registry::AZIENDA_IMPLICITA;

        // Nella radice: azienda implicita.
        assert_eq!(
            segmento_da_percorso(radice, std::path::Path::new("/p/impianto")),
            implicita
        );
        // Dentro la cartella di un'azienda: quella.
        assert_eq!(
            segmento_da_percorso(radice, std::path::Path::new("/p/acme/impianto")),
            "acme"
        );
        // **Il caso del difetto**: un `parent_path` che punta a un'altra
        // azienda non può più passare per implicito. Prima il codice forzava
        // `-` qui, e nasceva il disallineamento.
        assert_ne!(
            segmento_da_percorso(radice, std::path::Path::new("/p/altra/impianto")),
            implicita,
            "il percorso dice «altra»: chiamarlo implicito e' il difetto"
        );
        assert_eq!(
            segmento_da_percorso(radice, std::path::Path::new("/p/altra/impianto")),
            "altra"
        );
        // Più di un livello non è una cartella d'azienda.
        assert_eq!(
            segmento_da_percorso(radice, std::path::Path::new("/p/acme/sotto/impianto")),
            implicita
        );
    }

    /// Q46: il confine è la cartella dei progetti, e si misura dopo
    /// `canonicalize` — `radice/../altro` è una stringa che comincia con la
    /// radice e un percorso che ne esce.
    #[test]
    fn dentro_radice_tiene_dentro_e_rifiuta_fuori() {
        let tmp = tempfile::tempdir().unwrap();
        let radice = tmp.path().join("progetti");
        std::fs::create_dir_all(radice.join("impianto_a")).unwrap();
        std::fs::create_dir_all(tmp.path().join("altrove")).unwrap();

        assert!(dentro_radice(&radice, &radice).is_ok(), "la radice stessa");
        assert!(dentro_radice(&radice, &radice.join("impianto_a")).is_ok());
        assert!(
            dentro_radice(&radice, &radice.join("impianto_a/../..")).is_err(),
            "risale fuori"
        );
        assert!(dentro_radice(&radice, &tmp.path().join("altrove")).is_err());
        assert!(dentro_radice(&radice, std::path::Path::new("/etc")).is_err());
        assert!(
            dentro_radice(&radice, &radice.join("non_esiste")).is_err(),
            "deve esistere"
        );
    }

    #[test]
    fn dentro_radice_non_si_fa_ingannare_da_un_link_simbolico() {
        let tmp = tempfile::tempdir().unwrap();
        let radice = tmp.path().join("progetti");
        std::fs::create_dir_all(&radice).unwrap();
        std::fs::create_dir_all(tmp.path().join("fuori")).unwrap();
        std::os::unix::fs::symlink(tmp.path().join("fuori"), radice.join("scorciatoia")).unwrap();
        assert!(
            dentro_radice(&radice, &radice.join("scorciatoia")).is_err(),
            "un link dentro la radice che punta fuori è fuori"
        );
    }

    // La forma che usa l'**upload**: la cartella di un'azienda che non esiste
    // ancora, sotto la radice che esiste.
    //
    // Fino al 07-10-2026 `upload_project_zip` non passava da qui affatto:
    // faceva `create_dir_all` su qualunque percorso assoluto gli arrivasse.
    // `create_project` era stato corretto il 09-09 con Q46, l'upload no — e
    // il buco e rimasto aperto un mese, su una rotta che fino a ieri era
    // perfino pre-auth.

    /// La soglia che avvisa e il limite che rifiuta sono due cose diverse.
    ///
    /// Decisione del maintainer dell'08-10-2026: avvisa prima, rifiuta al
    /// limite. Senza tetto non si avvisa e non si rifiuta — e il caso
    /// normale, e misurare costerebbe per niente.
    #[test]
    fn la_quota_avvisa_prima_e_rifiuta_al_limite() {
        use super::StatoQuota;
        let q = |usato: u64, massimo: Option<u64>| StatoQuota { usato, massimo };

        // Nessun tetto: niente da dire.
        assert!(!q(1_000_000, None).vicina());
        assert!(!q(1_000_000, None).piena());

        // Sotto la soglia: silenzio.
        assert!(!q(80, Some(100)).vicina());

        // Dalla soglia in su: avvisa, ma non ferma.
        assert!(q(85, Some(100)).vicina());
        assert!(!q(85, Some(100)).piena());
        assert!(q(99, Some(100)).vicina());
        assert!(!q(99, Some(100)).piena());

        // Al limite, e oltre: ferma. «Vicina» resta vero — chi e oltre e
        // anche vicino, e l'avviso non deve sparire proprio quando serve.
        assert!(q(100, Some(100)).piena());
        assert!(q(100, Some(100)).vicina());
        assert!(q(250, Some(100)).piena());

        // Tetto a zero: non e' «nessun tetto», e' «niente spazio». Fino al
        // 09-10-2026 valeva il contrario, e contraddiceva la stessa colonna
        // sui progetti aperti, dove zero e' uno stato legittimo.
        assert!(q(5, Some(0)).piena());
        assert!(q(0, Some(0)).piena());
        // E assente resta assente: non limita niente.
        assert!(!q(1_000_000, None).piena());
    }

    /// La stessa regola, data in **cartelle** invece che in nomi: è così che
    /// la usa `risolvi_progetto` per decidere se un indirizzo è tuo.
    ///
    /// Sta qui, accanto all'altro, perché la funzione è una sola: se
    /// qualcuno ne scrivesse una seconda per le cartelle, questi due test
    /// resterebbero verdi mentre le due regole divergono.
    #[test]
    fn la_stessa_regola_vale_per_le_cartelle() {
        use super::visibilita;
        let mie_cartelle = vec!["sws".to_string()];

        // `-` nell'indirizzo = azienda implicita = `None` qui.
        assert_eq!(visibilita(None, &mie_cartelle, true, false), Some(false));
        assert_eq!(visibilita(None, &mie_cartelle, false, false), None);
        assert_eq!(
            visibilita(Some("sws"), &mie_cartelle, false, false),
            Some(false)
        );
        // Un'azienda che non e tua: 404, perche `None` qui diventa 404 la.
        assert_eq!(visibilita(Some("pixsys"), &mie_cartelle, true, false), None);
        // L'amministratore di piattaforma passa, come nell'elenco.
        assert_eq!(
            visibilita(Some("pixsys"), &mie_cartelle, true, true),
            Some(true)
        );
    }

    /// Il segmento dell'azienda si ricava da **dove sta** il progetto.
    #[test]
    fn il_segmento_viene_dal_percorso() {
        use super::segmento_da_percorso;
        let radice = StdPath::new("/progetti");
        // Subito sotto la radice: azienda implicita.
        assert_eq!(
            segmento_da_percorso(radice, StdPath::new("/progetti/impianto")),
            "-"
        );
        // Un livello piu sotto: la cartella e l'azienda.
        assert_eq!(
            segmento_da_percorso(radice, StdPath::new("/progetti/acme/impianto")),
            "acme"
        );
        // Fuori dalla radice — un progetto «esterno» — non sta in nessuna
        // azienda: implicita, come e sempre stato.
        assert_eq!(
            segmento_da_percorso(radice, StdPath::new("/altrove/impianto")),
            "-"
        );
        // Due livelli sotto non e una cartella d'azienda: non si inventa
        // un'azienda da un percorso che non ha quella forma.
        assert_eq!(
            segmento_da_percorso(radice, StdPath::new("/progetti/a/b/impianto")),
            "-"
        );
    }

    /// Chi non e di quell'azienda non vede quei progetti; l'amministratore di
    /// piattaforma li vede contrassegnati.
    ///
    /// Prima del 07-10-2026 non c'era nessun filtro: la scansione trovava le
    /// cartelle di tutte le aziende e le serviva a chiunque fosse collegato.
    #[test]
    fn i_progetti_di_un_altra_azienda_non_si_vedono() {
        use super::visibilita;
        let mie = vec!["Soligonet".to_string()];

        // I propri: visibili e non contrassegnati.
        assert_eq!(
            visibilita(Some("Soligonet"), &mie, false, false),
            Some(false)
        );
        // Quelli dell'azienda implicita, se ne fai parte.
        assert_eq!(visibilita(None, &mie, true, false), Some(false));
        assert_eq!(visibilita(None, &mie, false, false), None);
        // Di un'altra azienda: invisibili a chi non amministra la piattaforma.
        assert_eq!(visibilita(Some("Pixsys"), &mie, true, false), None);
        // E visibili, contrassegnati, a chi la amministra.
        assert_eq!(visibilita(Some("Pixsys"), &mie, true, true), Some(true));
        // Anche l'amministratore vede i PROPRI senza contrassegno: il
        // contrassegno dice «non e tua», non «sei amministratore».
        assert_eq!(visibilita(Some("Soligonet"), &mie, true, true), Some(false));
    }

    #[test]
    fn una_cartella_di_azienda_nuova_si_puo_creare_ma_solo_dentro_la_radice() {
        let d = tempfile::tempdir().unwrap();
        let radice = d.path();

        // Il caso buono: `<radice>/acme` non esiste, la radice si.
        let ok = dentro_radice_nuovo(radice, &radice.join("acme"));
        assert!(ok.is_ok(), "cartella d'azienda nuova rifiutata: {ok:?}");

        // Un livello inventato in piu: il genitore non esiste, si rifiuta.
        assert!(dentro_radice_nuovo(radice, &radice.join("acme").join("impianto")).is_err());

        // Fuori dalla radice: rifiutato anche se il genitore esiste.
        assert!(dentro_radice_nuovo(radice, &PathBuf::from("/tmp/altrove-sws")).is_err());

        // Risalita mascherata.
        assert!(dentro_radice_nuovo(radice, &radice.join("..").join("fuori")).is_err());
    }

    #[test]
    fn dentro_radice_nuovo_accetta_solo_un_nome_semplice_sotto_un_genitore_esistente() {
        let tmp = tempfile::tempdir().unwrap();
        let radice = tmp.path().join("progetti");
        std::fs::create_dir_all(&radice).unwrap();
        assert!(dentro_radice_nuovo(&radice, &radice.join("nuova")).is_ok());
        assert!(
            dentro_radice_nuovo(&radice, &radice.join("manca/nuova")).is_err(),
            "genitore inesistente"
        );
        assert!(
            dentro_radice_nuovo(&radice, &tmp.path().join("nuova")).is_err(),
            "genitore fuori"
        );
        assert!(dentro_radice_nuovo(&radice, &radice.join("..")).is_err());
    }
}

// ── Passo 2, sotto-passo 2c: migrazione automatica dei segreti ─────────────
#[cfg(test)]
mod segreti_migrazione_tests {
    use super::*;

    fn progetto_con_token_in_chiaro(dir: &std::path::Path) {
        std::fs::write(
            dir.join("project.yaml"),
            "meta: { name: p, version: \"1\" }\ntags: []\n\
             notifications:\n  telegram: { bot_token: tg-vecchio, chat_ids: [] }\n",
        )
        .unwrap();
    }

    /// Il caso che conta: un progetto con un token in chiaro (com'è ogni
    /// progetto salvato prima di questa sessione) viene backuppato **prima**
    /// e poi migrato.
    #[test]
    fn un_progetto_con_token_in_chiaro_viene_backuppato_e_migrato() {
        let dir = tempfile::tempdir().unwrap();
        progetto_con_token_in_chiaro(dir.path());

        let n = migra_segreti_se_serve(dir.path());
        assert_eq!(n, Some(1));

        assert!(dir.path().join("secrets.yaml").exists());
        let project_yaml = std::fs::read_to_string(dir.path().join("project.yaml")).unwrap();
        assert!(!project_yaml.contains("tg-vecchio"), "{project_yaml}");

        let backups = crate::backups::list_backups(dir.path());
        assert_eq!(
            backups.len(),
            1,
            "deve esserci un backup, fatto prima della migrazione"
        );
    }

    /// Idempotenza esplicitamente richiesta dal piano: «secondo avvio:
    /// nessuna nuova migrazione». Niente secondo backup, nessuna riscrittura.
    #[test]
    fn un_secondo_giro_non_migra_e_non_backuppa_di_nuovo() {
        let dir = tempfile::tempdir().unwrap();
        progetto_con_token_in_chiaro(dir.path());
        assert_eq!(migra_segreti_se_serve(dir.path()), Some(1));
        assert_eq!(migra_segreti_se_serve(dir.path()), None);
        assert_eq!(
            crate::backups::list_backups(dir.path()).len(),
            1,
            "il secondo giro non deve produrre un secondo backup"
        );
    }

    /// Un progetto senza nessun segreto in chiaro (il caso normale, dopo 2a/2b)
    /// non produce nessun backup: aprirlo non deve costare un backup a ogni giro.
    #[test]
    fn un_progetto_senza_segreti_non_produce_backup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("project.yaml"),
            "meta: { name: p, version: \"1\" }\ntags: []\n",
        )
        .unwrap();
        assert_eq!(migra_segreti_se_serve(dir.path()), None);
        assert!(crate::backups::list_backups(dir.path()).is_empty());
    }
}

/// The plant identity (27-11-2026, plan `2026-11-27-cambio-di-nome-del-progetto`):
/// «Save as», the new projects and the delete that keeps the users.
#[cfg(test)]
mod plant_identity_tests {
    use super::*;
    use axum::body::to_bytes;

    async fn state(name: &str) -> (AppState, PathBuf) {
        let dir = std::env::temp_dir().join(format!("sws-plant-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (crate::router::stato_di_prova(&dir).await, dir)
    }

    /// A project with history, backups, users and an id.
    fn plant(root: &StdPath, name: &str, id: Option<&str>) -> PathBuf {
        let p = root.join(name);
        std::fs::create_dir_all(p.join("history")).unwrap();
        std::fs::create_dir_all(p.join("backups")).unwrap();
        std::fs::create_dir_all(p.join("synoptics")).unwrap();
        let id = id.map(|i| format!("  plant_id: {i}\n")).unwrap_or_default();
        std::fs::write(
            p.join("project.yaml"),
            format!("meta:\n  name: {name}\n  version: 0.1.0\n{id}tags: []\nsources: []\n"),
        )
        .unwrap();
        std::fs::write(p.join("history/historian.db"), b"1.6 GB").unwrap();
        std::fs::write(p.join("backups/b1.zip"), b"zip").unwrap();
        std::fs::write(p.join("users.yaml"), b"users: []\n").unwrap();
        std::fs::write(p.join("secrets.yaml"), b"{}\n").unwrap();
        std::fs::write(p.join("synoptics/home.yaml"), b"id: home\n").unwrap();
        p
    }

    fn meta(dir: &StdPath) -> hmi_core::ProjectMeta {
        hmi_core::Project::load(dir).expect("project.yaml").meta
    }

    async fn duplicate(s: &AppState, from: &str, body: serde_json::Value) -> StatusCode {
        let req: RenameRequest = serde_json::from_value(body).unwrap();
        duplicate_project(
            State(s.clone()),
            None,
            Path(("-".to_string(), from.to_string())),
            Json(req),
        )
        .await
        .status()
    }

    /// «Duplica» is a door that makes a project (18-12-2026): until then it got
    /// past the 3 projects and the space. The service folder `.ambiente` (the
    /// company's symbol library) is not a project and does not count.
    #[tokio::test]
    async fn a_copy_obeys_the_two_quotas_of_the_company() {
        let (mut s, dir) = state("quote").await;
        let id = hmi_identita::Identita::apri(dir.join("identita.db"))
            .await
            .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(
            acme.id,
            serde_json::from_str(r#"{"max_progetti_totali":2}"#).unwrap(),
        )
        .await
        .unwrap();
        s.identita = Some(id.clone());
        let radice = dir.join(&acme.cartella);
        plant(&radice, "Casa", None);
        std::fs::create_dir_all(radice.join(".ambiente/symbols")).unwrap();
        let admin = crate::router::AuthUser {
            username: "admin@sws.it".into(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: true,
        };
        let copia = |nome: &'static str| {
            let s = s.clone();
            let admin = admin.clone();
            let c = acme.cartella.clone();
            async move {
                let r = duplicate_project(
                    State(s),
                    Some(axum::Extension(admin)),
                    Path((c, "Casa".to_string())),
                    Json(serde_json::from_value(serde_json::json!({ "new_name": nome })).unwrap()),
                )
                .await;
                let stato = r.status();
                let corpo = to_bytes(r.into_body(), 1 << 16).await.unwrap();
                (
                    stato,
                    serde_json::from_slice::<serde_json::Value>(&corpo).unwrap_or_default(),
                )
            }
        };
        // One project and the library: the second project is allowed.
        let (stato, _) = copia("Casa 2").await;
        assert_eq!(stato, StatusCode::CREATED, "`.ambiente` is not a project");
        let (stato, corpo) = copia("Casa 3").await;
        assert_eq!(stato, StatusCode::CONFLICT);
        assert_eq!(corpo["code"], "quota_progetti");
        assert_eq!(corpo["quanti"], "2");
        assert_eq!(corpo["massimo"], "2");
        assert!(!radice.join("Casa 3").exists());

        // No limit on the number, a full space: refused for the space.
        id.aggiorna_azienda(
            acme.id,
            serde_json::from_str(r#"{"max_progetti_totali":null,"max_byte":100}"#).unwrap(),
        )
        .await
        .unwrap();
        let (stato, corpo) = copia("Casa 3").await;
        assert_eq!(stato, StatusCode::CONFLICT);
        assert_eq!(corpo["code"], "quota_spazio");
        assert!(!radice.join("Casa 3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn save_as_a_copy_of_the_same_plant_keeps_the_id_and_the_data() {
        let (s, dir) = state("same").await;
        plant(&dir, "Casa", Some("id-1"));
        let st = duplicate(&s, "Casa", serde_json::json!({ "new_name": "Casa prova" })).await;
        assert_eq!(st, StatusCode::CREATED);
        let copy = dir.join("Casa prova");
        let m = meta(&copy);
        assert_eq!(m.name, "Casa prova", "the copy has its own name in meta");
        assert_eq!(m.plant_id.as_deref(), Some("id-1"));
        for f in [
            "history/historian.db",
            "backups/b1.zip",
            "users.yaml",
            "secrets.yaml",
        ] {
            assert!(copy.join(f).exists(), "{f} copied");
        }
        // The original is untouched.
        assert_eq!(meta(&dir.join("Casa")).name, "Casa");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn save_as_another_plant_gets_a_new_id_and_no_history() {
        let (s, dir) = state("new").await;
        let casa = plant(&dir, "Casa", Some("id-1"));
        let yaml = std::fs::read_to_string(casa.join("project.yaml")).unwrap();
        std::fs::write(
            casa.join("project.yaml"),
            format!("{yaml}tag_renames:\n- id: r1\n  from: a\n  to: b\n"),
        )
        .unwrap();
        let st = duplicate(
            &s,
            "Casa",
            serde_json::json!({ "new_name": "Garage", "new_plant": true }),
        )
        .await;
        assert_eq!(st, StatusCode::CREATED);
        let copy = dir.join("Garage");
        let m = meta(&copy);
        assert_eq!(m.name, "Garage");
        let id = m.plant_id.expect("a new id");
        assert_ne!(id, "id-1");
        assert!(!copy.join("history").exists(), "history is the plant's");
        assert!(!copy.join("backups").exists(), "backups are the plant's");
        assert!(copy.join("users.yaml").exists(), "users are copied");
        assert!(copy.join("synoptics/home.yaml").exists());
        let p = hmi_core::Project::load(&copy).unwrap();
        assert!(
            p.tag_renames.is_empty(),
            "the renames move the original's history"
        );
        // The copy of the same plant keeps them: the history comes along.
        duplicate(&s, "Casa", serde_json::json!({ "new_name": "Casa 2" })).await;
        let p = hmi_core::Project::load(&dir.join("Casa 2")).unwrap();
        assert_eq!(p.tag_renames.len(), 1);

        // A project made before the field: the copy of the same plant does
        // not invent one, another plant gets one.
        plant(&dir, "Vecchio", None);
        duplicate(
            &s,
            "Vecchio",
            serde_json::json!({ "new_name": "Vecchio 2" }),
        )
        .await;
        assert_eq!(meta(&dir.join("Vecchio 2")).plant_id, None);
        duplicate(
            &s,
            "Vecchio",
            serde_json::json!({ "new_name": "Vecchio 3", "new_plant": true }),
        )
        .await;
        assert!(meta(&dir.join("Vecchio 3")).plant_id.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_new_project_is_a_new_plant_and_the_list_says_its_id() {
        let (s, dir) = state("create").await;
        let req: CreateProjectRequest =
            serde_json::from_value(serde_json::json!({ "name": "Nuovo" })).unwrap();
        let r = create_project(State(s.clone()), None, Json(req)).await;
        assert!(r.status().is_success(), "{}", r.status());
        let id = meta(&dir.join("Nuovo")).plant_id.expect("an id at birth");
        let req: CreateProjectRequest =
            serde_json::from_value(serde_json::json!({ "name": "Altro" })).unwrap();
        create_project(State(s.clone()), None, Json(req)).await;
        assert_ne!(meta(&dir.join("Altro")).plant_id, Some(id.clone()));

        let r = list_projects(State(s.clone()), None).await;
        let body = to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let nuovo = v
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "Nuovo")
            .expect("in the list");
        assert_eq!(nuovo["plant_id"], serde_json::json!(id));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_template_does_not_give_its_id_to_the_projects() {
        let (s, dir) = state("template").await;
        let t = dir.join("templates").join("demo");
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(
            t.join("project.yaml"),
            "meta:\n  name: demo\n  version: 0.1.0\n  plant_id: template-id\ntags: []\nsources: []\n",
        )
        .unwrap();
        for n in ["Uno", "Due"] {
            let req: CreateProjectRequest =
                serde_json::from_value(serde_json::json!({ "name": n, "template": "demo" }))
                    .unwrap();
            let r = create_project(State(s.clone()), None, Json(req)).await;
            assert!(r.status().is_success(), "{}", r.status());
        }
        let uno = meta(&dir.join("Uno")).plant_id.unwrap();
        let due = meta(&dir.join("Due")).plant_id.unwrap();
        assert_ne!(uno, "template-id");
        assert_ne!(uno, due);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn delete_keep_users_leaves_only_the_users() {
        let (s, dir) = state("keep").await;
        let p = plant(&dir, "Casa", Some("id-1"));
        let q = DeleteQuery {
            preserve_state: false,
            keep: Some("users".into()),
        };
        let r = delete_project(
            State(s.clone()),
            None,
            Path(("-".to_string(), "Casa".to_string())),
            Query(q),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let rimasti: Vec<String> = std::fs::read_dir(&p)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(rimasti, vec!["users.yaml".to_string()]);

        // Any other value is refused, and touches nothing.
        let p = plant(&dir, "Altro", None);
        let r = delete_project(
            State(s.clone()),
            None,
            Path(("-".to_string(), "Altro".to_string())),
            Query(DeleteQuery {
                preserve_state: false,
                keep: Some("history".into()),
            }),
        )
        .await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        assert!(p.join("history/historian.db").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_rename_writes_its_row_in_the_audit_log() {
        let (s, dir) = state("rename-audit").await;
        plant(&dir, "Casa", Some("id-1"));
        let req: RenameRequest =
            serde_json::from_value(serde_json::json!({ "new_name": "Casa nuova" })).unwrap();
        let r = rename_project(
            State(s.clone()),
            None,
            Path(("-".to_string(), "Casa".to_string())),
            Json(req),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        // The audit log writes in the background: wait for the row.
        let log = dir.join("audit.jsonl");
        let mut row = None;
        for _ in 0..50 {
            row = std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find(|v| v["action"] == "project.rename");
            if row.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let row = row.expect("a project.rename row in the audit log");
        assert!(row["detail"]["from"].as_str().unwrap().ends_with("Casa"));
        assert!(row["detail"]["to"]
            .as_str()
            .unwrap()
            .ends_with("Casa nuova"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn patch_plant_id_writes_and_removes_the_field_and_keeps_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let y = d.path().join("project.yaml");
        std::fs::write(
            &y,
            "meta:\n  name: x\n  version: 0.1.0\nfuturo: 42\ntags: []\nsources: []\n",
        )
        .unwrap();
        patch_plant_id(&y, Some("abc")).await.unwrap();
        assert_eq!(read_plant_id(d.path()).as_deref(), Some("abc"));
        assert!(std::fs::read_to_string(&y).unwrap().contains("futuro: 42"));
        patch_plant_id(&y, None).await.unwrap();
        assert_eq!(read_plant_id(d.path()), None);
    }
}

#[cfg(test)]
mod close_history_tests {
    use super::*;

    /// The close writes the samples that wait in the history queue before
    /// it retires the registry (13-12-2026). Before, `close_project` called
    /// `chiudi()` only, and the samples of the last seconds were lost: the
    /// queue lives in the store, and after the close nobody looks at it.
    #[tokio::test]
    async fn close_writes_the_history_queue() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let project_dir = dir.path().join("p");
        std::fs::create_dir_all(&project_dir).unwrap();
        let project: Project = serde_yaml::from_str(
            r#"
meta: { name: p, version: "1" }
tags:
  - { id: piatto, data_type: f64, history: true }
datastores:
  - { id: default, label: d, backend: { kind: sqlite, path: "h.db" } }
"#,
        )
        .unwrap();
        let reg = DatastoreRegistry::from_project(&project, &project_dir)
            .await
            .unwrap()
            .expect("registry");
        let store = reg.primary_sqlite_store().unwrap();
        reg.record(
            "piatto",
            &hmi_historian::Sample {
                ts_ms: 1,
                value: hmi_core::TagValue::Float(1.0),
                quality: hmi_core::TagQuality::Good,
            },
        )
        .await;
        *s.registry.write().await = Some(reg);
        *s.project_dir.write().await = Some(project_dir);

        let r = close_project(State(s.clone())).await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            store.total_samples().await.unwrap(),
            1,
            "the sample in the queue is on disk after the close"
        );
    }
}
