//! Quale motore di rendering deve occupare lo schermo del pannello (Q25), e la
//! commutazione vera e propria, **dal runtime, via D-Bus** (Fase 4 del piano
//! `docs/archive/2026-09-27-aggiornamento-runtime-e-bus-utente.md`, 29-09-2026).
//!
//! Il progetto lo dichiara: `target.kind` vale `web`, `lvgl_framebuffer` o
//! `lvgl_wayland`.
//!
//! ## Da un file sull'host a D-Bus dal container
//!
//! Fino al 29-09-2026 il runtime scriveva `web`/`lvgl` in `display-target` e sull'host
//! tre pezzi (`sws-display.path`, `.service` e uno script di ~270 righe) lo
//! applicavano: un container non parlava col systemd dell'host. Ora il container
//! ha il bus di sistema (per il launcher e il browser, unit di sistema) e il bus
//! utente (per il viewer LVGL, unit utente), e commuta lui. Provato sul TC620 il
//! 29-09: da dentro il container, con `UserNS=keep-id`, polkit concede di
//! riavviare `chromium@main-app.service` come lo concedeva allo script.
//!
//! Il file non si scrive più (decisione 61): così i pezzi vecchi rimasti
//! sull'host non scattano, finché una reinstallazione non li toglie (62).
//!
//! ## Le regole portate dallo script, che costano care se si perdono
//!
//! - **La modalità configurazione non si tocca.** Tenendo premuto STOP
//!   all'accensione il launcher apre Cockpit (`chromium@wp-control.service`) e
//!   non raggiunge `desktop.target`: prendere lo schermo lì rende
//!   irraggiungibile la via di fuga. Si aspetta che il launcher si decida (fino a
//!   60 s) e, nel dubbio, non si tocca niente.
//! - **Passando a LVGL il viewer si *riavvia*, non si avvia**: un viewer già in
//!   esecuzione resterebbe sul progetto di prima (WP630, 08-09-2026).
//! - **Passando al web l'URL si imposta prima di avviare il browser**, che lo
//!   rilegge a ogni avvio; e se il browser non parte si ripiega su LVGL, perché
//!   uno schermo nero è peggio del motore sbagliato — e lo si dice.
//! - **PixsysOS < 2.1 non è supportato** (decisione 59): senza
//!   `WebBrowser.SetEnabled` la commutazione risulta «non supportata».
//! - **CODESYS non si tocca** (60): se può cambiare l'URL del browser, lo stato
//!   lo segnala, perché all'avvio si riprenderebbe lo schermo.

use std::path::Path;

use hmi_core::project::{Project, ProjectTargetKind};
use serde::Serialize;

/// Il file che il runtime scriveva fino al 29-09-2026. Non si scrive più; resta
/// il nome, perché l'installer lo tolga insieme ai pezzi vecchi.
pub const FILE_NAME: &str = "display-target";

/// I due motori, come li distingue chi deve scegliere cosa mandare a schermo:
/// `lvgl_framebuffer` e `lvgl_wayland` sono la stessa cosa a questo livello.
pub const WEB: &str = "web";
pub const LVGL: &str = "lvgl";

const BROWSER: &str = "chromium@main-app.service";
const CONFIGURAZIONE: &str = "chromium@wp-control.service";
const DESKTOP: &str = "desktop.target";
const ATTESA_MAX_S: u64 = 60;

/// Il motore che questo progetto chiede. Senza `target` è un progetto nato
/// prima del campo, e quei progetti sono tutti web: continuità, non una scelta.
pub fn wanted_engine(project: &Project) -> &'static str {
    match project.target.as_ref().map(|t| t.kind) {
        Some(ProjectTargetKind::LvglFramebuffer) | Some(ProjectTargetKind::LvglWayland) => LVGL,
        Some(ProjectTargetKind::Web) | None => WEB,
    }
}

/// Perché si chiede di pubblicare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    /// L'avvio del runtime.
    Avvio,
    /// Il progetto è stato sostituito: apertura, deploy, import, ripristino.
    Progetto,
    /// Una modifica dentro lo stesso progetto (una pagina, il tipo di destinazione).
    Modifica,
}

