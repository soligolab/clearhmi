//! Il codice di abbinamento, che è anche il primo accesso del pannello
//! (11-10-2026, piano `docs/archive/2026-10-11-abbinamento-e-primo-accesso.md`).
//!
//! Un pannello appena installato non ha nessun utente. Fino a ieri questo
//! voleva dire «aperto a tutti, da Admin» — l'Admin sintetico. Ora vuol dire
//! **in attesa**: non entra nessuno, nemmeno in lettura, e il pannello mostra
//! un codice (`7KQ2-M9XD-3HWP-T4BZ`) su log, installer, pagina locale e
//! schermo. Chi lo inserisce fissa la prima credenziale, l'**Admin del
//! dispositivo**, che vive in `<config>/utenti_dispositivo.yaml`, fuori dal
//! progetto: un deploy non se lo porta via.
//!
//! Il codice:
//! - 16 caratteri in 4 gruppi, alfabeto Crockford base32 maiuscolo (niente
//!   `I L O U`): 80 bit, non si indovina, e non si confonde letto da uno
//!   schermo. In ingresso si perdonano minuscole, spazi, trattini e le lettere
//!   che si scambiano per cifre;
//! - casuale, generato al primo avvio e salvato in `<config>/abbinamento.json`:
//!   resta uguale fra reinstallazioni del container e aggiornamenti, ne nasce
//!   uno nuovo dopo un factory reset;
//! - **monouso**: usato, se ne genera subito un altro, che si mostra solo se il
//!   pannello torna senza utenti.
//!
//! Vederlo è il «possesso fisico» che certifica (decisione 14): chi sta davanti
//! allo schermo o raggiunge la pagina locale può abbinare il pannello.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// L'intestazione con cui il gateway firma le richieste che inoltra nel tunnel
/// di un pannello abbinato (fetta E, 11-10-2026).
pub const INTESTAZIONE_GATEWAY: &str = "x-sws-dal-gateway";

/// La firma del gateway: `HMAC(token del pannello, "dal-gateway")`. Il token lo
/// conoscono solo il gateway (che lo ricalcola dal suo segreto) e il pannello;
/// la firma viaggia solo dentro il tunnel, mai in LAN.
pub fn firma_gateway(token: &str) -> String {
    crate::gateway::ritorno::hmac_sha256_hex(token.as_bytes(), b"dal-gateway")
}

/// The gateway's signature of the cloud user and the role it sends with the
/// remote screen (phase L2 of the remote link, 18-12-2026):
/// `HMAC(panel token, "identita-schermo\n<user>\n<role>")`. The plain
/// [`firma_gateway`] is the same on every request and covers no header: with
/// it alone, whoever could change the traffic in the tunnel could change the
/// role. A header value has no line feed, so the message is unambiguous.
pub fn firma_identita(token: &str, utente: &str, ruolo: hmi_auth::Role) -> String {
    let messaggio = format!("identita-schermo\n{utente}\n{}", ruolo.as_str());
    crate::gateway::ritorno::hmac_sha256_hex(token.as_bytes(), messaggio.as_bytes())
}

/// The role in the header, strictly: an unknown name is no role at all (the
/// lenient `role_from_name` would make it Operator).
pub fn ruolo_dal_nome(nome: &str) -> Option<hmi_auth::Role> {
    match nome {
        "Viewer" => Some(hmi_auth::Role::Viewer),
        "Operator" => Some(hmi_auth::Role::Operator),
        "Supervisor" => Some(hmi_auth::Role::Supervisor),
        "Admin" => Some(hmi_auth::Role::Admin),
        _ => None,
    }
}

/// Crockford base32, maiuscolo.
const ALFABETO: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LUNGHEZZA: usize = 16;

/// Tentativi sbagliati ammessi in una finestra, per tutto il pannello. Il
/// codice ha 80 bit e non si indovina comunque: il limite serve a non far
/// girare un ciclo contro la pagina locale, e a lasciarlo scritto nel log.
const TENTATIVI: u32 = 10;
const FINESTRA: Duration = Duration::from_secs(300);

/// Un codice nuovo, `XXXX-XXXX-XXXX-XXXX`.
pub fn genera_codice() -> anyhow::Result<String> {
    use std::io::Read as _;
    let mut buf = [0u8; LUNGHEZZA];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| {
            anyhow::anyhow!("nessuna sorgente casuale per il codice di abbinamento: {e}")
        })?;
    // 256 è multiplo di 32: il modulo non pende verso nessun simbolo.
    let grezzo: String = buf
        .iter()
        .map(|b| ALFABETO[(*b % 32) as usize] as char)
        .collect();
    Ok(a_gruppi(&grezzo))
}

fn a_gruppi(grezzo: &str) -> String {
    grezzo
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("-")
}

