use std::net::IpAddr;
use std::path::Path;
use std::time::Instant;

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use hmi_core::{AlarmDb, TagDb};
use hmi_historian::DatastoreRegistry;
use rcgen::{CertificateParams, KeyPair, SanType};
use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};

use crate::router::{active_dir, AppState, AuthUser};
use crate::source_supervisor::SourceSupervisor;

/// Un avviso sullo stato del runtime: **il runtime non sta facendo quello che
/// credi**, e questo dice cosa e come rimediare.
///
/// # Perché un elenco unico e non un campo per caso
///
/// Al 2026-09-04 di casi ce n'erano tre, arrivati da tre lavori diversi e con
/// tre destini diversi: uno script globale che non viene schedulato per un cron
/// illeggibile (l'errore finiva solo nel log del runtime, Q34); l'acquisizione
/// ferma dall'operatore, per cui un salvataggio persiste senza avviare (Q33); e
/// una scrittura rifiutata su un `project.yaml` non caricabile, che era l'unico
/// dei tre a rispondere qualcosa di leggibile (Q30). Tre istanze della stessa
/// mancanza — il runtime prende una decisione sensata e l'interfaccia tace —
/// che il quarto caso avrebbe ripetuto.
///
/// Si **calcolano dallo stato reale** a ogni chiamata, e non si accumulano in
/// una coda di eventi: un avviso che resta appeso dopo che la causa è sparita è
/// il difetto opposto, e costringerebbe a inventare quando cancellarlo. Il cron
/// in particolare si rilegge con `crate::cron`, lo **stesso** parser che
/// schedula, quindi l'avviso non può contraddire il comportamento — è la
/// ragione per cui quel parser è stato messo in un posto solo.
#[derive(Serialize, Debug, PartialEq, Clone)]
pub struct Avviso {
    /// `"errore"` = qualcosa che l'utente crede attivo non lo è.
    /// `"avviso"` = funziona, ma non come sembra.
    pub gravita: &'static str,
    /// Dove guardare, in forma leggibile: `script globale «pompa»`,
    /// `acquisizione`.
    pub dove: String,
    pub messaggio: String,
    /// Cosa fare. Senza questo un avviso dice solo che qualcosa non va, e chi
    /// lo legge deve indovinare — è la stessa ragione per cui i rilievi del
    /// validatore hanno un `hint`.
    pub rimedio: String,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct SystemStatus {
    pub runtime_version: String,
    /// The panel's time zone as an IANA name (`Europe/Rome`), when the system
    /// says it (plan docs/archive/2026-12-01-datetime-in-ora-locale-nei-widget.md):
    /// the web pages show their times in the panel's time, as the LVGL screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_time_zone: Option<String>,
    /// The panel's offset from UTC now, in minutes: the fallback of the web
    /// when the name is missing (podman can copy `/etc/localtime` instead of
    /// linking it, and then the name is lost).
    pub panel_utc_offset_min: i32,
    /// Questo runtime tiene i segreti di progetto in `secrets.yaml` e lo sa
    /// **leggere** (Passo 2 del piano di stabilizzazione).
    ///
    /// # Perché una capacità e non un numero di versione
    ///
    /// Chi deploya deve sapere se il dispositivo saprà usare le credenziali
    /// che gli manda. Confrontare le versioni sembra equivalente e non lo è:
    /// `2.11.1` è stata pubblicata come immagine il 22-09-2026 **senza** i
    /// segreti e riusata dal ramo che li ha introdotti, quindi lo stesso
    /// numero sta su due runtime che si comportano in modo opposto. Un
    /// confronto `>= 2.11.1` mentirebbe sulla metà di quei dispositivi.
    ///
    /// Su un runtime che non conosce questo campo la deserializzazione lo
    /// lascia a `false`, che è esattamente la risposta giusta: se non sa
    /// nemmeno il nome della capacità, non ce l'ha.
    #[serde(default)]
    pub segreti_separati: bool,
    /// This runtime reads project symbols with photos (plan
    /// `2026-11-21-simboli-fase-3-foto`). A capability, like
    /// `segreti_separati`: a runtime without it cannot even load a
    /// `project.yaml` whose symbols have an `image` operation, so the deploy
    /// stops before sending one.
    #[serde(default)]
    pub symbol_photos: bool,
    /// This runtime knows the plant identity (27-11-2026): its project list
    /// says `plant_id`, and its management port renames a project and
    /// deletes it keeping `users.yaml` (`DELETE …?keep=users`). The deploy
    /// of a project with another name needs both to keep history or users.
    #[serde(default)]
    pub plant_identity: bool,
    pub uptime_s: u64,
    /// Quale ruolo sta servendo questa istanza: `"runtime"` se ha un viewer
    /// operatori (`--viewer-port`), `"ide"` se no.
    ///
    /// # Perché è nell'API e non dedotto dal client
    ///
    /// La conseguenza pratica è grossa e invisibile: sull'IDE di un'istanza
    /// `runtime` si modifica il progetto dell'**impianto in servizio**, e il
    /// salvataggio ne ricarica sorgenti e allarmi senza riavvio; sull'IDE di
    /// un'istanza `ide` si modifica una cartella locale che il dispositivo
    /// riceve solo al deploy. Niente nella UI distingueva i due casi.
    ///
    /// Prima la SPA lo deduceva per due vie indirette — un 404 su
    /// `/api/ai/config` e una convenzione sulle porte (`runtimeUrl.ts`, che nel
    /// proprio commento dichiara di essere una convenzione). Una deduzione non
    /// basta per fondare un avviso: quando sbaglia, mente.
    ///
    /// Il nome dice il **fatto**, non la conclusione: che sia «stai toccando un
    /// impianto» è un giudizio che la UI deriva e che può cambiare, mentre
    /// «questa istanza ha un viewer» è una proprietà del processo.
    pub mode: &'static str,
    /// La revisione git da cui è stato compilato il binario, o
    /// `"sconosciuta"` quando si è costruito senza `.git` (il container copia
    /// i sorgenti). Vedi `build.rs`.
    pub runtime_git: &'static str,
    /// Quando il binario è stato scritto su disco.
    ///
    /// È la **mtime dell'eseguibile**, non un timestamp inciso a compile
    /// time: `build.rs` viene rieseguito solo quando cambiano i suoi
    /// `rerun-if-changed`, quindi una data incisa lì resterebbe quella della
    /// prima compilazione e mentirebbe a ogni ricompilazione successiva — che
    /// è esattamente il dubbio da togliere. La mtime è vera per costruzione.
    pub runtime_build_ms: Option<u64>,
    /// Quando è stato scritto il bundle della SPA **che questo runtime
    /// servirebbe adesso**, letto da `--www`.
    ///
    /// Serve a smascherare il caso che ha fatto nascere tutto questo: la
    /// pagina aperta nel browser può essere più vecchia di quella sul disco,
    /// perché `index-admin.html` esce senza `Cache-Control` e il browser se
    /// la tiene. Confrontando questa data con quella incisa nel bundle in
    /// esecuzione si vede subito, invece di sospettarlo.
    pub spa_build_ms: Option<u64>,
    pub active_project: Option<String>,
    /// L'**indirizzo** del progetto aperto: `<azienda>/<nome>`, con `-` per
    /// l'azienda implicita.
    ///
    /// Il nome da solo non basta più per rivolgersi a un progetto, e chi sta
    /// *dentro* l'editor non ha nessun altro modo di sapere di quale azienda
    /// sia quello che ha aperto: la schermata iniziale ce l'ha nell'elenco,
    /// l'editor no. Senza, «rinomina» dal menu mandava il nome nudo e si
    /// sentiva rispondere 404 su ogni progetto che non stia nella radice —
    /// segnalato dal maintainer il 07-10-2026, entrato come utente pixsys.
    pub active_project_riferimento: Option<String>,
    /// Runtime version that last saved the active project's `project.yaml`
    /// (`None` if no project is open or the file predates version stamping).
    pub project_saved_by: Option<String>,
    /// True when the active project was saved by a different runtime version
    /// and the IDE should offer to re-save it in the current format.
    pub project_needs_update: bool,
    pub tag_count: usize,
    pub source_count: usize,
    /// True when the supervisor has at least one source running.
    ///
    /// **È un effetto, non un'intenzione**, e la differenza conta: un progetto
    /// senza sorgenti dichiarate lo mette a `false` pur girando regolarmente.
    /// Per sapere se l'operatore ha fermato l'impianto si guarda `armed`.
    pub sources_running: bool,
    /// Q33: l'acquisizione è **armata**? `false` solo dopo uno Stop esplicito
    /// dell'operatore, e fino al successivo Avvia.
    ///
    /// Questo è ciò che l'IDE deve mostrare nel pallino di testata. Prima
    /// mostrava `sources_running`, cioè deduceva lo stop dall'assenza di
    /// sorgenti attive: un progetto con zero sorgenti si presentava come fermo,
    /// e un impianto fermo tornava «in marcia» appena un salvataggio riavviava
    /// le sorgenti — che è precisamente il difetto di Q33 visto dalla UI.
    pub armed: bool,
    /// Gli avvisi correnti: vedi [`Avviso`]. Vuoto quando non c'è niente da
    /// dire, che è il caso normale.
    pub avvisi: Vec<Avviso>,
    /// Il server ha utenti definiti, quindi pretende un login.
    ///
    /// Serve alla SPA per distinguere **«non sei autenticato»** da **«qui non
    /// serve autenticarsi»**: senza utenti il runtime apre tutte le rotte
    /// (no-auth mode), e i controlli riservati a chi può configurare — Stop e
    /// Avvia in testata — sparivano perché il ruolo era `null`. Un pulsante che
    /// non c'è per un permesso che non viene richiesto è un pulsante perso.
    ///
    /// Riportato e non dedotto, per la stessa ragione scritta sopra per `mode`:
    /// la SPA lo indovinava da un 404, e una deduzione quando sbaglia mente.
    pub auth_required: bool,
    pub alarm_active_count: usize,
    pub historian_samples: u64,
    pub cpu_usage_pct: f32,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub disk_used_gb: u64,
    pub disk_total_gb: u64,
    /// Architettura del binario (`aarch64`, `x86_64`): quella per cui è stato
    /// compilato, che è l'unica che conta per scegliere l'immagine con cui
    /// aggiornarlo. Q52 (2026-09-09): l'editor collegato a un dispositivo
    /// precompila la variante immagine da qui, senza dover prima fare il
    /// sondaggio via ssh.
    pub arch: &'static str,
    /// Nome della macchina, lo stesso che il runtime annuncia via mDNS.
    pub hostname: String,
    /// Motore del container (`podman`, `docker`, `container`) quando il runtime
    /// gira in un container; `None` quando gira nudo sull'host. Stesso valore
    /// della TXT mDNS `container`, ma qui lo si ha anche senza discovery.
    pub container: Option<String>,
    /// Com'è andata l'installazione dell'immagine di boot sul dispositivo (T-72
    /// F5): il **primo file scritto dall'host che il runtime legge**. `None` =
    /// nessun dato (dispositivo senza le unit, o non ancora scattate) — mai un
    /// errore.
    pub boot_image: Option<crate::boot_image::BootImageStato>,
    /// Com'è andata l'ultima commutazione dello schermo (Fase 4, decisione 61:
    /// lo stato si legge da qui, non più da un file). `None` = nessuna ancora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<crate::display_target::StatoDisplay>,
    /// Where the system turns the screen (PixsysOS, which restarts the device
    /// to do it): the rotation now and whether the device is mounted upside
    /// down. Absent elsewhere. The deploy reads it to ask before sending a
    /// project that would restart the device (rc.30, collaudo on the PLX800).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_rotation: Option<crate::control_panel::ScreenRotation>,
    /// Closing the project would leave **the caller** without access (rc.30):
    /// its session is a project user's, and nothing else carries the requests
    /// after the close (no device Admin, no gateway signature, not the
    /// development shortcut). A deploy closes the project before sending the
    /// new one, and with such a session it stopped half way, leaving the panel
    /// without a project (collaudo on the PLX800, 23-11-2026).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub close_locks_out: bool,
    /// This panel has a device Admin, who stays when the project changes
    /// (27-11-2026). The deploy reads it to tell the truth about the accounts
    /// that remain: a project without users does not leave such a panel
    /// without accounts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub device_admin: bool,
    /// La configurazione del servizio (i quadlet) rispetto a quella che questa
    /// immagine si aspetta (02-10-2026). `None` fuori da un container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quadlet: Option<crate::quadlet::Stato>,
    /// OpenPLC sul pannello: se risponde, e com'è andata l'ultima installazione
    /// chiesta dall'IDE (30-10-2026). `None` fuori da un container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openplc: Option<crate::openplc::Stato>,
    /// firewalld runs on this device, and the IDE can manage it (26-11-2026).
    /// A capability: a runtime without the field reads `false`.
    #[serde(default)]
    pub firewall: bool,
    /// Dopo un aggiornamento: la domanda (confermare, rimandare, tornare
    /// indietro), l'ultima pulizia e l'ultimo ritorno (03-10-2026). `None` fuori
    /// da un dispositivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conferma_aggiornamento: Option<crate::conferma_aggiornamento::Stato>,
}

/// Il nome della macchina, come lo dà `hostname`; `sws-runtime` se non c'è
/// nemmeno quello. Usato dall'annuncio mDNS e da `SystemStatus`, così i due
/// dicono lo stesso nome.
/// How old the cached number of history samples can be (plan
/// docs/archive/2026-11-28-sigkill-allo-stop.md, decision 2).
const CACHE_CAMPIONI: std::time::Duration = std::time::Duration::from_secs(300);

/// The number of history samples for `/api/system`, from a cache refreshed in
/// the background at most every `CACHE_CAMPIONI`. Before (28-11-2026) every
/// call counted the samples: three `COUNT(*)` on the whole table, about 1 s on
/// the TC620 with 39 million rows, holding the SQLite connection that the
/// history writes wait for — and the IDE asks every few seconds. The first
/// call answers 0 and starts the count.
fn campioni_in_cache(reg: &std::sync::Arc<hmi_historian::DatastoreRegistry>) -> u64 {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, u64)>> = Mutex::new(None);
    static IN_CORSO: AtomicBool = AtomicBool::new(false);
    let attuale = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let vecchio = attuale.is_none_or(|(quando, _)| quando.elapsed() >= CACHE_CAMPIONI);
    if vecchio && !IN_CORSO.swap(true, Ordering::SeqCst) {
        let reg = std::sync::Arc::clone(reg);
        tokio::spawn(async move {
            let n: u64 = reg
                .all_stats()
                .await
                .iter()
                .map(|(_, s)| s.sample_count)
                .sum();
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), n));
            IN_CORSO.store(false, Ordering::SeqCst);
        });
    }
    attuale.map(|(_, n)| n).unwrap_or(0)
}