/// Cosa fare, dato ciò che è stato applicato l'ultima volta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Azione {
    Niente,
    Commuta,
    /// Stesso motore LVGL, progetto nuovo: il viewer va riavviato per leggerlo.
    RiavviaViewer,
}

/// Il cuore della decisione, senza D-Bus. Una commutazione fa sfarfallare lo
/// schermo: non si rifà a ogni salvataggio di una qualunque sezione.
pub fn decidi(applicato: Option<&str>, voluto: &str, motivo: Motivo) -> Azione {
    match applicato {
        None => Azione::Commuta,
        Some(a) if a != voluto => Azione::Commuta,
        Some(_) if voluto == LVGL && motivo == Motivo::Progetto => Azione::RiavviaViewer,
        Some(_) => Azione::Niente,
    }
}

/// Com'è andata l'ultima commutazione, per l'IDE (decisione 61: lo stato si
/// legge da lì, non da un file).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StatoDisplay {
    /// Il motore che il progetto chiede.
    pub voluto: String,
    /// `web`, `lvgl`, `ripiego_lvgl` (il browser non è partito), `configurazione`
    /// (STOP all'accensione: non toccato), `indeciso` (il launcher non si è
    /// deciso in tempo), `non_supportato` (niente launcher Pixsys ≥ 2.1), `errore`.
    pub esito: String,
    pub messaggio: Option<String>,
    /// CODESYS può riprendersi il browser all'avvio (decisione 60: si segnala).
    pub codesys_url_override: Option<bool>,
    pub quando: String,
}

static STATO: std::sync::RwLock<Option<StatoDisplay>> = std::sync::RwLock::new(None);
/// Il motore applicato l'ultima volta, e il lucchetto che mette in fila le
/// commutazioni: due richieste ravvicinate non devono intrecciarsi.
static APPLICATO: tokio::sync::Mutex<Option<&'static str>> = tokio::sync::Mutex::const_new(None);

pub fn stato() -> Option<StatoDisplay> {
    STATO.read().ok().and_then(|g| g.clone())
}

fn registra(voluto: &str, esito: &str, messaggio: Option<String>, codesys: Option<bool>) {
    let st = StatoDisplay {
        voluto: voluto.into(),
        esito: esito.into(),
        messaggio: messaggio.clone(),
        codesys_url_override: codesys,
        quando: chrono::Utc::now()
            .format("%Y-%m-%d %H:%M:%S UTC")
            .to_string(),
    };
    tracing::info!(voluto, esito, messaggio = ?messaggio, codesys = ?codesys, "display: commutazione");
    if let Ok(mut g) = STATO.write() {
        *g = Some(st);
    }
}

/// Pubblica il motore del progetto: se serve, commuta lo schermo. Torna subito
/// — la commutazione può aspettare il launcher fino a un minuto — e gli errori
/// si registrano nello stato, senza far fallire chi l'ha chiamata.
/// Quante volte di fila il viewer deve risultare spento, con motore LVGL, prima
/// che la sorveglianza lo riavvii: una volta sola può essere il momento in cui
/// `podman auto-update` lo sta sostituendo.
const SPENTO_DI_FILA: u32 = 2;
const GIRO_SORVEGLIANZA_S: u64 = 30;

/// La decisione della sorveglianza, senza D-Bus: quante volte di fila il viewer
/// è stato visto spento con il motore LVGL applicato, e se va riavviato.
pub fn sorveglia_passo(
    applicato: Option<&str>,
    viewer_attivo: bool,
    spento_prima: u32,
) -> (u32, bool) {
    if applicato != Some(LVGL) || viewer_attivo {
        return (0, false);
    }
    let n = spento_prima + 1;
    (n, n >= SPENTO_DI_FILA)
}