/// Il codice come l'ha scritto una persona → la forma canonica, o `None` se
/// non è un codice. Minuscole, spazi e trattini vanno bene; `O` vale `0`,
/// `I` e `L` valgono `1` (Crockford).
pub fn normalizza(scritto: &str) -> Option<String> {
    let mut out = String::with_capacity(LUNGHEZZA);
    for c in scritto.chars() {
        let c = match c.to_ascii_uppercase() {
            ' ' | '-' | '\t' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !ALFABETO.contains(&(c as u8)) || !c.is_ascii() {
            return None;
        }
        out.push(c);
    }
    (out.len() == LUNGHEZZA).then(|| a_gruppi(&out))
}

/// Chi è questa scatola, in un modo che un factory reset non cambia.
///
/// Misurato il 10-10-2026 sul TC620: il seriale del device-tree resta, il MAC
/// resta, `machine-id` no. Se nessuno risponde (un PC, una VM) si torna un
/// identificativo casuale salvato accanto al codice, e lo si dice: funziona,
/// ma dopo un reset il gateway non riconoscerà la scatola.
pub fn identita_hardware() -> Option<String> {
    // `/host/devicetree` è il device-tree montato dal quadlet (lo stesso che
    // usa la sorgente Host): dentro il container podman maschera `/sys/firmware`.
    // The Pixsys serial on the label first, where there is one (Tiny TY:
    // `/etc/device.info`); on PixsysOS the device-tree already holds it.
    if let Some(s) = hmi_plugin_host::pixsys_device_info(
        Path::new(hmi_plugin_host::PIXSYS_DEVICE_INFO),
        "Serial number",
    ) {
        return Some(format!("seriale:{s}"));
    }
    let seriale = std::fs::read("/host/devicetree/serial-number")
        .or_else(|_| std::fs::read("/sys/firmware/devicetree/base/serial-number"))
        .ok()
        .map(|b| {
            String::from_utf8_lossy(&b)
                .trim_matches(char::from(0))
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty());
    if let Some(s) = seriale {
        return Some(format!("seriale:{s}"));
    }
    let mut interfacce: Vec<_> = std::fs::read_dir("/sys/class/net")
        .ok()?
        .flatten()
        .filter(|e| e.path().join("device").exists()) // solo le fisiche
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    interfacce.sort();
    for i in interfacce {
        if let Ok(mac) = std::fs::read_to_string(format!("/sys/class/net/{i}/address")) {
            let mac = mac.trim();
            if !mac.is_empty() && mac != "00:00:00:00:00:00" {
                return Some(format!("mac:{mac}"));
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Archivio {
    codice: String,
    /// `seriale:…`, `mac:…` oppure `casuale:<uuid>`.
    hw: String,
    creato_ms: u64,
    /// Nome e token nel tunnel, ricevuti dal gateway quando il pannello è
    /// stato abbinato al cloud (fetta D). Assenti: il pannello si presenta al
    /// gateway in attesa, col codice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tunnel_nome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tunnel_token: Option<String>,
}

/// Lo stato dell'abbinamento di questo pannello.
pub struct Abbinamento {
    percorso: PathBuf,
    archivio: Mutex<Option<Archivio>>,
    sbagliati: Mutex<(u32, Option<Instant>)>,
    /// Suona quando cambia qualcosa che il tunnel presenta al gateway: il
    /// codice (consumato) o le credenziali del tunnel. Il tunnel si ricollega.
    cambiato: std::sync::Arc<tokio::sync::Notify>,
    /// The cloud IDE address (`HMI_CLOUD_URL`), set only when the waiting
    /// tunnel is open: without it the gateway cannot find this panel, and a
    /// QR pointing there would end in an error.
    cloud_url: std::sync::OnceLock<String>,
}

impl Abbinamento {
    /// Legge `<config>/abbinamento.json`, o lo crea. `attivo = false` (IDE,
    /// gateway, container di progetto) non tocca il disco: lì l'abbinamento
    /// non esiste.
    pub fn apri(config_dir: &Path, attivo: bool) -> Self {
        let percorso = config_dir.join("abbinamento.json");
        let archivio = if attivo {
            match Self::carica_o_crea(&percorso) {
                Ok(a) => Some(a),
                Err(e) => {
                    tracing::error!(?percorso, "abbinamento: {e}");
                    None
                }
            }
        } else {
            None
        };
        Self {
            percorso,
            archivio: Mutex::new(archivio),
            sbagliati: Mutex::new((0, None)),
            cambiato: Default::default(),
            cloud_url: Default::default(),
        }
    }

    fn carica_o_crea(percorso: &Path) -> anyhow::Result<Archivio> {
        if let Ok(testo) = std::fs::read_to_string(percorso) {
            if let Ok(a) = serde_json::from_str::<Archivio>(&testo) {
                if normalizza(&a.codice).as_deref() == Some(a.codice.as_str()) {
                    return Ok(a);
                }
            }
            tracing::warn!(?percorso, "abbinamento.json illeggibile: ne creo uno nuovo");
        }
        let hw = match identita_hardware() {
            Some(h) => h,
            // Nessun identificativo dell'hardware: uno casuale, detto come tale.
            None => format!("casuale:{}", genera_codice()?.replace('-', "")),
        };
        let a = Archivio {
            codice: genera_codice()?,
            hw,
            creato_ms: ora_ms(),
            tunnel_nome: None,
            tunnel_token: None,
        };
        Self::scrivi(percorso, &a)?;
        Ok(a)
    }

    fn scrivi(percorso: &Path, a: &Archivio) -> anyhow::Result<()> {
        if let Some(d) = percorso.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = percorso.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(a)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, percorso)?;
        Ok(())
    }

    /// Il codice attuale, se questo pannello ne ha uno.
    pub fn codice(&self) -> Option<String> {
        self.archivio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|a| a.codice.clone())
    }

    /// Remembers the cloud IDE address for [`Self::cloud_link`]. Trailing
    /// slashes are dropped; an empty address is ignored.
    pub fn set_cloud_url(&self, url: &str) {
        let url = url.trim().trim_end_matches('/');
        if !url.is_empty() {
            let _ = self.cloud_url.set(url.to_string());
        }
    }

    /// The link the pairing QR carries: the cloud IDE with the code in the
    /// hash (`#pair=…`), which the IDE reads and keeps through the login.
    pub fn cloud_link(&self, code: &str) -> Option<String> {
        cloud_link(self.cloud_url.get()?, code)
    }

    /// L'identità hardware (`seriale:…`, `mac:…`, `casuale:…`).
    pub fn hw(&self) -> Option<String> {
        self.archivio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|a| a.hw.clone())
    }

    /// Nome e token nel tunnel, se il pannello è abbinato al cloud.
    pub fn tunnel(&self) -> Option<(String, String)> {
        let g = self.archivio.lock().unwrap_or_else(|e| e.into_inner());
        let a = g.as_ref()?;
        Some((a.tunnel_nome.clone()?, a.tunnel_token.clone()?))
    }

    /// La richiesta porta la firma del gateway di questo pannello?
    pub fn firma_valida(&self, intestazioni: &axum::http::HeaderMap) -> bool {
        let Some((_, token)) = self.tunnel() else {
            return false;
        };
        let Some(dato) = intestazioni
            .get(INTESTAZIONE_GATEWAY)
            .and_then(|v| v.to_str().ok())
        else {
            return false;
        };
        crate::router::confronto_costante(dato.as_bytes(), firma_gateway(&token).as_bytes())
    }

    /// The cloud user and its role, when the request carries them with the
    /// gateway's signature of both ([`firma_identita`]). `None` for a panel
    /// not paired with the cloud, a missing header, an unknown role or a
    /// signature that does not match: then nobody from the cloud is known.
    pub fn identita_firmata(
        &self,
        intestazioni: &axum::http::HeaderMap,
    ) -> Option<(String, hmi_auth::Role)> {
        let (_, token) = self.tunnel()?;
        let testo = |nome: &str| intestazioni.get(nome).and_then(|v| v.to_str().ok());
        let utente = testo(crate::control_panel::REMOTE_USER_HEADER)?;
        let ruolo = ruolo_dal_nome(testo(crate::control_panel::REMOTE_ROLE_HEADER)?)?;
        let firma = testo(crate::control_panel::REMOTE_SIGNATURE_HEADER)?;
        if utente.is_empty() {
            return None;
        }
        crate::router::confronto_costante(
            firma.as_bytes(),
            firma_identita(&token, utente, ruolo).as_bytes(),
        )
        .then(|| (utente.to_string(), ruolo))
    }

    /// Cambia il nome nel tunnel (Rinomina dal cloud), token invariato.
    fn imposta_nome(&self, nome: &str) -> anyhow::Result<()> {
        let mut g = self.archivio.lock().unwrap_or_else(|e| e.into_inner());
        let Some(a) = g.as_mut() else {
            anyhow::bail!("nessun archivio di abbinamento")
        };
        if a.tunnel_token.is_none() {
            anyhow::bail!("il pannello non è abbinato al cloud");
        }
        a.tunnel_nome = Some(nome.to_string());
        Self::scrivi(&self.percorso, a)?;
        drop(g);
        self.cambiato.notify_one();
        Ok(())
    }

    /// Il segnale «ricollegati»: codice o credenziali del tunnel cambiati.
    pub fn cambiato(&self) -> std::sync::Arc<tokio::sync::Notify> {
        self.cambiato.clone()
    }

    pub(crate) fn imposta_tunnel(&self, nome: &str, token: &str) -> anyhow::Result<()> {
        let mut g = self.archivio.lock().unwrap_or_else(|e| e.into_inner());
        let Some(a) = g.as_mut() else {
            anyhow::bail!("nessun archivio di abbinamento")
        };
        a.tunnel_nome = Some(nome.to_string());
        a.tunnel_token = Some(token.to_string());
        Self::scrivi(&self.percorso, a)
    }

    /// `scritto` è il codice giusto? Conta i tentativi sbagliati: oltre il
    /// limite rifiuta tutto fino alla fine della finestra.
    fn verifica(&self, scritto: &str) -> Result<(), Rifiuto> {
        {
            let mut s = self.sbagliati.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(da) = s.1 {
                if da.elapsed() > FINESTRA {
                    *s = (0, None);
                }
            }
            if s.0 >= TENTATIVI {
                return Err(Rifiuto::TroppiTentativi);
            }
        }
        let atteso = self.codice().ok_or(Rifiuto::NonDisponibile)?;
        let ok = normalizza(scritto)
            .is_some_and(|n| crate::router::confronto_costante(n.as_bytes(), atteso.as_bytes()));
        if ok {
            return Ok(());
        }
        let mut s = self.sbagliati.lock().unwrap_or_else(|e| e.into_inner());
        s.0 += 1;
        s.1.get_or_insert_with(Instant::now);
        tracing::warn!(tentativi = s.0, "codice di abbinamento sbagliato");
        Err(Rifiuto::CodiceSbagliato)
    }

    /// Usato: se ne fa un altro. Quello vecchio non vale più.
    fn consuma(&self) -> anyhow::Result<()> {
        let mut g = self.archivio.lock().unwrap_or_else(|e| e.into_inner());
        let Some(a) = g.as_mut() else { return Ok(()) };
        a.codice = genera_codice()?;
        a.creato_ms = ora_ms();
        Self::scrivi(&self.percorso, a)?;
        drop(g);
        *self.sbagliati.lock().unwrap_or_else(|e| e.into_inner()) = (0, None);
        self.cambiato.notify_one();
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum Rifiuto {
    CodiceSbagliato,
    TroppiTentativi,
    NonDisponibile,
}

fn ora_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn cloud_link(base: &str, code: &str) -> Option<String> {
    (!base.is_empty()).then(|| format!("{base}/#pair={code}"))
}

/// Il nome con cui questo pannello si presenta: l'hostname.
///
/// Lo usano tre cose che devono dire la **stessa** cosa — la schermata di
/// abbinamento, l'annuncio mDNS e, dal 23-10-2026, il soggetto del certificato
/// TLS (`hmi_web::system::genera_certificato`). Un certificato che dice
/// `CN=rcgen self signed cert` su ogni pannello del mondo non identifica
/// niente, ed è proprio la stringa che una colonna «soggetto» mostrerebbe a
/// tutti.
pub(crate) fn nome_proposto() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "pannello".to_string())
}

/// `GET /api/abbinamento` — pre-auth, in lista bianca.
///
/// Il codice si mostra **solo** finché il pannello è in attesa: con un utente
/// qualsiasi non serve più a entrare, e mostrarlo vorrebbe dire lasciare in
/// giro una chiave che domani (abbinamento al cloud) potrebbe aprire altro.
pub async fn stato(
    State(s): State<crate::router::AppState>,
    origin: crate::control_panel::Origin,
) -> Response {
    let in_attesa = crate::router::fonte_auth_corrente(&s).await
        == crate::router::FonteAutenticazione::InAttesa;
    let cloud = s.abbinamento.tunnel().map(|(n, _)| n);
    // Il codice si mostra anche a un pannello che ha già utenti ma non è
    // ancora abbinato al cloud: lì da solo non apre niente — per abbinare un
    // pannello con utenti servono anche le credenziali di un suo Admin.
    let codice = if in_attesa || cloud.is_none() {
        s.abbinamento.codice()
    } else {
        None
    };
    // Abbinato al cloud ma ancora senza utenti (fetta E): chiuso in LAN, aperto
    // al gateway, in attesa del primo progetto. Il codice non c'è più.
    let codice = if cloud.is_some() { None } else { codice };
    // The code is the panel's first credential: only the screen, the log and
    // the installer (which asks the operator page's port from the device)
    // show it, never the network, the cloud, or a page of another site in a
    // browser on the device (decision D16 of the CRA sessions, 18-11-2026,
    // which replaces decision 14 of 11-10). A page on the LAN is told where to
    // read it, and can still type it.
    let here = origin == crate::control_panel::Origin::Screen;
    let code_on_screen = codice.is_some() && !here;
    let codice = codice.filter(|_| here);
    Json(serde_json::json!({
        "in_attesa": in_attesa,
        "codice": codice,
        "code_on_screen": code_on_screen,
        "nome": nome_proposto(),
        "cloud_link": codice.as_deref().and_then(|c| s.abbinamento.cloud_link(c)),
        "cloud": cloud,
        "abbinato_cloud_senza_utenti": in_attesa && cloud.is_some(),
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rivendica {
    codice: String,
    // `Option` e non `String` con default: dal gateway possono arrivare `null`
    // (abbinamento dal cloud senza utente, fetta E), che `String` rifiuta.
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    /// Dal gateway, quando l'abbinamento arriva dal cloud (fetta D): nome e
    /// token con cui il pannello si presenterà nel tunnel.
    #[serde(default)]
    tunnel: Option<CredenzialiTunnel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredenzialiTunnel {
    nome: String,
    token: String,
}

/// Lunghezza minima della password dell'Admin del dispositivo.
const PASSWORD_MINIMA: usize = 8;

/// `POST /api/abbinamento/rivendica` — pre-auth, in lista bianca.
///
/// Codice giusto e pannello in attesa → nasce l'Admin del dispositivo, il
/// codice si consuma, e si risponde col token di sessione: chi ha abbinato è
/// già dentro.
pub async fn rivendica(
    State(s): State<crate::router::AppState>,
    Json(r): Json<Rivendica>,
) -> Response {
    let errore = |stato: StatusCode, codice: &str, testo: &str| {
        (
            stato,
            Json(serde_json::json!({ "error": codice, "detail": testo })),
        )
            .into_response()
    };
    let in_attesa = crate::router::fonte_auth_corrente(&s).await
        == crate::router::FonteAutenticazione::InAttesa;
    if !in_attesa && r.tunnel.is_none() {
        return errore(
            StatusCode::CONFLICT,
            "gia_abbinato",
            "questo pannello ha già degli utenti: si entra con quelli",
        );
    }
    // Paired to the cloud and without users (plan
    // docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase C, decision
    // 4): the code is not shown anywhere, and it does not open a local
    // pairing either — closed on the local network, one enters from the IDE of
    // the cloud. Before, the code kept working from the LAN.
    if r.tunnel.is_none() && s.abbinamento.tunnel().is_some() {
        return errore(
            StatusCode::CONFLICT,
            "abbinato_al_cloud",
            "questo pannello è abbinato al cloud: si entra dall'IDE del cloud",
        );
    }
    match s.abbinamento.verifica(&r.codice) {
        Ok(()) => {}
        Err(Rifiuto::TroppiTentativi) => {
            return errore(
                StatusCode::TOO_MANY_REQUESTS,
                "troppi_tentativi",
                "troppi codici sbagliati: riprova fra qualche minuto",
            )
        }
        Err(Rifiuto::NonDisponibile) => {
            return errore(
                StatusCode::SERVICE_UNAVAILABLE,
                "non_disponibile",
                "questo pannello non ha un codice di abbinamento",
            )
        }
        Err(Rifiuto::CodiceSbagliato) => {
            s.audit
                .log("abbinamento.codice_sbagliato", None, serde_json::json!({}));
            return errore(
                StatusCode::UNAUTHORIZED,
                "codice_sbagliato",
                "codice sbagliato",
            );
        }
    }
    let username = r.username.as_deref().unwrap_or("").trim().to_string();

    // **Un pannello che ha già utenti, abbinato al cloud**: il codice da solo
    // non basta — chi l'ha letto sullo schermo non deve potersi portare il
    // pannello nella sua azienda. Servono anche le credenziali di un suo Admin.
    if !in_attesa {
        let admin = s
            .auth
            .list_users()
            .await
            .into_iter()
            .chain(s.auth_dispositivo.list_users().await)
            .any(|u| u.username == username && u.role == hmi_auth::Role::Admin);
        let password_giusta = s
            .auth
            .verify_user_password(&username, r.password.as_deref().unwrap_or(""))
            .await
            || s.auth_dispositivo
                .verify_user_password(&username, r.password.as_deref().unwrap_or(""))
                .await;
        if !admin || !password_giusta {
            return errore(
                StatusCode::UNAUTHORIZED,
                "credenziali_admin",
                "questo pannello ha già utenti: per abbinarlo al cloud servono utente e password di un suo amministratore",
            );
        }
        let Some(t) = r.tunnel.as_ref() else {
            unreachable!("controllato sopra")
        };
        return match salva_tunnel(&s, t) {
            Ok(()) => {
                s.audit.log(
                    "abbinamento.cloud",
                    Some(username),
                    serde_json::json!({ "pannello": t.nome }),
                );
                Json(serde_json::json!({ "ok": true, "nome": t.nome })).into_response()
            }
            Err(e) => errore(
                StatusCode::INTERNAL_SERVER_ERROR,
                "salvataggio",
                &e.to_string(),
            ),
        };
    }

    // **Dal cloud senza utente** (fetta E, scelta del maintainer dell'11-10):
    // il pannello prende nome e token e resta senza utenti — chiuso in LAN,
    // raggiungibile dal gateway finché il primo progetto non porta i suoi.
    if username.is_empty() {
        if let Some(t) = r.tunnel.as_ref() {
            return match salva_tunnel(&s, t) {
                Ok(()) => {
                    s.audit.log(
                        "abbinamento.cloud",
                        None,
                        serde_json::json!({ "pannello": t.nome, "utenti": false }),
                    );
                    Json(serde_json::json!({ "ok": true, "nome": t.nome })).into_response()
                }
                Err(e) => errore(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "salvataggio",
                    &e.to_string(),
                ),
            };
        }
        return errore(
            StatusCode::BAD_REQUEST,
            "utente_vuoto",
            "serve un nome utente",
        );
    }
    if r.password.as_deref().unwrap_or("").chars().count() < PASSWORD_MINIMA {
        return errore(
            StatusCode::BAD_REQUEST,
            "password_corta",
            "la password deve avere almeno 8 caratteri",
        );
    }
    if let Err(e) = s
        .auth_dispositivo
        .create_user(hmi_auth::CreateUser {
            username: username.clone(),
            password: r.password.clone().unwrap_or_default(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            display_name: None,
            // The Admin of the pairing enters from outside too (phase L1 of
            // the remote link): the router lets every user of the device's
            // own store in, and the flag says the same in its file.
            remote_access: true,
        })
        .await
    {
        return errore(
            StatusCode::INTERNAL_SERVER_ERROR,
            "salvataggio",
            &format!("{e:?}"),
        );
    }
    // `salva_tunnel` consuma già il codice: consumarlo due volte farebbe
    // ricollegare il tunnel due volte.
    let consumato = match r.tunnel.as_ref() {
        Some(t) => match salva_tunnel(&s, t) {
            Ok(()) => true,
            Err(e) => {
                tracing::error!("abbinamento: credenziali del tunnel non salvate: {e}");
                false
            }
        },
        None => false,
    };
    if !consumato {
        if let Err(e) = s.abbinamento.consuma() {
            // L'utente c'è già: il pannello è abbinato. Un codice non rinnovato
            // non apre niente da solo: per il cloud servono anche le
            // credenziali di un Admin.
            tracing::error!("abbinamento: codice non rinnovato: {e}");
        }
    }
    s.audit.log(
        "abbinamento.rivendicato",
        Some(username.clone()),
        serde_json::json!({ "fonte": if r.tunnel.is_some() { "cloud" } else { "locale" } }),
    );
    tracing::info!(utente = %username, "pannello abbinato: nato l'Admin del dispositivo");
    match s
        .auth_dispositivo
        .login(&hmi_auth::Credentials {
            username,
            password: r.password.unwrap_or_default(),
        })
        .await
    {
        Ok(ok) => Json(ok).into_response(),
        Err(_) => StatusCode::NO_CONTENT.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NuovoNome {
    nome: String,
}

/// `POST /api/abbinamento/nome` — il gateway rinomina il pannello nel tunnel.
///
/// Non passa da `require_auth`: la protegge la **firma del gateway**, sempre,
/// anche quando il pannello ha utenti — è l'unico che conosce il token, e il
/// nome nel tunnel è cosa sua.
pub async fn rinomina(
    State(s): State<crate::router::AppState>,
    intestazioni: axum::http::HeaderMap,
    Json(n): Json<NuovoNome>,
) -> Response {
    if !s.abbinamento.firma_valida(&intestazioni) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if crate::tunnel::abbinati::normalizza_nome(&n.nome).as_deref() != Some(n.nome.as_str()) {
        return (StatusCode::BAD_REQUEST, "nome non valido").into_response();
    }
    match s.abbinamento.imposta_nome(&n.nome) {
        Ok(()) => {
            tracing::info!(pannello = %n.nome, "rinominato dal cloud: mi ricollego col nome nuovo");
            s.audit.log(
                "abbinamento.rinominato",
                None,
                serde_json::json!({ "pannello": n.nome }),
            );
            Json(serde_json::json!({ "ok": true, "nome": n.nome })).into_response()
        }
        Err(e) => (StatusCode::CONFLICT, e.to_string()).into_response(),
    }
}

/// Nome e token del tunnel dal gateway: salvati, codice consumato, e il
/// tunnel si ricollega da abbinato.
fn salva_tunnel(s: &crate::router::AppState, t: &CredenzialiTunnel) -> anyhow::Result<()> {
    if t.token.len() < 16
        || crate::tunnel::abbinati::normalizza_nome(&t.nome).as_deref() != Some(t.nome.as_str())
    {
        anyhow::bail!("credenziali del tunnel non valide");
    }
    s.abbinamento.imposta_tunnel(&t.nome, &t.token)?;
    s.abbinamento.consuma()?;
    tracing::info!(pannello = %t.nome, "abbinato al cloud: mi ricollego col nuovo nome");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn status_from(
        s: &crate::router::AppState,
        listener: crate::control_panel::Listener,
        caller: &str,
        headers: &[(&'static str, &str)],
    ) -> serde_json::Value {
        let mut h = axum::http::HeaderMap::new();
        for (k, v) in headers {
            h.insert(*k, v.parse().unwrap());
        }
        let peer = std::net::SocketAddr::new(caller.parse().unwrap(), 40000);
        let origin = crate::control_panel::origin(listener, Some(peer), &h);
        let r = stato(State(s.clone()), origin).await;
        let body = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    /// Phase C (04-12-2026): a panel paired to the cloud and without users
    /// does not take a local pairing with its code.
    #[tokio::test]
    async fn a_panel_paired_to_the_cloud_refuses_a_local_pairing() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let code = s.abbinamento.codice().expect("a fresh panel has a code");
        s.abbinamento.imposta_tunnel("pannello", "segreto").unwrap();
        let r: Rivendica = serde_json::from_value(serde_json::json!({
            "codice": code, "username": "admin", "password": "password-lunga"
        }))
        .unwrap();
        let res = rivendica(axum::extract::State(s.clone()), axum::Json(r)).await;
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert!(s.abbinamento.codice().is_some(), "the code is not spent");
    }

    /// D16 (18-11-2026): the code is shown on the device's screen only (and
    /// to the installer, which asks the same port from the device) — never to
    /// the network, the cloud, or a page of another site in a browser there.
    #[tokio::test]
    async fn the_code_is_shown_only_on_this_machine() {
        use crate::control_panel::{Listener, REMOTE_SCREEN_HEADER};
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let Some(code) = s.abbinamento.codice() else {
            panic!("a fresh panel has a pairing code");
        };
        let local = status_from(&s, Listener::Viewer, "127.0.0.1", &[]).await;
        assert_eq!(local["codice"], code.as_str());
        assert_eq!(local["code_on_screen"], false);
        // Who asks, from where, with which headers.
        type Chiamante<'a> = (Listener, &'a str, &'a [(&'static str, &'a str)]);
        let elsewhere: [Chiamante; 4] = [
            // The LAN.
            (Listener::Viewer, "10.0.1.20", &[]),
            // The cloud's remote screen.
            (
                Listener::Viewer,
                "127.0.0.1",
                &[(REMOTE_SCREEN_HEADER, "1")],
            ),
            // The tunnel, also to a panel declared by hand on the gateway.
            (Listener::Management, "127.0.0.1", &[]),
            // A page of another site in a browser on the device.
            (
                Listener::Viewer,
                "127.0.0.1",
                &[("sec-fetch-site", "cross-site")],
            ),
        ];
        for (listener, caller, headers) in elsewhere {
            let v = status_from(&s, listener, caller, headers).await;
            assert!(v["codice"].is_null(), "{listener:?} {caller} {headers:?}");
            assert!(v["cloud_link"].is_null());
            assert_eq!(v["code_on_screen"], true);
            assert_eq!(v["in_attesa"], local["in_attesa"]);
        }
    }

    #[test]
    fn cloud_link_only_with_a_cloud_address() {
        let dir = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(dir.path(), true);
        assert_eq!(a.cloud_link("7KQ2-M9XD-3HWP-T4BZ"), None);
        a.set_cloud_url("  ");
        assert_eq!(a.cloud_link("7KQ2-M9XD-3HWP-T4BZ"), None);
        a.set_cloud_url("https://sws.soligo.net/");
        assert_eq!(
            a.cloud_link("7KQ2-M9XD-3HWP-T4BZ").as_deref(),
            Some("https://sws.soligo.net/#pair=7KQ2-M9XD-3HWP-T4BZ")
        );
    }

    #[test]
    fn il_codice_ha_la_forma_chiesta() {
        for _ in 0..200 {
            let c = genera_codice().unwrap();
            assert_eq!(c.len(), 19);
            let gruppi: Vec<_> = c.split('-').collect();
            assert_eq!(gruppi.len(), 4);
            assert!(gruppi.iter().all(|g| g.len() == 4));
            assert!(c
                .chars()
                .all(|x| x == '-' || (x.is_ascii_uppercase() || x.is_ascii_digit())));
            assert!(!c.contains(['I', 'L', 'O', 'U']), "{c}");
            assert_eq!(normalizza(&c).as_deref(), Some(c.as_str()));
        }
    }

    #[test]
    fn si_perdona_come_lo_scrive_una_persona() {
        assert_eq!(
            normalizza("7kq2 m9xd 3hwp t4bz").as_deref(),
            Some("7KQ2-M9XD-3HWP-T4BZ")
        );
        assert_eq!(
            normalizza("7KQ2M9XD3HWPT4BZ").as_deref(),
            Some("7KQ2-M9XD-3HWP-T4BZ")
        );
        // O → 0, I e L → 1.
        assert_eq!(
            normalizza("OOOO-IIII-LLLL-0000").as_deref(),
            Some("0000-1111-1111-0000")
        );
        assert_eq!(normalizza("7KQ2-M9XD-3HWP"), None, "corto");
        assert_eq!(normalizza("7KQ2-M9XD-3HWP-T4BZ-X"), None, "lungo");
        assert_eq!(normalizza("UUUU-M9XD-3HWP-T4BZ"), None, "U non c'è");
        assert_eq!(normalizza("7KQ2-M9XD-3HWP-T4B€"), None);
    }

    #[test]
    fn il_codice_resta_e_si_consuma() {
        let d = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(d.path(), true);
        let c = a.codice().unwrap();
        assert!(a.hw().is_some());
        // Riaperto (container reinstallato): lo stesso.
        let b = Abbinamento::apri(d.path(), true);
        assert_eq!(b.codice().unwrap(), c);
        assert_eq!(b.verifica(&c.to_lowercase()), Ok(()));
        b.consuma().unwrap();
        let nuovo = b.codice().unwrap();
        assert_ne!(nuovo, c);
        assert_eq!(
            b.verifica(&c),
            Err(Rifiuto::CodiceSbagliato),
            "il vecchio non vale più"
        );
        // Anche su disco.
        assert_eq!(Abbinamento::apri(d.path(), true).codice().unwrap(), nuovo);
    }

    #[test]
    fn troppi_sbagliati_chiudono_anche_il_giusto() {
        let d = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(d.path(), true);
        for _ in 0..TENTATIVI {
            assert_eq!(
                a.verifica("0000-0000-0000-0000"),
                Err(Rifiuto::CodiceSbagliato)
            );
        }
        let giusto = a.codice().unwrap();
        assert_eq!(a.verifica(&giusto), Err(Rifiuto::TroppiTentativi));
    }

    #[test]
    fn la_firma_del_gateway_vale_solo_col_token_del_pannello() {
        let d = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(d.path(), true);
        let mut h = axum::http::HeaderMap::new();
        h.insert(
            INTESTAZIONE_GATEWAY,
            firma_gateway("token-del-pannello-lungo").parse().unwrap(),
        );
        assert!(
            !a.firma_valida(&h),
            "non abbinato al cloud: nessuna firma vale"
        );
        a.imposta_tunnel("tc620", "token-del-pannello-lungo")
            .unwrap();
        assert!(a.firma_valida(&h));
        let mut sbagliata = axum::http::HeaderMap::new();
        sbagliata.insert(
            INTESTAZIONE_GATEWAY,
            firma_gateway("altro-token").parse().unwrap(),
        );
        assert!(!a.firma_valida(&sbagliata));
        assert!(!a.firma_valida(&axum::http::HeaderMap::new()));
        // Rinominato: il token resta, la firma vale ancora.
        a.imposta_nome("tc620-casa").unwrap();
        assert_eq!(a.tunnel().unwrap().0, "tc620-casa");
        assert!(a.firma_valida(&h));
    }

    /// Phase L2 of the remote link: the signature covers user and role. A
    /// role changed on the way (Operator → Admin), another user, another
    /// panel's token or a role the panel does not know: nobody from the cloud.
    #[test]
    fn la_firma_dell_identita_copre_utente_e_ruolo() {
        use crate::control_panel::{
            REMOTE_ROLE_HEADER, REMOTE_SIGNATURE_HEADER, REMOTE_USER_HEADER,
        };
        use hmi_auth::Role;
        let d = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(d.path(), true);
        let token = "token-del-pannello-lungo";
        let con = |utente: &str, ruolo: &str, firma: &str| {
            let mut h = axum::http::HeaderMap::new();
            h.insert(REMOTE_USER_HEADER, utente.parse().unwrap());
            h.insert(REMOTE_ROLE_HEADER, ruolo.parse().unwrap());
            h.insert(REMOTE_SIGNATURE_HEADER, firma.parse().unwrap());
            h
        };
        let giusta = firma_identita(token, "mauro@example.com", Role::Operator);
        let h = con("mauro@example.com", "Operator", &giusta);
        assert_eq!(a.identita_firmata(&h), None, "not paired: nobody");
        a.imposta_tunnel("tc620", token).unwrap();
        assert_eq!(
            a.identita_firmata(&h),
            Some(("mauro@example.com".to_string(), Role::Operator))
        );
        assert_eq!(
            a.identita_firmata(&con("mauro@example.com", "Admin", &giusta)),
            None,
            "a changed role fails"
        );
        assert_eq!(
            a.identita_firmata(&con("altro@example.com", "Operator", &giusta)),
            None,
            "another user fails"
        );
        let altro_pannello = firma_identita("altro-token", "mauro@example.com", Role::Admin);
        assert_eq!(
            a.identita_firmata(&con("mauro@example.com", "Admin", &altro_pannello)),
            None,
            "the signature of another panel fails"
        );
        let ignoto = firma_identita(token, "mauro@example.com", Role::Operator);
        assert_eq!(
            a.identita_firmata(&con("mauro@example.com", "Padrone", &ignoto)),
            None,
            "an unknown role is no role"
        );
        let mut senza_firma = h.clone();
        senza_firma.remove(REMOTE_SIGNATURE_HEADER);
        assert_eq!(a.identita_firmata(&senza_firma), None);
        // The plain gateway signature is no signature of the identity.
        assert_eq!(
            a.identita_firmata(&con("mauro@example.com", "Operator", &firma_gateway(token))),
            None
        );
    }

    #[test]
    fn la_rivendica_dal_cloud_accetta_credenziali_assenti_o_nulle() {
        // Visto dal vivo l'11-10-2026: il gateway mandava `"username": null` e il
        // pannello rispondeva 422.
        for corpo in [
            r#"{"codice":"7KQ2-M9XD-3HWP-T4BZ","tunnel":{"nome":"tc620","token":"0123456789abcdef"}}"#,
            r#"{"codice":"7KQ2-M9XD-3HWP-T4BZ","username":null,"password":null,"tunnel":{"nome":"tc620","token":"0123456789abcdef"}}"#,
        ] {
            let r: Rivendica = serde_json::from_str(corpo).expect(corpo);
            assert!(r.username.is_none() && r.tunnel.is_some());
        }
    }

    #[test]
    fn fuori_da_un_pannello_non_si_tocca_il_disco() {
        let d = tempfile::tempdir().unwrap();
        let a = Abbinamento::apri(d.path(), false);
        assert!(a.codice().is_none());
        assert!(!d.path().join("abbinamento.json").exists());
    }
}
