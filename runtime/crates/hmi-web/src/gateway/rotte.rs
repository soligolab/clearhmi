//! Le rotte del gateway: `/p/<azienda>/<progetto>/…`.
//!
//! Tre cose succedono qui, e conviene tenerle distinte.
//!
//! **La pagina la serve il gateway.** La richiesta del documento HTML arriva
//! da una navigazione del browser, e una navigazione non porta nessun token:
//! quello vive in `localStorage` e lo aggiunge il codice della pagina, che
//! però non è ancora stato caricato. Quindi il guscio — `index-admin.html`, i
//! documenti delle due finestre staccate e i file in `/assets/` — è pubblico e
//! lo serve il gateway, esattamente come la console. Dentro non c'è niente di
//! privato: è la SPA, uguale per tutti.
//!
//! **I dati li serve il container.** Tutto quello che sta sotto il prefisso e
//! non è il guscio viene rigirato al progetto, e lì il token serve e c'è,
//! perché a chiamare è la SPA.
//!
//! **Il container si accende quando serve.** Se il progetto non è aperto, la
//! prima chiamata lo apre e aspetta. L'alternativa — rispondere «chiuso,
//! riaprilo dalla console» — farebbe fallire ogni ricarica di pagina dopo i
//! venti minuti di fermo, cioè nel caso più normale che ci sia.

use axum::body::Body;
use axum::extract::{ws::WebSocketUpgrade, State};
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::OnceLock;

use super::inoltro;
use super::progetti::{Aperto, Apertura};
use crate::router::{AppState, AuthUser};

/// Il client HTTP verso i container, uno solo per tutto il processo.
///
/// Uno per richiesta vorrebbe dire una connessione TCP nuova ogni volta e il
/// pool buttato via; e `reqwest::Client` è già fatto per essere condiviso.
/// Niente redirezioni automatiche: un 302 del figlio è una risposta che
/// riguarda il browser, non noi, e seguirlo qui la nasconderebbe.
fn cliente() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client HTTP del gateway")
    })
}

/// Il documento della SPA che questo percorso, sotto il prefisso, chiede: il
/// nome del file da prendere in `--www`, o `None` se non è un guscio.
///
/// La radice del progetto (`/p/<azienda>/<progetto>` e la stessa con la barra)
/// è l'IDE; `index-chat.html` e `index-log.html` sono le due finestre staccate
/// (`percorsoFinestra` nella SPA). Nient'altro: un file dentro — `/api/…`,
/// `/ws/…` — non lo è mai.
pub fn guscio_di(resto: &str) -> Option<&'static str> {
    match resto {
        "" | "/" => Some("index-admin.html"),
        "/index-chat.html" => Some("index-chat.html"),
        "/index-log.html" => Some("index-log.html"),
        // The symbol editor in a window of its own (22-11-2026).
        "/index-symbols.html" => Some("index-symbols.html"),
        _ => None,
    }
}

/// The presentation page of the product (07-12-2026): what the gateway shows
/// at `/`, in front of the login. The IDE and its login moved to `/accedi` on
/// that day, and to [`PERCORSO_LOGIN`] with decision 16 of 18-12-2026.
pub const PRESENTAZIONE: &str = "presentazione.html";

/// The IDE document, also served at [`PERCORSO_LOGIN`] (the address to keep
/// as a bookmark).
pub const IDE: &str = "index-admin.html";

/// The public login page of the cloud (decision 16 of 18-12-2026, phase D9):
/// the IDE document, which opens on the login or on the list of projects.
/// From 07-12-2026 to 18-12-2026 the page was `/accedi`: saved bookmarks and
/// the e-mails already sent ("your account is active") carry it, and it
/// answers with a permanent redirect here ([`login_vecchio`]).
pub const PERCORSO_LOGIN: &str = "/login";

/// What `/` serves: the presentation page when the build has it, otherwise
/// the IDE — a build without the page must not leave the cloud with no entry.
pub fn documento_della_radice(presentazione_presente: bool) -> &'static str {
    if presentazione_presente {
        PRESENTAZIONE
    } else {
        IDE
    }
}

/// `GET /` of the gateway.
pub async fn presentazione(State(s): State<AppState>) -> Response {
    let c_e = s
        .www_dir
        .as_ref()
        .is_some_and(|d| d.join(PRESENTAZIONE).is_file());
    guscio(&s, documento_della_radice(c_e)).await
}