pub fn hostname_locale() -> String {
    std::process::Command::new("hostname")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "sws-runtime".to_string())
}

/// Decide the container engine from the markers a container runtime leaves in
/// the filesystem. Pure so it can be tested without actually being in a
/// container — the caller does the I/O.
///
/// `/run/.containerenv` è il marcatore di podman, `/.dockerenv` quello di
/// docker; entrambi sono creati dal motore, non dall'immagine, quindi
/// funzionano anche con l'immagine legacy e senza ricostruire niente.
/// Il cgroup è il ripiego: su alcune configurazioni rootless il file di podman
/// non c'è, ma la gerarchia cgroup nomina comunque `libpod`/`docker`.
pub fn container_engine_from_markers(
    has_containerenv: bool,
    has_dockerenv: bool,
    cgroup: &str,
) -> Option<&'static str> {
    // Docker per primo: un docker può montare `/run/.containerenv` per
    // compatibilità, mentre `/.dockerenv` non compare mai sotto podman.
    if has_dockerenv {
        return Some("docker");
    }
    if has_containerenv {
        return Some("podman");
    }
    if cgroup.contains("libpod") {
        return Some("podman");
    }
    if cgroup.contains("docker") {
        return Some("docker");
    }
    // `containerd` da solo non dice quale motore c'è sopra: si dichiara
    // container senza inventare un nome.
    if cgroup.contains("containerd") {
        return Some("container");
    }
    None
}

/// `Some("podman" | "docker" | "container")` quando il runtime gira dentro un
/// container, `None` quando gira nudo sull'host.
///
/// `HMI_CONTAINER_ENGINE` forza il valore per i casi che il rilevamento non
/// copre. Deliberatamente **non** impostata nei nostri Containerfile: la stessa
/// immagine può essere eseguita da motori diversi, e un valore cotto
/// nell'immagine mentirebbe.
///
/// Viveva in `main.rs` (solo per l'annuncio mDNS); dal 2026-09-09 sta qui
/// perché lo legge anche `SystemStatus`, e due copie avrebbero divergito.
pub fn detect_container_engine() -> Option<String> {
    if let Ok(forced) = std::env::var("HMI_CONTAINER_ENGINE") {
        let forced = forced.trim().to_string();
        if !forced.is_empty() {
            return Some(forced);
        }
    }
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    container_engine_from_markers(
        std::path::Path::new("/run/.containerenv").exists(),
        std::path::Path::new("/.dockerenv").exists(),
        &cgroup,
    )
    .map(str::to_string)
}

