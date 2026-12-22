//! Le quattro rotte pre-auth della registrazione e del PIN (30-10-2026, ramo C
//! di `docs/archive/2026-10-26-aprire-sws-soligo-net.md`).
//!
//! La meccanica dei codici sta in `hmi-identita` (`registrazione.rs`): qui si
//! decide **se** la porta è aperta, si scrive l'e-mail e si risponde.
//!
//! **Due regole valgono per tutte e quattro:**
//!
//! - **la risposta non dice mai chi è iscritto.** «Mandami un PIN» e «registrami»
//!   rispondono uguale per un indirizzo nuovo, uno iscritto e uno inesistente; e
//!   l'e-mail parte **dopo** la risposta, così nemmeno il tempo lo dice;
//! - **la posta è sempre quella dell'installazione.** Quando arriva la richiesta
//!   si conosce solo l'indirizzo, e cercare a quale azienda appartiene prima di
//!   far entrare qualcuno direbbe a chi prova indirizzi a caso dove sono iscritti.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use hmi_identita::{Registrato, Rifiuto};
use serde::Deserialize;
use tracing::warn;

use crate::router::AppState;

/// La registrazione è aperta: gateway acceso con `--gateway-registrazione`, un
/// archivio delle identità, e una posta con cui mandare il codice.
pub(crate) async fn registrazione_aperta(s: &AppState) -> bool {
    s.identita.is_some()
        && s.regia.as_ref().is_some_and(|r| r.registrazione_aperta())
        && crate::amministrazione::leggi_smtp(s).await.is_some()
}

/// Il PIN si può chiedere dove c'è un archivio delle identità e una posta.
pub(crate) async fn pin_disponibile(s: &AppState) -> bool {
    s.identita.is_some() && crate::amministrazione::leggi_smtp(s).await.is_some()
}

fn inglese(lingua: &str) -> bool {
    lingua.starts_with("en")
}

/// Manda un'e-mail **dopo** aver risposto: chi chiede non deve poter misurare
/// se è partita. Un errore finisce nel log, non nella risposta.
fn spedisci(s: &AppState, a: String, oggetto: String, corpo: String) {
    let s = s.clone();
    tokio::spawn(async move {
        let Some(cfg) = crate::amministrazione::leggi_smtp(&s).await else {
            return;
        };
        let dest = vec![a.clone()];
        let esito = tokio::task::spawn_blocking(move || {
            crate::notifications::invia_una_prova(&cfg, &dest, &oggetto, &corpo)
        })
        .await;
        match esito {
            Ok(Ok(())) => {}
            Ok(Err(e)) => warn!(a = %a, "posta della registrazione non partita: {e:#}"),
            Err(e) => warn!(a = %a, "posta della registrazione non partita: {e}"),
        }
    });
}

fn bloccato(riprova_fra: std::time::Duration) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(
            axum::http::header::RETRY_AFTER,
            riprova_fra.as_secs().to_string(),
        )],
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct Registrazione {
    email: String,
    password: String,
    /// Le condizioni d'uso e l'informativa.
    #[serde(default)]
    condizioni: bool,
    /// L'approvazione specifica delle clausole (artt. 1341-1342 c.c.): una
    /// casella a parte, come vuole `docs/legale/LEGGIMI.md`.
    #[serde(default)]
    clausole: bool,
    #[serde(default)]
    lingua: String,
}