/// La sorveglianza del viewer (02-10-2026, il viewer che non riparte): sul
/// WP630, dopo «Aggiorna ora», il viewer è rimasto spento — `podman
/// auto-update` lo aveva fermato e nessuno lo ha riacceso, perché un arresto
/// chiesto non fa scattare `Restart=`. Ogni 30 s: se il motore applicato è
/// LVGL e il viewer è spento due volte di fila, lo si riavvia e lo si dice.
pub fn sorveglia_viewer() {
    static AVVIATA: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if AVVIATA.set(()).is_err() {
        return;
    }
    tokio::spawn(async {
        let mut spento = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(GIRO_SORVEGLIANZA_S)).await;
            let Ok(utente) = zbus::Connection::session().await else {
                continue;
            };
            let applicato = *APPLICATO.lock().await;
            let viewer = crate::quadlet::viewer_unit(&utente).await;
            let attivo = bus::unit_attiva(&utente, viewer).await;
            let (n, riavvia) = sorveglia_passo(applicato, attivo, spento);
            spento = n;
            if riavvia {
                let r = bus::unit(&utente, "StartUnit", viewer).await;
                registra(
                    LVGL,
                    if r.is_ok() { LVGL } else { "errore" },
                    Some(match r {
                        Ok(()) => {
                            "il viewer LVGL era spento: riavviato dalla sorveglianza del runtime"
                                .into()
                        }
                        Err(e) => format!("il viewer LVGL è spento e non riparte: {e}"),
                    }),
                    None,
                );
                spento = 0;
            }
        }
    });
}

pub async fn publish(config_dir: &Path, project_dir: &Path, motivo: Motivo) {
    if motivo == Motivo::Avvio {
        sorveglia_viewer();
    }
    let project = match Project::load(project_dir) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(dir = %project_dir.display(), "display: progetto non leggibile, schermo non toccato: {e:#}");
            return;
        }
    };
    let voluto = wanted_engine(&project);
    // Con che schema il browser del pannello chiede il viewer a sé stesso.
    // **Lo decide il certificato, non una costante**: è la stessa condizione che
    // accende il TLS nel runtime (`runtime/src/main.rs`, «se esiste
    // config/tls.crt»). Finché era scritto `http://` a mano, un pannello su cui
    // qualcuno accendeva il TLS — col pulsante che la card «Certificato TLS»
    // dell'IDE mette lì apposta — mandava il browser contro una porta che parla
    // TLS, e lo schermo restava su una pagina di errore senza che niente lo
    // collegasse al pulsante premuto.
    let schema = if config_dir.join("tls.crt").exists() {
        "https"
    } else {
        "http"
    };
    tokio::spawn(async move {
        let mut applicato = APPLICATO.lock().await;
        match decidi(*applicato, voluto, motivo) {
            Azione::Niente => {}
            azione => {
                if let Some(fatto) = commuta(voluto, azione, schema).await {
                    *applicato = Some(fatto);
                }
            }
        }
    });
}

/// Le operazioni D-Bus, una per riga di quello che faceva lo script. Le usa
/// anche `quadlet.rs` (02-10-2026), sul bus utente.
pub(crate) mod bus {
    use zbus::{zvariant::OwnedValue, Connection};

    const SD: &str = "org.freedesktop.systemd1";
    const SD_PATH: &str = "/org/freedesktop/systemd1";
    const SD_IFACE: &str = "org.freedesktop.systemd1.Manager";
    const PX: &str = "net.pixsys.Config1";
    const PX_BROWSER: &str = "/net/pixsys/Config1/WebBrowser/MainApp";
    const PX_IFACE: &str = "net.pixsys.Config1.WebBrowser";

    pub async fn unit_attiva(c: &Connection, unit: &str) -> bool {
        let Ok(m) = c
            .call_method(Some(SD), SD_PATH, Some(SD_IFACE), "GetUnit", &(unit))
            .await
        else {
            return false; // NoSuchUnit: una unit non caricata non è attiva
        };
        let Ok(path) = m.body().deserialize::<zbus::zvariant::OwnedObjectPath>() else {
            return false;
        };
        let Ok(r) = c
            .call_method(
                Some(SD),
                path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.systemd1.Unit", "ActiveState"),
            )
            .await
        else {
            return false;
        };
        r.body()
            .deserialize::<OwnedValue>()
            .ok()
            .and_then(|v| String::try_from(v).ok())
            .map(|s| s == "active")
            .unwrap_or(false)
    }