/// La mtime di un file in millisecondi, se si riesce a leggerla.
///
/// `None` e non zero: un file che non c'è e un file del 1970 sono due cose
/// diverse, e la console deve poter dire «non lo so» invece di mostrare una
/// data falsa.
fn mtime_ms(p: &Path) -> Option<u64> {
    std::fs::metadata(p)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

/// Il valore del campo `mode` a partire da `AppState::ide_only`.
///
/// Una funzione e non un letterale nei due punti che lo costruiscono: le due
/// stringhe sono un contratto con la SPA, e averle in un posto solo evita che
/// un domani una diventi `"IDE"` e l'altra `"ide"`.
pub fn mode_label(ide_only: bool) -> &'static str {
    if ide_only {
        "ide"
    } else {
        "runtime"
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn compute_system_status(
    db: &TagDb,
    alarms: &AlarmDb,
    supervisor: &SourceSupervisor,
    registry: Option<&std::sync::Arc<DatastoreRegistry>>,
    project_dir: Option<&Path>,
    started_at: Instant,
    // Passato, non ricavato qui: `compute_system_status` non ha accesso ad
    // `AppState`, e prenderlo come parametro fa sì che il compilatore fermi un
    // chiamante futuro che lo dimenticasse — invece di lasciarlo restituire un
    // campo sbagliato in silenzio.
    ide_only: bool,
    // Passato per la stessa ragione di `ide_only`: qui non c'è `AppState`, e
    // un chiamante che lo dimenticasse non deve poter restituire un campo
    // sbagliato in silenzio.
    auth_required: bool,
    // Stessa ragione delle due sopra: serve a ricavare l'azienda dal percorso
    // del progetto aperto, e qui `AppState` non c'è.
    radice_progetti: &Path,
    // E questa per la data del bundle servito.
    www_dir: Option<&Path>,
) -> SystemStatus {
    let mut sys = System::new_all();
    sys.refresh_all();
    let disks = Disks::new_with_refreshed_list();
    let disk = disks.list().first();

    let active_project = project_dir
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let active_project_riferimento = project_dir.zip(active_project.as_deref()).map(|(p, nome)| {
        crate::project_registry::riferimento(
            &crate::projects::segmento_da_percorso(radice_progetti, p),
            nome,
        )
    });

    // Version-drift detection: read the on-disk project to compare the runtime
    // that saved it against this build. Cheap (a small YAML file) and only when
    // a project is open.
    // Il progetto su disco serve due volte: per la deriva di versione e per gli
    // avvisi. Si carica una volta sola.
    let progetto = project_dir.and_then(|p| hmi_core::Project::load(p).ok());
    let (project_saved_by, project_needs_update) = match &progetto {
        Some(p) => (p.saved_by.clone(), p.needs_update()),
        None => (None, false),
    };
    let avvisi = calcola_avvisi(progetto.as_ref(), supervisor);

    let alarms_snap = alarms.snapshot().await;
    let alarm_active_count = alarms_snap.iter().filter(|a| a.active).count();

    let tags = db.snapshot().await;
    let tag_count = tags.len();
    let source_count = supervisor.running_count().await;

    // Somma i campioni di tutti i datastore configurati — prima era hardcoded
    // a 0 (mai calcolato). `all_stats()` è lo stesso metodo già usato da
    // `/api/datastores` per la card di ciascun backend.
    let historian_samples = match registry {
        Some(reg) => campioni_in_cache(reg),
        None => 0,
    };

    SystemStatus {
        runtime_version: hmi_core::project::runtime_version().to_string(),
        panel_time_zone: crate::aggiornamento_finestra::nome_fuso(),
        panel_utc_offset_min: chrono::Local::now().offset().local_minus_utc() / 60,
        segreti_separati: true,
        symbol_photos: true,
        plant_identity: true,
        uptime_s: started_at.elapsed().as_secs(),
        mode: mode_label(ide_only),
        runtime_git: env!("HMI_GIT_SHA"),
        runtime_build_ms: mtime_ms(&std::env::current_exe().unwrap_or_default()),
        // L'ingresso dell'IDE: è il file che nomina i bundle con l'hash,
        // quindi è lui che, se cacheato, trattiene indietro tutto il resto.
        spa_build_ms: www_dir.and_then(|d| mtime_ms(&d.join("index-admin.html"))),
        active_project,
        active_project_riferimento,
        project_saved_by,
        project_needs_update,
        tag_count,
        source_count,
        sources_running: source_count > 0,
        armed: supervisor.is_armed(),
        avvisi,
        auth_required,
        alarm_active_count,
        historian_samples,
        cpu_usage_pct: sys.global_cpu_info().cpu_usage(),
        mem_used_mb: sys.used_memory() / 1_048_576,
        mem_total_mb: sys.total_memory() / 1_048_576,
        disk_used_gb: disk
            .map(|d| (d.total_space() - d.available_space()) / 1_073_741_824)
            .unwrap_or(0),
        disk_total_gb: disk.map(|d| d.total_space() / 1_073_741_824).unwrap_or(0),
        arch: std::env::consts::ARCH,
        hostname: hostname_locale(),
        container: detect_container_engine(),
        boot_image: None,
        display: None,
        screen_rotation: None,
        close_locks_out: false,
        device_admin: false,
        quadlet: None,
        openplc: None,
        firewall: false,
        conferma_aggiornamento: None,
    }
}

/// Gli avvisi correnti, calcolati dallo stato reale. Vedi [`Avviso`].
fn calcola_avvisi(
    progetto: Option<&hmi_core::Project>,
    supervisor: &SourceSupervisor,
) -> Vec<Avviso> {
    let mut out = Vec::new();

    // ── Q33: l'acquisizione è ferma ──────────────────────────────────────────
    //
    // Non è un errore — è una scelta dell'operatore — ma va detto, perché ne
    // consegue una cosa che nessuno si aspetta: un salvataggio delle Sorgenti
    // persiste sul disco e **non** avvia niente. Prima quella conseguenza si
    // poteva solo dedurre dal fatto che il selettore restava su STOP.
    if !supervisor.is_armed() {
        out.push(Avviso {
            gravita: "avviso",
            dove: "acquisizione".into(),
            messaggio: "L'acquisizione è ferma: driver, script globali, notifiche e Telegram \
                        non stanno girando."
                .into(),
            rimedio: "Un salvataggio viene scritto sul disco ma non fa ripartire niente: \
                      premi RUN quando vuoi rimettere in marcia l'impianto."
                .into(),
        });
    }

    let Some(p) = progetto else { return out };

    // ── Q34: script globali che non partiranno mai ───────────────────────────
    //
    // Il cron si rilegge con `crate::cron`, cioè **lo stesso** parser che
    // schedula: l'avviso non può dire una cosa e il runtime farne un'altra. È
    // la ragione per cui quel parser vive in un posto solo — prima le regole
    // erano scritte due volte e la copia nel validatore ha mentito per un
    // giorno.
    for gs in &p.global_scripts {
        if !gs.enabled {
            continue; // disabilitato è una scelta, non un difetto.
        }
        let hmi_core::ScriptTrigger::Cron { schedule } = &gs.trigger else {
            continue;
        };
        let (cron, problemi) = crate::cron::analizza(schedule);
        let errori: Vec<&crate::cron::Problema> = problemi
            .iter()
            .filter(|x| x.gravita == crate::cron::Gravita::Errore)
            .collect();
        if cron.is_none() {
            let dettaglio = errori
                .iter()
                .map(|x| x.messaggio.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            out.push(Avviso {
                gravita: "errore",
                dove: format!("script globale «{}»", gs.id),
                messaggio: format!(
                    "Non è schedulato e non partirà mai: il cron `{schedule}` non è \
                     utilizzabile ({dettaglio})."
                ),
                rimedio: errori
                    .first()
                    .map(|x| x.suggerimento.clone())
                    .unwrap_or_else(|| "Correggi l'espressione cron.".into()),
            });
        } else {
            // Gli avvisi del parser (campi mancanti, campi di troppo) non
            // impediscono di partire, ma cambiano *quando*: `30 4` gira ogni
            // giorno di ogni mese, che non è quasi mai ciò che si intendeva.
            for a in problemi
                .iter()
                .filter(|x| x.gravita == crate::cron::Gravita::Avviso)
            {
                out.push(Avviso {
                    gravita: "avviso",
                    dove: format!("script globale «{}»", gs.id),
                    messaggio: format!(
                        "Il cron `{schedule}` parte, ma forse non quando credi: {}",
                        a.messaggio
                    ),
                    rimedio: a.suggerimento.clone(),
                });
            }
        }
    }
    out
}

pub async fn get_system_status(
    State(state): State<AppState>,
    utente: Option<axum::Extension<crate::router::AuthUser>>,
) -> Json<SystemStatus> {
    let dir_guard = state.project_dir.read().await;
    let registry = state.registry.read().await.clone();
    let boot_image = crate::boot_image::leggi_stato(&state.config_dir).await;
    let mut status = compute_system_status(
        &state.db,
        &state.alarms,
        &state.supervisor,
        registry.as_ref(),
        dir_guard.as_deref(),
        state.started_at,
        state.ide_only,
        // `auth_required` dice al frontend se mostrare il login, e dal
        // 06-10-2026 la domanda non e piu «il progetto ha utenti?» ma «questa
        // istanza chiede credenziali?». Su un IDE la risposta viene
        // dall'archivio dell'installazione, non da `users.yaml`: era proprio
        // quella confusione a far credere all'editor di essere in modalita
        // aperta mentre il progetto aveva utenti.
        crate::router::fonte_auth_corrente(&state).await
            != crate::router::FonteAutenticazione::Nessuna,
        state.projects_root.as_path(),
        state.www_dir.as_deref().map(|d| d.as_path()),
    )
    .await;
    status.boot_image = boot_image;
    status.display = crate::display_target::stato();
    // Il quadlet (02-10-2026): letto dal bus utente, con un minuto di cache —
    // l'IDE interroga ogni 8 s, e le versioni cambiano solo con un riavvio.
    let q = quadlet_in_cache(&state.config_dir).await;
    if q.attesa.is_some() {
        if q.da_aggiornare {
            status.avvisi.push(Avviso {
                gravita: "avviso",
                dove: "configurazione del servizio".into(),
                messaggio: format!(
                    "La configurazione del servizio sul pannello (quadlet {}) è più vecchia di quella di \
                     questa versione ({}): le righe nuove non valgono finché non la si aggiorna.",
                    q.installata.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                    q.attesa.unwrap_or(0)
                ),
                rimedio: if q.si_puo_aggiornare {
                    "Device → Connessione → «Configurazione del servizio» → Aggiorna (il pannello si riavvia).".into()
                } else {
                    q.motivo.clone().unwrap_or_default()
                },
            });
        }
        status.quadlet = Some(q);
    }
    status.openplc = crate::openplc::stato(&state.config_dir).await;
    status.firewall = state.is_device() && crate::firewall::available().await;
    // La ritenzione automatica che aspetta la conferma (20-10-2026): solo all'Admin,
    // che è chi può confermarla (decisione del maintainer).
    if utente
        .as_ref()
        .is_some_and(|u| u.0.role == hmi_auth::Role::Admin)
    {
        // Il percorso dal guard già preso in testa: una seconda `read()` sullo stesso
        // RwLock, con uno scrittore in coda, si bloccherebbe.
        if let Some(dir) = (*dir_guard).clone() {
            for ds in crate::ritenzione::da_confermare(&dir).await {
                status.avvisi.push(Avviso {
                    gravita: "avviso",
                    dove: format!("datastore «{ds}»"),
                    messaggio: "Ha limiti di ritenzione, ma il primo giro notturno aspetta una conferma: \
                                finché non arriva, lo storico non si cancella."
                        .into(),
                    rimedio: "Configurazione → Dati → Datastore → «Ritenzione automatica»: guarda quante righe \
                              cancellerà e conferma."
                        .into(),
                });
            }
        }
    }
    if crate::conferma_aggiornamento::disponibile() {
        status.conferma_aggiornamento =
            Some(crate::conferma_aggiornamento::stato(&state.config_dir).await);
    }
    Json(status)
}

/// Quello che `/api/system` dice sulla porta del viewer a chi **non** è Operator: solo
/// i campi dell'avviso d'aggiornamento sullo schermo del pannello (ramo 6 della
/// chiusura dei residui, 20-10-2026; decisione del maintainer: «solo i campi che
/// servono all'avviso»). CPU, memoria, tag, sorgenti, allarmi, TLS, avvisi del progetto
/// restano a chi è Operator.
///
/// È una struttura a sé, campo per campo, e **non** un `SystemStatus` con dei campi
/// tolti: un campo nuovo di `SystemStatus` non può finire qui per sbaglio. Il test
/// `la_risposta_anonima_ha_solo_i_campi_dell_avviso` fissa l'elenco.
#[derive(Serialize, Debug)]
pub struct SystemStatusViewer {
    pub runtime_version: String,
    /// The panel's time zone and offset (see [`SystemStatus`]): the viewer
    /// shows its times in the panel's time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_time_zone: Option<String>,
    pub panel_utc_offset_min: i32,
    /// Serve all'avviso per riconoscere un riavvio del runtime.
    pub uptime_s: u64,
    /// Se il pannello ha utenti: l'avviso chiede le credenziali al momento di applicare.
    pub auth_required: bool,
    pub quadlet: Option<crate::quadlet::Stato>,
    pub conferma_aggiornamento: Option<crate::conferma_aggiornamento::Stato>,
}

impl From<SystemStatus> for SystemStatusViewer {
    fn from(s: SystemStatus) -> Self {
        SystemStatusViewer {
            runtime_version: s.runtime_version,
            panel_time_zone: s.panel_time_zone,
            panel_utc_offset_min: s.panel_utc_offset_min,
            uptime_s: s.uptime_s,
            auth_required: s.auth_required,
            quadlet: s.quadlet,
            conferma_aggiornamento: s.conferma_aggiornamento,
        }
    }
}

#[derive(Deserialize, Default)]
pub struct SystemQuery {
    /// `?screen_rotation=1`: also ask the system how the screen is turned. A
    /// question to D-Bus, so only the deploy asks it, not the IDE's polling.
    #[serde(default)]
    screen_rotation: Option<String>,
}

/// `GET /api/system` on the management and IDE ports: the status, plus what
/// only a deploy needs to know about **this** caller and this device (rc.30).
pub async fn get_system_status_route(
    State(state): State<AppState>,
    utente: Option<axum::Extension<crate::router::AuthUser>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(q): axum::extract::Query<SystemQuery>,
) -> Json<SystemStatus> {
    let s = state.clone();
    let Json(mut status) = get_system_status(State(state), utente).await;
    if q.screen_rotation.is_some() && !s.ide_only {
        status.screen_rotation = crate::control_panel::screen_rotation(&s.config_dir).await;
    }
    status.close_locks_out = crate::router::close_locks_out(&s, &headers).await;
    status.device_admin = !s.ide_only && s.auth_dispositivo.has_users().await;
    Json(status)
}

/// `GET /api/system` sulla porta del viewer: intero per un Operator o più, ridotto ai
/// campi dell'avviso per un anonimo o un Viewer.
pub async fn get_system_status_viewer(
    State(state): State<AppState>,
    utente: Option<axum::Extension<crate::router::AuthUser>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let operatore = utente
        .as_ref()
        .is_some_and(|u| u.0.role >= hmi_auth::Role::Operator);
    let Json(pieno) = get_system_status(State(state), utente).await;
    if operatore {
        Json(pieno).into_response()
    } else {
        Json(SystemStatusViewer::from(pieno)).into_response()
    }
}

static QUADLET_CACHE: tokio::sync::Mutex<Option<(std::time::Instant, crate::quadlet::Stato)>> =
    tokio::sync::Mutex::const_new(None);

/// Dimentica lo stato in cache: lo chiama chi ha appena scritto un esito, così
/// `/api/system` non mostra per un minuto «in corso» un aggiornamento già
/// concluso (visto sul TC620 il 03-10-2026).
pub(crate) async fn quadlet_svuota_cache() {
    *QUADLET_CACHE.lock().await = None;
}

async fn quadlet_in_cache(config_dir: &std::path::Path) -> crate::quadlet::Stato {
    let mut g = QUADLET_CACHE.lock().await;
    if let Some((quando, st)) = g.as_ref() {
        if quando.elapsed() < std::time::Duration::from_secs(60) {
            return st.clone();
        }
    }
    let st = crate::quadlet::stato(config_dir).await;
    *g = Some((std::time::Instant::now(), st.clone()));
    st
}

/// `POST /api/project/migrate` — re-save the active project in the current
/// runtime's on-disk format, stamping this build's version. Reloading the
/// project through the tolerant deserializer and writing it back normalizes
/// the file and clears the IDE's "needs update" warning. 409 if no project
/// is open.
pub async fn migrate_project(State(s): State<AppState>) -> Response {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(_) => return (StatusCode::CONFLICT, "no active project").into_response(),
    };
    // Q10: la ri-scrittura passa da patch_project (no-op) e non da un
    // load+save diretto — il giro dal deserializzatore tollerante da solo
    // scarterebbe le sorgenti che questo binario non sa parsare e le chiavi
    // sconosciute, e "normalizzare il formato" non deve mai voler dire
    // "cancellare ciò che una versione più nuova ha scritto".
    let resp = crate::router::patch_project(&s.project_write_lock, &project_dir, |_| {}).await;
    if resp.status().is_success() {
        tracing::info!(
            version = hmi_core::project::runtime_version(),
            "project re-saved to current runtime version"
        );
    }
    resp
}

/// `POST /api/system/stop` — stop all sources and script/notification supervisors.
/// The web server and tag DB remain active; the project is still "open".
pub async fn system_stop(State(s): State<AppState>) -> StatusCode {
    // Q33: **prima** si disarma, poi si ferma. L'ordine conta: fra le due
    // istruzioni c'è un `await`, e un salvataggio delle Sorgenti che arrivasse
    // in mezzo troverebbe il supervisore ancora armato e ripartirebbe.
    s.supervisor.set_armed(false);
    s.supervisor.reload(vec![]).await;
    if let Some(sc) = s.script_supervisor.write().await.take() {
        sc.stop();
    }
    if let Some(ns) = s.notification_supervisor.write().await.take() {
        ns.stop();
    }
    crate::telegram::stop_sender(&s).await;
    tracing::info!("runtime acquisition stopped by operator");
    StatusCode::NO_CONTENT
}

/// `POST /api/system/start` — reload sources + script supervisor from the
/// current project on disk. No-op if no project is active.
pub async fn system_start(State(s): State<AppState>) -> StatusCode {
    let project_dir = match active_dir(&s).await {
        Ok(d) => d,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE,
    };
    let mut project = match hmi_core::Project::load(&project_dir) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("system_start: project load failed: {e:#}");
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
    };
    crate::projects::resolve_mqtt_client_ids(
        &project.meta.name,
        &mut project.sources,
        &s.config_dir,
        &s.instance_id,
    );
    // Q33: si arma **qui** — dopo che il progetto si è caricato, e prima del
    // reload, che altrimenti rifiuterebbe di avviare le sorgenti che gli stiamo
    // passando. Non in testa alla funzione: i due `return` sopra la
    // lascerebbero armata con niente in marcia, e l'indicatore direbbe «in
    // marcia» a impianto fermo — cioè lo stesso genere di bugia che questa
    // correzione esiste per togliere.
    //
    // Questo e `system_stop` sono i soli punti autorizzati a cambiare quel
    // flag: è l'intenzione dell'operatore, non l'effetto di un salvataggio.
    s.supervisor.set_armed(true);
    s.supervisor.reload(project.sources).await;
    crate::projects::start_project_services(
        &s,
        project.notifications,
        project.global_scripts,
        project.languages,
    )
    .await;
    tracing::info!("runtime acquisition started by operator");
    StatusCode::NO_CONTENT
}

/// `POST /api/system/reboot` — gracefully replaces the current process with a
/// fresh instance of the same binary and args (Unix `exec`). All WebSocket
/// clients disconnect and reconnect after the new instance is up (~1-2s).
///
/// Before exec, persists the current project path to `{projects_root}/.last-opened`
/// so the new instance can auto-reopen the same project (handled in main.rs).
pub async fn system_reboot(State(s): State<AppState>) -> StatusCode {
    // Snapshot state before the async block moves ownership.
    let projects_root = (*s.projects_root).clone();
    let project_dir = s.project_dir.read().await.clone();

    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;

        // Persist the currently-open project so the fresh process can reopen it.
        if let Some(dir) = &project_dir {
            let marker = projects_root.join(".last-opened");
            if let Err(e) = std::fs::write(&marker, dir.to_string_lossy().as_bytes()) {
                tracing::warn!("reboot: could not write .last-opened: {e}");
            }
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let exe = match std::env::current_exe() {
                Ok(e) => e,
                Err(e) => {
                    tracing::error!("reboot: current_exe: {e}");
                    std::process::exit(1);
                }
            };
            let args: Vec<_> = std::env::args_os().skip(1).collect();
            let err = std::process::Command::new(&exe).args(&args).exec();
            tracing::error!("reboot: exec failed: {err}");
        }
        std::process::exit(0);
    });
    tracing::info!("runtime reboot requested");
    StatusCode::NO_CONTENT
}