/// `GET /login` of the gateway (`/accedi` before decision 16 of 18-12-2026):
/// the IDE, which opens on the login or on the list of projects. Same document
/// that `/` served before 07-12-2026.
///
/// Also `GET /open/:pannello` (`/apri/:pannello` before decision 15 of
/// 18-12-2026, now a 308), the link of a panel's screen (phase L3 of the
/// remote link, 18-12-2026): the document sees the path and shows the page of
/// the link instead of the IDE (`editor/src/admin-main.tsx`).
pub async fn login(State(s): State<AppState>) -> Response {
    guscio(&s, IDE).await
}

/// Where an old address of the login page goes: [`PERCORSO_LOGIN`], with the
/// trailing slash if the old one had it, and the query as it came (for
/// example `?registrati`, which opens the sign-up form). The path is fixed:
/// only the query comes from the request, so the target always stays on this
/// host (never `//other.host`, never a scheme).
fn al_login(uri: &axum::http::Uri) -> String {
    let barra = if uri.path().ends_with('/') { "/" } else { "" };
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!("{PERCORSO_LOGIN}{barra}{query}")
}

/// `GET /accedi[/]` (and `HEAD`): the login page before decision 16 of
/// 18-12-2026, now a 308 to `/login[/]` with the query (phase D9). The browser
/// keeps the `#fragment` (`#pair=…` of a panel's QR code). `no-store`, as the
/// redirects of phase D8: the browser asks again each time, one request more,
/// and the old path stays free to change.
pub async fn login_vecchio(req: Request<Body>) -> Response {
    (
        StatusCode::PERMANENT_REDIRECT,
        [
            (axum::http::header::LOCATION, al_login(req.uri())),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        ],
    )
        .into_response()
}