    /// Una proprietà stringa di un'unità (`Description`, `LoadState`…),
    /// caricandola se serve: `GetUnit` fallisce per un'unità mai avviata, come il
    /// viewer su un progetto web, `LoadUnit` no.
    pub async fn proprieta_unita(c: &Connection, unit: &str, proprieta: &str) -> Option<String> {
        let m = c
            .call_method(Some(SD), SD_PATH, Some(SD_IFACE), "LoadUnit", &(unit))
            .await
            .ok()?;
        let path = m
            .body()
            .deserialize::<zbus::zvariant::OwnedObjectPath>()
            .ok()?;
        let r = c
            .call_method(
                Some(SD),
                path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.systemd1.Unit", proprieta),
            )
            .await
            .ok()?;
        r.body()
            .deserialize::<OwnedValue>()
            .ok()
            .and_then(|v| String::try_from(v).ok())
    }

    /// Un servizio **transitorio** dell'utente che esegue `argv` sull'host
    /// (02-10-2026, il quadlet che viaggia): sopravvive al riavvio del runtime
    /// che provoca, perché lo tiene systemd e non questo processo. Si toglie da
    /// sé quando finisce, anche se fallisce (`CollectMode`).
    pub async fn avvia_transitorio(
        c: &Connection,
        nome: &str,
        descrizione: &str,
        argv: &[String],
    ) -> Result<(), String> {
        use zbus::zvariant::Value;
        let exec: Vec<(String, Vec<String>, bool)> = vec![(argv[0].clone(), argv.to_vec(), false)];
        let proprieta: Vec<(&str, Value)> = vec![
            ("Description", Value::from(descrizione)),
            ("ExecStart", Value::from(exec)),
            ("CollectMode", Value::from("inactive-or-failed")),
        ];
        let aux: Vec<(&str, Vec<(&str, Value)>)> = Vec::new();
        c.call_method(
            Some(SD),
            SD_PATH,
            Some(SD_IFACE),
            "StartTransientUnit",
            &(nome, "replace", proprieta, aux),
        )
        .await
        .map(|_| ())
        .map_err(|e| format!("StartTransientUnit {nome}: {e}"))
    }

    pub async fn unit(c: &Connection, metodo: &str, unit: &str) -> Result<(), String> {
        c.call_method(
            Some(SD),
            SD_PATH,
            Some(SD_IFACE),
            metodo,
            &(unit, "replace"),
        )
        .await
        .map(|_| ())
        .map_err(|e| format!("{metodo} {unit}: {e}"))
    }

    /// `GetEnabled`: una lettura, per sapere se il launcher è un Pixsys ≥ 2.1
    /// senza scoprirlo scrivendo.
    pub async fn launcher_supportato(c: &Connection) -> bool {
        c.call_method(Some(PX), PX_BROWSER, Some(PX_IFACE), "GetEnabled", &())
            .await
            .is_ok()
    }

    pub async fn browser_abilitato(c: &Connection, si: bool) -> Result<(), String> {
        c.call_method(Some(PX), PX_BROWSER, Some(PX_IFACE), "SetEnabled", &(si))
            .await
            .map(|_| ())
            .map_err(|e| format!("SetEnabled: {e}"))
    }

    pub async fn browser_url(c: &Connection, url: &str) -> Result<(), String> {
        c.call_method(Some(PX), PX_BROWSER, Some(PX_IFACE), "SetUrl", &(url))
            .await
            .map(|_| ())
            .map_err(|e| format!("SetUrl: {e}"))
    }

    pub async fn browser_url_attuale(c: &Connection) -> Option<String> {
        let m = c
            .call_method(Some(PX), PX_BROWSER, Some(PX_IFACE), "GetUrl", &())
            .await
            .ok()?;
        m.body().deserialize::<String>().ok()
    }