// ── TLS management endpoints ─────────────────────────────────────────────────

#[derive(Serialize)]
pub struct TlsStatus {
    pub enabled: bool,
    /// **Il browser del pannello si fida del nostro certificato?**
    /// (26-10-2026.) Dove è vero, il kiosk apre il sinottico senza avvisi e
    /// l'HTTPS si accende da sé al primo avvio. Dove è falso — un dispositivo
    /// senza `certutil`, un'istanza IDE, il cloud — il TLS resta una scelta
    /// e un certificato autofirmato porta l'interstiziale.
    pub fiducia_browser: bool,
}

/// **La fiducia del browser del pannello** (26-10-2026). L'installatore lo
/// scrive quando sull'host c'è `certutil` e l'archivio NSS di `user` è
/// scrivibile: da lì in poi il certificato del runtime viene importato come
/// «peer fidato» e il kiosk apre il sinottico senza avvisi.
///
/// **Ha sostituito il certificato del dispositivo.** Fino al 26-10 l'HTTPS si
/// proponeva solo dove esisteva `/mnt/protected/ssl/<seriale>.server.key`, e
/// la chiave si copiava con `sudo`. Chi sviluppa PixsysOS ha detto che quella
/// chiave sul filesystem è **già un errore** e potrebbe sparire, e ha indicato
/// l'archivio del browser come la strada prevista. Provata sul WP630 lo stesso
/// giorno: basta il certificato del server importato con `-t "P,,"`, nessuna
/// CA, nessun privilegio.
pub const FILE_FIDUCIA_BROWSER: &str = "fiducia-browser";