/// Un documento HTML della SPA, preso dalla cartella `--www` del gateway.
async fn guscio(s: &AppState, nome: &str) -> Response {
    let Some(dir) = s.www_dir.as_ref() else {
        return (
            StatusCode::NOT_FOUND,
            "nessuna SPA servita da questo processo",
        )
            .into_response();
    };
    let file = dir.join(nome);
    match tokio::fs::read(&file).await {
        Ok(b) => (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            b,
        )
            .into_response(),
        Err(e) => {
            tracing::error!(?file, "guscio dell'IDE non leggibile: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "IDE non disponibile").into_response()
        }
    }
}

/// Apre il progetto se non lo è già, con il tetto dell'azienda.
///
/// Il tetto si legge **adesso** e non alla creazione dell'azienda: cambiarlo
/// dalla console deve valere alla prossima apertura, non al prossimo riavvio.
async fn assicura_aperto(s: &AppState, azienda: &str, progetto: &str) -> Result<Aperto, Response> {
    let regia = s
        .regia
        .as_ref()
        .expect("chiamata solo con il gateway acceso");

    // `cartella` vuota = azienda implicita, cioè i progetti in radice.
    // `scheda` è l'azienda, per la sua posta: l'implicita la si cerca dopo,
    // solo se serve.
    let (cartella, tetto, scheda) = if azienda == crate::project_registry::AZIENDA_IMPLICITA {
        (String::new(), None, None)
    } else {
        let aziende = match s.identita.as_ref() {
            Some(i) => i.elenca_aziende().await.unwrap_or_default(),
            None => vec![],
        };
        let trashed = match s.identita.as_ref() {
            Some(i) => i.trashed_companies().await.unwrap_or_default(),
            None => Default::default(),
        };
        match aziende.into_iter().find(|a| a.cartella == azienda) {
            // A company in the trash opens nothing (11-12-2026).
            Some(a) if trashed.contains_key(&a.id) => {
                return Err((StatusCode::GONE, "the company is in the trash").into_response());
            }
            Some(a) => (a.cartella.clone(), a.max_progetti_aperti, Some(a)),
            // L'azienda non c'è più ma la cartella sì: non si inventa un
            // tetto, si rifiuta. Aprire un container per un'azienda che non
            // esiste vuol dire un container che nessuna quota conta.
            None => {
                return Err((StatusCode::NOT_FOUND, "azienda sconosciuta").into_response());
            }
        }
    };

    // La catena progetto → azienda → installazione (10-11-2026): il gateway
    // consegna al container la posta dell'azienda, o quella dell'installazione;
    // quella del progetto la sceglie il progetto. È un `async` che `apri` aspetta
    // solo quando il container nasce: un progetto già aperto non rilegge la
    // posta a ogni richiesta.
    let posta = async {
        // Anche l'implicita è un'azienda della console, e può avere una posta
        // sua: la si cerca qui, solo quando serve.
        let scheda = match scheda {
            Some(a) => Some(a),
            None => match s.identita.as_ref() {
                Some(i) => i
                    .elenca_aziende()
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .find(|a| a.implicita),
                None => None,
            },
        };
        match &scheda {
            Some(a) => crate::amministrazione::posta_per_azienda(s, a).await,
            None => crate::amministrazione::leggi_smtp(s).await,
        }
    };
    // A project in the trash does not open from its address either: the
    // container would open it, because it gets the folder and not the list.
    if crate::trash::is_trashed(&s.projects_root.join(&cartella).join(progetto)) {
        return Err((
            StatusCode::CONFLICT,
            "the project is in the trash: restore it to open it",
        )
            .into_response());
    }
    match regia.apri(azienda, progetto, &cartella, tetto, posta).await {
        Ok(a) => Ok(a),
        // Il messaggio del tetto si legge: dice quanti sono e quanti ne
        // spettano, perché chi lo riceve deve sapere cosa chiudere.
        Err(e @ Apertura::TettoPieno { .. }) => {
            Err((StatusCode::CONFLICT, e.to_string()).into_response())
        }
        // **503 e non 409**: la macchina piena e' transitoria, e lo stato lo
        // deve dire — un 409 inviterebbe chi legge a chiudere qualcosa di
        // suo, e invece i progetti aperti sono di altri. `Retry-After` perche'
        // la risposta giusta e' esattamente «riprova fra un po'».
        Err(e @ Apertura::MacchinaPiena { .. }) => {
            tracing::warn!(azienda, progetto, "apertura rifiutata: {e}");
            Err((
                StatusCode::SERVICE_UNAVAILABLE,
                [(axum::http::header::RETRY_AFTER, "60")],
                e.to_string(),
            )
                .into_response())
        }
        // Si registra anche questo, non solo i guasti di podman: il 16-10-2026
        // un progetto che sul disco c'era tutto dava «elenco vuoto» nell'IDE e
        // **niente** nei log, perche' qui si usciva in silenzio. Mezz'ora di
        // diagnosi per un 404 che bastava scrivere.
        Err(Apertura::NonTrovato) => {
            tracing::warn!(
                azienda,
                progetto,
                "apertura rifiutata: nessuna cartella con questo nome sotto la radice dei progetti"
            );
            Err((StatusCode::NOT_FOUND, "progetto non trovato").into_response())
        }
        Err(Apertura::Podman(m)) => {
            tracing::error!("apertura del progetto {azienda}/{progetto} fallita: {m}");
            Err((StatusCode::BAD_GATEWAY, "il progetto non si apre").into_response())
        }
    }
}

/// `GET|POST|… /p/:azienda/:progetto/*resto`
pub async fn inoltra_al_progetto(
    State(s): State<AppState>,
    ws: Option<WebSocketUpgrade>,
    req: Request<Body>,
) -> Response {
    let percorso = req.uri().path().to_string();
    let Some((azienda, progetto, resto)) = inoltro::separa_prefisso(&percorso) else {
        return (StatusCode::NOT_FOUND, "indirizzo di progetto non valido").into_response();
    };

    if let Some(nome) = guscio_di(&resto) {
        return guscio(&s, nome).await;
    }

    if s.regia.is_none() {
        return (StatusCode::NOT_FOUND, "questo processo non è un gateway").into_response();
    }

    // Chi sei lo ha già deciso `require_auth`, che sta davanti a questa rotta.
    let chi = req.extensions().get::<AuthUser>().cloned();
    let Some(utente) = chi.as_ref().map(|c| c.username.clone()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    // L'autorizzazione è la **stessa** del resto dell'IDE: un progetto di
    // un'altra azienda non esiste (404, non 403). Scrivere qui una seconda
    // regola vorrebbe dire due regole da tenere d'accordo.
    let risolto =
        match crate::projects::risolvi_progetto(&s, chi.as_ref(), &azienda, &progetto).await {
            Ok(p) => p,
            Err(r) => return r,
        };

    // **The space quota, before the container** (18-12-2026): the container
    // has no identity archive, so the gateway is the one place that knows the
    // company and its limit. Only the writes that grow are refused; reads,
    // deletes, the plant and the history go on (`quota.rs`). Before the
    // opening: a refused save does not wake a closed project.
    if crate::quota::scrittura_che_cresce(req.method(), &resto) {
        let crescita = crate::quota::crescita_dichiarata(req.headers());
        if let Some(rifiuto) =
            crate::quota::rifiuta_scrittura_se_piena(&s, &azienda, crescita).await
        {
            return rifiuto;
        }
    }

    let aperto = match assicura_aperto(&s, &azienda, &progetto).await {
        Ok(a) => a,
        Err(r) => return r,
    };
    let regia = s.regia.as_ref().expect("verificata sopra");
    // The secret of this container, not the gateway's: see
    // `ritorno::container_secret`.
    let segreto =
        crate::gateway::ritorno::container_secret(regia.container_key(), &aperto.riferimento);
    // Who is working in this project right now: the AI key of the user is handed
    // to its container only for someone noted here (`ai_keys.rs`).
    crate::ai_keys::forwarded().note(&aperto.riferimento, &utente, std::time::Instant::now());

    if let Some(ws) = ws {
        // Una finestra in più collegata: è questo che tiene acceso il
        // container, e lo scollegamento fa ripartire il timer dei venti
        // minuti. Il WebSocket dei tag resta aperto per tutta la sessione di
        // lavoro, quindi è il segnale giusto — una richiesta HTTP no, perché
        // una pagina ferma non ne fa.
        regia.collegato(&aperto.riferimento).await;
        // An IDE window on the project is an opening (plan
        // 2026-12-13-quattro-semi-in-una-sessione, part 2): the list of the
        // projects sorts by it. The tag WebSocket and not the page: the page
        // comes before the login, the socket only with a session.
        s.known_projects.touch(&risolto.chiave, &risolto.dir).await;
        let poi = s.regia.clone().expect("verificata sopra");
        let riferimento = aperto.riferimento.clone();
        return inoltro::inoltra_ws(
            ws,
            &aperto.indirizzo,
            &segreto,
            &utente,
            &resto,
            req.uri().query(),
            move || {
                tokio::spawn(async move { poi.scollegato(&riferimento).await });
            },
        );
    }

    let risposta =
        inoltro::inoltra_http(cliente(), &aperto.indirizzo, &segreto, &utente, &resto, req).await;
    if risposta
        .headers()
        .contains_key(inoltro::INTESTAZIONE_NON_RAGGIUNTO)
        && !regia.verifica_vivo(&aperto.riferimento).await
    {
        // Il corpo della richiesta è già consumato: non si può ripetere qui.
        // L'IDE riprova da solo (l'impronta del progetto ogni pochi secondi), e
        // quella richiesta trova il progetto chiuso e lo riapre.
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "il progetto si sta riaprendo: riprova fra qualche secondo",
        )
            .into_response();
    }
    risposta
}

#[cfg(test)]
mod tests {
    use super::{al_login, documento_della_radice, guscio_di, IDE, PRESENTAZIONE};

    /// Phase D9 (decision 16): the old login address goes to `/login`, with
    /// the query, and never off this host.
    #[test]
    fn l_indirizzo_vecchio_del_login_va_a_login_con_la_query() {
        let uri = |u: &str| u.parse::<axum::http::Uri>().unwrap();
        for (vecchio, nuovo) in [
            ("/accedi", "/login"),
            ("/accedi/", "/login/"),
            ("/accedi?registrati", "/login?registrati"),
            ("/accedi/?registrati", "/login/?registrati"),
            (
                "/accedi?x=1&y=%2F%2Fevil.example",
                "/login?x=1&y=%2F%2Fevil.example",
            ),
            ("/accedi?//evil.example", "/login?//evil.example"),
        ] {
            assert_eq!(al_login(&uri(vecchio)), nuovo, "{vecchio}");
        }
    }

    #[test]
    fn la_radice_mostra_la_presentazione_se_c_e_altrimenti_l_ide() {
        assert_eq!(documento_della_radice(true), PRESENTAZIONE);
        assert_eq!(documento_della_radice(false), IDE);
    }

    #[test]
    fn il_guscio_e_la_radice_e_le_due_finestre() {
        assert_eq!(guscio_di("/"), Some("index-admin.html"));
        assert_eq!(guscio_di(""), Some("index-admin.html"));
        assert_eq!(guscio_di("/index-chat.html"), Some("index-chat.html"));
        assert_eq!(guscio_di("/index-log.html"), Some("index-log.html"));
        assert_eq!(guscio_di("/index-symbols.html"), Some("index-symbols.html"));
        assert_eq!(guscio_di("/api/project"), None);
        assert_eq!(guscio_di("/ws/tags"), None);
        // Il documento dell'IDE si serve solo alla radice, e un altro .html
        // non è un guscio: lo serve il container, col token.
        assert_eq!(guscio_di("/index-admin.html"), None);
        assert_eq!(guscio_di("/index-chat.html/altro"), None);
    }

    /// The space quota on the forwarded writes (18-12-2026): a full company
    /// gets 409 `quota_spazio` on a save, before any container opens; a
    /// delete, a read and the same save with the quota off go on to the
    /// opening. The opening of a project that is not on the disk answers 404,
    /// with no podman: that 404 is the proof the quota let the request pass.
    #[tokio::test]
    async fn a_full_space_refuses_the_saves_and_lets_the_rest_through() {
        use axum::body::{to_bytes, Body};
        use axum::extract::State;
        use axum::http::{Method, Request, StatusCode};
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = hmi_identita::Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(acme.id, serde_json::from_str(r#"{"max_byte":10}"#).unwrap())
            .await
            .unwrap();
        s.identita = Some(id);
        let regia = |quota: bool| {
            crate::gateway::progetti::Regia::nuova(
                crate::gateway::podman::Podman::nuovo(dir.path().join("podman.sock")),
                "immagine-di-prova",
                dir.path(),
                crate::gateway::progetti::ComeRaggiungere::PortaPubblicata,
                "segretolungoabbastanza0123",
                "test-container-key",
            )
            .con_quota_spazio(quota)
        };
        s.regia = Some(Arc::new(regia(true)));
        // 11 bytes in a project of the company: over its 10.
        let impianto = s.projects_root.join(&acme.cartella).join("Impianto");
        std::fs::create_dir_all(&impianto).unwrap();
        std::fs::write(impianto.join("project.yaml"), "12345678901").unwrap();

        let chiedi = |s: crate::router::AppState, metodo: Method, percorso: String| async move {
            let mut req = Request::builder()
                .method(metodo)
                .uri(percorso)
                .body(Body::empty())
                .unwrap();
            req.extensions_mut().insert(crate::router::AuthUser {
                username: "admin@sws.it".into(),
                role: hmi_auth::Role::Admin,
                must_change_password: false,
                allowed_zones: vec![],
                amministratore_piattaforma: true,
            });
            let r = super::inoltra_al_progetto(State(s), None, req).await;
            let stato = r.status();
            let corpo = to_bytes(r.into_body(), 1 << 16).await.unwrap();
            (stato, String::from_utf8_lossy(&corpo).to_string())
        };
        let c = acme.cartella.clone();

        let (stato, corpo) = chiedi(
            s.clone(),
            Method::PUT,
            format!("/p/{c}/Impianto/api/synoptics/main"),
        )
        .await;
        assert_eq!(stato, StatusCode::CONFLICT, "{corpo}");
        let v: serde_json::Value = serde_json::from_str(&corpo).unwrap();
        assert_eq!(v["code"], "quota_spazio");
        assert_eq!(v["usato"], "11 B");
        assert_eq!(v["massimo"], "10 B");
        // A new project of the same company is refused too: the space is
        // the company's.
        let (stato, _) = chiedi(
            s.clone(),
            Method::POST,
            format!("/p/{c}/Assente/api/project/images/logo.png"),
        )
        .await;
        assert_eq!(stato, StatusCode::CONFLICT);

        // A delete and a read pass the quota.
        for metodo in [Method::DELETE, Method::GET] {
            let (stato, corpo) = chiedi(
                s.clone(),
                metodo.clone(),
                format!("/p/{c}/Assente/api/synoptics/main"),
            )
            .await;
            assert_eq!(stato, StatusCode::NOT_FOUND, "{metodo}: {corpo}");
        }
        // The plant runs: a tag write is never a write that grows.
        let (stato, _) = chiedi(
            s.clone(),
            Method::PUT,
            format!("/p/{c}/Assente/api/tags/t1"),
        )
        .await;
        assert_eq!(stato, StatusCode::NOT_FOUND);

        // The switch off: the same save passes.
        let mut spenta = s.clone();
        spenta.regia = Some(Arc::new(regia(false)));
        let (stato, _) = chiedi(
            spenta,
            Method::PUT,
            format!("/p/{c}/Assente/api/synoptics/main"),
        )
        .await;
        assert_eq!(stato, StatusCode::NOT_FOUND);

        // Space freed: the next save passes at once, with no old number in
        // the way (near or over the limit, every check measures again).
        std::fs::remove_file(impianto.join("project.yaml")).unwrap();
        let (stato, _) = chiedi(
            s.clone(),
            Method::PUT,
            format!("/p/{c}/Assente/api/synoptics/main"),
        )
        .await;
        assert_eq!(stato, StatusCode::NOT_FOUND);
    }

    /// A burst of writes inside the 30 seconds of a measure (review of phase
    /// S3, 18-12-2026): the measure said 10%, and every upload after it went
    /// through on that old number, gigabytes past the limit. Now each write let
    /// through adds its `Content-Length`, and the burst reaches the threshold
    /// that measures again.
    #[tokio::test]
    async fn a_burst_of_uploads_does_not_ride_an_old_measure() {
        use axum::body::Body;
        use axum::extract::State;
        use axum::http::{header, Method, Request, StatusCode};
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = hmi_identita::Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(
            acme.id,
            serde_json::from_str(r#"{"max_byte":1000}"#).unwrap(),
        )
        .await
        .unwrap();
        s.identita = Some(id);
        s.regia = Some(Arc::new(crate::gateway::progetti::Regia::nuova(
            crate::gateway::podman::Podman::nuovo(dir.path().join("podman.sock")),
            "immagine-di-prova",
            dir.path(),
            crate::gateway::progetti::ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )));
        let impianto = s.projects_root.join(&acme.cartella).join("Impianto");
        std::fs::create_dir_all(impianto.join("images")).unwrap();
        std::fs::write(impianto.join("project.yaml"), [b'x'; 100]).unwrap();

        let c = acme.cartella.clone();
        let carica = |s: crate::router::AppState, nome: &'static str, lunghezza: Option<usize>| {
            let c = c.clone();
            async move {
                let mut b = Request::builder()
                    .method(Method::POST)
                    .uri(format!("/p/{c}/Assente/api/project/images/{nome}"));
                if let Some(n) = lunghezza {
                    b = b.header(header::CONTENT_LENGTH, n.to_string());
                }
                let mut req = b.body(Body::empty()).unwrap();
                req.extensions_mut().insert(crate::router::AuthUser {
                    username: "admin@sws.it".into(),
                    role: hmi_auth::Role::Admin,
                    must_change_password: false,
                    allowed_zones: vec![],
                    amministratore_piattaforma: true,
                });
                super::inoltra_al_progetto(State(s), None, req)
                    .await
                    .status()
            }
        };
        // 100 of 1000: the first upload passes (404 = the quota let it go to
        // the opening), and the container writes its 600 bytes.
        assert_eq!(
            carica(s.clone(), "a.png", Some(600)).await,
            StatusCode::NOT_FOUND
        );
        std::fs::write(impianto.join("images/a.png"), [b'x'; 600]).unwrap();
        // 700 counted: 70%, under the threshold, so no new measure — the
        // second passes too, and the container writes 600 more.
        assert_eq!(
            carica(s.clone(), "b.png", Some(600)).await,
            StatusCode::NOT_FOUND
        );
        std::fs::write(impianto.join("images/b.png"), [b'x'; 600]).unwrap();
        // 1300 counted: over the threshold, the check measures the disk
        // (1300 of 1000) and refuses. Before, the measure of 100 said 10% for
        // 30 seconds, and this upload went through.
        assert_eq!(
            carica(s.clone(), "c.png", Some(600)).await,
            StatusCode::CONFLICT
        );

        // A write of unknown size forgets the measure: the next one measures.
        std::fs::remove_dir_all(impianto.join("images")).unwrap();
        assert_eq!(
            carica(s.clone(), "d.png", Some(10)).await,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            carica(s.clone(), "e.png", None).await,
            StatusCode::NOT_FOUND
        );
        std::fs::write(impianto.join("grande.bin"), [b'x'; 2000]).unwrap();
        assert_eq!(
            carica(s.clone(), "f.png", Some(10)).await,
            StatusCode::CONFLICT,
            "after a write of unknown size the measure is not trusted"
        );
    }
}
