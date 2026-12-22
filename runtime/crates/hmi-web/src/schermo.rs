//! Lo schermo del pannello dal cloud (29-10-2026, piano
//! `docs/archive/2026-10-29-schermo-remoto.md`).
//!
//! Dall'IDE su sws.soligo.net il tasto Viewer apre in una scheda la **pagina
//! operatore del pannello**, coi suoi valori, attraverso il tunnel: un'anteprima
//! dell'accesso remoto, al posto di VNC. Since phase L2 of the remote link
//! (18-12-2026) the panel sees the cloud user, `cloud:<name>`, with the role of
//! the panel's company, and counts the screen as «from outside»: a panel user
//! who signs in there needs «Remote access» (see [`verso_il_viewer`]).
//!
//! Due lati in questo file.
//!
//! **Il gateway** dà un *biglietto* monouso a chi può parlare col pannello
//! (`POST /api/pannelli/:nome/schermo`), e lo scambia con un **cookie tecnico**
//! ristretto a `/screen/<pannello>/`. Serve perché nel cloud la sessione è un
//! gettone `Bearer`, e una scheda nuova o un websocket non lo possono mandare.
//! Il cookie si toglie prima di entrare nel tunnel: il pannello non vede mai le
//! credenziali del cloud. `Authorization` invece passa com'è: è il login del
//! pannello, se l'utente lo fa.
//!
//! **Il pannello** risponde a `/schermo/*` sulla porta di gestione girando la
//! richiesta alla propria pagina operatore, **solo con la firma del gateway**:
//! la porta di gestione è raggiungibile in rete locale, e non deve diventare una
//! seconda porta della pagina operatore.
//!
//! **The screen on a host of its own** (phase L5 of the remote link,
//! 18-12-2026): with `--gateway-schermo-host` the screens answer only on that
//! host, and that host serves nothing else ([`per_host`]). The page of the
//! panel then runs on an origin where the IDE never runs, so its scripts cannot
//! read the cloud token in the IDE's `localStorage`. Without the option nothing
//! changes.
//!
//! **Public paths in English** (decision 15 of 18-12-2026, phase D8): the
//! gateway serves the screens at `/screen/<panel>/` ([`PREFISSO_SCHERMO`]).
//! The old `/schermo/<panel>/` answers with a 308 to the new path, so saved
//! addresses keep working ([`schermo_vecchio`]). Inside the tunnel, toward the
//! panel, the path stays `/schermo` ([`PREFISSO_NEL_TUNNEL`]): a panel and a
//! gateway of different versions still meet. A panel whose page knows only
//! the old path (2.28.0-dev.52 and older) has no [`INTESTAZIONE_PAGINA_NUOVA`]
//! on its answers: the gateway keeps its screen on `/schermo/<panel>/`.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::abbinamento::INTESTAZIONE_GATEWAY;
use crate::router::{AppState, AuthUser};

/// Il cookie dello schermo: uno per pannello, ristretto al suo percorso.
pub const NOME_COOKIE: &str = "sws_schermo";
/// The public path of the panel screens on the gateway (decision 15 of
/// 18-12-2026): English, like every public address of the product.
pub const PREFISSO_SCHERMO: &str = "/screen";
/// The public path before decision 15. A saved address there goes to
/// [`PREFISSO_SCHERMO`] with a 308; the screen of a panel whose page knows
/// only this path is still served here. See [`schermo_vecchio`].
pub const PREFISSO_VECCHIO: &str = "/schermo";
/// The path of the screen inside the tunnel, on the panel's management port.
/// Decision 15 does not change it: a panel of 2.28.0-dev.52 and a gateway of
/// dev.53 (and the reverse) still meet there.
pub const PREFISSO_NEL_TUNNEL: &str = "/schermo";
/// The public path of the link of a panel's screen (decision 15): the page
/// that asks for the login and then opens the screen.
pub const PERCORSO_LINK: &str = "/open";
/// The path of the link before decision 15: a 308 to [`PERCORSO_LINK`].
pub const PERCORSO_LINK_VECCHIO: &str = "/apri";
/// The mark the panel puts on every answer of its screen (2.28.0-dev.53):
/// «my page finds its prefix also under [`PREFISSO_SCHERMO`]». A panel
/// without it has a page that knows only `/schermo/<panel>/`: its calls would
/// go to the root of the gateway from `/screen/<panel>/`.
pub const INTESTAZIONE_PAGINA_NUOVA: &str = "x-sws-schermo-screen";
/// Quanto vale un biglietto: il tempo di aprire la scheda.
const DURATA_BIGLIETTO: Duration = Duration::from_secs(60);
/// Quanto vale lo schermo aperto: come una sessione dell'IDE.
const DURATA_SESSIONE: Duration = Duration::from_secs(8 * 3600);

// ── Il pannello ──────────────────────────────────────────────────────────────

/// La pagina operatore di questo processo: porta e TLS. La imposta `main` quando
/// lega la porta del viewer; un runtime senza pagina operatore non la imposta.
static PAGINA: OnceLock<(u16, bool)> = OnceLock::new();

pub fn imposta_pagina_operatore(porta: u16, tls: bool) {
    let _ = PAGINA.set((porta, tls));
}

/// Il percorso della pagina operatore dentro `/schermo…` (the path inside the
/// tunnel, [`PREFISSO_NEL_TUNNEL`]).
pub fn percorso_della_pagina(percorso: &str) -> String {
    match percorso.strip_prefix(PREFISSO_NEL_TUNNEL) {
        Some("") => "/".to_string(),
        Some(resto) if resto.starts_with('/') => resto.to_string(),
        _ => "/".to_string(),
    }
}

/// `/schermo` e `/schermo/*` sulla porta di gestione del pannello.
///
/// Every answer carries [`INTESTAZIONE_PAGINA_NUOVA`]: this panel's page
/// works under `/screen/<panel>/` too (phase D8), and the gateway serves it
/// there.
pub async fn dal_gateway(State(s): State<AppState>, req: Request<Body>) -> Response {
    let mut r = dal_gateway_alla_pagina(s, req).await;
    r.headers_mut().insert(
        INTESTAZIONE_PAGINA_NUOVA,
        axum::http::HeaderValue::from_static("1"),
    );
    r
}

async fn dal_gateway_alla_pagina(s: AppState, mut req: Request<Body>) -> Response {
    // Senza la firma del gateway non esiste: 404 come per una rotta che non c'è.
    if !s.abbinamento.firma_valida(req.headers()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(&(porta, tls)) = PAGINA.get() else {
        return (
            StatusCode::NOT_FOUND,
            "questo runtime non ha una pagina operatore",
        )
            .into_response();
    };
    verso_il_viewer(&s.abbinamento, req.headers_mut());
    let percorso = percorso_della_pagina(req.uri().path());
    let query = req
        .uri()
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    match verso_la_pagina(porta, tls, &percorso, &query, req).await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("schermo remoto: la pagina operatore non risponde: {e}");
            (
                StatusCode::BAD_GATEWAY,
                format!("la pagina operatore non risponde: {e}"),
            )
                .into_response()
        }
    }
}

/// The headers of a request the gateway signed, on the way to the operator
/// page. Who is at the remote screen, and with which role (phase L2 of the
/// remote link), passes only with the gateway's signature of both. Without it
/// (a gateway of an older version, a changed role) nobody from the cloud is
/// known, and the operator page asks for the panel's login, as from outside.
/// The gateway's signatures and the cookie stop here; the internal secret goes
/// on, so the viewer believes the rest.
pub fn verso_il_viewer(abbinamento: &crate::abbinamento::Abbinamento, h: &mut HeaderMap) {
    let identita = abbinamento.identita_firmata(h);
    h.remove(INTESTAZIONE_GATEWAY);
    h.remove(header::COOKIE);
    crate::tunnel::gateway::togli_identita_dello_schermo(h);
    if let Some((utente, ruolo)) = &identita {
        if let Ok(v) = axum::http::HeaderValue::from_str(utente) {
            h.insert(crate::control_panel::REMOTE_USER_HEADER, v);
            h.insert(
                crate::control_panel::REMOTE_ROLE_HEADER,
                axum::http::HeaderValue::from_static(ruolo.as_str()),
            );
        }
    }
    // The operator page sees 127.0.0.1 like the device's own screen: this
    // header tells the control panel the request comes from the cloud
    // (18-11-2026, decision D13 of the CRA sessions).
    h.insert(
        crate::control_panel::REMOTE_SCREEN_HEADER,
        axum::http::HeaderValue::from_static("1"),
    );
    // And this one makes the viewer believe it: a value of this process, that
    // nobody on the LAN knows.
    if let Ok(v) = axum::http::HeaderValue::from_str(segreto_interno()) {
        h.insert(crate::control_panel::REMOTE_SECRET_HEADER, v);
    }
}

// ── Il viewer: a chi crede ───────────────────────────────────────────────────

/// The secret of this process for what [`dal_gateway`] forwards to the operator
/// page (phase L2 of the remote link, 18-12-2026). Random, made at the first
/// use, never written anywhere: it changes at every start, and only this
/// process knows it.
pub fn segreto_interno() -> &'static str {
    static SEGRETO: OnceLock<String> = OnceLock::new();
    // Two v4 UUIDs (244 random bits) from the system's source, which they
    // never replace with zeros: `casuale` keeps an all-zero buffer when
    // `/dev/urandom` cannot be read, and here that would be a known secret.
    SEGRETO.get_or_init(|| {
        format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        )
    })
}

/// A request of the cloud's remote screen, as the viewer port sees it: it came
/// from [`dal_gateway`], with the internal secret, from the loopback. The
/// viewer counts it as «from outside» (decision 5 of the maintainer: the
/// remote screen is never in the panel's networks), and `cloud` is who opened
/// it, when the gateway signed it.
#[derive(Clone, Debug)]
pub struct SchermoRemoto {
    /// The cloud user and its role, from the gateway's signature.
    pub cloud: Option<(String, hmi_auth::Role)>,
}

impl SchermoRemoto {
    /// The cloud user as the panel knows it: `cloud:<name>`, with the role of
    /// the company. It is in the tag thresholds, the `min_role` of the
    /// functions, the audit and the confirmations, like a panel user.
    pub fn utente(&self) -> Option<AuthUser> {
        let (nome, ruolo) = self.cloud.as_ref()?;
        Some(AuthUser {
            username: format!("cloud:{nome}"),
            role: *ruolo,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        })
    }
}

/// The first layer of the viewer port. The port is open on the LAN, so the
/// `x-sws-remote-*` headers are believed only with the internal secret
/// **and** from the loopback: then the request gets a [`SchermoRemoto`].
/// Otherwise the identity headers are taken away and count for nothing; the
/// marker of the remote screen stays only from the loopback, where it can only
/// lower the trust (a reset from the cloud is refused, the device's PIN does
/// not count), as before.
pub async fn fiducia_interna(mut req: Request<Body>, next: axum::middleware::Next) -> Response {
    let loopback = crate::router::peer_della_richiesta(&req)
        .is_some_and(|p| p.ip().to_canonical().is_loopback());
    let h = req.headers();
    let segreto_giusto = loopback
        && h.get(crate::control_panel::REMOTE_SECRET_HEADER)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                crate::router::confronto_costante(v.as_bytes(), segreto_interno().as_bytes())
            });
    let marcato = loopback && h.contains_key(crate::control_panel::REMOTE_SCREEN_HEADER);
    let schermo = (segreto_giusto && marcato).then(|| {
        let testo = |nome: &str| h.get(nome).and_then(|v| v.to_str().ok());
        let cloud = testo(crate::control_panel::REMOTE_USER_HEADER)
            .filter(|u| !u.is_empty())
            .zip(
                testo(crate::control_panel::REMOTE_ROLE_HEADER)
                    .and_then(crate::abbinamento::ruolo_dal_nome),
            )
            .map(|(u, r)| (u.to_string(), r));
        SchermoRemoto { cloud }
    });
    let h = req.headers_mut();
    h.remove(crate::control_panel::REMOTE_SECRET_HEADER);
    h.remove(crate::control_panel::REMOTE_SIGNATURE_HEADER);
    if schermo.is_none() {
        h.remove(crate::control_panel::REMOTE_USER_HEADER);
        h.remove(crate::control_panel::REMOTE_ROLE_HEADER);
    }
    if !loopback {
        h.remove(crate::control_panel::REMOTE_SCREEN_HEADER);
    }
    if let Some(sc) = schermo {
        req.extensions_mut().insert(sc);
    }
    next.run(req).await
}

async fn verso_la_pagina(
    porta: u16,
    tls: bool,
    percorso: &str,
    query: &str,
    req: Request<Body>,
) -> anyhow::Result<Response> {
    let tcp = tokio::net::TcpStream::connect(("127.0.0.1", porta)).await?;
    if tls {
        let nome = rustls::pki_types::ServerName::IpAddress(std::net::Ipv4Addr::LOCALHOST.into());
        let sicura = tokio_rustls::TlsConnector::from(crate::tunnel::pannello::config_loopback())
            .connect(nome, tcp)
            .await?;
        crate::tunnel::http::http_su(sicura, percorso, query, req).await
    } else {
        crate::tunnel::http::http_su(tcp, percorso, query, req).await
    }
}

// ── Il gateway ───────────────────────────────────────────────────────────────

struct Voce {
    pannello: String,
    chi: Apertura,
    scade: Instant,
}

/// Chi ha aperto uno schermo: il nome per il registro, il gettone per
/// ricontrollare a ogni richiesta che possa ancora farlo.
#[derive(Clone, PartialEq, Eq)]
pub struct Apertura {
    /// Who, for the audit: the cloud account, or `pannello:<user>` for a
    /// panel user who signed in from the link (phase L3).
    pub utente: String,
    /// Il gettone della sessione cloud di chi l'ha aperto: lo schermo vale
    /// finché vale lei. `None` su un gateway senza autenticazione, e per un
    /// utente del pannello.
    pub gettone: Option<String>,
    /// The panel's session token of a panel user who signed in from the link
    /// (phase L3 of the remote link). The gateway puts it in `Authorization`
    /// when the browser sends none: the panel checks it at every request, so
    /// the screen lasts as long as that session.
    pub token_pannello: Option<String>,
}

/// Without the tokens: a `{:?}` in a log must not carry a session.
impl std::fmt::Debug for Apertura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Apertura")
            .field("utente", &self.utente)
            .field("gettone", &self.gettone.as_ref().map(|_| "…"))
            .field("token_pannello", &self.token_pannello.as_ref().map(|_| "…"))
            .finish()
    }
}