    pub async fn codesys_override(c: &Connection) -> Option<bool> {
        let m = c
            .call_method(
                Some(PX),
                PX_BROWSER,
                Some(PX_IFACE),
                "GetCodesysAllowUrlOverride",
                &(),
            )
            .await
            .ok()?;
        m.body().deserialize::<bool>().ok()
    }
}

/// La commutazione. Restituisce il motore applicato, o `None` se non ha
/// toccato lo schermo (configurazione, launcher indeciso, non supportato).
async fn commuta(voluto: &'static str, azione: Azione, schema: &str) -> Option<&'static str> {
    let Ok(sistema) = zbus::Connection::system().await else {
        registra(
            voluto,
            "non_supportato",
            Some("bus di sistema non raggiungibile".into()),
            None,
        );
        return None;
    };
    if !bus::launcher_supportato(&sistema).await {
        registra(voluto, "non_supportato",
            Some("nessun launcher Pixsys con WebBrowser.SetEnabled (PixsysOS ≥ 2.1): lo schermo non si commuta".into()), None);
        return None;
    }
    let codesys = bus::codesys_override(&sistema).await;

    // Il launcher ha la precedenza: si aspetta che si decida.
    let mut attesa = 0;
    loop {
        if bus::unit_attiva(&sistema, CONFIGURAZIONE).await {
            registra(voluto, "configurazione",
                Some("modalità configurazione (STOP all'accensione): lo schermo resta a Cockpit, il runtime continua".into()), codesys);
            return None;
        }
        if bus::unit_attiva(&sistema, DESKTOP).await {
            break;
        }
        if attesa >= ATTESA_MAX_S {
            registra(voluto, "indeciso",
                Some(format!("dopo {ATTESA_MAX_S} s né {DESKTOP} né {CONFIGURAZIONE} sono attivi: non commuto")), codesys);
            return None;
        }
        attesa += 1;
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }

    let utente = match zbus::Connection::session().await {
        Ok(c) => c,
        Err(e) => {
            registra(voluto, "errore",
                Some(format!("bus utente non raggiungibile ({e}): il quadlet è precedente al 27-09-2026, reinstallare dall'Installazione")), codesys);
            return None;
        }
    };

    let viewer = crate::quadlet::viewer_unit(&utente).await;
    if azione == Azione::RiavviaViewer {
        // Un riavvio fallito non si dà per fatto (02-10-2026: prima tornava LVGL
        // comunque, e nessuno riprovava); la sorveglianza del viewer lo riprende.
        return match bus::unit(&utente, "RestartUnit", viewer).await {
            Ok(()) => {
                registra(voluto, LVGL, None, codesys);
                Some(LVGL)
            }
            Err(e) => {
                registra(voluto, "errore", Some(e), codesys);
                None
            }
        };
    }

    if voluto == LVGL {
        let mut note = Vec::new();
        // La politica vale dal prossimo avvio (la legge il launcher); per questa
        // sessione il browser va comunque fermato.
        if let Err(e) = bus::browser_abilitato(&sistema, false).await {
            note.push(e);
        }
        if let Err(e) = bus::unit(&sistema, "StopUnit", BROWSER).await {
            note.push(e);
        }
        return match bus::unit(&utente, "RestartUnit", viewer).await {
            Ok(()) => {
                registra(
                    voluto,
                    LVGL,
                    (!note.is_empty()).then(|| note.join("; ")),
                    codesys,
                );
                Some(LVGL)
            }
            Err(e) => {
                registra(voluto, "errore", Some(e), codesys);
                None
            }
        };
    }

    // Web.
    let mut note = Vec::new();
    let _ = bus::unit(&utente, "StopUnit", viewer).await; // se non gira, niente da fermare
    let url =
        std::env::var("HMI_VIEWER_URL").unwrap_or_else(|_| format!("{schema}://127.0.0.1:7443"));
    // Prima l'URL: il browser lo rilegge a ogni avvio.
    let url_prima = bus::browser_url_attuale(&sistema).await;
    if let Err(e) = bus::browser_url(&sistema, &url).await {
        note.push(e);
    }
    if let Err(e) = bus::browser_abilitato(&sistema, true).await {
        note.push(e);
    }
    // **Il browser l'URL lo legge solo quando parte** (11-10-2026). Se sta già
    // girando su un URL diverso — all'accensione il launcher lo avvia con
    // quello salvato, che può essere quello che CODESYS ha scritto al giro
    // prima — `StartUnit` non fa niente e lo schermo resta sulla pagina
    // vecchia. Visto sul TC620 dopo aver spento `allow_url_override`: Cockpit
    // a schermo con la configurazione già giusta. Si riavvia, come fa
    // l'installer (regola polkit 17-chromium.rules).
    let gia_attivo = bus::unit_attiva(&sistema, BROWSER).await;
    let metodo = if browser_da_riavviare(gia_attivo, url_prima.as_deref(), &url) {
        "RestartUnit"
    } else {
        "StartUnit"
    };
    if let Err(e) = bus::unit(&sistema, metodo, BROWSER).await {
        note.push(e);
    }
    // `StartUnit` over D-Bus returns when systemd takes the job, not when the
    // service runs (29-11-2026, collaudo of the dev.10 on the TC620: Chromium
    // ran 3 s after the start of the runtime, the check came at 2 s, and the
    // screen fell back to LVGL with the web wanted). Up to `ATTESA_BROWSER_S`,
    // one check a second.
    let attivo = attendi_attivo(ATTESA_BROWSER_S, || bus::unit_attiva(&sistema, BROWSER)).await;
    if !attivo {
        let _ = bus::unit(&utente, "StartUnit", viewer).await;
        note.push("il browser non è attivo dopo l'avvio: a schermo c'è LVGL, NON ciò che il progetto chiede".into());
        registra(voluto, "ripiego_lvgl", Some(note.join("; ")), codesys);
        return Some(LVGL);
    }
    if codesys == Some(true) {
        note.push("CODESYS può cambiare l'URL del browser (allow_url_override): all'avvio potrebbe riprendersi lo schermo".into());
    }
    registra(
        voluto,
        WEB,
        (!note.is_empty()).then(|| note.join("; ")),
        codesys,
    );
    Some(WEB)
}

/// How long the browser has to start before the screen falls back to LVGL.
const ATTESA_BROWSER_S: u32 = 20;

/// `true` as soon as `attivo` says so, checking once a second for at most
/// `max_s` seconds (the first check after one second).
async fn attendi_attivo<F, Fut>(max_s: u32, mut attivo: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..max_s.max(1) {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if attivo().await {
            return true;
        }
    }
    false
}

/// Il browser va riavviato (e non solo avviato)? Solo se sta già girando su
/// un URL diverso: riavviarlo quando mostra già la pagina giusta farebbe solo
/// lampeggiare lo schermo.
fn browser_da_riavviare(gia_attivo: bool, url_prima: Option<&str>, url: &str) -> bool {
    gia_attivo && url_prima != Some(url)
}

#[cfg(test)]
mod tests {
    /// The browser that starts in 3 s is waited for; one that never starts is
    /// given up after the limit, not before (29-11-2026).
    #[tokio::test(start_paused = true)]
    async fn the_browser_is_waited_for_up_to_the_limit() {
        let inizio = tokio::time::Instant::now();
        let mut n = 0;
        let ok = attendi_attivo(20, || {
            n += 1;
            let k = n;
            async move { k >= 3 }
        })
        .await;
        assert!(ok);
        assert_eq!(inizio.elapsed().as_secs(), 3);
        let inizio = tokio::time::Instant::now();
        assert!(!attendi_attivo(20, || async { false }).await);
        assert_eq!(inizio.elapsed().as_secs(), 20);
    }

    #[test]
    fn il_browser_si_riavvia_solo_se_mostra_un_altro_url() {
        let sws = "http://127.0.0.1:8443";
        assert!(
            browser_da_riavviare(true, Some("http://127.0.0.1:9443"), sws),
            "Cockpit a schermo"
        );
        assert!(
            !browser_da_riavviare(true, Some(sws), sws),
            "già giusto: niente lampeggio"
        );
        assert!(
            !browser_da_riavviare(false, Some("http://127.0.0.1:9443"), sws),
            "spento: basta avviarlo"
        );
        assert!(
            browser_da_riavviare(true, None, sws),
            "URL illeggibile: meglio riavviare"
        );
    }

    #[test]
    fn la_sorveglianza_riavvia_il_viewer_solo_dopo_due_giri_spento_con_lvgl() {
        // Web: il viewer spento è giusto.
        assert_eq!(sorveglia_passo(Some(WEB), false, 5), (0, false));
        // LVGL e acceso: niente.
        assert_eq!(sorveglia_passo(Some(LVGL), true, 1), (0, false));
        // LVGL e spento: al primo giro si aspetta, al secondo si riavvia.
        assert_eq!(sorveglia_passo(Some(LVGL), false, 0), (1, false));
        assert_eq!(sorveglia_passo(Some(LVGL), false, 1), (2, true));
        // Nessun motore applicato ancora: non si tocca.
        assert_eq!(sorveglia_passo(None, false, 3), (0, false));
    }

    use super::*;

    /// Il progetto si costruisce dal YAML, non con un letterale di struct.
    ///
    /// Due motivi: un letterale va aggiornato a ogni campo nuovo di `Project`
    /// (e infatti si è rotto subito), e soprattutto questo è il percorso vero —
    /// `target` arriva da `project.yaml`, quindi il test verifica anche che si
    /// deserializzi come si crede.
    fn progetto(target_yaml: &str) -> Project {
        let yaml =
            format!("meta:\n  name: prova\n  version: '1'\ntags: []\nsources: []\n{target_yaml}");
        serde_yaml::from_str(&yaml)
            .unwrap_or_else(|e| panic!("YAML di prova non valido: {e}\n{yaml}"))
    }

    /// Un progetto senza `target` è precedente al campo, e quei progetti sono
    /// tutti web: il default è continuità, non una scelta arbitraria.
    #[test]
    fn senza_target_si_resta_sul_web() {
        assert_eq!(wanted_engine(&progetto("")), WEB);
    }

    #[test]
    fn web_esplicito_resta_web() {
        assert_eq!(wanted_engine(&progetto("target:\n  kind: web\n")), WEB);
    }

    /// Framebuffer e Wayland sono la stessa cosa per chi deve scegliere quale
    /// programma mandare a schermo.
    #[test]
    fn entrambe_le_varianti_lvgl_danno_lvgl() {
        assert_eq!(
            wanted_engine(&progetto("target:\n  kind: lvgl_framebuffer\n")),
            LVGL
        );
        assert_eq!(
            wanted_engine(&progetto("target:\n  kind: lvgl_wayland\n")),
            LVGL
        );
    }

    /// Una commutazione fa sfarfallare lo schermo: si fa solo quando serve.
    #[test]
    fn si_commuta_solo_quando_serve() {
        // Al primo avvio si applica sempre (lo stato dello schermo è ignoto).
        assert_eq!(decidi(None, WEB, Motivo::Avvio), Azione::Commuta);
        // Motore cambiato: si commuta, qualunque sia il motivo.
        assert_eq!(decidi(Some(WEB), LVGL, Motivo::Modifica), Azione::Commuta);
        // Stesso motore, un salvataggio qualunque: niente sfarfallio.
        assert_eq!(decidi(Some(WEB), WEB, Motivo::Modifica), Azione::Niente);
        assert_eq!(decidi(Some(LVGL), LVGL, Motivo::Modifica), Azione::Niente);
        // Stesso motore LVGL ma progetto nuovo (deploy): il viewer va riavviato,
        // o resta sul progetto di prima (WP630, 08-09-2026).
        assert_eq!(
            decidi(Some(LVGL), LVGL, Motivo::Progetto),
            Azione::RiavviaViewer
        );
        // Il web si ricarica da sé quando cambia il progetto.
        assert_eq!(decidi(Some(WEB), WEB, Motivo::Progetto), Azione::Niente);
    }
}