/// `POST /api/identita/registrazione` — 202 in ogni caso in cui la richiesta è
/// ben fatta, iscritto o no.
pub async fn registra(State(s): State<AppState>, Json(r): Json<Registrazione>) -> Response {
    let product = hmi_core::prodotto::product_name();
    if !registrazione_aperta(&s).await {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !r.condizioni || !r.clausole {
        return (
            StatusCode::BAD_REQUEST,
            "servono tutte e due le accettazioni",
        )
            .into_response();
    }
    let Some(id) = s.identita.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let en = inglese(&r.lingua);
    match id.registra(&r.email, &r.password).await {
        Ok(Registrato::Codice(codice)) => {
            s.audit.log(
                "auth.registrazione",
                Some(r.email.trim().to_string()),
                serde_json::json!({}),
            );
            let (oggetto, corpo) = if en {
                (
                    format!("{product} — your confirmation code {codice}"),
                    format!(
                        "Welcome to {product}.\n\nYour confirmation code is:\n\n    {codice}\n\n\
                         It is valid for 10 minutes. If you did not sign up, ignore this message: \
                         without the code no account is created."
                    ),
                )
            } else {
                (
                    format!("{product} — il tuo codice di conferma {codice}"),
                    format!(
                        "Benvenuto in {product}.\n\nIl tuo codice di conferma è:\n\n    {codice}\n\n\
                         Vale 10 minuti. Se non ti sei registrato tu, ignora questo messaggio: \
                         senza il codice nessun account viene attivato."
                    ),
                )
            };
            spedisci(&s, r.email.trim().to_string(), oggetto, corpo);
        }
        Ok(Registrato::GiaIscritto) => {
            let (oggetto, corpo) = if en {
                (
                    format!("{product} — you already have an account"),
                    format!("Someone tried to sign up to {product} with this address, which already has an \
                     account. If it was you, just sign in — with your password or with a PIN by \
                     e-mail. If it was not you, no action is needed."),
                )
            } else {
                (
                    format!("{product} — hai già un account"),
                    format!("Qualcuno ha provato a registrarsi a {product} con questo indirizzo, che ha già un \
                     account. Se eri tu, accedi pure — con la password o con un PIN per e-mail. \
                     Se non eri tu, non serve fare niente."),
                )
            };
            spedisci(&s, r.email.trim().to_string(), oggetto, corpo);
        }
        Ok(Registrato::TroppoPresto) => {}
        // Indirizzo o password non validi: questo si può dire, non rivela niente.
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
    StatusCode::ACCEPTED.into_response()
}

#[derive(Deserialize)]
pub struct Conferma {
    email: String,
    codice: String,
}

/// `POST /api/identita/registrazione/conferma` — il codice giusto attiva
/// l'account, crea l'azienda personale e fa entrare.
pub async fn conferma(State(s): State<AppState>, Json(r): Json<Conferma>) -> Response {
    if !registrazione_aperta(&s).await {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = s.identita.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match id.conferma_registrazione(&r.email, &r.codice).await {
        Ok((accesso, azienda)) => {
            s.audit.log(
                "auth.registrazione_confermata",
                Some(accesso.utente.email.clone()),
                serde_json::json!({"azienda": azienda.cartella}),
            );
            announce_new_account(&s, &accesso.utente.email);
            crate::router::entra(&s, accesso, "registrazione", false).await
        }
        Err(Rifiuto::Bloccato { riprova_fra }) => bloccato(riprova_fra),
        Err(_) => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// The mail to whoever approves: a new account waits (maintainer, 07-12-2026).
fn approval_notice(email: &str, public_url: Option<&str>) -> (String, String) {
    let product = hmi_core::prodotto::product_name();
    let console = public_url
        .map(|u| format!("{}/index-console.html", u.trim_end_matches('/')))
        .unwrap_or_else(|| "(admin console, page Companies / Aziende)".to_string());
    (
        format!("{product} — new account to approve: {email}"),
        format!(
            "Nuova registrazione: {email}\n\
             L'utente non entra finché non lo approvi.\n\n\
             New sign-up: {email}\n\
             The user cannot sign in before your approval.\n\n\
             {console}"
        ),
    )
}

/// Whoever approves: the configured address, else the platform administrators.
async fn approvers(s: &AppState) -> Vec<String> {
    match s.regia.as_ref().and_then(|r| r.approval_email()) {
        Some(a) => vec![a.to_string()],
        None => match s.identita.as_ref() {
            Some(id) => id.platform_admin_emails().await.unwrap_or_default(),
            None => Vec::new(),
        },
    }
}

fn announce_new_account(s: &AppState, email: &str) {
    let (s, email) = (s.clone(), email.to_string());
    tokio::spawn(async move {
        let Some(regia) = s.regia.as_ref() else {
            return;
        };
        let to = approvers(&s).await;
        if to.is_empty() {
            warn!(email = %email, "new account, and nobody to tell about it");
        }
        let (subject, body) = approval_notice(&email, regia.public_url());
        for a in to {
            spedisci(&s, a, subject.clone(), body.clone());
        }
    });
}

/// The mail to the user whose workspace has just been approved.
fn approved_notice(public_url: Option<&str>) -> (String, String) {
    let product = hmi_core::prodotto::product_name();
    let link = public_url
        // `/login` since decision 16 of 18-12-2026 (phase D9). The mails
        // sent before carry `/accedi`, which redirects here.
        .map(|u| {
            format!(
                "{}{}",
                u.trim_end_matches('/'),
                crate::gateway::rotte::PERCORSO_LOGIN
            )
        })
        .unwrap_or_default();
    (
        format!("{product} — your account is active"),
        format!(
            "Il tuo account {product} è stato approvato: ora puoi accedere.\n\n\
             Your {product} account is approved: you can sign in now.\n\n\
             {link}"
        ),
    )
}

pub(crate) async fn announce_approval(s: &AppState, company_id: i64) {
    let Some(id) = s.identita.as_ref() else {
        return;
    };
    let (subject, body) = approved_notice(s.regia.as_ref().and_then(|r| r.public_url()));
    match id.member_emails(company_id).await {
        Ok(to) => {
            for a in to {
                spedisci(s, a, subject.clone(), body.clone());
            }
        }
        Err(e) => warn!("approval mail not sent: {e:#}"),
    }
}

/// A sign-up that waits this long gets one reminder (maintainer, 07-12-2026).
pub(crate) const REMIND_AFTER_MS: u64 = 3 * 24 * 3600 * 1000;

fn reminder_notice(names: &[String], public_url: Option<&str>) -> (String, String) {
    let product = hmi_core::prodotto::product_name();
    let console = public_url
        .map(|u| format!("{}/index-console.html", u.trim_end_matches('/')))
        .unwrap_or_default();
    let list = names.join("\n");
    (
        format!("{product} — sign-ups waiting for approval: {}", names.len()),
        format!(
            "Queste iscrizioni aspettano da più di 3 giorni.\n\
             These sign-ups have waited for more than 3 days.\n\n\
             {list}\n\n{console}"
        ),
    )
}

/// Part of the daily round of the gateway. A sign-up is marked only after the
/// mail left, so a broken SMTP does not eat the reminder.
pub(crate) async fn remind_waiting_sign_ups(s: &AppState, now_ms: u64) {
    let (Some(id), Some(regia)) = (s.identita.as_ref(), s.regia.as_ref()) else {
        return;
    };
    let due = match id
        .sign_ups_to_remind(now_ms.saturating_sub(REMIND_AFTER_MS))
        .await
    {
        Ok(d) if !d.is_empty() => d,
        Ok(_) => return,
        Err(e) => return warn!("waiting sign-ups not read: {e:#}"),
    };
    let to = approvers(s).await;
    let Some(cfg) = crate::amministrazione::leggi_smtp(s).await else {
        return;
    };
    if to.is_empty() {
        return;
    }
    let names: Vec<String> = due.iter().map(|(_, n)| n.clone()).collect();
    let (subject, body) = reminder_notice(&names, regia.public_url());
    let sent = tokio::task::spawn_blocking(move || {
        crate::notifications::invia_una_prova(&cfg, &to, &subject, &body)
    })
    .await;
    match sent {
        Ok(Ok(())) => {
            let ids = due.into_iter().map(|(i, _)| i).collect();
            if let Err(e) = id.mark_reminded(ids, now_ms).await {
                warn!("reminder sent but not recorded: {e:#}");
            }
        }
        Ok(Err(e)) => warn!("sign-up reminder not sent: {e:#}"),
        Err(e) => warn!("sign-up reminder not sent: {e}"),
    }
}

/// The mail to a user whose sign-up was refused.
pub(crate) fn announce_rejection(s: &AppState, emails: Vec<String>) {
    let product = hmi_core::prodotto::product_name();
    for a in emails {
        spedisci(
            s,
            a,
            format!("{product} — your sign-up was not accepted"),
            format!("La tua iscrizione a {product} non è stata accettata. L'account e i suoi dati sono stati cancellati.\n\n\
             Your {product} sign-up was not accepted. The account and its data are deleted."),
        );
    }
}

#[derive(Deserialize)]
pub struct ChiediPin {
    email: String,
    #[serde(default)]
    lingua: String,
}

/// `POST /api/auth/pin` — «mandami un PIN». **Sempre 204**, esista o no
/// l'indirizzo.
pub async fn chiedi_pin(State(s): State<AppState>, Json(r): Json<ChiediPin>) -> Response {
    let product = hmi_core::prodotto::product_name();
    if !pin_disponibile(&s).await {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = s.identita.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(pin) = id.chiedi_pin(&r.email).await {
        let (oggetto, corpo) = if inglese(&r.lingua) {
            (
                format!("{product} — your sign-in PIN {pin}"),
                format!(
                    "Your PIN to sign in to {product} is:\n\n    {pin}\n\nIt is valid for 10 minutes and \
                     can be used once. If you did not ask for it, ignore this message: your \
                     password has not changed."
                ),
            )
        } else {
            (
                format!("{product} — il tuo PIN di accesso {pin}"),
                format!(
                    "Il PIN per accedere a {product} è:\n\n    {pin}\n\nVale 10 minuti e si usa una \
                     volta sola. Se non l'hai chiesto tu, ignora questo messaggio: la tua \
                     password non è cambiata."
                ),
            )
        };
        spedisci(&s, r.email.trim().to_string(), oggetto, corpo);
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub struct AccessoPin {
    email: String,
    pin: String,
    #[serde(default)]
    ricordami: bool,
    /// Dal modale «Sessione scaduta»: vedi `router::entra`.
    #[serde(default)]
    riautentica: bool,
}

/// `POST /api/auth/pin/accesso` — entra con il PIN.
pub async fn accedi_con_pin(State(s): State<AppState>, Json(r): Json<AccessoPin>) -> Response {
    if !pin_disponibile(&s).await {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = s.identita.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let durata = r.ricordami.then_some(hmi_identita::DURATA_RICORDAMI);
    match id.accedi_con_pin(&r.email, &r.pin, durata).await {
        Ok(a) => crate::router::entra(&s, a, "pin", r.riautentica).await,
        Err(Rifiuto::SecondFactor { challenge, kind }) => {
            crate::two_factor_routes::challenge_response(&s, r.email.trim(), &challenge, kind)
        }
        Err(Rifiuto::Bloccato { riprova_fra }) => bloccato(riprova_fra),
        Err(motivo) => {
            s.audit.log(
                "auth.login_failed",
                Some(r.email.trim().to_string()),
                serde_json::json!({"fonte": "installazione", "via": "pin", "motivo": motivo.to_string()}),
            );
            StatusCode::UNAUTHORIZED.into_response()
        }
    }
}

/// Le condizioni d'uso e l'informativa, come stanno in `docs/legale/`.
/// Compilate dentro il binario: viaggiano con la versione che le applica.
const CONDIZIONI: &str = include_str!("../../../../docs/legale/condizioni-d-uso.md");
const PRIVACY: &str = include_str!("../../../../docs/legale/informativa-privacy.md");

/// `GET /condizioni` and `GET /privacy` — public, because whoever signs up
/// must read them before having an account, and whoever has one must be able
/// to read them again. Plain text for now; the formatted page comes with the
/// final text.
///
/// **They exist only on a gateway with the legal texts on**
/// (`--gateway-testi-legali`, or `--gateway-registrazione`): decision of
/// 17-12-2026. They stay also while registration is closed (GDPR art. 12(1),
/// D.Lgs. 70/2003 art. 7). A panel, a local IDE and a customer's own gateway
/// answer 404: the texts are those of Soligonet's service.
pub async fn condizioni(State(s): State<AppState>) -> Response {
    testo_legale(&s, CONDIZIONI).await
}

pub async fn privacy(State(s): State<AppState>) -> Response {
    testo_legale(&s, PRIVACY).await
}

/// `true` when this process serves `/condizioni` and `/privacy`.
pub(crate) fn testi_legali_accesi(s: &AppState) -> bool {
    s.regia.as_ref().is_some_and(|r| r.testi_legali())
}

async fn testo_legale(s: &AppState, testo: &'static str) -> Response {
    if !testi_legali_accesi(s) {
        return StatusCode::NOT_FOUND.into_response();
    }
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; charset=utf-8",
        )],
        testo,
    )
        .into_response()
}

#[cfg(test)]
mod test {
    use super::*;
    use axum::body::to_bytes;

    async fn stato(nome: &str, con_posta: bool) -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sws-prova-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = crate::router::stato_di_prova(&dir).await;
        let id = hmi_identita::Identita::apri(dir.join("identita.db"))
            .await
            .unwrap();
        id.crea_utente(
            "admin@sws.it",
            "Admin",
            "password-lunga",
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        s.identita = Some(id);
        if con_posta {
            // Un server che non risponde: la posta parte dopo la risposta, e
            // il suo fallimento finisce nel log, non qui.
            std::fs::write(
                s.config_dir.join("smtp.yaml"),
                "host: 127.0.0.1\nport: 9\nfrom: sws@prova.it\n",
            )
            .unwrap();
        }
        (s, dir)
    }

    #[test]
    fn the_approval_notice_names_the_account_and_links_the_console() {
        let (subject, body) =
            super::approval_notice("anna@example.test", Some("https://sws.example.test/"));
        assert!(subject.contains("anna@example.test"));
        assert!(body.contains("https://sws.example.test/index-console.html"));
        let (_, without) = super::approval_notice("anna@example.test", None);
        assert!(!without.contains("http"));
    }

    /// Phase D9 (decision 16): the mail «your account is active» links the
    /// login page at `/login`, not the old `/accedi`.
    #[test]
    fn the_approved_notice_links_the_login_page() {
        let (_, body) = super::approved_notice(Some("https://sws.example.test/"));
        assert!(body.contains("https://sws.example.test/login"), "{body}");
        assert!(!body.contains("/accedi"), "{body}");
        let (_, without) = super::approved_notice(None);
        assert!(!without.contains("http"));
    }

    #[tokio::test]
    async fn senza_gateway_la_registrazione_non_esiste() {
        let (s, dir) = stato("registrazione-chiusa", true).await;
        let r = registra(
            State(s.clone()),
            Json(Registrazione {
                email: "nuovo@sws.it".into(),
                password: "password-lunga".into(),
                condizioni: true,
                clausole: true,
                lingua: "it".into(),
            }),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        let r = conferma(
            State(s),
            Json(Conferma {
                email: "nuovo@sws.it".into(),
                codice: "AAAA-AAAA".into(),
            }),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn regia_di_prova(dir: &std::path::Path) -> crate::gateway::progetti::Regia {
        crate::gateway::progetti::Regia::nuova(
            crate::gateway::podman::Podman::nuovo(dir.join("podman.sock")),
            "immagine-di-prova",
            dir,
            crate::gateway::progetti::ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )
    }

    /// Answers `(status, content type, body)` of the two legal routes.
    async fn testi(s: &AppState) -> Vec<(StatusCode, String, String)> {
        let mut fuori = Vec::new();
        for r in [
            condizioni(State(s.clone())).await,
            privacy(State(s.clone())).await,
        ] {
            let stato = r.status();
            let tipo = r
                .headers()
                .get(axum::http::header::CONTENT_TYPE)
                .map(|v| v.to_str().unwrap().to_string())
                .unwrap_or_default();
            let corpo = to_bytes(r.into_body(), 1 << 20).await.unwrap();
            fuori.push((stato, tipo, String::from_utf8(corpo.to_vec()).unwrap()));
        }
        fuori
    }

    /// Decision of 17-12-2026: `/condizioni` and `/privacy` stay on the cloud
    /// gateway also while registration is closed, and never appear on a panel,
    /// a local IDE or a customer's own gateway.
    #[tokio::test]
    async fn legal_texts_stay_on_the_gateway_with_the_option_also_with_registration_closed() {
        let (mut s, dir) = stato("testi-legali", false).await;

        // No gateway (a panel, a local IDE): no texts.
        assert!(!testi_legali_accesi(&s));
        for (stato, ..) in testi(&s).await {
            assert_eq!(stato, StatusCode::NOT_FOUND);
        }

        // A gateway without the option (a customer's own): no texts.
        s.regia = Some(std::sync::Arc::new(regia_di_prova(&dir)));
        for (stato, ..) in testi(&s).await {
            assert_eq!(stato, StatusCode::NOT_FOUND);
        }

        // The option on, registration closed and no mail: the texts answer.
        s.regia = Some(std::sync::Arc::new(
            regia_di_prova(&dir).con_testi_legali(true),
        ));
        assert!(!registrazione_aperta(&s).await);
        let risposte = testi(&s).await;
        for (i, (stato, tipo, corpo)) in risposte.iter().enumerate() {
            assert_eq!(*stato, StatusCode::OK);
            assert_eq!(tipo, "text/plain; charset=utf-8");
            assert_eq!(corpo, [CONDIZIONI, PRIVACY][i]);
        }
        // Registration itself stays closed.
        let r = registra(
            State(s.clone()),
            Json(Registrazione {
                email: "nuovo@sws.it".into(),
                password: "password-lunga".into(),
                condizioni: true,
                clausole: true,
                lingua: "it".into(),
            }),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);

        // `--gateway-registrazione` alone turns them on: whoever signs up
        // accepts them and must read them first.
        s.regia = Some(std::sync::Arc::new(
            regia_di_prova(&dir).con_registrazione(true),
        ));
        for (stato, ..) in testi(&s).await {
            assert_eq!(stato, StatusCode::OK);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn il_pin_risponde_uguale_per_tutti_e_vuole_la_posta() {
        let (s, dir) = stato("pin-senza-posta", false).await;
        let r = chiedi_pin(
            State(s),
            Json(ChiediPin {
                email: "admin@sws.it".into(),
                lingua: "it".into(),
            }),
        )
        .await;
        assert_eq!(
            r.status(),
            StatusCode::NOT_FOUND,
            "senza posta il PIN non c'e"
        );
        let _ = std::fs::remove_dir_all(&dir);

        let (s, dir) = stato("pin-con-posta", true).await;
        for email in ["admin@sws.it", "nessuno@sws.it", "non-un-indirizzo"] {
            let r = chiedi_pin(
                State(s.clone()),
                Json(ChiediPin {
                    email: email.into(),
                    lingua: "en".into(),
                }),
            )
            .await;
            assert_eq!(
                r.status(),
                StatusCode::NO_CONTENT,
                "{email}: la risposta non dice chi e iscritto"
            );
            assert!(to_bytes(r.into_body(), 1024).await.unwrap().is_empty());
        }
        let r = accedi_con_pin(
            State(s),
            Json(AccessoPin {
                email: "admin@sws.it".into(),
                pin: "AAAA-AAAA".into(),
                ricordami: false,
                riautentica: false,
            }),
        )
        .await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