impl Apertura {
    /// A cloud user, with the token of the cloud session.
    pub fn dal_cloud(utente: impl Into<String>, gettone: Option<String>) -> Self {
        Apertura {
            utente: utente.into(),
            gettone,
            token_pannello: None,
        }
    }

    /// A panel user, with the panel's session token.
    pub fn dal_pannello(utente: &str, token: String) -> Self {
        Apertura {
            utente: format!("pannello:{utente}"),
            gettone: None,
            token_pannello: Some(token),
        }
    }
}

static BIGLIETTI: Mutex<Option<HashMap<String, Voce>>> = Mutex::new(None);
static SESSIONI: Mutex<Option<HashMap<String, Voce>>> = Mutex::new(None);

fn casuale() -> String {
    // `/dev/urandom`, come i gettoni del telefono: niente crate in più.
    let mut b = [0u8; 32];
    {
        use std::io::Read as _;
        let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn metti(
    dove: &Mutex<Option<HashMap<String, Voce>>>,
    pannello: &str,
    chi: Apertura,
    durata: Duration,
) -> String {
    let codice = casuale();
    let mut g = dove.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    let adesso = Instant::now();
    m.retain(|_, v| v.scade > adesso);
    m.insert(
        codice.clone(),
        Voce {
            pannello: pannello.to_string(),
            chi,
            scade: adesso + durata,
        },
    );
    codice
}

/// Un biglietto per lo schermo di `pannello`, a nome di chi lo chiede.
pub fn emetti_biglietto(pannello: &str, chi: Apertura) -> String {
    metti(&BIGLIETTI, pannello, chi, DURATA_BIGLIETTO)
}

/// Il biglietto si usa una volta sola, e solo per il suo pannello.
pub fn consuma_biglietto(codice: &str, pannello: &str) -> Option<Apertura> {
    let mut g = BIGLIETTI.lock().unwrap_or_else(|e| e.into_inner());
    let v = g.as_mut()?.remove(codice)?;
    (v.pannello == pannello && v.scade > Instant::now()).then_some(v.chi)
}

pub fn apri_sessione(pannello: &str, chi: Apertura) -> String {
    metti(&SESSIONI, pannello, chi, DURATA_SESSIONE)
}

/// Chi ha aperto lo schermo con questo cookie, se vale per questo pannello.
pub fn sessione(id: &str, pannello: &str) -> Option<Apertura> {
    let g = SESSIONI.lock().unwrap_or_else(|e| e.into_inner());
    let v = g.as_ref()?.get(id)?;
    (v.pannello == pannello && v.scade > Instant::now()).then(|| v.chi.clone())
}

/// Chi apre lo schermo **adesso**: la sessione cloud del gettone, se vale ancora.
/// Così lo schermo si chiude con lei (logout, scadenza), e chi esce
/// dall'azienda o vede il pannello spostato altrove smette di vederlo subito.
async fn chi_adesso(s: &AppState, gettone: Option<&str>) -> Option<AuthUser> {
    let fonte = crate::router::fonte_auth_corrente(s).await;
    match gettone {
        Some(g) => crate::router::utente_del_gettone(s, fonte, g).await,
        None if fonte == crate::router::FonteAutenticazione::Nessuna => {
            Some(crate::router::admin_sintetico())
        }
        None => None,
    }
}

/// Il valore del cookie dello schermo, se la richiesta lo porta.
pub fn cookie_di(intestazioni: &HeaderMap) -> Option<String> {
    intestazioni
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(n, _)| *n == NOME_COOKIE)
        .map(|(_, v)| v.to_string())
}

/// L'intestazione che posa il cookie: solo HTTPS, invisibile agli script, solo
/// dallo stesso sito, e solo sotto lo schermo di quel pannello.
///
/// Never a `Domain`: the cookie stays host-only, so with the screens on their
/// own host (phase L5) the main host of the gateway never receives it.
/// `prefisso` is the public path of the screen: [`PREFISSO_SCHERMO`], or
/// [`PREFISSO_VECCHIO`] for a panel whose page knows only that one.
pub fn posa_cookie(prefisso: &str, pannello: &str, id: &str) -> String {
    format!(
        "{NOME_COOKIE}={id}; Path={prefisso}/{pannello}/; Max-Age={}; HttpOnly; Secure; SameSite=Strict",
        DURATA_SESSIONE.as_secs()
    )
}

/// The panels whose screen page knows only `/schermo/<panel>/` (phase D8):
/// their answers came without [`INTESTAZIONE_PAGINA_NUOVA`]. In memory, like
/// the sessions; every answer of the panel updates it, so an updated panel
/// leaves the set at its first answer.
static PAGINE_VECCHIE: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

fn ricorda_la_pagina(pannello: &str, nuova: bool) {
    let mut g = PAGINE_VECCHIE.lock().unwrap_or_else(|e| e.into_inner());
    let insieme = g.get_or_insert_with(Default::default);
    if nuova {
        insieme.remove(pannello);
    } else if !insieme.contains(pannello) {
        insieme.insert(pannello.to_string());
    }
}

fn pagina_vecchia(pannello: &str) -> bool {
    let g = PAGINE_VECCHIE.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().is_some_and(|i| i.contains(pannello))
}

/// The panel and the rest of a public path of the screen under `prefisso`:
/// `/screen/tc620/api/x` gives `("tc620", Some("api/x"))`, `/screen/tc620`
/// gives `("tc620", None)`. `None` without a panel name.
fn pannello_e_resto<'a>(percorso: &'a str, prefisso: &str) -> Option<(&'a str, Option<&'a str>)> {
    let resto = percorso.strip_prefix(prefisso)?.strip_prefix('/')?;
    let (pannello, dentro) = match resto.split_once('/') {
        Some((p, d)) => (p, Some(d)),
        None => (resto, None),
    };
    (!pannello.is_empty()).then_some((pannello, dentro))
}

/// The same address under the new prefix, with the query (phase D8). Only for
/// a path with a non-empty first segment after `vecchio`: the result always
/// starts with `nuovo` followed by `/` and a name, so it stays on this host
/// (never `//other.host`, never a scheme).
pub(crate) fn al_percorso_nuovo(
    uri: &axum::http::Uri,
    vecchio: &str,
    nuovo: &str,
) -> Option<String> {
    let resto = uri.path().strip_prefix(vecchio)?;
    let primo = resto.strip_prefix('/')?.split('/').next()?;
    if primo.is_empty() {
        return None;
    }
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    Some(format!("{nuovo}{resto}{query}"))
}

/// A permanent redirect of an old public path (phase D8, decision 15): 308,
/// so the method and the body stay; the browser keeps the `#fragment`.
fn rimanda_al_nuovo(dove: String) -> Response {
    (
        StatusCode::PERMANENT_REDIRECT,
        [
            (header::LOCATION, dove),
            // Not kept by the browser: under `/schermo/` the answer depends
            // on the panel's version (see `schermo_vecchio`), which can
            // change. Under `/apri/` it costs one request more, no more.
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
    )
        .into_response()
}

/// `GET /apri/:pannello[/]` — the link before decision 15 of 18-12-2026: a
/// 308 to `/open/:pannello[/]`, with the query. A saved or printed link (the
/// QR of phase L4) keeps working; the `#pagina=` stays in the browser.
pub async fn link_vecchio(req: Request<Body>) -> Response {
    match al_percorso_nuovo(req.uri(), PERCORSO_LINK_VECCHIO, PERCORSO_LINK) {
        Some(dove) => rimanda_al_nuovo(dove),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `/schermo/:pannello[/][*resto]` on the gateway, the public path before
/// decision 15 (phase D8).
///
/// - A panel whose page knows only this path (no [`INTESTAZIONE_PAGINA_NUOVA`]
///   on its answers), for a request with a valid session of that panel: its
///   screen is served here, as before.
/// - Every other case: a 308 to the same address under `/screen/`. When the
///   request carries the session cookie of this panel (its path was
///   `/schermo/<panel>/`), the redirect sets it again under the new path, so
///   an open screen does not ask for the login again.
pub async fn schermo_vecchio(State(s): State<AppState>, req: Request<Body>) -> Response {
    let Some((pannello, _)) = pannello_e_resto(req.uri().path(), PREFISSO_VECCHIO) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let pannello = pannello.to_string();
    // Only a request with a valid session of this panel is told apart: for
    // everybody else the answer is the same 308 whatever the name, so the
    // old path does not say which panels exist or are older than D8
    // (decision 13: no panel-name enumeration before the login).
    let aperta = cookie_di(req.headers()).filter(|id| sessione(id, &pannello).is_some());
    if aperta.is_some() && pagina_vecchia(&pannello) {
        return servi(s, req, PREFISSO_VECCHIO).await;
    }
    let Some(dove) = al_percorso_nuovo(req.uri(), PREFISSO_VECCHIO, PREFISSO_SCHERMO) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut r = rimanda_al_nuovo(dove);
    if let Some(id) = aperta {
        if let Ok(v) = posa_cookie(PREFISSO_SCHERMO, &pannello, &id).parse() {
            r.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    r
}

/// Il biglietto nella query, se c'è.
fn biglietto_nella_query(query: Option<&str>) -> Option<String> {
    query?
        .split('&')
        .filter_map(|c| c.split_once('='))
        .find(|(n, _)| *n == "biglietto")
        .map(|(_, v)| v.to_string())
}

/// `POST /api/pannelli/:nome/schermo` — il biglietto per aprire lo schermo.
///
/// Solo una **persona**: il container di un progetto parla coi pannelli della
/// sua azienda, ma uno schermo lo apre qualcuno, e il registro deve dire chi.
pub async fn biglietto(
    State(s): State<AppState>,
    Path(nome): Path<String>,
    req: Request<Body>,
) -> Response {
    let gettone = crate::router::token_della_richiesta(&req);
    let Some(chi) = req.extensions().get::<AuthUser>().cloned() else {
        return (
            StatusCode::FORBIDDEN,
            "lo schermo lo apre una persona, dall'IDE o dalla console",
        )
            .into_response();
    };
    if !crate::tunnel::gateway::puo_parlargli(&s, Some(&chi), &nome).await {
        return (StatusCode::NOT_FOUND, "pannello non trovato").into_response();
    }
    let Some(abbinati) = s.pannelli_abbinati.as_ref() else {
        return (StatusCode::NOT_FOUND, "pannello non trovato").into_response();
    };
    if abbinati.per_nome(&nome).is_none() {
        // I pannelli dichiarati a mano non conoscono la firma del gateway.
        return (
            StatusCode::CONFLICT,
            "lo schermo remoto c'è solo per i pannelli abbinati col codice",
        )
            .into_response();
    }
    if !abbinati.schermo_acceso(&nome) {
        return (
            StatusCode::FORBIDDEN,
            "lo schermo remoto di questo pannello è spento (console → Pannelli)",
        )
            .into_response();
    }
    let collegato = match s.tunnel.as_ref() {
        Some(r) => r.di(&nome).await.is_some(),
        None => false,
    };
    if !collegato {
        return crate::tunnel::gateway::panel_offline(&nome);
    }
    let codice = emetti_biglietto(&nome, Apertura::dal_cloud(chi.username.clone(), gettone));
    s.audit.log(
        "pannello.schermo",
        Some(chi.username.clone()),
        serde_json::json!({ "pannello": nome }),
    );
    axum::Json(serde_json::json!({ "url": indirizzo_del_biglietto(&s, &nome, &codice) }))
        .into_response()
}

/// User, role and their signature, toward the panel (phase L2). Without the
/// signature (a panel declared by hand) the panel would not believe them:
/// nothing is sent.
fn metti_identita(
    s: &AppState,
    pannello: &str,
    utente: &str,
    ruolo: hmi_auth::Role,
    h: &mut HeaderMap,
) {
    let Some(firma) = crate::tunnel::gateway::firma_identita_per(s, pannello, utente, ruolo) else {
        return;
    };
    let (Ok(u), Ok(f)) = (
        axum::http::HeaderValue::from_str(utente),
        axum::http::HeaderValue::from_str(&firma),
    ) else {
        return;
    };
    h.insert(crate::control_panel::REMOTE_USER_HEADER, u);
    h.insert(
        crate::control_panel::REMOTE_ROLE_HEADER,
        axum::http::HeaderValue::from_static(ruolo.as_str()),
    );
    h.insert(crate::control_panel::REMOTE_SIGNATURE_HEADER, f);
}

fn non_valido() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "Lo schermo del pannello si apre dall'IDE, dalla console o dal suo link: questa sessione è scaduta o non è valida.\n\
         Open the panel screen from the IDE, the console or its link: this session has expired or is not valid.\n",
    )
        .into_response()
}

/// A page the browser opens (a navigation), not a call of the page's code.
fn e_una_pagina(h: &HeaderMap) -> bool {
    match h.get("sec-fetch-mode").and_then(|v| v.to_str().ok()) {
        Some(m) => m.eq_ignore_ascii_case("navigate"),
        None => h
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|a| a.contains("text/html")),
    }
}

/// A screen without a valid session (phase L3 of the remote link). A saved
/// address of the screen, opened again when the session has expired, goes to
/// the link `/open/<panel>`, which asks for the login and opens the screen
/// again: the browser keeps the `#pagina=` of the address through the
/// redirect. The calls of the page, and a gateway without the IDE (no
/// `/open`), keep the 401.
fn sessione_mancante(s: &AppState, pannello: &str, dentro: &str, req: &Request<Body>) -> Response {
    if s.regia.is_some()
        && dentro == "/"
        && req.method() == axum::http::Method::GET
        && e_una_pagina(req.headers())
    {
        if let Some(dove) = indirizzo_del_link(s, pannello) {
            return (StatusCode::SEE_OTHER, [(header::LOCATION, dove)]).into_response();
        }
    }
    non_valido()
}

/// The value of `Authorization` a browser sends without a session: the
/// viewer's sentinel for «nobody», which the panel ignores.
fn senza_credenziali(h: &HeaderMap) -> bool {
    match h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(v) => matches!(v.trim(), "" | "Bearer" | "Bearer no-auth"),
    }
}

/// `/screen/:pannello` e `/screen/:pannello/*` sul gateway (decision 15,
/// phase D8; `/schermo/…` before).
pub async fn schermo(State(s): State<AppState>, req: Request<Body>) -> Response {
    servi(s, req, PREFISSO_SCHERMO).await
}

/// The screen of a panel under the public path `prefisso`. The path inside
/// the tunnel is always [`PREFISSO_NEL_TUNNEL`].
async fn servi(s: AppState, mut req: Request<Body>, prefisso: &str) -> Response {
    let percorso = req.uri().path().to_string();
    let Some((pannello, dentro)) = pannello_e_resto(&percorso, prefisso) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let pannello = pannello.to_string();
    let dentro = match dentro {
        Some(d) => format!("/{d}"),
        None => {
            // Senza la barra finale gli indirizzi relativi della pagina
            // salirebbero di un livello: si rimanda alla forma giusta.
            let query = req
                .uri()
                .query()
                .map(|q| format!("?{q}"))
                .unwrap_or_default();
            return (
                StatusCode::PERMANENT_REDIRECT,
                [(header::LOCATION, format!("{prefisso}/{pannello}/{query}"))],
            )
                .into_response();
        }
    };

    // Il biglietto si scambia col cookie, e si torna alla pagina senza.
    if let Some(codice) = biglietto_nella_query(req.uri().query()) {
        let Some(chi) = consuma_biglietto(&codice, &pannello) else {
            return sessione_mancante(&s, &pannello, &dentro, &req);
        };
        let dal_pannello = chi.token_pannello.is_some();
        let id = apri_sessione(&pannello, chi);
        let mut r = (
            StatusCode::SEE_OTHER,
            [
                (header::SET_COOKIE, posa_cookie(prefisso, &pannello, &id)),
                (header::LOCATION, format!("{prefisso}/{pannello}/")),
            ],
        )
            .into_response();
        // A panel user from the link starts without the login the screen's
        // page may keep in this browser. On the main host the page of the
        // link removes it (`ApriSchermo.tsx`); on the screen's own host that
        // page cannot reach it, so the gateway asks the browser here. Only
        // there: on the main host this would remove the IDE's session too.
        if dal_pannello && host_attivo(&s).is_some() {
            r.headers_mut().insert(
                INTESTAZIONE_PULIZIA,
                axum::http::HeaderValue::from_static("\"storage\""),
            );
        }
        return r;
    }

    let Some(id) = cookie_di(req.headers()) else {
        return sessione_mancante(&s, &pannello, &dentro, &req);
    };
    let Some(aperta) = sessione(&id, &pannello) else {
        return sessione_mancante(&s, &pannello, &dentro, &req);
    };
    // Who goes toward the panel: the cloud user with its role, or the panel
    // user of the link (phase L3), whom the panel knows by its own token.
    let cloud = match aperta.token_pannello {
        Some(_) => None,
        None => {
            let Some(chi) = chi_adesso(&s, aperta.gettone.as_deref()).await else {
                return sessione_mancante(&s, &pannello, &dentro, &req);
            };
            // Come il tunnel: un pannello che non è della tua azienda non
            // esiste. The same reading gives the role on the panel (phase
            // L2), at every request.
            let Some(ruolo) = crate::tunnel::gateway::ruolo_sul_pannello(&s, &chi, &pannello).await
            else {
                return StatusCode::NOT_FOUND.into_response();
            };
            Some((chi.username, ruolo))
        }
    };
    // Spento dalla console mentre era aperto: si chiude subito.
    if !s
        .pannelli_abbinati
        .as_ref()
        .is_some_and(|a| a.schermo_acceso(&pannello))
    {
        return (
            StatusCode::FORBIDDEN,
            "lo schermo remoto di questo pannello è spento",
        )
            .into_response();
    }
    let Some(maniglia) = (match s.tunnel.as_ref() {
        Some(r) => r.di(&pannello).await,
        None => None,
    }) else {
        // The page itself: a line to read, not JSON. The calls of the page
        // get the code, so the viewer waits instead of «no project».
        if e_una_pagina(req.headers()) {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                format!("il pannello «{pannello}» non è collegato"),
            )
                .into_response();
        }
        return crate::tunnel::gateway::panel_offline(&pannello);
    };

    // Le credenziali del cloud non entrano nel tunnel; la firma sì.
    req.headers_mut().remove(header::COOKIE);
    req.headers_mut().remove(INTESTAZIONE_GATEWAY);
    // Who is at the remote screen and with which role: set here, never taken
    // from the browser, and signed (phase L2), so the panel gives the role
    // only to what the gateway wrote.
    crate::tunnel::gateway::togli_identita_dello_schermo(req.headers_mut());
    if let Some((utente, ruolo)) = &cloud {
        metti_identita(&s, &pannello, utente, *ruolo, req.headers_mut());
    }
    // The panel user of the link: its panel session, unless the browser has
    // signed in inside the screen with a session of its own.
    if let Some(token) = &aperta.token_pannello {
        if senza_credenziali(req.headers()) {
            if let Ok(v) = axum::http::HeaderValue::from_str(&format!("Bearer {token}")) {
                req.headers_mut().insert(header::AUTHORIZATION, v);
            }
        }
    }
    if let Some(firma) = crate::tunnel::gateway::firma_per(&s, &pannello) {
        if let Ok(v) = firma.parse() {
            req.headers_mut().insert(INTESTAZIONE_GATEWAY, v);
        }
    }
    let query = req
        .uri()
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let pagina = dentro == "/" && req.method() == axum::http::Method::GET;
    let risposta = crate::tunnel::gateway::attraverso(
        &maniglia,
        &format!("{PREFISSO_NEL_TUNNEL}{dentro}"),
        &query,
        req,
    )
    .await
    .map(|mut r| {
        // Phase D8: does the page of this panel know `/screen/`?
        let nuova = r.headers_mut().remove(INTESTAZIONE_PAGINA_NUOVA).is_some();
        ricorda_la_pagina(&pannello, nuova);
        (r, nuova)
    });
    // A panel whose page knows only `/schermo/<panel>/` (2.28.0-dev.52 and
    // older): from `/screen/` its calls would go to the root of the gateway.
    // Its page goes back to the old path, with the session cookie there.
    if let Ok((r, false)) = &risposta {
        if pagina && prefisso == PREFISSO_SCHERMO && r.status().is_success() {
            let mut via = (
                StatusCode::TEMPORARY_REDIRECT,
                [
                    (
                        header::LOCATION,
                        format!("{PREFISSO_VECCHIO}/{pannello}/{query}"),
                    ),
                    (header::CACHE_CONTROL, "no-store".to_string()),
                ],
            )
                .into_response();
            if let Ok(v) = posa_cookie(PREFISSO_VECCHIO, &pannello, &id).parse() {
                via.headers_mut().append(header::SET_COOKIE, v);
            }
            return via;
        }
    }
    match risposta.map(|(r, _)| r) {
        // Un pannello di una versione che non conosce lo schermo risponde 404
        // alla radice: lo si dice, invece di una pagina bianca.
        Ok(r) if r.status() == StatusCode::NOT_FOUND && dentro == "/" => (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            "Questo pannello non sa ancora mostrare lo schermo remoto: va aggiornato.\n\
             This panel can't show the remote screen yet: it needs an update.\n",
        )
            .into_response(),
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(%pannello, "schermo remoto: richiesta nel tunnel fallita: {e}");
            (
                StatusCode::BAD_GATEWAY,
                format!("il pannello non risponde: {e}"),
            )
                .into_response()
        }
    }
}