/// Il marcatore messo da parte da «Disabilita TLS» (11-11-2026, decisione del
/// maintainer). Cancellare il certificato non bastava: al riavvio il runtime
/// trovava `fiducia-browser` senza `tls.crt`, ne generava uno e ripartiva in
/// HTTPS. Il marcatore però lo scrive l'installatore, che sa se l'host ha
/// `certutil`: il runtime da solo non saprebbe ricrearlo. Quindi non si cancella,
/// si rinomina, e un certificato nuovo (generato o caricato) lo rimette a posto.
pub const FILE_FIDUCIA_SPENTA: &str = "fiducia-browser.spento";

/// «Disabilita TLS»: il marcatore della fiducia va da parte.
pub fn spegni_fiducia(config_dir: &std::path::Path) -> std::io::Result<()> {
    let m = config_dir.join(FILE_FIDUCIA_BROWSER);
    if m.exists() {
        std::fs::rename(&m, config_dir.join(FILE_FIDUCIA_SPENTA))?;
    }
    Ok(())
}

/// Un certificato di nuovo al suo posto: la fiducia messa da parte torna.
pub fn riaccendi_fiducia(config_dir: &std::path::Path) -> std::io::Result<()> {
    let spenta = config_dir.join(FILE_FIDUCIA_SPENTA);
    if spenta.exists() {
        std::fs::rename(&spenta, config_dir.join(FILE_FIDUCIA_BROWSER))?;
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct HostCatalog {
    temperature: Vec<String>,
    mount: Vec<String>,
    interfacce: Vec<String>,
    core: usize,
}

/// `GET /api/host/catalog` — cosa può mappare la sorgente «host» **su questa
/// macchina**: zone termiche, mount, interfacce, core. Alimenta i suggerimenti
/// dell'editor. Legge il sistema (sysinfo), quindi fuori dal thread async.
pub async fn get_host_catalog() -> Json<HostCatalog> {
    let c = tokio::task::spawn_blocking(hmi_plugin_host::catalogo)
        .await
        .unwrap_or_default();
    Json(HostCatalog {
        temperature: c.temperature,
        mount: c.mount,
        interfacce: c.interfacce,
        core: c.core,
    })
}

/// `GET /api/plx800/status` — the I/O module segment of a PLX800 **on this
/// machine** (23-11-2026): present, valid, refreshed, and whether a writer
/// holds its lock. The editor asks the connected device
/// (`/api/remote/plx800/status`): the PC of whoever designs has no module.
pub async fn get_plx800_status() -> Json<hmi_plugin_plx800::Status> {
    Json(
        tokio::task::spawn_blocking(hmi_plugin_plx800::probe)
            .await
            .unwrap_or_default(),
    )
}

/// Una porta seriale vista da questo runtime (04-10-2026).
#[derive(serde::Serialize, Debug, PartialEq)]
pub struct PortaSeriale {
    /// Il percorso da scrivere nel campo della sorgente: `/dev/ttyCOM1`.
    pub percorso: String,
    /// Se è un collegamento, dove porta (`ttyS2`): le regole udev Pixsys danno
    /// i nomi delle prese (`ttyCOM1` = RS485-1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collegamento: Option<String>,
    /// `ok`, `permesso` (esiste ma il runtime non la apre: gruppo dialout?),
    /// `occupata` (già aperta in esclusiva, di solito dal runtime stesso).
    pub accesso: &'static str,
}

#[derive(serde::Serialize)]
pub struct PorteSeriali {
    pub porte: Vec<PortaSeriale>,
    /// Il runtime gira in un container: vede solo le porte che il servizio gli
    /// passa (quadlet, `AddDevice=`). Una lista vuota lì vuol dire quello.
    pub container: bool,
}

/// I nomi di file che sono porte seriali: le UART (`ttyS`, `ttyAMA`, `ttymxc`),
/// gli adattatori USB (`ttyUSB`, `ttyACM`) e i nomi delle prese Pixsys (`ttyCOM`).
pub fn e_nome_seriale(nome: &str) -> bool {
    [
        "ttyS", "ttyUSB", "ttyACM", "ttyAMA", "ttymxc", "ttyCOM", "ttyLP", "ttySC",
    ]
    .iter()
    .any(|p| {
        nome.strip_prefix(p)
            .is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
    })
}

/// Prova ad aprire la porta senza diventarne il terminale e senza bloccare:
/// è il solo modo onesto di sapere se il runtime **può** usarla (permessi e
/// gruppi dentro un container rootless non si leggono dai bit del file).
fn accesso_porta(p: &std::path::Path) -> &'static str {
    use std::os::unix::fs::OpenOptionsExt;
    // O_NOCTTY | O_NONBLOCK su Linux (uguali su x86_64 e aarch64).
    const FLAG: i32 = 0o400 | 0o4000;
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FLAG)
        .open(p)
    {
        Ok(_) => "ok",
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "permesso",
        Err(e) if e.raw_os_error() == Some(16) => "occupata", // EBUSY: TIOCEXCL di chi la usa
        Err(_) => "permesso",
    }
}

/// Le porte seriali in una cartella (di solito `/dev`), in ordine di nome.
pub fn porte_seriali_in(dev: &std::path::Path) -> Vec<PortaSeriale> {
    let Ok(rd) = std::fs::read_dir(dev) else {
        return Vec::new();
    };
    let mut out: Vec<PortaSeriale> = rd
        .flatten()
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().to_string();
            if !e_nome_seriale(&nome) {
                return None;
            }
            let p = e.path();
            let collegamento = std::fs::read_link(&p)
                .ok()
                .map(|l| l.to_string_lossy().to_string());
            Some(PortaSeriale {
                percorso: p.to_string_lossy().to_string(),
                collegamento,
                accesso: accesso_porta(&p),
            })
        })
        .collect();
    // I nomi delle prese (collegamenti) prima: sono quelli da scegliere.
    // Per numero, non per lettera: ttyS2 prima di ttyS10.
    let chiave = |p: &PortaSeriale| {
        let n = p.percorso.trim_end_matches(|c: char| c.is_ascii_digit());
        let num: u32 = p.percorso[n.len()..].parse().unwrap_or(0);
        (p.collegamento.is_none(), n.to_string(), num)
    };
    out.sort_by_key(chiave);
    out
}

/// `GET /api/host/seriali` — le porte seriali che **questo** runtime vede e
/// può aprire, per il campo «Porta seriale» di Modbus RTU (04-10-2026). L'editor
/// lo chiede al dispositivo connesso (`/api/remote/host/seriali`): il collaudo
/// del 04-10 aveva `/dev/ttyCOM1` scritto a mano, giusto sul pannello ma
/// invisibile dal container, e niente lo diceva.
pub async fn get_porte_seriali() -> Json<PorteSeriali> {
    let porte = tokio::task::spawn_blocking(|| porte_seriali_in(std::path::Path::new("/dev")))
        .await
        .unwrap_or_default();
    Json(PorteSeriali {
        porte,
        container: std::path::Path::new("/run/.containerenv").exists(),
    })
}

/// `GET /api/system/tls` — se il TLS è acceso, e se **il browser del pannello
/// si fida** del certificato (26-10-2026).
///
/// `fiducia_browser` non è una proposta da accettare: è un fatto da mostrare.
/// Dove vale, l'HTTPS è acceso da sé e l'operatore non ha niente da fare —
/// dove non vale, la card lo dice invece di far credere che il kiosk sia a
/// posto.
pub async fn get_tls_status(State(s): State<AppState>) -> Json<TlsStatus> {
    let enabled = s.config_dir.join("tls.crt").exists();
    let dir = (*s.config_dir).clone();
    let fiducia_browser =
        tokio::task::spawn_blocking(move || dir.join(FILE_FIDUCIA_BROWSER).exists())
            .await
            .unwrap_or(false);
    Json(TlsStatus {
        enabled,
        fiducia_browser,
    })
}