// ── The screen on a host of its own (phase L5) ───────────────────────────────

/// The header that asks the browser to forget what this origin stored. See
/// the ticket exchange in [`schermo`].
const INTESTAZIONE_PULIZIA: &str = "clear-site-data";

/// The host of the screens as the configuration writes it
/// (`--gateway-schermo-host`, phase L5 of the remote link), checked and in
/// lowercase. `Ok(None)` for an empty value: the screens stay where they are.
///
/// A leading `https://` and a final `/` are accepted and dropped. A port is
/// accepted (`hmi.localhost:8460`, for a gateway under development). A
/// path, a user, another scheme or an IPv6 address are refused: the value
/// goes as it is into a `Location` and into the address of every ticket.
pub fn host_dello_schermo(valore: &str) -> Result<Option<String>, String> {
    let v = valore.trim().to_ascii_lowercase();
    let v = v.strip_prefix("https://").unwrap_or(&v);
    let v = v.strip_suffix('/').unwrap_or(v);
    if v.is_empty() {
        return Ok(None);
    }
    let errore =
        || format!("«{valore}» is not a host name: write only the name, e.g. hmi.sws.example.net");
    if !v
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    {
        return Err(errore());
    }
    let (nome, porta) = match v.split_once(':') {
        Some((n, p)) => (n, Some(p)),
        None => (v, None),
    };
    // 443 is the port of `https://` itself: a browser never writes it in
    // `Host`, so kept here it would never match, and the redirect of
    // `per_host` would send the browser to the same address for ever.
    let porta = match porta.map(|p| p.parse::<u16>()) {
        None | Some(Ok(443)) => None,
        Some(Ok(n)) if n > 0 => Some(n),
        Some(_) => return Err(errore()),
    };
    let nome = nome.strip_suffix('.').unwrap_or(nome);
    let etichette_buone = !nome.is_empty()
        && nome
            .split('.')
            .all(|e| !e.is_empty() && !e.starts_with('-') && !e.ends_with('-'));
    if !etichette_buone {
        return Err(errore());
    }
    Ok(Some(match porta {
        Some(p) => format!("{nome}:{p}"),
        None => nome.to_string(),
    }))
}

/// The host of the screens of this gateway, if it has one.
fn host_attivo(s: &AppState) -> Option<&str> {
    s.regia.as_ref().and_then(|r| r.schermo_host())
}

/// The host the browser asked for: the authority of the address (HTTP/2) or
/// the `Host` header (HTTP/1.1). Never `X-Forwarded-Host`: Traefik keeps
/// `Host`, and a header the client writes decides nothing here.
fn host_della_richiesta(h: &HeaderMap, uri: &axum::http::Uri) -> Option<String> {
    uri.authority()
        .map(|a| a.as_str().to_string())
        .or_else(|| {
            h.get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        })
        .map(|v| v.trim().to_ascii_lowercase())
}

/// Whether the host of a request is the configured one. A configured port
/// must match; without it, any port of that name does (a `Host` with `:443`).
fn sullo_host(richiesta: &str, configurato: &str) -> bool {
    let r = richiesta.trim().to_ascii_lowercase();
    if configurato.contains(':') {
        return r == configurato;
    }
    let nome = match r.rsplit_once(':') {
        Some((n, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => n,
        _ => r.as_str(),
    };
    nome.strip_suffix('.').unwrap_or(nome) == configurato
}

/// The address of a ticket: on the screens' host when this gateway has one,
/// otherwise on the same host as the call, as before phase L5.
pub fn indirizzo_del_biglietto(s: &AppState, pannello: &str, codice: &str) -> String {
    match host_attivo(s) {
        Some(h) => format!("https://{h}{PREFISSO_SCHERMO}/{pannello}/?biglietto={codice}"),
        None => format!("{PREFISSO_SCHERMO}/{pannello}/?biglietto={codice}"),
    }
}

/// The link `/open/<panel>`, where a screen without a session goes. On the
/// screens' host the link lives on the main host, so it takes the public
/// address of the gateway (`--cloud-url`); without it there is nowhere to go.
fn indirizzo_del_link(s: &AppState, pannello: &str) -> Option<String> {
    if host_attivo(s).is_none() {
        return Some(format!("{PERCORSO_LINK}/{pannello}"));
    }
    let base = s.regia.as_ref()?.public_url()?.trim_end_matches('/');
    Some(format!("{base}{PERCORSO_LINK}/{pannello}"))
}

/// A path the screen routes answer: `/screen/<panel>` and below, with a
/// panel, and the same under the old `/schermo/` (phase D8). `/screen` and
/// `/screen/` match no route and would fall to the IDE's document: on the
/// screens' host that is exactly what must not load.
fn percorso_dello_schermo(percorso: &str) -> bool {
    [PREFISSO_SCHERMO, PREFISSO_VECCHIO]
        .iter()
        .any(|p| pannello_e_resto(percorso, p).is_some())
}

fn percorso_e_query(uri: &axum::http::Uri) -> &str {
    uri.path_and_query().map_or("/", |p| p.as_str())
}

/// Phase L5 of the remote link: the screens on a host of their own.
///
/// With `--gateway-schermo-host`:
/// - `/screen/*` (and the old `/schermo/*`, phase D8) on another host of the
///   gateway goes to the same address on the screens' host (307). A saved
///   address keeps working;
/// - on the screens' host only `/screen/*` and `/schermo/*` answer. A page opened there
///   (`GET`/`HEAD`) goes to the same address on the main host, if the gateway
///   knows it (`--cloud-url`); everything else is a 404. The IDE never runs
///   on that origin, so its token never lands in that `localStorage`.
///
/// Without the option the request goes on unchanged.
pub async fn per_host(
    State(s): State<AppState>,
    req: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    let Some(host) = host_attivo(&s).map(str::to_string) else {
        return next.run(req).await;
    };
    let dello_schermo = percorso_dello_schermo(req.uri().path());
    let qui = host_della_richiesta(req.headers(), req.uri()).is_some_and(|h| sullo_host(&h, &host));
    match (qui, dello_schermo) {
        (true, true) | (false, false) => next.run(req).await,
        (false, true) => (
            StatusCode::TEMPORARY_REDIRECT,
            [(
                header::LOCATION,
                format!("https://{host}{}", percorso_e_query(req.uri())),
            )],
        )
            .into_response(),
        (true, false) => {
            let pagina = matches!(
                *req.method(),
                axum::http::Method::GET | axum::http::Method::HEAD
            );
            let principale = s
                .regia
                .as_ref()
                .and_then(|r| r.public_url())
                .map(|u| u.trim_end_matches('/').to_string());
            match principale {
                Some(base) if pagina => (
                    StatusCode::TEMPORARY_REDIRECT,
                    [(
                        header::LOCATION,
                        format!("{base}{}", percorso_e_query(req.uri())),
                    )],
                )
                    .into_response(),
                _ => (
                    StatusCode::NOT_FOUND,
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    "Qui ci sono solo gli schermi dei pannelli.\nOnly the panel screens are here.\n",
                )
                    .into_response(),
            }
        }
    }
}

// ── The link, with a user of the panel (phase L3) ────────────────────────────

/// The header of the panel's login answer that says «this login counted as
/// from outside, and the user has Remote access» (phase L3 of the remote
/// link). A panel older than the rule does not send it, and there the gateway
/// opens nothing: that panel would let in any of its users.
pub const INTESTAZIONE_ACCESSO_REMOTO: &str = "x-sws-accesso-remoto";

/// Failed attempts from one address before the link stops listening to it.
const TENTATIVI_MAX: u32 = 10;
/// The window of those attempts; the block lasts until its end.
const FINESTRA_TENTATIVI: Duration = Duration::from_secs(15 * 60);
/// Over this many addresses, the old ones are forgotten.
const TENTATIVI_DA_PULIRE: usize = 10_000;

/// The attempt limit of the panel login from the link, per address. It adds
/// to the lockout of the panel, which counts per user: this one counts per
/// address, every answer that is not an entry (a wrong password, a user
/// without Remote access, a panel that does not exist or is off).
pub struct Tentativi {
    voci: Mutex<Option<HashMap<std::net::IpAddr, (Instant, u32)>>>,
}

impl Tentativi {
    pub const fn nuovi() -> Self {
        Tentativi {
            voci: Mutex::new(None),
        }
    }

    /// `Err(wait)` when `ip` used up its attempts in the window.
    pub fn ammesso(&self, ip: std::net::IpAddr, ora: Instant) -> Result<(), Duration> {
        let g = self.voci.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref().and_then(|m| m.get(&ip)) {
            Some((inizio, n)) if *n >= TENTATIVI_MAX => {
                let fine = *inizio + FINESTRA_TENTATIVI;
                if fine > ora {
                    Err(fine - ora)
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        }
    }

    /// One more failed attempt from `ip`.
    pub fn fallito(&self, ip: std::net::IpAddr, ora: Instant) {
        let mut g = self.voci.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() >= TENTATIVI_DA_PULIRE {
            m.retain(|_, (inizio, _)| ora.saturating_duration_since(*inizio) < FINESTRA_TENTATIVI);
        }
        let v = m.entry(ip).or_insert((ora, 0));
        if ora.saturating_duration_since(v.0) >= FINESTRA_TENTATIVI {
            *v = (ora, 0);
        }
        v.1 += 1;
    }

    /// An entry: the address starts again from zero.
    pub fn riuscito(&self, ip: std::net::IpAddr) {
        let mut g = self.voci.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = g.as_mut() {
            m.remove(&ip);
        }
    }
}

static TENTATIVI: Tentativi = Tentativi::nuovi();

/// The address to count: the client's, as the request limiter reads it
/// (behind Traefik, the last `X-Forwarded-For`, only from a private peer).
/// A request with no address shares one entry: better a shared limit than
/// none.
fn indirizzo_del_client(s: &AppState, req: &Request<Body>) -> std::net::IpAddr {
    let peer = crate::router::peer_della_richiesta(req);
    chiave_dei_tentativi(
        crate::limiti::indirizzo(peer, req.headers(), s.regia.is_some())
            .or(peer.map(|p| p.ip()))
            .unwrap_or(std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)),
    )
}

/// The entry of the attempt limit for an address. An IPv6 client usually
/// owns a whole /64 and can change its address at every attempt: the /64
/// counts as one address. An IPv4 address counts as it is.
fn chiave_dei_tentativi(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => std::net::IpAddr::V6(std::net::Ipv6Addr::from(
                u128::from(v6) & !((1u128 << 64) - 1),
            )),
        },
        v4 => v4,
    }
}

/// A JSON body (`application/json`, also with parameters), as `axum::Json`
/// wants it.
fn corpo_json(h: &HeaderMap) -> bool {
    h.get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"))
}

/// An answer of the link's panel login: the status and a code the page
/// translates.
fn esito(stato: StatusCode, codice: &str, dettaglio: &str) -> Response {
    (
        stato,
        axum::Json(serde_json::json!({ "error": codice, "detail": dettaglio })),
    )
        .into_response()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredenzialiPannello {
    username: String,
    password: String,
}

/// What the panel answered to the login from the link, read by the gateway.
#[derive(Debug, PartialEq)]
enum Risposta {
    /// In, with the session token.
    Entrato { token: String, utente: String },
    /// The password is right, but the user must change it first: that is
    /// done inside the panel's network.
    CambioPassword { token: String },
    /// A panel older than the rule «from outside»: nothing opens.
    PannelloVecchio { token: Option<String> },
    /// Refused: the status and the code for the browser. It counts as a
    /// failed attempt.
    Rifiuto(StatusCode, &'static str),
}

/// The pure reading of the panel's answer to `POST /api/auth/login`.
fn leggi_risposta(stato: StatusCode, accesso_remoto: bool, corpo: &[u8]) -> Risposta {
    let json: serde_json::Value = serde_json::from_slice(corpo).unwrap_or_default();
    let testo = |k: &str| json.get(k).and_then(|v| v.as_str()).map(str::to_string);
    match stato {
        StatusCode::OK => {
            let Some(token) = testo("token") else {
                return Risposta::Rifiuto(StatusCode::BAD_GATEWAY, "risposta_non_valida");
            };
            if !accesso_remoto {
                return Risposta::PannelloVecchio { token: Some(token) };
            }
            if json.get("must_change_password").and_then(|v| v.as_bool()) == Some(true) {
                return Risposta::CambioPassword { token };
            }
            Risposta::Entrato {
                utente: testo("username").unwrap_or_default(),
                token,
            }
        }
        StatusCode::FORBIDDEN
            if testo("error").as_deref() == Some(crate::router::ACCESSO_REMOTO_NEGATO) =>
        {
            Risposta::Rifiuto(StatusCode::FORBIDDEN, crate::router::ACCESSO_REMOTO_NEGATO)
        }
        StatusCode::UNAUTHORIZED => Risposta::Rifiuto(StatusCode::UNAUTHORIZED, "credenziali"),
        StatusCode::TOO_MANY_REQUESTS => {
            Risposta::Rifiuto(StatusCode::TOO_MANY_REQUESTS, "troppi_tentativi")
        }
        // A panel that does not know the remote screen answers 404.
        StatusCode::NOT_FOUND => Risposta::PannelloVecchio { token: None },
        _ => Risposta::Rifiuto(StatusCode::BAD_GATEWAY, "pannello_non_risponde"),
    }
}

/// The code of the one answer of the link's panel login (decision 13).
pub const NON_RAGGIUNGIBILE_O_CREDENZIALI: &str = "pannello_o_credenziali";

/// The one answer of the link's panel login for a caller with no cloud
/// session that may talk to the panel: the same status and body for an
/// unknown panel, a screen turned off, a panel not connected or not
/// answering, refused credentials and a user without «Remote access».
fn generico() -> Response {
    esito(
        StatusCode::UNAUTHORIZED,
        NON_RAGGIUNGIBILE_O_CREDENZIALI,
        "pannello non raggiungibile o credenziali errate",
    )
}

/// Does the caller get the clear refusals of the link's panel login? Only
/// with a cloud session that may talk to the panel, the same rule as the
/// ticket (`puo_parlargli`): a session of another company learns nothing
/// more than an anonymous caller.
async fn risposte_chiare(s: &AppState, gettone: Option<&str>, pannello: &str) -> bool {
    let Some(gettone) = gettone else {
        return false;
    };
    let fonte = crate::router::fonte_auth_corrente(s).await;
    match crate::router::utente_del_gettone(s, fonte, gettone).await {
        Some(chi) => crate::tunnel::gateway::puo_parlargli(s, Some(&chi), pannello).await,
        None => false,
    }
}

/// The text of a refusal, for the logs and a client that does not translate.
fn dettaglio_del_rifiuto(codice: &str) -> &'static str {
    match codice {
        "credenziali" => "nome utente o password sbagliati",
        crate::router::ACCESSO_REMOTO_NEGATO => {
            "questo utente non ha l'accesso remoto: entra solo dalla rete del pannello"
        }
        "troppi_tentativi" => "troppi tentativi: riprova più tardi",
        _ => "il pannello non risponde come previsto",
    }
}

/// Closes a panel session the gateway will not use, through the tunnel.
async fn esci_dal_pannello(
    s: &AppState,
    pannello: &str,
    maniglia: &crate::tunnel::multiplex::Maniglia,
    token: &str,
) {
    let mut b = Request::builder()
        .method(axum::http::Method::POST)
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    if let Some(firma) = crate::tunnel::gateway::firma_per(s, pannello) {
        b = b.header(INTESTAZIONE_GATEWAY, firma);
    }
    if let Ok(req) = b.body(Body::empty()) {
        if let Err(e) = crate::tunnel::gateway::attraverso(
            maniglia,
            &format!("{PREFISSO_NEL_TUNNEL}/api/auth/logout"),
            "",
            req,
        )
        .await
        {
            tracing::warn!(%pannello, "link: logout on the panel failed: {e}");
        }
    }
}

/// `POST /api/pannelli/:nome/schermo/accesso` — «Sign in with a user of the
/// panel» on the page of the link (phase L3 of the remote link).
///
/// Public: a panel user has no cloud account. The login goes to the panel
/// through its tunnel, signed by the gateway and marked as the remote screen,
/// so for the panel it comes **from outside**: only a user with «Remote
/// access» gets in (phase L1). On success the gateway opens the screen bound
/// to that panel session, and answers the address with the ticket, like
/// `POST /api/pannelli/:nome/schermo`.
///
/// The same conditions as the ticket: a panel paired with the code, its
/// screen on in the console, its tunnel connected. And a limit of attempts
/// per address, on top of the panel's lockout.
///
/// One answer for a caller with no cloud session (maintainer's decision 13 of
/// 18-12-2026, phase D7): an unknown panel, a screen turned off, a panel not
/// connected, refused credentials and a user without «Remote access» all get
/// the same 401 and the same body ([`generico`]), so the page of the link
/// tells nobody which panel names exist. The real reason goes to the log and,
/// for a refusal of the panel, to the audit. A caller whose cloud session may
/// talk to the panel (the same rule as the ticket) keeps the clear answers.
pub async fn accesso(
    State(s): State<AppState>,
    Path(nome): Path<String>,
    req: Request<Body>,
) -> Response {
    let ip = indirizzo_del_client(&s, &req);
    if let Err(attesa) = TENTATIVI.ammesso(ip, Instant::now()) {
        let secondi = attesa.as_secs().max(1);
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, secondi.to_string())],
            axum::Json(serde_json::json!({
                "error": "troppi_tentativi",
                "detail": "troppi tentativi da questo indirizzo: riprova più tardi",
            })),
        )
            .into_response();
    }
    let fallito = |r: Response| {
        TENTATIVI.fallito(ip, Instant::now());
        r
    };
    // The cloud session, if the page sends one: read before the body goes.
    let gettone = crate::router::token_della_richiesta(&req).filter(|t| t != "no-auth");
    // JSON only, as the panel's own login (`axum::Json`): a form or a
    // `text/plain` body is what another site can send without asking the
    // browser first, and this login must not be one of those.
    if !corpo_json(req.headers()) {
        return esito(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "richiesta",
            "serve un corpo application/json",
        );
    }
    let corpo = match axum::body::to_bytes(req.into_body(), 16 * 1024).await {
        Ok(b) => b,
        Err(_) => {
            return fallito(esito(
                StatusCode::BAD_REQUEST,
                "richiesta",
                "corpo non valido",
            ))
        }
    };
    let Ok(cred) = serde_json::from_slice::<CredenzialiPannello>(&corpo) else {
        return fallito(esito(
            StatusCode::BAD_REQUEST,
            "richiesta",
            "servono username e password",
        ));
    };

    // Clear answers only for a cloud user who may talk to this panel.
    let chiaro = risposte_chiare(&s, gettone.as_deref(), &nome).await;
    // A refusal: the clear one, or the one answer for everybody else.
    let rifiuta = |stato: StatusCode, codice: &str, dettaglio: &str| {
        if chiaro {
            esito(stato, codice, dettaglio)
        } else {
            // `?`: the name comes from anybody, and a newline must not forge
            // a line of the log.
            tracing::info!(pannello = ?nome, motivo = codice, "link: panel login refused, generic answer");
            generico()
        }
    };

    // A panel paired with the code: the others do not know the signature.
    let abbinato = s
        .pannelli_abbinati
        .as_ref()
        .is_some_and(|a| a.per_nome(&nome).is_some());
    if !abbinato || crate::tunnel::gateway::firma_per(&s, &nome).is_none() {
        return fallito(rifiuta(
            StatusCode::NOT_FOUND,
            "pannello_non_trovato",
            "pannello non trovato",
        ));
    }
    if !s
        .pannelli_abbinati
        .as_ref()
        .is_some_and(|a| a.schermo_acceso(&nome))
    {
        return fallito(rifiuta(
            StatusCode::FORBIDDEN,
            "schermo_spento",
            "lo schermo remoto di questo pannello è spento (console → Pannelli)",
        ));
    }
    let Some(maniglia) = (match s.tunnel.as_ref() {
        Some(r) => r.di(&nome).await,
        None => None,
    }) else {
        return fallito(rifiuta(
            StatusCode::SERVICE_UNAVAILABLE,
            "non_collegato",
            "il pannello non è collegato",
        ));
    };

    // The login, as the remote screen sends it: no cloud user, the gateway's
    // signature, nothing the browser wrote.
    let mut b = Request::builder()
        .method(axum::http::Method::POST)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(firma) = crate::tunnel::gateway::firma_per(&s, &nome) {
        b = b.header(INTESTAZIONE_GATEWAY, firma);
    }
    let corpo = serde_json::json!({ "username": cred.username, "password": cred.password });
    let Ok(dentro) = b.body(Body::from(corpo.to_string())) else {
        return fallito(esito(
            StatusCode::INTERNAL_SERVER_ERROR,
            "richiesta",
            "richiesta non costruita",
        ));
    };
    let risposta = match crate::tunnel::gateway::attraverso(
        &maniglia,
        &format!("{PREFISSO_NEL_TUNNEL}/api/auth/login"),
        "",
        dentro,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(pannello = %nome, "link: login through the tunnel failed: {e}");
            return fallito(rifiuta(
                StatusCode::BAD_GATEWAY,
                "pannello_non_risponde",
                "il pannello non risponde",
            ));
        }
    };
    let stato = risposta.status();
    let accesso_remoto = risposta.headers().contains_key(INTESTAZIONE_ACCESSO_REMOTO);
    let riprova = risposta.headers().get(header::RETRY_AFTER).cloned();
    let corpo = axum::body::to_bytes(risposta.into_body(), 64 * 1024)
        .await
        .unwrap_or_default();

    match leggi_risposta(stato, accesso_remoto, &corpo) {
        Risposta::Entrato { token, utente } => {
            TENTATIVI.riuscito(ip);
            // The name the panel answered; the one typed if it gave none, so
            // the audit never says only `pannello:`.
            let utente = if utente.trim().is_empty() {
                cred.username.trim().to_string()
            } else {
                utente
            };
            let chi = Apertura::dal_pannello(&utente, token);
            s.audit.log(
                "pannello.schermo",
                Some(chi.utente.clone()),
                serde_json::json!({ "pannello": nome, "via": "link" }),
            );
            let codice = emetti_biglietto(&nome, chi);
            axum::Json(serde_json::json!({ "url": indirizzo_del_biglietto(&s, &nome, &codice) }))
                .into_response()
        }
        Risposta::CambioPassword { token } => {
            esci_dal_pannello(&s, &nome, &maniglia, &token).await;
            fallito(esito(
                StatusCode::FORBIDDEN,
                "cambio_password",
                "questo utente deve cambiare la password: la si cambia dalla rete del pannello",
            ))
        }
        Risposta::PannelloVecchio { token } => {
            // With a token the panel accepted the password: who typed it may
            // know the panel is old. Without one (the panel does not know the
            // login of the link) nothing was checked yet.
            let verificato = token.is_some();
            if let Some(t) = token {
                esci_dal_pannello(&s, &nome, &maniglia, &t).await;
            }
            let (stato, codice, dettaglio) = (
                StatusCode::CONFLICT,
                "pannello_da_aggiornare",
                "questo pannello non conosce ancora l'accesso remoto dei suoi utenti: va aggiornato",
            );
            fallito(if verificato {
                esito(stato, codice, dettaglio)
            } else {
                rifiuta(stato, codice, dettaglio)
            })
        }
        Risposta::Rifiuto(stato, codice) => {
            if stato == StatusCode::FORBIDDEN {
                s.audit.log(
                    "pannello.schermo_negato",
                    Some(format!("pannello:{}", cred.username)),
                    serde_json::json!({ "pannello": nome, "motivo": codice }),
                );
            }
            if !chiaro {
                // Also the panel's own lockout: a 429 that only a panel which
                // exists can give would say the name is real.
                return fallito(rifiuta(stato, codice, dettaglio_del_rifiuto(codice)));
            }
            let mut r = fallito(esito(stato, codice, dettaglio_del_rifiuto(codice)));
            if let Some(v) = riprova.filter(|_| stato == StatusCode::TOO_MANY_REQUESTS) {
                r.headers_mut().insert(header::RETRY_AFTER, v);
            }
            r
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_percorso_della_pagina_toglie_il_prefisso() {
        assert_eq!(percorso_della_pagina("/schermo"), "/");
        assert_eq!(percorso_della_pagina("/schermo/"), "/");
        assert_eq!(
            percorso_della_pagina("/schermo/assets/main.js"),
            "/assets/main.js"
        );
        assert_eq!(percorso_della_pagina("/schermo/ws/tags"), "/ws/tags");
        assert_eq!(
            percorso_della_pagina("/schermofuori"),
            "/",
            "non è sotto /schermo"
        );
    }

    #[test]
    fn il_biglietto_vale_una_volta_e_solo_per_il_suo_pannello() {
        let chi = || Apertura::dal_cloud("mauro@example.com", Some("gettone".to_string()));
        let b = emetti_biglietto("tc620-magazzino", chi());
        assert_eq!(
            consuma_biglietto(&b, "altro-pannello"),
            None,
            "per un altro pannello no"
        );
        assert_eq!(
            consuma_biglietto(&b, "tc620-magazzino"),
            None,
            "consumato anche dal tentativo sbagliato"
        );
        let b = emetti_biglietto("tc620-magazzino", chi());
        assert_eq!(
            consuma_biglietto(&b, "tc620-magazzino"),
            Some(chi()),
            "chi e il suo gettone passano alla sessione"
        );
        assert_eq!(
            consuma_biglietto(&b, "tc620-magazzino"),
            None,
            "una volta sola"
        );
    }

    #[test]
    fn la_sessione_vale_solo_per_il_suo_pannello() {
        let id = apri_sessione(
            "tc620-magazzino",
            Apertura::dal_cloud("mauro@example.com", None),
        );
        assert_eq!(
            sessione(&id, "tc620-magazzino")
                .map(|a| a.utente)
                .as_deref(),
            Some("mauro@example.com")
        );
        assert_eq!(sessione(&id, "wp630"), None);
        assert_eq!(sessione("inventato", "tc620-magazzino"), None);
    }

    #[test]
    fn il_cookie_si_legge_fra_gli_altri_e_si_posa_ristretto() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            "altro=1; sws_schermo=abc123; terzo=x".parse().unwrap(),
        );
        assert_eq!(cookie_di(&h).as_deref(), Some("abc123"));
        assert_eq!(cookie_di(&HeaderMap::new()), None);
        let c = posa_cookie(PREFISSO_SCHERMO, "tc620-magazzino", "abc");
        for pezzo in [
            "sws_schermo=abc",
            "Path=/screen/tc620-magazzino/",
            "HttpOnly",
            "Secure",
            "SameSite=Strict",
        ] {
            assert!(c.contains(pezzo), "{c} senza {pezzo}");
        }
        // Host-only (phase L5): with the screens on their own host, the
        // main host of the gateway never gets this cookie.
        assert!(!c.to_ascii_lowercase().contains("domain"), "{c}");
    }

    /// Il pannello gira alla propria pagina operatore una GET e un websocket:
    /// i tag dal vivo dello schermo remoto passano di qui.
    #[tokio::test]
    async fn la_pagina_operatore_risponde_attraverso_il_giro() {
        use axum::extract::ws::{Message, WebSocketUpgrade};
        use futures_util::{SinkExt as _, StreamExt as _};

        // La «pagina operatore»: una pagina e un'eco websocket.
        let pagina = axum::Router::new()
            .route("/", axum::routing::get(|| async { "pagina operatore" }))
            .route(
                "/ws/tags",
                axum::routing::get(|ws: WebSocketUpgrade| async move {
                    ws.on_upgrade(|mut s| async move {
                        while let Some(Ok(Message::Text(t))) = s.recv().await {
                            let _ = s.send(Message::Text(format!("tag: {t}"))).await;
                        }
                    })
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta_pagina = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, pagina).await.unwrap() });

        // Il giro del pannello, senza la firma (la verifica `dal_gateway`).
        let giro = axum::Router::new().fallback(move |req: Request<Body>| async move {
            let p = percorso_della_pagina(req.uri().path());
            verso_la_pagina(porta_pagina, false, &p, "", req)
                .await
                .unwrap()
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta_giro = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, giro).await.unwrap() });

        let testo = reqwest::get(format!("http://127.0.0.1:{porta_giro}/schermo/"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(testo, "pagina operatore");

        let (mut ws, _) = tokio_tungstenite::connect_async(format!(
            "ws://127.0.0.1:{porta_giro}/schermo/ws/tags"
        ))
        .await
        .expect("upgrade attraverso il giro");
        use tokio_tungstenite::tungstenite::Message as T;
        ws.send(T::Text("caldaia".into())).await.unwrap();
        let r = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("entro 5 s")
            .unwrap()
            .unwrap();
        assert_eq!(r.into_text().unwrap(), "tag: caldaia");
    }

    /// Phase L2: what `dal_gateway` passes to the viewer. The signed identity
    /// goes on with the internal secret; a changed role, or a secret written
    /// by the caller, does not; the gateway's signatures and the cookie stop.
    #[test]
    fn verso_il_viewer_passa_solo_l_identita_firmata() {
        use crate::control_panel::{
            REMOTE_ROLE_HEADER, REMOTE_SCREEN_HEADER, REMOTE_SECRET_HEADER,
            REMOTE_SIGNATURE_HEADER, REMOTE_USER_HEADER,
        };
        let d = tempfile::tempdir().unwrap();
        let a = crate::abbinamento::Abbinamento::apri(d.path(), true);
        let token = "token-del-pannello-lungo";
        a.imposta_tunnel("tc620", token).unwrap();
        let firma = crate::abbinamento::firma_identita(
            token,
            "mauro@example.com",
            hmi_auth::Role::Operator,
        );
        let dal_gateway = |ruolo: &str| {
            let mut h = HeaderMap::new();
            h.insert(
                INTESTAZIONE_GATEWAY,
                crate::abbinamento::firma_gateway(token).parse().unwrap(),
            );
            h.insert(header::COOKIE, "sws_schermo=abc".parse().unwrap());
            h.insert(REMOTE_USER_HEADER, "mauro@example.com".parse().unwrap());
            h.insert(REMOTE_ROLE_HEADER, ruolo.parse().unwrap());
            h.insert(REMOTE_SIGNATURE_HEADER, firma.parse().unwrap());
            h.insert(REMOTE_SECRET_HEADER, "scritto-dal-browser".parse().unwrap());
            h
        };
        let testo = |h: &HeaderMap, n: &str| h.get(n).map(|v| v.to_str().unwrap().to_string());

        let mut h = dal_gateway("Operator");
        verso_il_viewer(&a, &mut h);
        assert_eq!(
            testo(&h, REMOTE_USER_HEADER).as_deref(),
            Some("mauro@example.com")
        );
        assert_eq!(testo(&h, REMOTE_ROLE_HEADER).as_deref(), Some("Operator"));
        assert_eq!(testo(&h, REMOTE_SCREEN_HEADER).as_deref(), Some("1"));
        assert_eq!(
            testo(&h, REMOTE_SECRET_HEADER).as_deref(),
            Some(segreto_interno()),
            "the secret of this process, not the caller's"
        );
        for tolta in [INTESTAZIONE_GATEWAY, REMOTE_SIGNATURE_HEADER, "cookie"] {
            assert!(!h.contains_key(tolta), "{tolta} stops at the panel");
        }

        let mut h = dal_gateway("Admin");
        verso_il_viewer(&a, &mut h);
        assert!(
            !h.contains_key(REMOTE_USER_HEADER),
            "a changed role: nobody"
        );
        assert!(!h.contains_key(REMOTE_ROLE_HEADER));
        assert!(
            h.contains_key(REMOTE_SCREEN_HEADER),
            "still the remote screen"
        );
        assert_eq!(
            testo(&h, REMOTE_SECRET_HEADER).as_deref(),
            Some(segreto_interno())
        );
    }

    #[test]
    fn il_segreto_interno_e_lungo_e_fisso_nel_processo() {
        let s = segreto_interno();
        assert_eq!(s.len(), 64);
        assert!(s.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(s.chars().any(|c| c != '0'));
        assert_eq!(s, segreto_interno());
    }

    #[test]
    fn il_biglietto_si_trova_nella_query() {
        assert_eq!(
            biglietto_nella_query(Some("biglietto=xyz")).as_deref(),
            Some("xyz")
        );
        assert_eq!(
            biglietto_nella_query(Some("a=1&biglietto=xyz")).as_deref(),
            Some("xyz")
        );
        assert_eq!(biglietto_nella_query(Some("a=1")), None);
        assert_eq!(biglietto_nella_query(None), None);
    }

    /// Phase L3: the attempt limit of the link, per address. Ten failures in
    /// the window, then a wait until the window ends; an entry starts again
    /// from zero, and another address is not touched.
    #[test]
    fn i_tentativi_del_link_hanno_un_tetto_per_indirizzo() {
        let t = Tentativi::nuovi();
        let a: std::net::IpAddr = "203.0.113.7".parse().unwrap();
        let b: std::net::IpAddr = "203.0.113.8".parse().unwrap();
        let ora = Instant::now();
        for _ in 0..TENTATIVI_MAX {
            assert!(t.ammesso(a, ora).is_ok());
            t.fallito(a, ora);
        }
        let attesa = t.ammesso(a, ora).unwrap_err();
        assert!(attesa > Duration::from_secs(60), "{attesa:?}");
        assert!(t.ammesso(b, ora).is_ok(), "another address is free");
        // After the window it listens again.
        assert!(t
            .ammesso(a, ora + FINESTRA_TENTATIVI + Duration::from_secs(1))
            .is_ok());
        // An entry clears the count.
        t.riuscito(a);
        assert!(t.ammesso(a, ora).is_ok());
    }

    /// An IPv6 client counts by its /64: changing the last 64 bits does not
    /// give new attempts. IPv4 and IPv4-mapped addresses count as they are.
    #[test]
    fn i_tentativi_contano_ipv6_per_rete_64() {
        let a: std::net::IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let b: std::net::IpAddr = "2001:db8:1:2:bbbb::7".parse().unwrap();
        let c: std::net::IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert_eq!(chiave_dei_tentativi(a), chiave_dei_tentativi(b));
        assert_ne!(chiave_dei_tentativi(a), chiave_dei_tentativi(c));
        let v4: std::net::IpAddr = "203.0.113.7".parse().unwrap();
        assert_eq!(chiave_dei_tentativi(v4), v4);
        let mapped: std::net::IpAddr = "::ffff:203.0.113.7".parse().unwrap();
        assert_eq!(chiave_dei_tentativi(mapped), v4);
        let t = Tentativi::nuovi();
        let ora = Instant::now();
        for i in 0..TENTATIVI_MAX {
            let ip: std::net::IpAddr = format!("2001:db8:1:2::{:x}", i + 1).parse().unwrap();
            t.fallito(chiave_dei_tentativi(ip), ora);
        }
        assert!(t.ammesso(chiave_dei_tentativi(b), ora).is_err());
        assert!(t.ammesso(chiave_dei_tentativi(c), ora).is_ok());
    }

    #[test]
    fn la_risposta_del_pannello_al_login_del_link() {
        let ok =
            br#"{"token":"t1","username":"remoto","role":"Operator","must_change_password":false}"#;
        assert_eq!(
            leggi_risposta(StatusCode::OK, true, ok),
            Risposta::Entrato {
                token: "t1".into(),
                utente: "remoto".into()
            }
        );
        // Without the mark of the rule «from outside»: an older panel.
        assert_eq!(
            leggi_risposta(StatusCode::OK, false, ok),
            Risposta::PannelloVecchio {
                token: Some("t1".into())
            }
        );
        assert_eq!(
            leggi_risposta(
                StatusCode::OK,
                true,
                br#"{"token":"t2","username":"x","must_change_password":true}"#
            ),
            Risposta::CambioPassword { token: "t2".into() }
        );
        assert_eq!(
            leggi_risposta(
                StatusCode::FORBIDDEN,
                false,
                br#"{"error":"accesso_remoto_negato"}"#
            ),
            Risposta::Rifiuto(StatusCode::FORBIDDEN, crate::router::ACCESSO_REMOTO_NEGATO)
        );
        assert_eq!(
            leggi_risposta(StatusCode::UNAUTHORIZED, false, b""),
            Risposta::Rifiuto(StatusCode::UNAUTHORIZED, "credenziali")
        );
        assert_eq!(
            leggi_risposta(StatusCode::NOT_FOUND, false, b""),
            Risposta::PannelloVecchio { token: None }
        );
        assert!(matches!(
            leggi_risposta(StatusCode::FORBIDDEN, false, b"forbidden"),
            Risposta::Rifiuto(StatusCode::BAD_GATEWAY, _)
        ));
    }

    #[test]
    fn il_token_del_pannello_si_aggiunge_solo_senza_credenziali() {
        let con = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::AUTHORIZATION, v.parse().unwrap());
            h
        };
        assert!(senza_credenziali(&HeaderMap::new()));
        assert!(senza_credenziali(&con("Bearer no-auth")));
        assert!(!senza_credenziali(&con("Bearer token-vero")));
        let mut pagina = HeaderMap::new();
        pagina.insert("sec-fetch-mode", "navigate".parse().unwrap());
        assert!(e_una_pagina(&pagina));
        let mut api = HeaderMap::new();
        api.insert("sec-fetch-mode", "cors".parse().unwrap());
        api.insert(header::ACCEPT, "text/html".parse().unwrap());
        assert!(!e_una_pagina(&api));
        assert!(!e_una_pagina(&HeaderMap::new()));
    }

    /// A gateway with a paired panel and a fake panel behind its tunnel: the
    /// management port answers the login of the link as a panel of phase L3
    /// would, and echoes the `Authorization` it receives.
    async fn gateway_con_pannello(
        dir: &std::path::Path,
    ) -> (AppState, std::sync::Arc<Mutex<Vec<String>>>) {
        gateway_con_pannello_su(dir, None).await
    }

    /// The same gateway, with the screens on `schermo_host` (phase L5) and
    /// `https://sws.example.net` as its public address.
    async fn gateway_con_pannello_su(
        dir: &std::path::Path,
        schermo_host: Option<&str>,
    ) -> (AppState, std::sync::Arc<Mutex<Vec<String>>>) {
        gateway_con_pannello_come(dir, schermo_host, "tc620", true).await
    }

    /// The same gateway with a panel named `nome`. `pagina_nuova`: the panel
    /// marks its answers with [`INTESTAZIONE_PAGINA_NUOVA`], like a panel of
    /// 2.28.0-dev.53 (phase D8); without it, like dev.52 and older. The
    /// set of old pages is global: a test with an old panel uses a name of
    /// its own.
    async fn gateway_con_pannello_come(
        dir: &std::path::Path,
        schermo_host: Option<&str>,
        nome: &str,
        pagina_nuova: bool,
    ) -> (AppState, std::sync::Arc<Mutex<Vec<String>>>) {
        use axum::routing::{any, get, post};
        use tokio_util::compat::TokioAsyncReadCompatExt as _;

        let regia = crate::gateway::progetti::Regia::nuova(
            crate::gateway::podman::Podman::nuovo(dir.join("podman.sock")),
            "immagine-di-prova",
            dir,
            crate::gateway::progetti::ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )
        .with_approval_notice(None, Some("https://sws.example.net".into()))
        .con_schermo_host(schermo_host.map(str::to_string));
        let (_, _, s) =
            crate::router::build_di_prova(dir, None, Some(std::sync::Arc::new(regia))).await;
        let abbinati = s.pannelli_abbinati.clone().unwrap();
        let (p, _) = abbinati
            .prepara(
                "segretolungoabbastanza0123",
                "seriale:L3",
                "-",
                Some(nome),
                "x",
                &[],
            )
            .unwrap();
        abbinati.salva(p).unwrap();

        let usciti = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
        let registro = usciti.clone();
        let pannello = axum::Router::new()
            .route(
                "/schermo/api/auth/login",
                post(|h: HeaderMap, corpo: String| async move {
                    assert!(h.contains_key(INTESTAZIONE_GATEWAY), "signed");
                    assert!(
                        !h.contains_key(crate::control_panel::REMOTE_USER_HEADER),
                        "no cloud user on the link of a panel user"
                    );
                    let v: serde_json::Value = serde_json::from_str(&corpo).unwrap();
                    let utente = v["username"].as_str().unwrap().to_string();
                    let entra = serde_json::json!({
                        "token": format!("tok-{utente}"),
                        "username": utente,
                        "role": "Operator",
                        "must_change_password": false,
                    });
                    match (utente.as_str(), v["password"].as_str()) {
                        (_, Some(p)) if p != "giusta" => StatusCode::UNAUTHORIZED.into_response(),
                        // The panel's own lockout of a user.
                        ("bloccato", _) => {
                            (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "60")])
                                .into_response()
                        }
                        // A panel that does not know the login of the link.
                        ("antico", _) => StatusCode::NOT_FOUND.into_response(),
                        ("remoto", _) => ([(INTESTAZIONE_ACCESSO_REMOTO, "1")], axum::Json(entra))
                            .into_response(),
                        ("vecchio", _) => axum::Json(entra).into_response(),
                        _ => (
                            StatusCode::FORBIDDEN,
                            axum::Json(serde_json::json!({"error": "accesso_remoto_negato"})),
                        )
                            .into_response(),
                    }
                }),
            )
            .route(
                "/schermo/api/auth/logout",
                post(move |h: HeaderMap| async move {
                    let t = h
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    registro.lock().unwrap().push(t);
                    StatusCode::NO_CONTENT
                }),
            )
            // The page of the screen, at the root of the path in the tunnel.
            .route("/schermo/", get(|| async { "pagina" }))
            // `eco/…` answers with the path and query the panel received
            // (phase D8); the rest with the `Authorization` it received.
            .route(
                "/schermo/*resto",
                any(|uri: axum::http::Uri, h: HeaderMap| async move {
                    if uri.path().starts_with("/schermo/eco/") {
                        return format!("eco {}", uri.path_and_query().map_or("", |p| p.as_str()));
                    }
                    h.get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("nessuna")
                        .to_string()
                }),
            )
            .layer(axum::middleware::map_response(
                move |mut r: Response| async move {
                    if pagina_nuova {
                        r.headers_mut().insert(
                            INTESTAZIONE_PAGINA_NUOVA,
                            axum::http::HeaderValue::from_static("1"),
                        );
                    }
                    r
                },
            ));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let porta = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, pannello).await.unwrap() });

        let (a, b) = tokio::io::duplex(256 * 1024);
        let (gw, _) =
            crate::tunnel::multiplex::avvia(a.compat(), crate::tunnel::multiplex::Verso::Chiama);
        let (_lato_pannello, mut in_arrivo) =
            crate::tunnel::multiplex::avvia(b.compat(), crate::tunnel::multiplex::Verso::Risponde);
        tokio::spawn(async move {
            let _tieni = _lato_pannello;
            while let Some(stream) = in_arrivo.recv().await {
                tokio::spawn(crate::tunnel::pannello::gira_alla_porta(
                    stream, porta, false,
                ));
            }
        });
        s.tunnel.as_ref().unwrap().entra(nome, gw).await;
        (s, usciti)
    }

    async fn accedi_dal_link(
        s: &AppState,
        ip: &str,
        pannello: &str,
        utente: &str,
        password: &str,
    ) -> (StatusCode, serde_json::Value) {
        accedi_dal_link_con(s, ip, pannello, utente, password, None).await
    }

    /// The same login, with the cloud session the page may send.
    async fn accedi_dal_link_con(
        s: &AppState,
        ip: &str,
        pannello: &str,
        utente: &str,
        password: &str,
        gettone: Option<&str>,
    ) -> (StatusCode, serde_json::Value) {
        let r = risposta_del_link(s, ip, pannello, utente, password, gettone).await;
        let stato = r.status();
        let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        (
            stato,
            serde_json::from_slice(&corpo).unwrap_or(serde_json::Value::Null),
        )
    }

    /// The whole answer of the link's panel login, headers included.
    async fn risposta_del_link(
        s: &AppState,
        ip: &str,
        pannello: &str,
        utente: &str,
        password: &str,
        gettone: Option<&str>,
    ) -> Response {
        let mut b = Request::builder()
            .method("POST")
            .uri(format!("/api/pannelli/{pannello}/schermo/accesso"))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(g) = gettone {
            b = b.header(header::AUTHORIZATION, format!("Bearer {g}"));
        }
        let mut req = b
            .body(Body::from(
                serde_json::json!({"username": utente, "password": password}).to_string(),
            ))
            .unwrap();
        req.extensions_mut()
            .insert(std::net::SocketAddr::new(ip.parse().unwrap(), 40000));
        accesso(State(s.clone()), Path(pannello.to_string()), req).await
    }

    /// Phase L3: «Sign in with a user of the panel» from the link. A user with
    /// «Remote access» gets the address of the screen, and the screen goes to
    /// the panel with that user's session; a user without it is refused, and
    /// an older panel opens nothing.
    #[tokio::test]
    async fn il_login_del_pannello_dal_link_apre_lo_schermo() {
        let dir = tempfile::tempdir().unwrap();
        let (s, usciti) = gateway_con_pannello(dir.path()).await;
        let ip = "198.51.100.31";

        let (st, v) = accedi_dal_link(&s, ip, "tc620", "remoto", "giusta").await;
        assert_eq!(st, StatusCode::OK, "{v}");
        let url = v["url"].as_str().unwrap().to_string();
        let codice = url
            .strip_prefix("/screen/tc620/?biglietto=")
            .expect("the address of the screen, with the ticket");
        let aperta = consuma_biglietto(codice, "tc620").unwrap();
        assert_eq!(aperta.utente, "pannello:remoto");
        assert_eq!(aperta.gettone, None, "no cloud session");
        assert_eq!(aperta.token_pannello.as_deref(), Some("tok-remoto"));

        // The screen with that session: the gateway gives the panel the
        // user's token, unless the browser has a session of its own.
        let id = apri_sessione("tc620", aperta);
        let chiedi = |auth: Option<&'static str>| {
            let s = s.clone();
            let id = id.clone();
            async move {
                let mut b = Request::builder()
                    .uri("/screen/tc620/api/auth/whoami")
                    .header(header::COOKIE, format!("{NOME_COOKIE}={id}"));
                if let Some(a) = auth {
                    b = b.header(header::AUTHORIZATION, a);
                }
                let r = schermo(State(s), b.body(Body::empty()).unwrap()).await;
                let st = r.status();
                let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
                (st, String::from_utf8_lossy(&corpo).to_string())
            }
        };
        assert_eq!(
            chiedi(None).await,
            (StatusCode::OK, "Bearer tok-remoto".into())
        );
        assert_eq!(
            chiedi(Some("Bearer no-auth")).await,
            (StatusCode::OK, "Bearer tok-remoto".into()),
            "the viewer's sentinel is no session"
        );
        assert_eq!(
            chiedi(Some("Bearer sua")).await,
            (StatusCode::OK, "Bearer sua".into())
        );

        // A panel older than the rule: nothing opens, and its session closes.
        // The panel accepted the password, so the answer is clear.
        let (st, v) = accedi_dal_link(&s, ip, "tc620", "vecchio", "giusta").await;
        assert_eq!(st, StatusCode::CONFLICT);
        assert_eq!(v["error"], "pannello_da_aggiornare");
        assert_eq!(
            *usciti.lock().unwrap(),
            vec!["Bearer tok-vecchio".to_string()]
        );
    }

    /// Decision 13 of 18-12-2026 (phase D7): without a cloud session every
    /// refusal of the link's panel login is the same 401 with the same body,
    /// so nobody learns which panel names exist. The audit keeps the real
    /// reason of a refusal of the panel.
    #[tokio::test]
    async fn senza_sessione_cloud_il_rifiuto_e_uno_solo() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        let ip = "198.51.100.35";
        let generica = |(st, v): (StatusCode, serde_json::Value), caso: &str| {
            assert_eq!(st, StatusCode::UNAUTHORIZED, "{caso}: {v}");
            assert_eq!(
                v,
                serde_json::json!({
                    "error": NON_RAGGIUNGIBILE_O_CREDENZIALI,
                    "detail": "pannello non raggiungibile o credenziali errate",
                }),
                "{caso}"
            );
        };

        // Refused credentials, and a user without «Remote access».
        generica(
            accedi_dal_link(&s, ip, "tc620", "remoto", "sbagliata").await,
            "credenziali",
        );
        generica(
            accedi_dal_link(&s, ip, "tc620", "op", "giusta").await,
            "senza accesso remoto",
        );
        // The audit is written by a task of its own: wait for the row.
        let mut riga = None;
        for _ in 0..50 {
            let testo = std::fs::read_to_string(dir.path().join("audit.jsonl")).unwrap_or_default();
            riga = testo
                .lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find(|v| v["action"] == "pannello.schermo_negato");
            if riga.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let riga = riga.expect("a pannello.schermo_negato row in the audit");
        assert_eq!(riga["actor"], "pannello:op");
        assert_eq!(
            riga["detail"]["motivo"],
            crate::router::ACCESSO_REMOTO_NEGATO,
            "the audit keeps the real reason"
        );
        // The viewer's sentinel is no session.
        generica(
            accedi_dal_link_con(&s, ip, "tc620", "op", "giusta", Some("no-auth")).await,
            "sentinella",
        );
        // An invented token is no session either.
        generica(
            accedi_dal_link_con(&s, ip, "tc620", "op", "giusta", Some("inventato")).await,
            "gettone inventato",
        );
        // An unknown panel.
        generica(
            accedi_dal_link(&s, ip, "altro", "remoto", "giusta").await,
            "pannello sconosciuto",
        );
        // The screen turned off in the console.
        let abbinati = s.pannelli_abbinati.clone().unwrap();
        abbinati.imposta_schermo("tc620", false).unwrap();
        generica(
            accedi_dal_link(&s, ip, "tc620", "remoto", "giusta").await,
            "schermo spento",
        );
        abbinati.imposta_schermo("tc620", true).unwrap();
        // A panel not connected.
        s.tunnel.as_ref().unwrap().stacca("tc620").await;
        generica(
            accedi_dal_link(&s, ip, "tc620", "remoto", "giusta").await,
            "non collegato",
        );
    }

    /// Decision 13, the two answers only a real panel gives: its own lockout
    /// of a user (429 with `Retry-After`) and the 404 of a panel that does not
    /// know the login of the link. Without a cloud session they are the one
    /// answer too, with no `Retry-After` that would say the panel exists.
    #[tokio::test]
    async fn il_blocco_e_il_pannello_antico_restano_generici() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        let ip = "198.51.100.37";
        let generica = serde_json::json!({
            "error": NON_RAGGIUNGIBILE_O_CREDENZIALI,
            "detail": "pannello non raggiungibile o credenziali errate",
        });
        for utente in ["bloccato", "antico"] {
            let r = risposta_del_link(&s, ip, "tc620", utente, "giusta", None).await;
            assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{utente}");
            assert!(
                !r.headers().contains_key(header::RETRY_AFTER),
                "{utente}: no Retry-After"
            );
            let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
            let v: serde_json::Value = serde_json::from_slice(&corpo).unwrap();
            assert_eq!(v, generica, "{utente}");
        }
    }

    /// After a cloud login the clear answers stay: a cloud user who may talk
    /// to the panel learns why it does not open.
    #[tokio::test]
    async fn con_la_sessione_cloud_i_rifiuti_restano_chiari() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        s.auth
            .create_user(hmi_auth::CreateUser {
                username: "mauro".into(),
                password: "a-password-1".into(),
                role: hmi_auth::Role::Admin,
                must_change_password: false,
                allowed_zones: vec![],
                display_name: None,
                remote_access: false,
            })
            .await
            .unwrap();
        let gettone = s
            .auth
            .login(&hmi_auth::Credentials {
                username: "mauro".into(),
                password: "a-password-1".into(),
            })
            .await
            .unwrap()
            .token;
        let g = Some(gettone.as_str());
        let ip = "198.51.100.36";

        let (st, v) = accedi_dal_link_con(&s, ip, "tc620", "op", "giusta", g).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        assert_eq!(v["error"], crate::router::ACCESSO_REMOTO_NEGATO);
        let (st, v) = accedi_dal_link_con(&s, ip, "tc620", "remoto", "sbagliata", g).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        assert_eq!(v["error"], "credenziali");
        // The panel's lockout, with its wait.
        let r = risposta_del_link(&s, ip, "tc620", "bloccato", "giusta", g).await;
        assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(r.headers()[header::RETRY_AFTER], "60");
        // A panel the session may not talk to (here: no such panel) gets the
        // one answer: a session of another company learns nothing more.
        let (st, v) = accedi_dal_link_con(&s, ip, "altro", "remoto", "giusta", g).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        assert_eq!(v["error"], NON_RAGGIUNGIBILE_O_CREDENZIALI);
        let abbinati = s.pannelli_abbinati.clone().unwrap();
        abbinati.imposta_schermo("tc620", false).unwrap();
        let (st, v) = accedi_dal_link_con(&s, ip, "tc620", "remoto", "giusta", g).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        assert_eq!(v["error"], "schermo_spento");
        abbinati.imposta_schermo("tc620", true).unwrap();
        s.tunnel.as_ref().unwrap().stacca("tc620").await;
        let (st, v) = accedi_dal_link_con(&s, ip, "tc620", "remoto", "giusta", g).await;
        assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(v["error"], "non_collegato");
    }

    /// 21-12-2026 (plx800 without network): a panel out of the tunnel answers
    /// 503 with the code `panel_offline` on the ticket, on `/dev/` and on the
    /// screen. Before, a bare 503 that the IDE read as «No active project».
    #[tokio::test]
    async fn an_offline_panel_answers_panel_offline() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        s.tunnel.as_ref().unwrap().stacca("tc620").await;
        let chi = AuthUser {
            username: "mauro".into(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: true,
        };
        let con_chi = |uri: &str| {
            let mut r = Request::builder()
                .method("POST")
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            r.extensions_mut().insert(chi.clone());
            r
        };
        async fn codice(r: Response) -> (StatusCode, serde_json::Value) {
            let st = r.status();
            let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
            (st, serde_json::from_slice(&corpo).unwrap())
        }
        let controlla = |(st, v): (StatusCode, serde_json::Value)| {
            assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(v["code"], crate::tunnel::gateway::PANEL_OFFLINE);
            assert_eq!(v["error"], crate::tunnel::gateway::PANEL_OFFLINE);
            assert_eq!(v["panel"], "tc620");
            // The old text stays, for an IDE that reads only that.
            assert!(v["detail"].as_str().unwrap().contains("non è collegato"));
        };

        let r = biglietto(
            State(s.clone()),
            Path("tc620".into()),
            con_chi("/api/pannelli/tc620/schermo"),
        )
        .await;
        controlla(codice(r).await);

        let r = crate::tunnel::gateway::inoltra(
            State(s.clone()),
            Path(("tc620".into(), "api/project".into())),
            con_chi("/dev/tc620/api/project"),
        )
        .await;
        controlla(codice(r).await);

        let id = apri_sessione(
            "tc620",
            Apertura::dal_pannello("remoto", "tok-remoto".into()),
        );
        let r = schermo(
            State(s.clone()),
            con_cookie("/screen/tc620/api/project", &id),
        )
        .await;
        controlla(codice(r).await);
        // The page itself, opened by the browser: the line to read stays.
        let mut pagina = con_cookie("/screen/tc620/", &id);
        pagina
            .headers_mut()
            .insert("sec-fetch-mode", "navigate".parse().unwrap());
        let r = schermo(State(s), pagina).await;
        assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(testo(r).await, "il pannello «tc620» non è collegato");
    }

    /// The limit per address, through the handler: ten failures, then 429
    /// with `Retry-After`, before anything reaches a panel.
    #[tokio::test]
    async fn il_link_si_ferma_dopo_troppi_tentativi() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        let ip = "198.51.100.32";
        for _ in 0..TENTATIVI_MAX {
            let (st, _) = accedi_dal_link(&s, ip, "tc620", "remoto", "sbagliata").await;
            assert_eq!(st, StatusCode::UNAUTHORIZED);
        }
        let (st, v) = accedi_dal_link(&s, ip, "tc620", "remoto", "giusta").await;
        assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(v["error"], "troppi_tentativi");
        // Another address still gets in.
        let (st, _) = accedi_dal_link(&s, "198.51.100.33", "tc620", "remoto", "giusta").await;
        assert_eq!(st, StatusCode::OK);
    }

    /// Only a JSON body: a `text/plain` POST, which another site can send
    /// without a preflight, reaches no panel.
    #[tokio::test]
    async fn il_login_del_link_vuole_un_corpo_json() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        for tipo in [
            None,
            Some("text/plain"),
            Some("application/x-www-form-urlencoded"),
        ] {
            let mut b = Request::builder()
                .method("POST")
                .uri("/api/pannelli/tc620/schermo/accesso");
            if let Some(t) = tipo {
                b = b.header(header::CONTENT_TYPE, t);
            }
            let mut req = b
                .body(Body::from(
                    serde_json::json!({"username": "remoto", "password": "giusta"}).to_string(),
                ))
                .unwrap();
            req.extensions_mut().insert(std::net::SocketAddr::new(
                "198.51.100.34".parse().unwrap(),
                40000,
            ));
            let r = accesso(State(s.clone()), Path("tc620".into()), req).await;
            assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE, "{tipo:?}");
        }
        let mut h = HeaderMap::new();
        h.insert(
            header::CONTENT_TYPE,
            "application/json; charset=utf-8".parse().unwrap(),
        );
        assert!(corpo_json(&h));
    }

    // ── Phase L5: the screens on a host of their own ────────────────────────

    #[test]
    fn il_host_dello_schermo_si_scrive_solo_come_nome() {
        for (valore, atteso) in [
            ("", None),
            ("  ", None),
            ("hmi.sws.soligo.net", Some("hmi.sws.soligo.net")),
            ("Hmi.SWS.soligo.net", Some("hmi.sws.soligo.net")),
            ("https://hmi.sws.soligo.net/", Some("hmi.sws.soligo.net")),
            ("hmi.sws.soligo.net.", Some("hmi.sws.soligo.net")),
            ("hmi.localhost:8460", Some("hmi.localhost:8460")),
            // The port of https itself: a browser never sends it in `Host`.
            ("hmi.sws.soligo.net:443", Some("hmi.sws.soligo.net")),
            (
                "https://hmi.sws.soligo.net:443/",
                Some("hmi.sws.soligo.net"),
            ),
        ] {
            assert_eq!(
                host_dello_schermo(valore),
                Ok(atteso.map(str::to_string)),
                "{valore:?}"
            );
        }
        for cattivo in [
            "http://hmi.sws.soligo.net",
            "hmi.sws.soligo.net/schermo",
            "utente@hmi.sws.soligo.net",
            "hmi.sws.soligo.net:0",
            "hmi.sws.soligo.net:99999",
            "hmi..soligo.net",
            "-hmi.soligo.net",
            "[::1]",
            "hmi sws",
            "hmi.sws.soligo.net\r\nX: y",
        ] {
            assert!(host_dello_schermo(cattivo).is_err(), "{cattivo:?}");
        }
    }

    #[test]
    fn solo_i_percorsi_con_un_pannello_sono_dello_schermo() {
        for si in [
            "/screen/tc620",
            "/screen/tc620/",
            "/screen/tc620/api/x",
            // The old public path (phase D8): answered on the screens' host
            // too, with its 308.
            "/schermo/tc620",
            "/schermo/tc620/",
            "/schermo/tc620/api/x",
        ] {
            assert!(percorso_dello_schermo(si), "{si}");
        }
        for no in [
            "/",
            "/schermo",
            "/schermo/",
            "/schermo//x",
            "/schermofinto",
            "/screen",
            "/screen/",
            "/screen//x",
            "/screenfinto",
            "/open/tc620",
            "/p/a/b",
        ] {
            assert!(!percorso_dello_schermo(no), "{no}");
        }
    }

    #[test]
    fn il_host_della_richiesta_si_confronta_senza_porta() {
        assert!(sullo_host("hmi.sws.soligo.net", "hmi.sws.soligo.net"));
        assert!(sullo_host("Hmi.SWS.soligo.net:443", "hmi.sws.soligo.net"));
        assert!(sullo_host("hmi.sws.soligo.net.", "hmi.sws.soligo.net"));
        assert!(!sullo_host("sws.soligo.net", "hmi.sws.soligo.net"));
        assert!(!sullo_host("hmi.sws.soligo.net.evil", "hmi.sws.soligo.net"));
        assert!(!sullo_host("[::1]:8444", "hmi.sws.soligo.net"));
        // A configured port must match.
        assert!(sullo_host("hmi.localhost:8460", "hmi.localhost:8460"));
        assert!(!sullo_host("hmi.localhost:8461", "hmi.localhost:8460"));
        assert!(!sullo_host("hmi.localhost", "hmi.localhost:8460"));

        let mut h = HeaderMap::new();
        h.insert(header::HOST, "Hmi.example.net:443".parse().unwrap());
        let uri: axum::http::Uri = "/screen/p/".parse().unwrap();
        assert_eq!(
            host_della_richiesta(&h, &uri).as_deref(),
            Some("hmi.example.net:443")
        );
        // HTTP/2: the authority of the address wins over a `Host`.
        let uri: axum::http::Uri = "https://altro.example.net/screen/p/".parse().unwrap();
        assert_eq!(
            host_della_richiesta(&h, &uri).as_deref(),
            Some("altro.example.net")
        );
        // `X-Forwarded-Host` decides nothing.
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-host", "hmi.example.net".parse().unwrap());
        let uri: axum::http::Uri = "/screen/p/".parse().unwrap();
        assert_eq!(host_della_richiesta(&h, &uri), None);
    }

    /// Both paths of the ticket: relative without the option, as before;
    /// absolute on the screens' host with it. Also the ticket of the panel
    /// login of the link.
    #[tokio::test]
    async fn il_biglietto_va_sul_host_dello_schermo_solo_se_configurato() {
        let dir = tempfile::tempdir().unwrap();
        let (senza, _) = gateway_con_pannello(dir.path()).await;
        assert_eq!(
            indirizzo_del_biglietto(&senza, "tc620", "xyz"),
            "/screen/tc620/?biglietto=xyz"
        );
        assert_eq!(
            indirizzo_del_link(&senza, "tc620").as_deref(),
            Some("/open/tc620")
        );

        let dir = tempfile::tempdir().unwrap();
        let (con, _) = gateway_con_pannello_su(dir.path(), Some("hmi.example.net")).await;
        assert_eq!(
            indirizzo_del_biglietto(&con, "tc620", "xyz"),
            "https://hmi.example.net/screen/tc620/?biglietto=xyz"
        );
        assert_eq!(
            indirizzo_del_link(&con, "tc620").as_deref(),
            Some("https://sws.example.net/open/tc620")
        );
        let (st, v) = accedi_dal_link(&con, "198.51.100.41", "tc620", "remoto", "giusta").await;
        assert_eq!(st, StatusCode::OK, "{v}");
        assert!(
            v["url"]
                .as_str()
                .unwrap()
                .starts_with("https://hmi.example.net/screen/tc620/?biglietto="),
            "{v}"
        );
    }

    /// The ticket exchange on the screens' host: the cookie as before, and
    /// for a panel user of the link the browser forgets the screen logins of
    /// that origin. Never for a cloud user, never without the option.
    #[tokio::test]
    async fn lo_scambio_sul_host_dello_schermo_pulisce_solo_per_il_pannello() {
        let scambio = |s: AppState, chi: Apertura| async move {
            let codice = emetti_biglietto("tc620", chi);
            let req = Request::builder()
                .uri(format!("/screen/tc620/?biglietto={codice}"))
                .body(Body::empty())
                .unwrap();
            schermo(State(s), req).await
        };
        let dir = tempfile::tempdir().unwrap();
        let (con, _) = gateway_con_pannello_su(dir.path(), Some("hmi.example.net")).await;
        let r = scambio(con.clone(), Apertura::dal_pannello("remoto", "tok".into())).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(r.headers().get(header::LOCATION).unwrap(), "/screen/tc620/");
        assert!(r.headers().contains_key(header::SET_COOKIE));
        assert_eq!(
            r.headers().get(INTESTAZIONE_PULIZIA).unwrap(),
            "\"storage\""
        );
        let r = scambio(con, Apertura::dal_cloud("mauro@example.net", None)).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert!(!r.headers().contains_key(INTESTAZIONE_PULIZIA));

        let dir = tempfile::tempdir().unwrap();
        let (senza, _) = gateway_con_pannello(dir.path()).await;
        let r = scambio(senza, Apertura::dal_pannello("remoto", "tok".into())).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert!(
            !r.headers().contains_key(INTESTAZIONE_PULIZIA),
            "on the IDE's host it would take the IDE's session"
        );
    }

    /// An expired screen on the screens' host goes back to the link on the
    /// main host; without `--cloud-url` it keeps the 401.
    #[tokio::test]
    async fn lo_schermo_scaduto_torna_al_link_sul_host_principale() {
        let pagina = || {
            Request::builder()
                .uri("/screen/tc620/")
                .header("sec-fetch-mode", "navigate")
                .body(Body::empty())
                .unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let (con, _) = gateway_con_pannello_su(dir.path(), Some("hmi.example.net")).await;
        let r = schermo(State(con), pagina()).await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "https://sws.example.net/open/tc620"
        );

        let dir = tempfile::tempdir().unwrap();
        let regia = crate::gateway::progetti::Regia::nuova(
            crate::gateway::podman::Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            crate::gateway::progetti::ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )
        .con_schermo_host(Some("hmi.example.net".into()));
        let (_, _, senza_url) =
            crate::router::build_di_prova(dir.path(), None, Some(std::sync::Arc::new(regia))).await;
        let r = schermo(State(senza_url), pagina()).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    }

    /// The router of the host (phase L5), on both paths, through a real
    /// server: the `Host` header is the one a browser behind Traefik sends.
    #[tokio::test]
    async fn le_rotte_dello_schermo_rispondono_solo_sul_loro_host() {
        use axum::routing::{any, get};
        async fn servi(s: AppState) -> String {
            let r = axum::Router::new()
                .route("/screen/*resto", any(|| async { "schermo" }))
                .route("/schermo/*resto", any(|| async { "vecchio" }))
                .route("/", get(|| async { "ide" }))
                .route("/api/auth/login", any(|| async { "login" }))
                .layer(axum::middleware::from_fn_with_state(s, per_host));
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let porta = l.local_addr().unwrap().port();
            tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
            format!("http://127.0.0.1:{porta}")
        }
        async fn chiedi(
            base: &str,
            metodo: reqwest::Method,
            host: &str,
            percorso: &str,
        ) -> (u16, Option<String>, String) {
            let c = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let r = c
                .request(metodo, format!("{base}{percorso}"))
                .header("host", host)
                .send()
                .await
                .unwrap();
            let dove = r
                .headers()
                .get("location")
                .map(|v| v.to_str().unwrap().to_string());
            (r.status().as_u16(), dove, r.text().await.unwrap())
        }
        use reqwest::Method as M;

        // Without the option: every host, as before.
        let dir = tempfile::tempdir().unwrap();
        let (senza, _) = gateway_con_pannello(dir.path()).await;
        let base = servi(senza).await;
        for host in ["sws.example.net", "hmi.example.net"] {
            assert_eq!(
                chiedi(&base, M::GET, host, "/screen/tc620/").await.2,
                "schermo"
            );
            assert_eq!(chiedi(&base, M::GET, host, "/").await.2, "ide");
        }

        // With it.
        let dir = tempfile::tempdir().unwrap();
        let (con, _) = gateway_con_pannello_su(dir.path(), Some("hmi.example.net")).await;
        let base = servi(con).await;
        // The main host sends the screen there, with path and query.
        let (st, dove, _) = chiedi(
            &base,
            M::GET,
            "sws.example.net",
            "/screen/tc620/?biglietto=xyz",
        )
        .await;
        assert_eq!(st, 307);
        assert_eq!(
            dove.as_deref(),
            Some("https://hmi.example.net/screen/tc620/?biglietto=xyz")
        );
        // The tunnel host of the same gateway too.
        let (st, _, _) = chiedi(&base, M::GET, "tunnel.example.net", "/screen/tc620").await;
        assert_eq!(st, 307);
        // A saved address on the old path (phase D8) goes to the screens'
        // host as it is: its 308 to `/screen/` comes from there.
        let (st, dove, _) =
            chiedi(&base, M::GET, "sws.example.net", "/schermo/tc620/?pagina=1").await;
        assert_eq!(st, 307);
        assert_eq!(
            dove.as_deref(),
            Some("https://hmi.example.net/schermo/tc620/?pagina=1")
        );
        assert_eq!(
            chiedi(&base, M::GET, "hmi.example.net", "/schermo/tc620/").await,
            (200, None, "vecchio".into())
        );
        // The IDE stays on the main host.
        assert_eq!(chiedi(&base, M::GET, "sws.example.net", "/").await.2, "ide");
        // The screens' host serves the screens, with or without the port.
        for host in ["hmi.example.net", "HMI.example.net:443"] {
            assert_eq!(
                chiedi(&base, M::GET, host, "/screen/tc620/api/project").await,
                (200, None, "schermo".into()),
                "{host}"
            );
        }
        // And nothing else: a page goes to the main host, a call is a 404.
        let (st, dove, _) = chiedi(&base, M::GET, "hmi.example.net", "/login?x=1").await;
        assert_eq!(st, 307);
        assert_eq!(dove.as_deref(), Some("https://sws.example.net/login?x=1"));
        let (st, dove, _) = chiedi(&base, M::POST, "hmi.example.net", "/api/auth/login").await;
        assert_eq!((st, dove), (404, None));
        // Not a screen path: no route answers them, and the IDE's document
        // would load in its place.
        for percorso in [
            "/schermofinto",
            "/schermo",
            "/schermo/",
            "/schermo//x",
            "/screen",
            "/screen/",
            "/screen//x",
            "/open/tc620",
        ] {
            let (st, dove, _) = chiedi(&base, M::GET, "hmi.example.net", percorso).await;
            assert_eq!(st, 307, "{percorso}");
            assert_eq!(
                dove,
                Some(format!("https://sws.example.net{percorso}")),
                "{percorso}"
            );
        }
    }

    /// A request of a screen with the cookie of `id`.
    fn con_cookie(uri: &str, id: &str) -> Request<Body> {
        Request::builder()
            .uri(uri)
            .header(header::COOKIE, format!("{NOME_COOKIE}={id}"))
            .body(Body::empty())
            .unwrap()
    }

    async fn testo(r: Response) -> String {
        let corpo = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        String::from_utf8_lossy(&corpo).to_string()
    }

    /// Phase D8 (decision 15): the public path is `/screen/`, the path in the
    /// tunnel stays `/schermo`. A panel of 2.28.0-dev.52 answers only there,
    /// and a gateway of dev.53 still reaches it.
    #[tokio::test]
    async fn la_rotta_pubblica_nuova_arriva_al_pannello_sul_percorso_vecchio() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        let id = apri_sessione(
            "tc620",
            Apertura::dal_pannello("remoto", "tok-remoto".into()),
        );
        let r = schermo(
            State(s.clone()),
            con_cookie("/screen/tc620/eco/x?y=1&z=2", &id),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(
            !r.headers().contains_key(INTESTAZIONE_PAGINA_NUOVA),
            "the mark stops at the gateway"
        );
        assert_eq!(testo(r).await, "eco /schermo/eco/x?y=1&z=2");
        // The page of a panel that knows `/screen/` is served there.
        let r = schermo(State(s), con_cookie("/screen/tc620/", &id)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(testo(r).await, "pagina");
    }

    /// Phase D8: an address saved on `/schermo/` goes to `/screen/` with a
    /// 308, the rest of the path and the query; an open screen keeps its
    /// session, because the cookie is set again under the new path.
    #[tokio::test]
    async fn il_percorso_vecchio_rimanda_al_nuovo_col_cookie() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello(dir.path()).await;
        let id = apri_sessione(
            "tc620",
            Apertura::dal_pannello("remoto", "tok-remoto".into()),
        );

        let r = schermo_vecchio(
            State(s.clone()),
            con_cookie("/schermo/tc620/api/x?a=1&b=%2F", &id),
        )
        .await;
        assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "/screen/tc620/api/x?a=1&b=%2F"
        );
        assert_eq!(r.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");
        let cookie = r
            .headers()
            .get(header::SET_COOKIE)
            .expect("the cookie under the new path")
            .to_str()
            .unwrap()
            .to_string();
        assert!(cookie.contains(&format!("{NOME_COOKIE}={id};")), "{cookie}");
        assert!(cookie.contains("Path=/screen/tc620/;"), "{cookie}");

        // Without the panel's slash, without a cookie, with a cookie of
        // nobody, with the cookie of another panel: the redirect, no cookie.
        let altro = apri_sessione("altro", Apertura::dal_pannello("r", "t".into()));
        for (uri, id) in [
            ("/schermo/tc620", None),
            ("/schermo/tc620/", Some("inventato")),
            ("/schermo/tc620/", Some(altro.as_str())),
        ] {
            let req = match id {
                Some(id) => con_cookie(uri, id),
                None => Request::builder().uri(uri).body(Body::empty()).unwrap(),
            };
            let r = schermo_vecchio(State(s.clone()), req).await;
            assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT, "{uri}");
            assert_eq!(
                r.headers().get(header::LOCATION).unwrap(),
                &uri.replacen("/schermo/", "/screen/", 1),
                "{uri}"
            );
            assert!(!r.headers().contains_key(header::SET_COOKIE), "{uri}");
        }

        // Through the redirect, the new path opens the screen.
        let r = schermo(State(s), con_cookie("/screen/tc620/eco/y", &id)).await;
        assert_eq!(testo(r).await, "eco /schermo/eco/y");
    }

    /// Phase D8: a panel whose page knows only `/schermo/<panel>/` (no mark
    /// on its answers, 2.28.0-dev.52 and older). From `/screen/` its page
    /// would call the root of the gateway, so it goes back to the old path,
    /// with the session cookie there, and the old path serves it.
    #[tokio::test]
    async fn una_pagina_vecchia_resta_sul_percorso_vecchio() {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = gateway_con_pannello_come(dir.path(), None, "tc-d8-vecchio", false).await;
        let id = apri_sessione(
            "tc-d8-vecchio",
            Apertura::dal_pannello("remoto", "tok-remoto".into()),
        );
        let r = schermo(
            State(s.clone()),
            con_cookie("/screen/tc-d8-vecchio/?x=1", &id),
        )
        .await;
        assert_eq!(r.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            r.headers().get(header::LOCATION).unwrap(),
            "/schermo/tc-d8-vecchio/?x=1"
        );
        let cookie = r
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(cookie.contains("Path=/schermo/tc-d8-vecchio/;"), "{cookie}");

        // The old path now serves that panel, page and calls.
        let r = schermo_vecchio(State(s.clone()), con_cookie("/schermo/tc-d8-vecchio/", &id)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(testo(r).await, "pagina");
        let r = schermo_vecchio(
            State(s.clone()),
            con_cookie("/schermo/tc-d8-vecchio/eco/z", &id),
        )
        .await;
        assert_eq!(testo(r).await, "eco /schermo/eco/z");
        // A call of the page under `/screen/` is not sent back: only the page.
        let r = schermo(
            State(s.clone()),
            con_cookie("/screen/tc-d8-vecchio/eco/w", &id),
        )
        .await;
        assert_eq!(testo(r).await, "eco /schermo/eco/w");

        // Without a valid session of that panel the old path answers as for
        // any name: the same 308, so nobody learns which panels exist or are
        // older than D8 (decision 13).
        let altro = apri_sessione("altro-d8", Apertura::dal_pannello("r", "t".into()));
        for req in [
            Request::builder()
                .uri("/schermo/tc-d8-vecchio/")
                .header("sec-fetch-mode", "navigate")
                .body(Body::empty())
                .unwrap(),
            con_cookie("/schermo/tc-d8-vecchio/eco/z", "inventato"),
            con_cookie("/schermo/tc-d8-vecchio/eco/z", &altro),
        ] {
            let uri = req.uri().to_string();
            let r = schermo_vecchio(State(s.clone()), req).await;
            assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT, "{uri}");
            assert_eq!(
                r.headers().get(header::LOCATION).unwrap(),
                &uri.replacen("/schermo/", "/screen/", 1),
                "{uri}"
            );
            assert!(!r.headers().contains_key(header::SET_COOKIE), "{uri}");
        }
    }

    /// Phase D8: the old link `/apri/<panel>` goes to `/open/<panel>` with a
    /// 308 and the query. The address always stays on this host.
    #[tokio::test]
    async fn il_link_vecchio_rimanda_al_nuovo() {
        for (vecchio, nuovo) in [
            ("/apri/tc620", "/open/tc620"),
            ("/apri/tc620/", "/open/tc620/"),
            ("/apri/tc620?x=1&y=%2F%2F", "/open/tc620?x=1&y=%2F%2F"),
            ("/apri/%2F%2Fevil.example", "/open/%2F%2Fevil.example"),
        ] {
            let r =
                link_vecchio(Request::builder().uri(vecchio).body(Body::empty()).unwrap()).await;
            assert_eq!(r.status(), StatusCode::PERMANENT_REDIRECT, "{vecchio}");
            assert_eq!(
                r.headers().get(header::LOCATION).unwrap(),
                nuovo,
                "{vecchio}"
            );
        }
        let uri = |u: &str| u.parse::<axum::http::Uri>().unwrap();
        for cattivo in ["/apri", "/apri/", "/apri//evil.example", "/aprix/tc620"] {
            assert_eq!(
                al_percorso_nuovo(&uri(cattivo), PERCORSO_LINK_VECCHIO, PERCORSO_LINK),
                None,
                "{cattivo}"
            );
        }
    }

    /// Phase D8: the panel marks every answer of its screen, errors too, so
    /// the gateway never takes a dev.53 panel for an old one.
    #[tokio::test]
    async fn il_pannello_marca_ogni_risposta_dello_schermo() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, s) = crate::router::build_di_prova(dir.path(), None, None).await;
        // No gateway signature: the 404 of a route that is not there, marked.
        let r = dal_gateway(
            State(s),
            Request::builder()
                .uri("/schermo/")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        assert_eq!(r.headers().get(INTESTAZIONE_PAGINA_NUOVA).unwrap(), "1");
    }
}