/// `POST /api/system/tls/generate` — generate a self-signed cert, write to config dir,
/// then reboot so the new TLS config takes effect.
///
/// **Nell'audit, e con un nome** (decisione 7 del piano dei certificati,
/// 23-10-2026). Su sei operazioni che cambiano un certificato, cinque non
/// lasciavano traccia: c'era solo un `tracing::info!`, che non è il registro
/// che si va a rileggere. È il requisito CRA di tracciabilità, e si chiude qui
/// invece di restare aperto nel fascicolo. La voce si scrive **prima** della
/// scrittura, perché il riavvio porta via il processo subito dopo e un log
/// scritto «dopo» sarebbe quello che non c'è proprio quando serve.
pub async fn generate_tls_cert(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> StatusCode {
    s.audit
        .log("tls.generate", Some(user.username), serde_json::json!({}));
    let config_dir = (*s.config_dir).clone();
    match tokio::task::spawn_blocking(move || {
        genera_certificato(&config_dir)?;
        riaccendi_fiducia(&config_dir).map_err(anyhow::Error::from)
    })
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            tracing::error!("generate_tls_cert: {e:#}");
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
        Err(e) => {
            tracing::error!("generate_tls_cert: join error: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR;
        }
    }
    tracing::info!("TLS certificate generated — rebooting to activate HTTPS");
    system_reboot(State(s)).await
}

/// `DELETE /api/system/tls` — remove the TLS cert files and reboot into plain HTTP.
/// Nell'audit: vedi `generate_tls_cert`.
pub async fn remove_tls_cert(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> StatusCode {
    s.audit
        .log("tls.remove", Some(user.username), serde_json::json!({}));
    let cert_path = s.config_dir.join("tls.crt");
    let key_path = s.config_dir.join("tls.key");
    for path in [&cert_path, &key_path] {
        if path.exists() {
            if let Err(e) = tokio::fs::remove_file(path).await {
                tracing::error!("remove_tls_cert: could not remove {}: {e}", path.display());
                return StatusCode::INTERNAL_SERVER_ERROR;
            }
        }
    }
    // Il guardiano della fiducia vede sparire `tls.crt` e toglie il
    // certificato anche dall'archivio del browser. Il marcatore va da parte,
    // altrimenti al riavvio il runtime ne genererebbe un altro e ripartirebbe
    // in HTTPS (11-11-2026).
    if let Err(e) = spegni_fiducia(&s.config_dir) {
        tracing::error!("remove_tls_cert: marcatore della fiducia non spostato: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    tracing::info!("TLS certificate removed — rebooting to plain HTTP");
    system_reboot(State(s)).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct TlsUpload {
    pub cert_pem: String,
    pub key_pem: String,
}

/// `PUT /api/system/tls` — upload a user-provided certificate + private key (PEM),
/// validate that they parse and match, write them to the config dir, then reboot
/// so the new cert takes effect (HTTPS). Rejects invalid input before writing so
/// the user gets immediate feedback instead of a silent self-signed regeneration.
pub async fn upload_tls_cert(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(body): Json<TlsUpload>,
) -> Response {
    // Dopo la validazione: un PEM rifiutato non ha cambiato niente, e una voce
    // di audit per ogni incollata sbagliata sommerge quelle che contano.
    if let Err(e) = validate_cert_key(&body.cert_pem, &body.key_pem) {
        tracing::warn!("upload_tls_cert: invalid cert/key: {e:#}");
        return (
            StatusCode::BAD_REQUEST,
            format!("Certificato/chiave non validi: {e}"),
        )
            .into_response();
    }

    s.audit
        .log("tls.upload", Some(user.username), serde_json::json!({}));
    let config_dir = (*s.config_dir).clone();
    let cert = body.cert_pem;
    let key = body.key_pem;
    let write = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        use anyhow::Context;
        std::fs::create_dir_all(&config_dir).context("creating config directory")?;
        std::fs::write(config_dir.join("tls.crt"), cert.as_bytes()).context("writing tls.crt")?;
        // Chiave privata: 0600 alla creazione (2f).
        hmi_core::segreti::scrivi_atomico_0600(&config_dir.join("tls.key"), key.as_bytes())
            .context("writing tls.key")?;
        riaccendi_fiducia(&config_dir).context("restoring browser trust marker")?;
        Ok(())
    })
    .await;
    match write {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            tracing::error!("upload_tls_cert: write failed: {e:#}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Err(e) => {
            tracing::error!("upload_tls_cert: join error: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    tracing::info!("TLS certificate uploaded — rebooting to activate HTTPS");
    system_reboot(State(s)).await.into_response()
}

/// Parse a PEM cert chain + private key and confirm they form a valid TLS
/// keypair (mirrors the runtime's startup loader). `with_single_cert` also
/// catches a key that does not match the certificate.
fn validate_cert_key(cert_pem: &str, key_pem: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    let certs: Vec<rustls::pki_types::CertificateDer<'static>> =
        rustls_pemfile::certs(&mut cert_pem.as_bytes())
            .collect::<Result<_, _>>()
            .context("parsing certificate PEM")?;
    anyhow::ensure!(!certs.is_empty(), "nessun certificato trovato nel PEM");
    let key = rustls_pemfile::private_key(&mut key_pem.as_bytes())
        .context("parsing private key PEM")?
        .ok_or_else(|| anyhow::anyhow!("nessuna chiave privata trovata nel PEM"))?;
    rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("la chiave privata non corrisponde al certificato")?;
    Ok(())
}

/// I nomi DNS che il certificato deve coprire, dato l'hostname del pannello.
///
/// **Pura perché è la lista che si sbaglia.** Fino al 23-10-2026 c'era solo
/// `localhost`: un pannello raggiunto al suo nome — che è come lo trova la
/// scoperta mDNS, e come lo scrive chi usa l'IDE — presentava un certificato
/// che quel nome non lo nominava. `<host>.local` c'è perché è la forma che
/// l'annuncio mDNS pubblica, e `localhost` resta perché il browser del
/// pannello chiede sé stesso.
///
/// Senza doppioni e senza nomi vuoti: un SAN ripetuto non è un errore, ma è
/// rumore in una cosa che qualcuno leggerà a mano.
pub(crate) fn nomi_del_certificato(host: &str) -> Vec<String> {
    let host = host.trim();
    let mut nomi = vec!["localhost".to_string()];
    if host.is_empty() || host == "localhost" {
        return nomi;
    }
    nomi.push(host.to_string());
    // `.local` si aggiunge **solo a un nome corto**: un hostname che un punto
    // ce l'ha già è o `pannello.local` — e diventerebbe `pannello.local.local`
    // — o un nome di dominio vero, a cui `.local` non si attacca.
    if !host.contains('.') {
        nomi.push(format!("{host}.local"));
    }
    nomi
}

/// Genera il certificato autofirmato del runtime e lo scrive in `config_dir`.
///
/// **Un posto solo** (23-10-2026). Erano due funzioni gemelle, una qui e una in
/// `runtime/src/main.rs`, con lo stesso rcgen e gli stessi SAN: il nome e
/// la scadenza che le decisioni 5-6 del piano dei certificati vogliono cambiare
/// si sarebbero dovuti cambiare in due posti, e un giorno in uno solo.
///
/// Il soggetto è il **nome del pannello**, lo stesso che mostrano la schermata
/// di abbinamento e l'annuncio mDNS. Prima era `CN=rcgen self signed cert` —
/// il default della libreria — su ogni pannello del mondo.
///
/// **Quello che questa funzione non fa ancora**: la scadenza. Il certificato
/// non scade (rcgen: 1975 → 4096). La decisione 6 dice di accorciarla, ma ogni
/// rinnovo rompe il pinning di chiunque si fosse già fidato, e quella parte
/// aspetta una risposta — vedi `docs/archive/2026-10-23-c4-tls-di-default.md`.
pub fn genera_certificato(config_dir: &std::path::Path) -> anyhow::Result<()> {
    use anyhow::Context;

    std::fs::create_dir_all(config_dir).context("creating config directory")?;

    // Detect LAN IP via connected UDP socket (no packets sent).
    let lan_ip: Option<IpAddr> = (|| {
        let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        sock.connect("8.8.8.8:80").ok()?;
        sock.local_addr().ok().map(|a| a.ip())
    })();

    let nome = crate::abbinamento::nome_proposto();
    let mut params = CertificateParams::new(nomi_del_certificato(&nome))
        .context("rcgen: CertificateParams::new")?;
    let mut soggetto = rcgen::DistinguishedName::new();
    soggetto.push(rcgen::DnType::CommonName, nome.clone());
    soggetto.push(rcgen::DnType::OrganizationName, "ClearHMI");
    params.distinguished_name = soggetto;
    params
        .subject_alt_names
        .push(SanType::IpAddress(std::net::IpAddr::V4(
            std::net::Ipv4Addr::LOCALHOST,
        )));
    if let Some(ip) = lan_ip {
        params.subject_alt_names.push(SanType::IpAddress(ip));
        tracing::info!(%ip, "TLS cert will include LAN IP SAN");
    }

    let key_pair = KeyPair::generate().context("rcgen: KeyPair::generate")?;
    let cert = params
        .self_signed(&key_pair)
        .context("rcgen: self_signed")?;

    std::fs::write(config_dir.join("tls.crt"), cert.pem()).context("writing tls.crt")?;
    hmi_core::segreti::scrivi_atomico_0600(
        &config_dir.join("tls.key"),
        key_pair.serialize_pem().as_bytes(),
    )
    .context("writing tls.key")?;
    tracing::info!(path = %config_dir.display(), soggetto = %nome, "self-signed TLS certificate saved");
    Ok(())
}

#[cfg(test)]
mod prove_nomi_certificato {
    use super::nomi_del_certificato;

    /// **Un generatore solo.** Fino al 23-10-2026 ce n'erano due gemelli — uno
    /// qui, uno in `runtime/src/main.rs` — con lo stesso rcgen e gli stessi
    /// SAN. Il nome e la scadenza che le decisioni 5-6 del piano dei
    /// certificati vogliono cambiare si sarebbero dovuti cambiare in due posti,
    /// e un giorno in uno solo. Il test tiene fermo che il secondo non rinasca.
    #[test]
    fn il_certificato_si_genera_in_un_posto_solo() {
        let runtime = include_str!("../../hmi-runtime/src/main.rs");
        assert!(
            !runtime.contains("self_signed(&key_pair)"),
            "in sws-runtime è ricomparso un generatore di certificati: deve passare da genera_certificato()"
        );
        assert!(
            runtime.contains("hmi_web::system::genera_certificato("),
            "sws-runtime non chiama più genera_certificato(): o l'ha riscritta, o non genera più niente"
        );
        // Il conteggio si fa **fuori dai test**: questo file contiene la
        // stringa anche qui dentro, e contarla tutta direbbe sempre «tre».
        let qui = include_str!("system.rs");
        let codice = &qui[..qui.find("#[cfg(test)]").expect("nessun blocco di test")];
        assert_eq!(
            codice.matches("self_signed(&key_pair)").count(),
            1,
            "più di un generatore in system.rs"
        );
    }

    /// E il soggetto è il **nome del pannello**, non il default della libreria:
    /// `CN=rcgen self signed cert` era uguale su ogni pannello del mondo, ed è
    /// proprio la stringa che una colonna «soggetto» mostrerebbe a tutti.
    #[test]
    fn il_soggetto_e_il_nome_del_pannello() {
        let qui = include_str!("system.rs");
        let gen = &qui[qui
            .find("pub fn genera_certificato")
            .expect("genera_certificato")..];
        let gen = &gen[..gen.find("\n}\n").expect("fine di genera_certificato")];
        assert!(
            gen.contains("crate::abbinamento::nome_proposto()"),
            "il soggetto non viene più dal nome del pannello: tornerebbe il default di rcgen"
        );
        assert!(
            gen.contains("DnType::CommonName"),
            "nessun CommonName impostato: rcgen rimetterebbe il suo"
        );
    }

    /// Il caso vero di un pannello: `localhost` perché il suo browser chiede
    /// sé stesso, il nome perché è come lo scrive chi usa l'IDE, `.local`
    /// perché è la forma che l'annuncio mDNS pubblica. Prima c'era solo il
    /// primo, e un pannello raggiunto al suo nome presentava un certificato
    /// che quel nome non lo nominava.
    #[test]
    fn il_pannello_si_chiama_in_tre_modi() {
        assert_eq!(
            nomi_del_certificato("tc620-a-p3-c6-0a1b2c"),
            vec![
                "localhost",
                "tc620-a-p3-c6-0a1b2c",
                "tc620-a-p3-c6-0a1b2c.local"
            ]
        );
    }

    /// Un hostname mancante o già `localhost` non produce doppioni né nomi
    /// vuoti: il certificato lo legge qualcuno a mano, e `.local` da solo non
    /// vuol dire niente.
    #[test]
    fn niente_doppioni_e_niente_nomi_vuoti() {
        assert_eq!(nomi_del_certificato("localhost"), vec!["localhost"]);
        assert_eq!(nomi_del_certificato(""), vec!["localhost"]);
        assert_eq!(nomi_del_certificato("  "), vec!["localhost"]);
    }

    /// Un hostname che un punto ce l'ha già non prende il `.local`: o lo ha
    /// già (e diventerebbe `pannello.local.local`), o è un nome di dominio
    /// vero, a cui `.local` non si attacca. Il primo giro di questa funzione
    /// lo sbagliava, e l'ha detto questo test.
    #[test]
    fn un_nome_col_punto_non_prende_local() {
        assert_eq!(
            nomi_del_certificato("pannello.local"),
            vec!["localhost", "pannello.local"]
        );
        assert_eq!(
            nomi_del_certificato("pannello.officina.example.com"),
            vec!["localhost", "pannello.officina.example.com"]
        );
    }
}

#[cfg(test)]
mod tests_viewer {
    /// Il filtro della risposta anonima si scrive campo per campo e va mantenuto: se
    /// qualcuno aggiunge un campo a `SystemStatusViewer`, questo test lo costringe a
    /// chiedersi se un anonimo davanti al pannello deve vederlo.
    #[test]
    fn la_risposta_anonima_ha_solo_i_campi_dell_avviso() {
        let v = super::SystemStatusViewer {
            runtime_version: "x".into(),
            uptime_s: 1,
            auth_required: true,
            quadlet: None,
            conferma_aggiornamento: None,
            // The panel's zone (03-12-2026): an anonymous viewer needs it to
            // write the page's times, and the panel's time is on its screen anyway.
            panel_time_zone: Some("Europe/Rome".into()),
            panel_utc_offset_min: 60,
        };
        let j = serde_json::to_value(&v).unwrap();
        let mut chiavi: Vec<_> = j.as_object().unwrap().keys().cloned().collect();
        chiavi.sort();
        assert_eq!(
            chiavi,
            [
                "auth_required",
                "conferma_aggiornamento",
                "panel_time_zone",
                "panel_utc_offset_min",
                "quadlet",
                "runtime_version",
                "uptime_s"
            ]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmi_core::TagWriteBus;
    use hmi_core::{
        AlarmCondition, AlarmDb, AlarmDef, AlarmSeverity, TagDb, TagQuality, TagState, TagValue,
    };
    use std::path::PathBuf;

    fn make_supervisor() -> std::sync::Arc<crate::source_supervisor::SourceSupervisor> {
        let db = std::sync::Arc::new(TagDb::new(64));
        let bus = std::sync::Arc::new(TagWriteBus::new());
        crate::source_supervisor::SourceSupervisor::new(
            db,
            bus,
            crate::source_supervisor::store_di_prova(),
        )
    }

    #[tokio::test]
    async fn compute_system_status_reflects_inputs() {
        let db = TagDb::new(64);
        db.set("t1".into(), TagValue::Float(1.0), TagQuality::Good)
            .await;
        db.set("t2".into(), TagValue::Float(2.0), TagQuality::Good)
            .await;
        db.set("t3".into(), TagValue::Bool(true), TagQuality::Good)
            .await;

        let alarms = AlarmDb::new(64);
        alarms.load(vec![]).await;

        let supervisor = make_supervisor();
        let started = Instant::now() - std::time::Duration::from_secs(5);
        let project_path = PathBuf::from("/tmp/demo-project");

        let status = compute_system_status(
            &db,
            &alarms,
            &supervisor,
            None,
            Some(&project_path),
            started,
            false,
            false,
            Path::new("/tmp"),
            None,
        )
        .await;

        assert_eq!(status.tag_count, 3);
        assert_eq!(status.active_project.as_deref(), Some("demo-project"));
        assert!(status.uptime_s >= 5);
        assert!(!status.runtime_version.is_empty());
        assert!(status.mem_total_mb > 0);
        assert_eq!(status.source_count, 0);
        assert!(!status.sources_running);
    }

    #[tokio::test]
    async fn compute_system_status_no_project_is_none() {
        let db = TagDb::new(64);
        let alarms = AlarmDb::new(64);
        alarms.load(vec![]).await;
        let supervisor = make_supervisor();
        let status = compute_system_status(
            &db,
            &alarms,
            &supervisor,
            None,
            None,
            Instant::now(),
            false,
            false,
            Path::new("/tmp"),
            None,
        )
        .await;
        assert!(status.active_project.is_none());
        assert_eq!(status.tag_count, 0);
        assert_eq!(status.alarm_active_count, 0);
    }

    /// Il campo `mode` deve seguire `ide_only`, e va provato in **entrambi** i
    /// versi.
    ///
    /// Il verso che conta è il secondo: un'istanza che serve un impianto e si
    /// dichiara `"ide"` farebbe sparire l'avviso proprio dove serve, e sarebbe
    /// un difetto invisibile — la UI mostrerebbe con sicurezza la cosa
    /// sbagliata. Per questo l'asserzione non è solo «non è vuoto».
    #[tokio::test]
    async fn mode_segue_ide_only_nei_due_versi() {
        let db = TagDb::new(64);
        let alarms = AlarmDb::new(64);
        alarms.load(vec![]).await;
        let supervisor = make_supervisor();

        let ide = compute_system_status(
            &db,
            &alarms,
            &supervisor,
            None,
            None,
            Instant::now(),
            true,
            false,
            Path::new("/tmp"),
            None,
        )
        .await;
        assert_eq!(ide.mode, "ide", "senza viewer l'istanza è un IDE");

        let runtime = compute_system_status(
            &db,
            &alarms,
            &supervisor,
            None,
            None,
            Instant::now(),
            false,
            false,
            Path::new("/tmp"),
            None,
        )
        .await;
        assert_eq!(
            runtime.mode, "runtime",
            "con un viewer l'istanza serve un impianto"
        );

        // Le due stringhe sono un contratto con la SPA: se cambiano qui senza
        // cambiare là, il badge non si accende più e nessun test lo nota.
        assert_eq!(mode_label(true), "ide");
        assert_eq!(mode_label(false), "runtime");
    }

    #[tokio::test]
    async fn alarm_active_count_includes_only_active() {
        let db = TagDb::new(64);
        db.set("temp".into(), TagValue::Float(100.0), TagQuality::Good)
            .await;

        let alarms = AlarmDb::new(64);
        alarms
            .load(vec![AlarmDef {
                id: "hi".into(),
                tag: "temp".into(),
                levels: vec![hmi_core::AlarmLevel {
                    condition: AlarmCondition::Above { threshold: 50.0 },
                    severity: AlarmSeverity::Warning,
                    message: "too hot".into(),
                    dead_band: None,
                }],
                condition: None,
                severity: AlarmSeverity::Warning,
                message: String::new(),
                notify_url: None,
                dead_band: None,
                on_delay_s: None,
                off_delay_s: None,
                inhibit_tag: None,
                inhibit_condition: None,
                notify_email: None,
                email_mode: None,
                escalate_after_s: None,
                escalate_to: None,
                telegram_mode: None,
                telegram_chat_ids: None,
            }])
            .await;

        let state = TagState {
            value: TagValue::Float(100.0),
            quality: TagQuality::Good,
            timestamp_ms: 0,
        };
        alarms.evaluate("temp", &state).await;

        let supervisor = make_supervisor();
        let status = compute_system_status(
            &db,
            &alarms,
            &supervisor,
            None,
            None,
            Instant::now(),
            false,
            false,
            Path::new("/tmp"),
            None,
        )
        .await;
        assert_eq!(status.alarm_active_count, 1);
    }

    /// Generate a fresh self-signed cert+key PEM pair for validation tests.
    /// Also installs the ring CryptoProvider (the runtime does this in `main()`;
    /// the test process must do it before `ServerConfig::builder()` is used).
    fn make_cert_key() -> (String, String) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        let cert = params.self_signed(&key).unwrap();
        (cert.pem(), key.serialize_pem())
    }

    #[test]
    fn validate_cert_key_accepts_matching_pair() {
        let (cert, key) = make_cert_key();
        assert!(validate_cert_key(&cert, &key).is_ok());
    }

    #[test]
    fn validate_cert_key_rejects_garbage() {
        assert!(validate_cert_key("not a cert", "not a key").is_err());
        let (cert, _) = make_cert_key();
        assert!(
            validate_cert_key(&cert, "").is_err(),
            "missing key must fail"
        );
    }

    #[test]
    fn validate_cert_key_rejects_mismatched_key() {
        let (cert, _) = make_cert_key();
        let (_, other_key) = make_cert_key();
        // A valid cert and a valid key, but from different keypairs → must be rejected.
        assert!(validate_cert_key(&cert, &other_key).is_err());
    }
}

/// Gli avvisi: il runtime dice quando non sta facendo quello che si crede.
#[cfg(test)]
mod tests_avvisi {
    use super::*;

    fn supervisore() -> std::sync::Arc<SourceSupervisor> {
        SourceSupervisor::new(
            std::sync::Arc::new(TagDb::new(16)),
            std::sync::Arc::new(hmi_core::TagWriteBus::new()),
            crate::source_supervisor::store_di_prova(),
        )
    }

    fn progetto(script_yaml: &str) -> hmi_core::Project {
        serde_yaml::from_str(&format!(
            "meta:\n  name: p\n  version: \"1\"\nglobal_scripts:\n{script_yaml}"
        ))
        .expect("progetto di prova valido")
    }

    #[tokio::test]
    async fn niente_da_dire_niente_avvisi() {
        let s = supervisore();
        assert!(calcola_avvisi(None, &s).is_empty());
    }

    /// Q33: a impianto fermo l'avviso deve nominare la conseguenza che nessuno
    /// si aspetta — il salvataggio persiste e non avvia.
    #[tokio::test]
    async fn acquisizione_ferma_lo_dice_e_dice_cosa_ne_consegue() {
        let s = supervisore();
        s.set_armed(false);
        let a = calcola_avvisi(None, &s);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].dove, "acquisizione");
        assert!(a[0].rimedio.contains("RUN"), "manca il rimedio: {:?}", a[0]);
        assert!(
            a[0].rimedio.contains("non fa ripartire"),
            "l'avviso deve dire che un salvataggio non avvia: {:?}",
            a[0]
        );
    }

    /// **Il test di Q34 lato UI.** Un cron illeggibile deve comparire fra gli
    /// avvisi, dire che lo script non partirà mai, e portare il rimedio.
    #[tokio::test]
    async fn un_cron_illeggibile_diventa_un_avviso() {
        let p = progetto("  - { id: rotto, trigger: { kind: cron, schedule: \"*/0 pippo * * *\" }, code: \"x = 1\" }\n");
        let a = calcola_avvisi(Some(&p), &supervisore());
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(a[0].gravita, "errore");
        assert!(a[0].dove.contains("rotto"));
        assert!(a[0].messaggio.contains("non partirà mai"), "{:?}", a[0]);
        assert!(!a[0].rimedio.is_empty());
    }

    /// Il verso opposto, che è quello che si dimentica: un cron **valido** non
    /// deve produrre nessun avviso. Un indicatore che si accende sul buono
    /// insegna a ignorarlo.
    #[tokio::test]
    async fn un_cron_valido_non_avvisa() {
        let p = progetto(
            "  - { id: ok, trigger: { kind: cron, schedule: \"*/5 * * * *\" }, code: \"x = 1\" }\n",
        );
        assert!(calcola_avvisi(Some(&p), &supervisore()).is_empty());
    }

    /// Un cron corto parte, ma non quando si crede: è un avviso, non un errore.
    #[tokio::test]
    async fn un_cron_corto_avvisa_senza_essere_un_errore() {
        let p = progetto(
            "  - { id: corto, trigger: { kind: cron, schedule: \"30 4\" }, code: \"x = 1\" }\n",
        );
        let a = calcola_avvisi(Some(&p), &supervisore());
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(a[0].gravita, "avviso");
        assert!(a[0].messaggio.contains("non quando credi"), "{:?}", a[0]);
    }

    /// Uno script disabilitato non è un difetto: è una scelta. Avvisare su
    /// quello riempirebbe l'elenco di cose volute.
    #[tokio::test]
    async fn uno_script_disabilitato_non_avvisa() {
        let p = progetto("  - { id: spento, enabled: false, trigger: { kind: cron, schedule: \"*/0 x * * *\" }, code: \"x = 1\" }\n");
        assert!(calcola_avvisi(Some(&p), &supervisore()).is_empty());
    }

    /// E i trigger che non sono cron non hanno un'espressione da leggere.
    #[tokio::test]
    async fn un_trigger_non_cron_non_avvisa() {
        let p = progetto("  - { id: a_intervallo, trigger: { kind: interval, interval_s: 5 }, code: \"x = 1\" }\n");
        assert!(calcola_avvisi(Some(&p), &supervisore()).is_empty());
    }
}

#[cfg(test)]
mod tests_container_engine {
    use super::container_engine_from_markers;

    /// Host nudo: nessun marcatore, cgroup della macchina.
    #[test]
    fn nessun_marcatore_significa_nativo() {
        assert_eq!(
            container_engine_from_markers(false, false, "0::/user.slice/user-1000.slice"),
            None
        );
    }

    #[test]
    fn riconosce_podman_e_docker_dai_file_marcatori() {
        assert_eq!(
            container_engine_from_markers(true, false, ""),
            Some("podman")
        );
        assert_eq!(
            container_engine_from_markers(false, true, ""),
            Some("docker")
        );
    }

    /// Un docker che monta anche `/run/.containerenv` non deve passare per
    /// podman: `/.dockerenv` è il segnale più specifico dei due.
    #[test]
    fn docker_vince_quando_ci_sono_entrambi_i_marcatori() {
        assert_eq!(
            container_engine_from_markers(true, true, ""),
            Some("docker")
        );
    }

    /// Ripiego per le configurazioni rootless dove il file di podman non c'è.
    #[test]
    fn ricade_sul_cgroup_quando_i_file_mancano() {
        assert_eq!(
            container_engine_from_markers(false, false, "0::/machine.slice/libpod-abc123.scope"),
            Some("podman")
        );
        assert_eq!(
            container_engine_from_markers(false, false, "0::/docker/abc123"),
            Some("docker")
        );
    }

    /// `containerd` non dice quale motore c'è sopra: si dichiara container
    /// senza inventare un nome che finirebbe nella UI.
    #[test]
    fn containerd_da_solo_resta_generico() {
        assert_eq!(
            container_engine_from_markers(false, false, "0::/system.slice/containerd.service"),
            Some("container")
        );
    }

    /// L'architettura è quella del binario e non è mai vuota: è ciò da cui
    /// l'editor sceglie l'immagine con cui aggiornare il dispositivo.
    #[test]
    fn l_architettura_e_quella_del_binario() {
        assert!(!std::env::consts::ARCH.is_empty());
        assert!(!super::hostname_locale().is_empty());
    }
}

#[cfg(test)]
mod porte_seriali_tests {
    use super::*;

    #[test]
    fn i_nomi_delle_seriali() {
        for n in [
            "ttyS0", "ttyS12", "ttyUSB0", "ttyACM1", "ttyCOM1", "ttymxc3", "ttyAMA0",
        ] {
            assert!(e_nome_seriale(n), "{n}");
        }
        for n in [
            "tty",
            "tty0",
            "ttyS",
            "ttySx",
            "ttyprintk",
            "console",
            "ttyCOM1.bak",
        ] {
            assert!(!e_nome_seriale(n), "{n}");
        }
    }

    #[test]
    fn i_collegamenti_prima_e_dove_portano() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("ttyS2"), b"").unwrap();
        std::fs::write(d.path().join("ttyS0"), b"").unwrap();
        std::fs::write(d.path().join("ttyS10"), b"").unwrap();
        std::fs::write(d.path().join("null"), b"").unwrap();
        std::os::unix::fs::symlink("ttyS2", d.path().join("ttyCOM1")).unwrap();
        let p = porte_seriali_in(d.path());
        let nomi: Vec<_> = p
            .iter()
            .map(|x| x.percorso.rsplit('/').next().unwrap().to_string())
            .collect();
        assert_eq!(nomi, vec!["ttyCOM1", "ttyS0", "ttyS2", "ttyS10"]);
        assert_eq!(p[0].collegamento.as_deref(), Some("ttyS2"));
        assert_eq!(p[0].accesso, "ok", "un file normale si apre");
    }
}

#[cfg(test)]
mod tests_fiducia_browser {
    /// **La proposta dell'HTTPS col certificato del dispositivo non esiste
    /// più** (26-10-2026), e con lei i test che la provavano.
    ///
    /// Non è stata sostituita da una proposta diversa: non c'è più niente da
    /// proporre. Dove il browser del pannello si fida — lo dice il marcatore
    /// `fiducia-browser`, che l'installatore scrive misurando `certutil` — il
    /// TLS si accende da sé al primo avvio (`main.rs`) e l'operatore non ha
    /// nessuna scelta da fare. Dove non si fida, resta in chiaro.
    ///
    /// Quel che resta da provare è una riga sola: il nome del marcatore, che
    /// tre pezzi devono scrivere e leggere uguale — l'installatore in shell,
    /// il runtime all'avvio, e la card che lo mostra.
    #[test]
    fn disabilitare_tls_mette_da_parte_la_fiducia_e_un_certificato_la_rimette() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(super::FILE_FIDUCIA_BROWSER), "").unwrap();
        super::spegni_fiducia(d.path()).unwrap();
        assert!(!d.path().join(super::FILE_FIDUCIA_BROWSER).exists());
        assert!(d.path().join(super::FILE_FIDUCIA_SPENTA).exists());
        super::riaccendi_fiducia(d.path()).unwrap();
        assert!(d.path().join(super::FILE_FIDUCIA_BROWSER).exists());
        assert!(!d.path().join(super::FILE_FIDUCIA_SPENTA).exists());
        // Senza marcatore non succede niente: un'istanza senza fiducia resta così.
        let vuota = tempfile::tempdir().unwrap();
        super::spegni_fiducia(vuota.path()).unwrap();
        super::riaccendi_fiducia(vuota.path()).unwrap();
        assert!(!vuota.path().join(super::FILE_FIDUCIA_BROWSER).exists());
    }

    #[test]
    fn il_marcatore_della_fiducia_ha_un_nome_solo() {
        assert_eq!(super::FILE_FIDUCIA_BROWSER, "fiducia-browser");
    }
}
