//! Le API della **console di amministrazione**: aziende, persone, posta.
//!
//! # Perché è un modulo a sé, e non un pezzo del router
//!
//! La console governa la piattaforma, non il progetto aperto. In particolare —
//! decisione 44 del 06-10-2026 — è da qui che si deciderà su quale versione
//! gira ogni azienda, e **lo strumento che governa le versioni non può essere
//! fissato a una di esse**: la console appartiene al gateway (Fase 4), non
//! all'IDE. Tenerla in un modulo suo, con un prefisso suo
//! (`/api/amministrazione/*`) e una guardia sua, è ciò che le permetterà di
//! traslocare senza essere riscritta.
//!
//! # La guardia
//!
//! Ogni rotta qui dentro passa da `require_auth` **più**
//! `require_amministratore_piattaforma`. Non è una disciplina da ricordare:
//! `scripts/check_amministrazione.sh` verifica che ogni rotta dichiarata in
//! questo file sia dentro quel gruppo, e fallisce se una ne esce.

use crate::router::AuthUser;
use axum::Extension;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch},
    Json, Router,
};
use hmi_identita::{Identita, ModificaAzienda, Ruolo};
use serde::Deserialize;
use tracing::info;

use crate::router::AppState;

/// L'archivio delle identità, o 503 con un motivo leggibile.
///
/// Su un dispositivo non c'è: lì gli utenti sono quelli del progetto. Un 503
/// con una frase è meglio di un 500 muto, perché dice *perché* e non solo che
/// è andata male.
// `result_large_err`: l'errore è la risposta HTTP già pronta, ed è il modo in
// cui tutti gli handler di questo modulo escono con `?`.
#[allow(clippy::result_large_err)]
fn identita(s: &AppState) -> Result<&Identita, Response> {
    s.identita.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "questa istanza non ha un archivio delle identità: gli utenti sono quelli del progetto",
        )
            .into_response()
    })
}

fn errore(e: impl std::fmt::Display) -> Response {
    (StatusCode::BAD_REQUEST, e.to_string()).into_response()
}

/// Il confine di chi sta guardando la console.
///
/// `None` = la piattaforma, che non ha confine. `Some(ids)` = le aziende che
/// quella persona amministra, e **solo** quelle: essere sviluppatore di
/// un'azienda non dà nessun titolo ad amministrarla.
///
/// Un posto solo. Il confinamento della 3c è la stessa domanda ripetuta su
/// ogni oggetto che la console mostra — «di quale azienda è questo?» — e la
/// risposta la deve dare una funzione sola, o le risposte divergono. È la
/// lezione di `visibilita()` per i progetti, applicata qui.
/// Lo stesso confine, per chi sta in un altro modulo (`marchi.rs`).
///
/// La funzione resta una sola: esporla e meglio che lasciarne nascere una
/// seconda altrove, che e il modo in cui le due risposte iniziano a divergere.
pub async fn confine_pubblico(s: &AppState, chi: &AuthUser) -> Option<Vec<i64>> {
    confine(s, chi).await
}

async fn confine(s: &AppState, chi: &AuthUser) -> Option<Vec<i64>> {
    if chi.amministratore_piattaforma {
        return None;
    }
    Some(
        crate::projects::appartenenze_di(s, Some(chi))
            .await
            .amministrate,
    )
}

/// Il segmento dell'URL con cui il gateway nomina un'azienda: `-` per l'implicita,
/// la cartella per le altre (vedi `gateway/rotte.rs`).
fn segmento_di(a: &hmi_identita::Azienda) -> String {
    if a.implicita {
        crate::project_registry::AZIENDA_IMPLICITA.to_string()
    } else {
        a.cartella.clone()
    }
}

/// Le aziende che `chi` può vedere, come segmento → (id, nome).
async fn aziende_visibili(
    s: &AppState,
    chi: &AuthUser,
) -> Result<std::collections::HashMap<String, (i64, String)>, Response> {
    let id = identita(s)?;
    let mie = confine(s, chi).await;
    Ok(id
        .elenca_aziende()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|a| mie.as_ref().is_none_or(|ids| ids.contains(&a.id)))
        .map(|a| (segmento_di(&a), (a.id, a.nome.clone())))
        .collect())
}

/// `GET /api/amministrazione/progetti-aperti` — i container di progetto accesi
/// adesso, con quante finestre ci sono collegate. Confinato: un amministratore
/// d'azienda vede solo i suoi.
async fn progetti_aperti(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
) -> Response {
    let Some(regia) = s.regia.clone() else {
        return Json(serde_json::json!({ "si_applica": false, "progetti": [] })).into_response();
    };
    let visibili = match aziende_visibili(&s, &chi).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut progetti: Vec<serde_json::Value> = regia
        .elenco()
        .await
        .into_iter()
        .filter_map(|a| {
            let (id, nome) = visibili.get(&a.azienda)?;
            Some(serde_json::json!({
                "riferimento": a.riferimento,
                "azienda": a.azienda,
                "azienda_id": id,
                "azienda_nome": nome,
                "progetto": a.nome_progetto,
                "collegati": a.collegati,
                "fermo_da_s": a.fermo_da.map(|t| t.elapsed().as_secs()),
            }))
        })
        .collect();
    progetti.sort_by(|x, y| x["riferimento"].as_str().cmp(&y["riferimento"].as_str()));
    Json(serde_json::json!({ "si_applica": true, "progetti": progetti })).into_response()
}

#[derive(serde::Deserialize, Default)]
struct ChiudiQuery {
    /// Conferma che si chiude anche con qualcuno collegato: senza, e con
    /// `collegati > 0`, la risposta è 409 con il numero (decisione del 19-10-2026:
    /// avvisare, non vietare).
    #[serde(default)]
    anche_con_collegati: bool,
}

/// `DELETE /api/amministrazione/progetti-aperti/:azienda/:nome` — spegne il
/// container di un progetto. Chi era dentro perde la sessione su quel progetto: per
/// questo con qualcuno collegato serve `anche_con_collegati`.
async fn chiudi_progetto_aperto(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    axum::extract::Path((azienda, nome)): axum::extract::Path<(String, String)>,
    axum::extract::Query(q): axum::extract::Query<ChiudiQuery>,
) -> Response {
    let Some(regia) = s.regia.clone() else {
        return (
            StatusCode::NOT_FOUND,
            "nessun gateway: qui non ci sono progetti aperti da chiudere",
        )
            .into_response();
    };
    let visibili = match aziende_visibili(&s, &chi).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if !visibili.contains_key(&azienda) {
        // Non si dice se esiste: per chi non la vede, non c'è.
        return (StatusCode::NOT_FOUND, "progetto non aperto").into_response();
    }
    let riferimento = format!("{azienda}/{nome}");
    let Some(aperto) = regia
        .elenco()
        .await
        .into_iter()
        .find(|a| a.riferimento == riferimento)
    else {
        return (StatusCode::NOT_FOUND, "progetto non aperto").into_response();
    };
    if aperto.collegati > 0 && !q.anche_con_collegati {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "collegati": aperto.collegati })),
        )
            .into_response();
    }
    match regia.chiudi(&riferimento).await {
        Ok(()) => {
            s.audit.log(
                "amministrazione.progetto_chiuso",
                Some(chi.username.clone()),
                serde_json::json!({ "progetto": riferimento, "collegati": aperto.collegati }),
            );
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response(),
    }
}

// ── Aziende ──────────────────────────────────────────────────────────────────

async fn elenca_aziende(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let mie = confine(&s, &chi).await;
    match id.elenca_aziende().await {
        Ok(v) => {
            let v: Vec<_> = match &mie {
                None => v,
                Some(ids) => v.into_iter().filter(|a| ids.contains(&a.id)).collect(),
            };
            // The trash state of each company (11-12-2026), `null` if none.
            let trashed = id.trashed_companies().await.unwrap_or_default();
            let v: Vec<serde_json::Value> = v
                .into_iter()
                .map(|a| {
                    let t = trashed.get(&a.id).cloned();
                    let mut j = serde_json::to_value(a).unwrap_or_default();
                    if let Some(o) = j.as_object_mut() {
                        o.insert("cestino".into(), serde_json::json!(t));
                    }
                    j
                })
                .collect();
            Json(v).into_response()
        }
        Err(e) => errore(e),
    }
}

#[derive(Deserialize)]
struct NuovaAzienda {
    nome: String,
}

async fn crea_azienda(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Json(req): Json<NuovaAzienda>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    match id.crea_azienda(&req.nome).await {
        Ok(a) => {
            info!(azienda = %a.nome, "azienda creata dalla console");
            s.audit.log(
                "amministrazione.azienda_creata",
                Some(chi.username.clone()),
                serde_json::json!({"nome": a.nome, "id": a.id}),
            );
            Json(a).into_response()
        }
        Err(e) => errore(e),
    }
}

async fn modifica_azienda(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Path(azienda_id): Path<i64>,
    Json(mut m): Json<ModificaAzienda>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    // **Il confine, prima di toccare qualunque cosa.** Un elenco filtrato non
    // e una guardia: chi amministra un'azienda conosce gli id delle altre
    // (gli bastano le sue appartenenze passate) e senza questo potrebbe
    // modificarle. Stessa lezione di `risolvi_progetto` nella 3b.
    //
    // 404 e non 403: che quell'azienda esista non e cosa sua.
    if let Some(mie) = confine(&s, &chi).await {
        if !mie.contains(&azienda_id) {
            return (StatusCode::NOT_FOUND, "nessuna azienda con questo id").into_response();
        }
        // E dentro la **sua** azienda non puo toccare tutto: approvazione,
        // marchio e quote sono della piattaforma — sono cio che l'azienda ha
        // *concordato*, e una parte che rinegozia da sola non e un accordo.
        //
        // **La posta dell'azienda no** (campi `smtp_*`, 10-11-2026): e
        // dell'azienda, non una cosa concordata con la piattaforma come stato,
        // marchio e quote. E l'unico campo che sposta il confine della 3c, e lo
        // sposta di proposito: deciso dal maintainer il 10-11-2026 (piano
        // 2026-10-26-aprire-sws-soligo-net, punto 4). Il test `prove_confine`
        // in fondo al file lo tiene fermo.
        let riservati = m.stato.is_some()
            || m.marchio.is_some()
            || m.versione_predefinita.is_some()
            || m.max_progetti_aperti.is_some()
            || m.max_progetti_totali.is_some()
            || m.max_pannelli.is_some()
            || m.max_byte.is_some();
        if riservati {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "riservato_alla_piattaforma",
                    "detail": "stato, marchio, versione e quote li decide l'amministratore di piattaforma"
                })),
            )
                .into_response();
        }
    }
    // La posta dell'azienda: la password uguale al segnaposto vuol dire «tieni
    // quella di prima», come in `scrivi_posta`; un campo di testo vuoto vuol
    // dire «svuota», non «salva una stringa vuota».
    if let Err(r) = normalizza_posta(&mut m) {
        return r;
    }
    let posta_toccata = m.smtp_host.is_some()
        || m.smtp_porta.is_some()
        || m.smtp_da.is_some()
        || m.smtp_utente.is_some()
        || m.smtp_password.is_some()
        || m.smtp_starttls.is_some();
    // Lo stato di un'azienda è la cosa che decide se può avere pannelli e VPN
    // (decisione 17): va nel registro, non solo nel log.
    let stato = m.stato.map(|v| v.come_testo());
    // A sign-up that turns «approved» now gets a mail, once.
    let just_approved = m.stato == Some(hmi_identita::StatoAzienda::Approvata)
        && id.elenca_aziende().await.is_ok_and(|all| {
            all.iter().any(|c| {
                c.id == azienda_id
                    && c.personale
                    && c.stato != hmi_identita::StatoAzienda::Approvata
            })
        });
    match id.aggiorna_azienda(azienda_id, m).await {
        Ok(()) => {
            if just_approved {
                crate::registrazione::announce_approval(&s, azienda_id).await;
            }
            // Della posta va nel registro CHE è cambiata, mai cosa: dentro
            // c'è una password (stessa regola di `scrivi_posta`).
            s.audit.log(
                "amministrazione.azienda_modificata",
                Some(chi.username.clone()),
                serde_json::json!({"id": azienda_id, "stato": stato, "smtp": posta_toccata}),
            );
            // Sul gateway, i progetti di quest'azienda già aperti prendono
            // subito la posta nuova (o tornano a quella dell'installazione).
            if posta_toccata {
                if let Some(regia) = &s.regia {
                    let tutte = id.elenca_aziende().await.unwrap_or_default();
                    if let Some(a) = tutte.iter().find(|a| a.id == azienda_id) {
                        let posta = posta_per_azienda(&s, a).await;
                        regia.aggiorna_posta(&segmento_di(a), posta.as_ref()).await;
                    }
                }
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => errore(e),
    }
}

/// `DELETE /api/amministrazione/aziende/:id/sign-up` — refuses a sign-up that
/// waits: account, workspace and projects go (maintainer, 07-12-2026).
async fn reject_sign_up(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Path(company_id): Path<i64>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let gone = match id.reject_sign_up(company_id).await {
        Ok(Some(g)) => g,
        Ok(None) => {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "not_a_waiting_sign_up",
                    "detail": "only a sign-up that waits for the approval can be refused"
                })),
            )
                .into_response()
        }
        Err(e) => return errore(e),
    };
    // A held account has no open project; an administrator may have opened one.
    if let Some(regia) = s.regia.as_ref() {
        for open in regia.elenco().await {
            if open.azienda == gone.name || open.azienda == gone.folder {
                if let Err(e) = regia.chiudi(&open.riferimento).await {
                    tracing::warn!(project = %open.riferimento, "not closed before the refusal: {e:#}");
                }
            }
        }
    }
    crate::ciclo_account::togli_cartella(&s.projects_root, &gone.folder).await;
    // The log keeps the id, not the address: the account is gone.
    s.audit.log(
        "amministrazione.sign_up_rejected",
        Some(chi.username.clone()),
        serde_json::json!({ "id": company_id }),
    );
    crate::registrazione::announce_rejection(&s, gone.emails);
    StatusCode::NO_CONTENT.into_response()
}

/// Le regole della posta dell'azienda prima di scriverla (10-11-2026).
///
/// - la password uguale a [`MASCHERA`] non tocca quella salvata: chi cambia il
///   server non deve ridigitare una password che non ha mai visto;
/// - un testo vuoto (o di soli spazi) è `null`: «nessun server» si scrive
///   così, e un `smtp_host` vuoto ma non nullo sembrerebbe una posta che c'è;
/// - la porta deve essere una porta.
#[allow(clippy::result_large_err)]
fn normalizza_posta(m: &mut ModificaAzienda) -> Result<(), Response> {
    if matches!(&m.smtp_password, Some(Some(p)) if p == MASCHERA) {
        m.smtp_password = None;
    }
    for campo in [
        &mut m.smtp_host,
        &mut m.smtp_da,
        &mut m.smtp_utente,
        &mut m.smtp_password,
    ] {
        if matches!(campo, Some(Some(v)) if v.trim().is_empty()) {
            *campo = Some(None);
        }
    }
    if let Some(Some(h)) = &mut m.smtp_host {
        *h = h.trim().to_string();
    }
    if let Some(Some(p)) = m.smtp_porta {
        if !(1..=65535).contains(&p) {
            return Err(errore(format!("la porta {p} non è una porta (1-65535)")));
        }
    }
    Ok(())
}

/// La posta di un'azienda come la vuole il mailer, o `None` se l'azienda non
/// ne ha una sua (10-11-2026). Servono il server **e** il mittente: senza
/// mittente non parte niente, e un mezzo SMTP non deve nascondere quello
/// dell'installazione. La porta assente resta assente: la mette
/// `build_transport` (587).
pub(crate) fn smtp_di(a: &hmi_identita::Azienda) -> Option<hmi_core::SmtpConfig> {
    let pieno = |v: &Option<String>| v.clone().filter(|t| !t.trim().is_empty());
    let host = pieno(&a.smtp_host)?;
    let from = pieno(&a.smtp_da)?;
    Some(hmi_core::SmtpConfig {
        host,
        port: a.smtp_porta.and_then(|p| u16::try_from(p).ok()),
        from,
        username: pieno(&a.smtp_utente),
        password: pieno(&a.smtp_password),
        starttls: a.smtp_starttls,
    })
}

/// La catena azienda → installazione (10-11-2026): la posta dell'azienda se
/// ce l'ha, altrimenti quella dell'installazione. Quella del progetto viene
/// prima di tutte e due, ma la sceglie il progetto nel suo container
/// (`notifications::smtp_effettivo`). PIN e registrazione non passano da qui:
/// usano sempre la posta dell'installazione.
pub(crate) async fn posta_per_azienda(
    s: &AppState,
    a: &hmi_identita::Azienda,
) -> Option<hmi_core::SmtpConfig> {
    match smtp_di(a) {
        Some(c) => Some(c),
        None => leggi_smtp(s).await,
    }
}

// ── Persone ──────────────────────────────────────────────────────────────────

/// L'elenco delle persone, **con le loro appartenenze**.
///
/// Le appartenenze viaggiano insieme all'utente e non su una chiamata a parte:
/// la console deve poter mostrare «di quali aziende fa parte» accanto al nome,
/// e senza questo dato l'unica cosa che poteva fare era offrire un menu per
/// aggiungere — senza mai dire a cosa. Il 07-10-2026 il maintainer ha
/// giustamente cercato un pulsante che non c'era: il difetto non era il
/// pulsante, era che la pagina non sapeva cosa mostrare.
async fn elenca_utenti(State(s): State<AppState>, Extension(chi): Extension<AuthUser>) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let utenti = match id.elenca().await {
        Ok(v) => v,
        Err(e) => return errore(e),
    };
    let mie = confine(&s, &chi).await;
    let aziende = id.elenca_aziende().await.unwrap_or_default();
    let trashed = id.trashed_users().await.unwrap_or_default();
    let mut fuori = Vec::new();
    for u in utenti {
        let appartenenze = id.aziende_di(u.id).await.unwrap_or_default();
        // Chi amministra un'azienda vede le persone **di quell'azienda**, e
        // di ciascuna solo le appartenenze che lo riguardano: che il tale sia
        // anche di un altro cliente non e cosa sua.
        if let Some(ids) = &mie {
            if !appartenenze.iter().any(|(aid, _)| ids.contains(aid)) {
                continue;
            }
        }
        let appartenenze: Vec<_> = match &mie {
            None => appartenenze,
            Some(ids) => appartenenze
                .into_iter()
                .filter(|(aid, _)| ids.contains(aid))
                .collect(),
        };
        let elenco: Vec<_> = appartenenze
            .iter()
            .filter_map(|(aid, ruolo)| {
                aziende.iter().find(|a| a.id == *aid).map(|a| {
                    serde_json::json!({
                        "id": a.id,
                        "nome": if a.implicita { "—".to_string() } else { a.nome.clone() },
                        "implicita": a.implicita,
                        "ruolo": ruolo.come_testo(),
                    })
                })
            })
            .collect();
        let mut v = serde_json::to_value(&u).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.insert("aziende".into(), serde_json::Value::Array(elenco));
            o.insert("cestino".into(), serde_json::json!(trashed.get(&u.id)));
        }
        fuori.push(v);
    }
    Json(fuori).into_response()
}

#[derive(Deserialize)]
struct NuovoUtente {
    email: String,
    #[serde(default)]
    nome: String,
    password: String,
    #[serde(default)]
    amministratore: bool,
    /// Se indicata, l'utente nasce già dentro quell'azienda.
    azienda_id: Option<i64>,
}

async fn crea_utente(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Json(req): Json<NuovoUtente>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let ruolo = if req.amministratore {
        Ruolo::Amministratore
    } else {
        Ruolo::Sviluppatore
    };
    // `deve_cambiare_password: true` sempre: la password l'ha scelta chi crea
    // l'account, non chi lo userà, e finché non la cambia la conoscono in due.
    // Chi amministra un'azienda crea utenti **in liberta** (decisione del
    // maintainer, 08-10-2026: il numero di utenti non e una quota) — ma solo
    // dentro una delle sue. Senza azienda l'utente nascerebbe fuori da
    // qualunque confine, e non sarebbe piu suo da gestire.
    if let Some(mie) = confine(&s, &chi).await {
        match req.azienda_id {
            Some(a) if mie.contains(&a) => {}
            _ => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "fuori_dalle_tue_aziende",
                        "detail": "un utente nuovo va messo in un'azienda che amministri"
                    })),
                )
                    .into_response()
            }
        }
    }
    match id
        .crea_utente(&req.email, &req.nome, &req.password, ruolo, true)
        .await
    {
        Ok(u) => {
            if let Some(a) = req.azienda_id {
                if let Err(e) = id.iscrivi(a, u.id, ruolo).await {
                    return errore(e);
                }
            }
            s.audit.log(
                "amministrazione.utente_creato",
                Some(chi.username.clone()),
                serde_json::json!({"creato": u.email, "ruolo": ruolo.come_testo(), "azienda": req.azienda_id}),
            );
            Json(u).into_response()
        }
        Err(e) => errore(e),
    }
}

#[derive(Deserialize)]
struct ModificaUtente {
    /// Disattivazione. Non esiste la cancellazione: un id che sparisce rende
    /// illeggibile il registro di audit, che cita gli utenti per nome.
    attivo: Option<bool>,
    amministratore_piattaforma: Option<bool>,
    /// Il nome visualizzato. L'email no: e l'identita, ed e la chiave con cui
    /// il registro di audit cita le persone.
    nome: Option<String>,
    /// Il ruolo nell'installazione.
    ruolo: Option<String>,
    /// **Tutte** le appartenenze volute, non una differenza da applicare.
    ///
    /// Il pannello della console salva lo stato che si vede: manda l'elenco
    /// intero e il server lo fa diventare vero in una transazione. Prima
    /// c'erano `azienda_id` + `amministratore` per aggiungerne una e
    /// `togli_da_azienda` per toglierne una, cioe tre campi per una cosa sola
    /// e un'operazione per volta: con un pannello che salva tutto insieme,
    /// un errore a meta avrebbe lasciato l'utente in uno stato che nessuno
    /// aveva chiesto.
    aziende: Option<Vec<Appartenenza>>,
    /// Reset della password dall'amministrazione: chiude le sessioni e
    /// obbliga l'interessato a sceglierne una sua al primo accesso.
    nuova_password: Option<String>,
}

#[derive(Deserialize)]
struct Appartenenza {
    azienda_id: i64,
    #[serde(default)]
    amministratore: bool,
}

async fn modifica_utente(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Path(utente_id): Path<i64>,
    Json(m): Json<ModificaUtente>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    // **Il confine.** Il bersaglio dev'essere una persona di una delle mie
    // aziende, e i poteri della piattaforma restano alla piattaforma.
    let mie = confine(&s, &chi).await;
    if let Some(mie) = &mie {
        let sue = id.aziende_di(utente_id).await.unwrap_or_default();
        if !sue.iter().any(|(aid, _)| mie.contains(aid)) {
            return (StatusCode::NOT_FOUND, "nessun utente con questo id").into_response();
        }
        if m.amministratore_piattaforma.is_some() {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "riservato_alla_piattaforma",
                    "detail": "l'amministratore di piattaforma lo nomina la piattaforma"
                })),
            )
                .into_response();
        }
    }

    // L'ordine conta. Il nome e il ruolo per primi, perche non possono
    // fallire per causa d'altri; i rifiuti che proteggono l'installazione
    // («e l'ultimo amministratore») vengono dopo, e fermano il salvataggio
    // prima di aver toccato quello che li riguarda.
    let ruolo_nuovo = match m.ruolo.as_deref() {
        None => None,
        Some("amministratore") => Some(Ruolo::Amministratore),
        Some("sviluppatore") => Some(Ruolo::Sviluppatore),
        Some(altro) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error": "ruolo", "detail": format!("ruolo sconosciuto «{altro}»")})),
            )
                .into_response()
        }
    };
    if let Err(e) = id
        .aggiorna_utente(utente_id, m.nome.as_deref(), ruolo_nuovo)
        .await
    {
        return errore(e);
    }
    match m.attivo {
        Some(false) => {
            if let Err(e) = id.disattiva(utente_id).await {
                return errore(e);
            }
        }
        Some(true) => {
            if let Err(e) = id.riattiva(utente_id).await {
                return errore(e);
            }
        }
        None => {}
    }
    if let Some(ref pw) = m.nuova_password {
        if let Err(e) = id.reimposta_password(utente_id, pw).await {
            return errore(e);
        }
        // Nel registro va CHE è stata reimpostata, mai il valore.
        s.audit.log(
            "amministrazione.password_reimpostata",
            Some(chi.username.clone()),
            serde_json::json!({"id": utente_id}),
        );
    }
    if let Some(v) = m.amministratore_piattaforma {
        if let Err(e) = id.imposta_amministratore_piattaforma(utente_id, v).await {
            // È qui che scatta il rifiuto «è l'ultimo»: va riportato parola per
            // parola, perché spiega da solo cosa fare.
            return errore(e);
        }
    }
    if let Some(volute) = m.aziende {
        let mut volute: Vec<(i64, Ruolo)> = volute
            .into_iter()
            .map(|a| {
                (
                    a.azienda_id,
                    if a.amministratore {
                        Ruolo::Amministratore
                    } else {
                        Ruolo::Sviluppatore
                    },
                )
            })
            .collect();
        if let Some(mie) = &mie {
            // `imposta_appartenenze` sostituisce l'elenco INTERO. Chi
            // amministra un'azienda ne vede solo una fetta, e salvando
            // cancellerebbe le appartenenze che non vede — quelle di un altro
            // cliente, che non sono cosa sua ne' da vedere ne' da togliere.
            // Quindi: si tiene cio che sta fuori dal suo confine e si
            // sostituisce solo cio che ci sta dentro.
            if volute.iter().any(|(aid, _)| !mie.contains(aid)) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "error": "fuori_dalle_tue_aziende",
                        "detail": "puoi cambiare solo le appartenenze alle aziende che amministri"
                    })),
                )
                    .into_response();
            }
            let fuori: Vec<(i64, Ruolo)> = id
                .aziende_di(utente_id)
                .await
                .unwrap_or_default()
                .into_iter()
                .filter(|(aid, _)| !mie.contains(aid))
                .collect();
            volute.extend(fuori);
        }
        if let Err(e) = id.imposta_appartenenze(utente_id, volute).await {
            return errore(e);
        }
    }
    s.audit.log(
        "amministrazione.utente_modificato",
        Some(chi.username.clone()),
        serde_json::json!({"id": utente_id, "attivo": m.attivo}),
    );
    StatusCode::NO_CONTENT.into_response()
}

// ── Posta ────────────────────────────────────────────────────────────────────
//
// La configurazione SMTP **dell'installazione**, distinta da quella del
// progetto. Serve a mandare le email che riguardano la piattaforma e non
// l'impianto: verifica dell'indirizzo alla registrazione, inviti, recupero
// password (Fase 5).
//
// Vive in `<config_dir>/smtp.yaml` con permessi 0600 — fuori dal progetto,
// quindi fuori da backup, export e deploy, perché non ha niente a che fare
// con l'impianto e non deve viaggiare con lui.

/// Il segnaposto della password. Stesso di `router.rs`: un secondo valore
/// «mascherato» sarebbe un secondo posto da ricordare.
const MASCHERA: &str = "********";

fn percorso_smtp(s: &AppState) -> std::path::PathBuf {
    s.config_dir.join("smtp.yaml")
}

pub(crate) async fn leggi_smtp(s: &AppState) -> Option<hmi_core::SmtpConfig> {
    let testo = tokio::fs::read_to_string(percorso_smtp(s)).await.ok()?;
    serde_yaml::from_str(&testo).ok()
}

/// `GET /api/amministrazione/smtp` — la configurazione, **senza la password**.
///
/// Un campo vuoto resta vuoto: mascherare il nulla direbbe al browser che una
/// password c'è quando non c'è, e al primo salvataggio il segnaposto tornerebbe
/// indietro come valore vero. È la stessa regola di `segreti.rs`.
async fn leggi_posta(State(s): State<AppState>) -> Response {
    match leggi_smtp(&s).await {
        Some(mut c) => {
            if c.password.as_deref().is_some_and(|p| !p.is_empty()) {
                c.password = Some(MASCHERA.to_string());
            }
            Json(serde_json::json!({"configurata": true, "smtp": c})).into_response()
        }
        None => Json(serde_json::json!({"configurata": false})).into_response(),
    }
}

/// `PUT /api/amministrazione/smtp` — scrive la configurazione.
///
/// Se la password arriva uguale al segnaposto si **tiene quella di prima**:
/// chi modifica l'indirizzo del server non deve essere costretto a ridigitare
/// una password che non ha mai visto.
async fn scrivi_posta(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Json(mut nuova): Json<hmi_core::SmtpConfig>,
) -> Response {
    if nuova.password.as_deref() == Some(MASCHERA) {
        nuova.password = leggi_smtp(&s).await.and_then(|v| v.password);
    }
    let testo = match serde_yaml::to_string(&nuova) {
        Ok(t) => t,
        Err(e) => return errore(e),
    };
    let p = percorso_smtp(&s);
    if let Err(e) = tokio::fs::write(&p, testo).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    info!(host = %nuova.host, "configurazione della posta salvata");
    // Nel registro va CHE è cambiata, non cosa: il contenuto è un segreto.
    s.audit.log(
        "amministrazione.smtp_salvata",
        Some(chi.username.clone()),
        serde_json::json!({"host": nuova.host}),
    );
    // Sul gateway, i progetti già aperti delle aziende senza una posta loro
    // usano quella dell'installazione (10-11-2026): prendono subito la nuova.
    if let (Some(regia), Some(id)) = (&s.regia, &s.identita) {
        for a in id.elenca_aziende().await.unwrap_or_default() {
            if smtp_di(&a).is_none() {
                regia.aggiorna_posta(&segmento_di(&a), Some(&nuova)).await;
            }
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct Prova {
    a: String,
}

/// `POST /api/amministrazione/smtp/prova` — manda un'email di prova.
///
/// Senza, una configurazione sbagliata si scopre il giorno in cui qualcuno si
/// registra e non riceve niente — cioè quando il guasto è invisibile e la
/// colpa sembra della registrazione.
async fn prova_posta(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Json(req): Json<Prova>,
) -> Response {
    let Some(cfg) = leggi_smtp(&s).await else {
        return (
            StatusCode::PRECONDITION_FAILED,
            "la posta non è configurata",
        )
            .into_response();
    };
    let destinatari = vec![req.a.clone()];
    let esito = tokio::task::spawn_blocking(move || {
        crate::notifications::invia_una_prova(
            &cfg,
            &destinatari,
            &format!("{} — prova di invio", hmi_core::prodotto::product_name()),
            &format!(
                "Se leggi questo messaggio, la configurazione della posta di {} funziona.",
                hmi_core::prodotto::product_name()
            ),
        )
    })
    .await;
    match esito {
        Ok(Ok(())) => {
            s.audit.log(
                "amministrazione.smtp_prova",
                Some(chi.username.clone()),
                serde_json::json!({"a": req.a, "esito": "ok"}),
            );
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(Err(e)) => {
            // L'errore di lettre va riportato per intero: dice quasi sempre
            // cosa non va (porta chiusa, credenziali, TLS), e riassumerlo
            // significherebbe buttare via l'unica informazione utile.
            (StatusCode::BAD_GATEWAY, e.to_string()).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// `POST /api/amministrazione/aziende/:id/smtp/prova` — un'email di prova con
/// la posta **dell'azienda** (10-11-2026), quella salvata.
///
/// La apre chi amministra l'azienda, non solo la piattaforma: la posta
/// dell'azienda è sua, e una configurazione che non si può provare si scopre
/// sbagliata il giorno dell'allarme.
async fn prova_posta_azienda(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Path(azienda_id): Path<i64>,
    Json(req): Json<Prova>,
) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    // Lo stesso confine di `modifica_azienda`: 404, perché che quell'azienda
    // esista non è cosa sua.
    if let Some(mie) = confine(&s, &chi).await {
        if !mie.contains(&azienda_id) {
            return (StatusCode::NOT_FOUND, "nessuna azienda con questo id").into_response();
        }
    }
    let tutte = id.elenca_aziende().await.unwrap_or_default();
    let Some(a) = tutte.into_iter().find(|a| a.id == azienda_id) else {
        return (StatusCode::NOT_FOUND, "nessuna azienda con questo id").into_response();
    };
    let Some(cfg) = smtp_di(&a) else {
        return (
            StatusCode::PRECONDITION_FAILED,
            "l'azienda non ha una posta sua (servono server e mittente)",
        )
            .into_response();
    };
    let destinatari = vec![req.a.clone()];
    let esito = tokio::task::spawn_blocking(move || {
        crate::notifications::invia_una_prova(
            &cfg,
            &destinatari,
            &format!("{} — prova di invio", hmi_core::prodotto::product_name()),
            &format!(
                "Se leggi questo messaggio, la posta della tua azienda su {} funziona.",
                hmi_core::prodotto::product_name()
            ),
        )
    })
    .await;
    match esito {
        Ok(Ok(())) => {
            s.audit.log(
                "amministrazione.smtp_azienda_prova",
                Some(chi.username.clone()),
                serde_json::json!({"azienda": azienda_id, "a": req.a, "esito": "ok"}),
            );
            StatusCode::NO_CONTENT.into_response()
        }
        // Per intero, come in `prova_posta`: l'errore di lettre dice cosa non va.
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ── Il router ────────────────────────────────────────────────────────────────

/// Tutte le rotte della console, **senza** il livello di autenticazione: lo
/// applica `router.rs`, insieme a `require_auth`, così il «chi può» sta in un
/// posto solo.
/// Le rotte aperte anche a chi amministra **un'azienda**, non la piattaforma.
///
/// Ognuna confina da sé ciò che restituisce: `elenca_aziende` dà le aziende
/// che chi guarda amministra, `elenca_utenti` le persone di quelle aziende.
/// Il confinamento sta **nell'handler** e non in un filtro attorno, perché
/// quello che va filtrato è il contenuto della risposta, non il diritto di
/// fare la chiamata.
///
/// **La posta dell'azienda** sta qui (10-11-2026): viaggia nel PATCH
/// dell'azienda e ha la sua prova, perché è dell'azienda. La posta
/// dell'**installazione** resta in [`rotte_di_piattaforma`].
pub fn rotte_di_azienda() -> Router<AppState> {
    Router::new()
        .route("/api/amministrazione/risorse", get(risorse))
        // I progetti aperti nel cloud, e la chiusura a mano (20-10-2026, ramo 1 della
        // chiusura dei residui): solo dove c'è una regia, cioè sul gateway.
        .route("/api/amministrazione/progetti-aperti", get(progetti_aperti))
        .route(
            "/api/amministrazione/progetti-aperti/:azienda/:nome",
            axum::routing::delete(chiudi_progetto_aperto),
        )
        .route("/api/amministrazione/aziende", get(elenca_aziende))
        .route("/api/amministrazione/aziende/:id", patch(modifica_azienda))
        .route(
            "/api/amministrazione/aziende/:id/smtp/prova",
            axum::routing::post(prova_posta_azienda),
        )
        .route(
            "/api/amministrazione/utenti",
            get(elenca_utenti).post(crea_utente),
        )
        .route("/api/amministrazione/utenti/:id", patch(modifica_utente))
        // Two-factor authentication (plan 2026-11-21-p6-2fa-e-ldap): a company
        // requires it of its members; a reset for a phone lost.
        .route(
            "/api/amministrazione/aziende/:id/require-2fa",
            get(crate::two_factor_routes::company_get).put(crate::two_factor_routes::company_put),
        )
        .route(
            "/api/amministrazione/utenti/:id/2fa/reset",
            axum::routing::post(crate::two_factor_routes::user_reset),
        )
        // I marchi si **leggono** per mostrarli; sceglierli è della
        // piattaforma (decisione del maintainer, 08-10-2026: un marchio è
        // anche il nome di qualcun altro).
        .route("/api/amministrazione/marchi", get(crate::marchi::elenca))
}

/// Le rotte che restano alla sola piattaforma.
///
/// Non sono di nessuna azienda: la posta è dell'installazione, i marchi sono
/// un catalogo comune, e creare un'azienda è l'atto con cui la piattaforma
/// accetta un cliente nuovo.
///
/// La posta dell'installazione è quella di PIN, registrazione e ciclo degli
/// account, e il ripiego delle aziende senza una posta loro. Quella di
/// un'azienda sta in [`rotte_di_azienda`] (10-11-2026).
pub fn rotte_di_piattaforma() -> Router<AppState> {
    Router::new()
        // The trash of companies and users (11-12-2026): only the platform.
        .merge(crate::admin_trash::routes())
        .route(
            "/api/amministrazione/aziende",
            axum::routing::post(crea_azienda),
        )
        .route(
            "/api/amministrazione/aziende/:id/sign-up",
            axum::routing::delete(reject_sign_up),
        )
        .route(
            "/api/amministrazione/smtp",
            get(leggi_posta).put(scrivi_posta),
        )
        // The platform requires 2FA of every account.
        .route(
            "/api/amministrazione/require-2fa",
            get(crate::two_factor_routes::platform_get).put(crate::two_factor_routes::platform_put),
        )
        .route(
            "/api/amministrazione/smtp/prova",
            axum::routing::post(prova_posta),
        )
        // The AI price list (plan 2026-11-17-ia-a-scelta-del-cliente, F2): of
        // the installation, edited only here.
        .route(
            "/api/amministrazione/ai-prices",
            get(read_ai_prices).put(save_ai_prices),
        )
        .route(
            "/api/amministrazione/ai-prices/refresh",
            axum::routing::post(refresh_ai_prices),
        )
        // I marchi hanno un modulo loro (`marchi.rs`): sono file, non righe
        // di database, e portano con sé la questione di come servirli senza
        // che un SVG caricato da terzi possa eseguire script.
        .route(
            "/api/amministrazione/marchi/:id",
            axum::routing::put(crate::marchi::salva).delete(crate::marchi::elimina),
        )
        .route(
            "/api/amministrazione/marchi/:id/file/:nome",
            axum::routing::put(crate::marchi::carica_file),
        )
}

// ── The AI price list ────────────────────────────────────────────────────────
//
// The gateway resolves it (manual rows, models.dev, built-in table) and pushes
// it into the project containers; see `ai/price_list.rs`.

/// `GET /api/amministrazione/ai-prices` — the prices in effect, and the
/// manual rows as they were written.
async fn read_ai_prices(State(s): State<AppState>) -> Response {
    Json(serde_json::json!({
        "resolved": crate::ai::price_list::current(&s.config_dir),
        "manual": crate::ai::price_list::manual_as_written(&s.config_dir),
    }))
    .into_response()
}

/// `PUT /api/amministrazione/ai-prices` — the manual rows, as JSON. Refused
/// whole on any wrong price: a 0 typed by mistake would switch the spending
/// cap off for every project.
///
/// Only on the gateway: a panel or a local IDE keeps its list up to date by
/// itself and nobody edits it (maintainer's decision, 17-11-2026).
async fn save_ai_prices(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
    Json(body): Json<serde_json::Value>,
) -> Response {
    if s.regia.is_none() {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error": "ai_prices_cloud_only"})),
        )
            .into_response();
    }
    let list = match crate::ai::price_list::save_manual(&s.config_dir, &body) {
        Ok(l) => l,
        Err(detail) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "ai_prices_invalid", "detail": detail})),
            )
                .into_response()
        }
    };
    s.audit.log(
        "amministrazione.ai_prices_saved",
        Some(chi.username.clone()),
        serde_json::json!({}),
    );
    crate::ai::price_list::push(&s).await;
    Json(list).into_response()
}

/// `POST /api/amministrazione/ai-prices/refresh` — «Update now»: downloads
/// models.dev without waiting for the daily round.
async fn refresh_ai_prices(
    State(s): State<AppState>,
    Extension(chi): Extension<AuthUser>,
) -> Response {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let outcome = crate::ai::price_list::refresh(
        &s.config_dir,
        &reqwest::Client::new(),
        crate::ai::price_list::MODELS_DEV_URL,
        now,
    )
    .await;
    s.audit.log(
        "amministrazione.ai_prices_refreshed",
        Some(chi.username.clone()),
        serde_json::json!({"ok": outcome.is_ok()}),
    );
    // Even a failed download rewrote the file with its error.
    crate::ai::price_list::push(&s).await;
    match outcome {
        Ok(list) => Json(list).into_response(),
        Err(detail) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": "ai_prices_refresh_failed", "detail": detail})),
        )
            .into_response(),
    }
}

// ── Le risorse ───────────────────────────────────────────────────────────────
//
// La prima pagina della console (decisione del maintainer, 08-10-2026): «un
// sinottico dove poter visualizzare in un colpo d'occhio unico tutte le
// risorse disponibili e quante sono al limite».
//
// Due risorse hanno un tetto concordato — lo **spazio** e i **progetti
// aperti** — e una terza, lo stato della macchina, non è di nessuna azienda
// ma dice se il limite vero sta arrivando per tutti.
//
// **Lo spazio si spacca in progetti e storico.** Chi arriva al limite ci
// arriva quasi sempre per lo storico, che cresce da solo nel tempo mentre i
// sinottici no: dire «sei pieno» senza dire di cosa non aiuta a decidere cosa
// cancellare.

/// Per quanto vale una misura prima di rifarla.
///
/// Sommare le dimensioni di un albero di cartelle costa, e il sinottico si
/// apre spesso: si misura una volta al minuto e si serve l'ultimo valore. Il
/// momento della misura viaggia nella risposta — **un dato vecchio che si
/// dichiara vecchio è utile, uno che finge di essere fresco no**.
const VALIDITA_MISURA_MS: u64 = 60_000;

static MISURA: std::sync::OnceLock<tokio::sync::Mutex<Option<(u64, serde_json::Value)>>> =
    std::sync::OnceLock::new();

async fn risorse(State(s): State<AppState>, Extension(chi): Extension<AuthUser>) -> Response {
    let id = match identita(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let mie = confine(&s, &chi).await;

    let cella = MISURA.get_or_init(|| tokio::sync::Mutex::new(None));
    let mut cache = cella.lock().await;
    let adesso = hmi_core::now_ms();
    let fresca = cache
        .as_ref()
        .is_some_and(|(quando, _)| adesso.saturating_sub(*quando) < VALIDITA_MISURA_MS);

    if !fresca {
        let aziende = id.elenca_aziende().await.unwrap_or_default();
        let radice = s.projects_root.as_ref().clone();
        let misurato = tokio::task::spawn_blocking(move || {
            let mut righe = Vec::new();
            for a in &aziende {
                // La stessa misura che usa chi RIFIUTA (`quota_spazio`), non
                // una seconda copia: un cruscotto che conta in un modo e un
                // rifiuto che conta in un altro si contraddicono, e chi li
                // guarda non sa a quale credere.
                let (progetti, storico) = crate::projects::spazio_di_azienda(&radice, a, &aziende);
                righe.push(serde_json::json!({
                    "id": a.id,
                    "nome": a.nome,
                    "implicita": a.implicita,
                    // Come il gateway nomina l'azienda nei progetti aperti: il segmento
                    // dell'URL, `-` per l'implicita (la cui cartella è vuota) e la
                    // cartella per le altre (`gateway/rotte.rs`). Senza, la console non
                    // saprebbe a chi attribuire un progetto aperto.
                    "segmento": segmento_di(a),
                    "progetti_byte": progetti,
                    "storico_byte": storico,
                    "max_byte": a.max_byte,
                    "max_progetti_aperti": a.max_progetti_aperti,
                    // Quanti progetti in tutto, e quanti ne ha adesso: la
                    // console mostra la frazione come per lo spazio, perche'
                    // una quota senza il numero corrente non dice niente a
                    // chi deve decidere se alzarla (28-10-2026).
                    "max_progetti_totali": a.max_progetti_totali,
                    "progetti": crate::projects::quanti_progetti(&radice, a, &aziende),
                    // **L'azienda di una persona sola**, nata con lei alla
                    // registrazione: serve a non confondere venti curiosi con
                    // venti clienti.
                    "personale": a.personale,
                    // Il tetto dei pannelli è un **dato concordato che si
                    // mostra**, non una quota applicata: la console lo scrive
                    // accanto al numero vero e nessuno rifiuta niente
                    // (decisione del maintainer, 21-10-2026 — prima di fermare
                    // qualcosa va deciso quando una licenza si libera, e non lo
                    // è ancora).
                    "max_pannelli": a.max_pannelli,
                }));
            }
            righe
        })
        .await
        .unwrap_or_default();

        let mut sys = sysinfo::System::new_all();
        sys.refresh_all();
        let dischi = sysinfo::Disks::new_with_refreshed_list();
        let disco = dischi.list().first();
        let macchina = serde_json::json!({
            "disco_totale_byte": disco.map(|d| d.total_space()).unwrap_or(0),
            "disco_libero_byte": disco.map(|d| d.available_space()).unwrap_or(0),
            "ram_totale_byte": sys.total_memory(),
            "ram_usata_byte": sys.used_memory(),
            "cpu_percento": sys.global_cpu_info().cpu_usage(),
        });
        *cache = Some((
            adesso,
            serde_json::json!({"aziende": misurato, "macchina": macchina}),
        ));
    }

    let (quando, dati) = cache.clone().unwrap_or((adesso, serde_json::json!({})));
    drop(cache);

    let mut aziende = dati
        .get("aziende")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if let Some(ids) = &mie {
        aziende.retain(|a| {
            a.get("id")
                .and_then(|x| x.as_i64())
                .is_some_and(|x| ids.contains(&x))
        });
    }

    // Quanti progetti sono aperti **adesso**. Sul gateway li conta la regia, per
    // azienda, ed è lì che il tetto si applica (`gateway/rotte.rs`); fino al
    // 20-10-2026 qui si leggeva `project_dir`, che sul gateway è sempre vuoto, e la
    // console mostrava 0 / N a ogni azienda. Fuori dalla cache dei 60 secondi: contare
    // una mappa in memoria non costa niente.
    let progetti_aperti_ora = match &s.regia {
        Some(regia) => {
            let mut totale = 0usize;
            for a in aziende.iter_mut() {
                let seg = a
                    .get("segmento")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let n = regia.aperti_di(&seg).await;
                totale += n;
                if let Some(o) = a.as_object_mut() {
                    o.insert("progetti_aperti".into(), serde_json::json!(n));
                }
            }
            totale
        }
        None => usize::from(s.project_dir.read().await.is_some()),
    };

    // How many members each company has (11-12-2026): the Companies table
    // shows it, and the delete confirmation will. One query, out of the cache.
    let members = id.count_members().await.unwrap_or_default();
    for a in aziende.iter_mut() {
        let n = a
            .get("id")
            .and_then(|x| x.as_i64())
            .and_then(|x| members.get(&x).copied())
            .unwrap_or(0);
        if let Some(o) = a.as_object_mut() {
            o.insert("utenti".into(), serde_json::json!(n));
        }
    }

    // Quanti pannelli ha ogni azienda, e quanti sono accesi adesso (21-10-2026).
    // Fuori dalla cache dei 60 secondi come i progetti aperti: sono due `filter`
    // su una lista in memoria. Il numero c'era già nel file del gateway e non lo
    // leggeva nessuno — la console mostrava le aziende senza dire quanti
    // dispositivi avessero in campo.
    if let Some(abbinati) = s.pannelli_abbinati.as_ref() {
        let collegati = match s.tunnel.as_ref() {
            Some(r) => r.collegati().await,
            None => vec![],
        };
        for a in aziende.iter_mut() {
            let seg = a
                .get("segmento")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let (quanti, accesi) = abbinati.conta_di(&seg, &collegati);
            if let Some(o) = a.as_object_mut() {
                o.insert("pannelli".into(), serde_json::json!(quanti));
                o.insert("pannelli_collegati".into(), serde_json::json!(accesi));
            }
        }
    }

    Json(serde_json::json!({
        "aziende": aziende,
        // Lo stato della macchina non è di nessuna azienda: lo vede solo chi
        // amministra la piattaforma.
        "macchina": if mie.is_none() { dati.get("macchina").cloned() } else { None },
        "misurato_ms": quando,
        "validita_ms": VALIDITA_MISURA_MS,
        "progetti_aperti_ora": progetti_aperti_ora,
        "progetti_aperti_si_applicano": s.regia.is_some(),
        // The space quota refuses (18-12-2026): `false` on a gateway with
        // `--gateway-quota-spazio off`, where the sizes above are only shown.
        "quota_spazio_applicata": crate::quota::applicata(&s),
        // Il conteggio dei pannelli esiste solo dove c'è il gateway: su un
        // pannello o su un IDE locale la console non deve mostrare «0 pannelli»,
        // che sarebbe falso, ma non mostrare niente.
        "pannelli_si_contano": s.pannelli_abbinati.is_some(),
    }))
    .into_response()
}

/// **Il confine della console** messo alla prova (10-11-2026). Fino a oggi non
/// c'era un test: il confine si reggeva sulla lettura del codice. Nasce con la
/// posta dell'azienda, l'unico campo che lo sposta di proposito — e un
/// confine spostato di proposito si distingue da uno spostato per omissione
/// solo se qualcosa lo tiene fermo.
#[cfg(test)]
mod prove_confine {
    use super::*;
    use axum::body::to_bytes;

    struct Banco {
        s: AppState,
        acme: i64,
        rossi: i64,
        _dir: tempfile::TempDir,
    }

    async fn banco() -> Banco {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        let anna = id
            .crea_utente(
                "anna@acme.it",
                "Anna",
                "password-lunga",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap().id;
        let rossi = id.crea_azienda("Rossi").await.unwrap().id;
        id.iscrivi(acme, anna.id, Ruolo::Amministratore)
            .await
            .unwrap();
        s.identita = Some(id);
        Banco {
            s,
            acme,
            rossi,
            _dir: dir,
        }
    }

    fn utente(email: &str, piattaforma: bool) -> AuthUser {
        AuthUser {
            username: email.to_string(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: piattaforma,
        }
    }

    fn amministratrice() -> AuthUser {
        utente("anna@acme.it", false)
    }

    async fn modifica(b: &Banco, chi: AuthUser, id: i64, corpo: serde_json::Value) -> Response {
        let m: ModificaAzienda = serde_json::from_value(corpo).unwrap();
        modifica_azienda(State(b.s.clone()), Extension(chi), Path(id), Json(m)).await
    }

    async fn azienda(b: &Banco, id: i64) -> hmi_identita::Azienda {
        b.s.identita
            .as_ref()
            .unwrap()
            .elenca_aziende()
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.id == id)
            .unwrap()
    }

    async fn testo(r: Response) -> String {
        String::from_utf8(to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
    }

    /// La posta è dell'azienda: chi la amministra la imposta da sé.
    #[tokio::test]
    async fn l_amministratore_d_azienda_imposta_la_sua_posta() {
        let b = banco().await;
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": "mail.acme.it", "smtp_da": "allarmi@acme.it"}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let a = azienda(&b, b.acme).await;
        assert_eq!(a.smtp_host.as_deref(), Some("mail.acme.it"));
        assert_eq!(a.smtp_da.as_deref(), Some("allarmi@acme.it"));
    }

    /// Lo stato, il marchio e le quote restano della piattaforma.
    #[tokio::test]
    async fn lo_stato_resta_della_piattaforma() {
        let b = banco().await;
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"stato": "approvata"}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        assert!(testo(r).await.contains("riservato_alla_piattaforma"));
        // La piattaforma sì, e insieme alla posta.
        let r = modifica(
            &b,
            utente("root@sws.it", true),
            b.acme,
            serde_json::json!({"stato": "approvata", "smtp_host": "mail.acme.it"}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
    }

    /// L'azienda di un altro non esiste, nemmeno per la sua posta.
    #[tokio::test]
    async fn l_azienda_di_un_altro_e_un_404() {
        let b = banco().await;
        let r = modifica(
            &b,
            amministratrice(),
            b.rossi,
            serde_json::json!({"smtp_host": "mail.rossi.it"}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        assert_eq!(azienda(&b, b.rossi).await.smtp_host, None);
    }

    /// Il segnaposto tiene la password di prima, il campo vuoto la toglie, e
    /// la password non esce mai dall'elenco.
    #[tokio::test]
    async fn la_maschera_tiene_la_password_e_l_elenco_non_la_mostra() {
        let b = banco().await;
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": "mail.acme.it", "smtp_password": "segreta"}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": "altro.acme.it", "smtp_password": MASCHERA}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let a = azienda(&b, b.acme).await;
        assert_eq!(a.smtp_host.as_deref(), Some("altro.acme.it"));
        assert_eq!(a.smtp_password.as_deref(), Some("segreta"));

        let corpo =
            testo(elenca_aziende(State(b.s.clone()), Extension(amministratrice())).await).await;
        assert!(!corpo.contains("segreta"), "la password e uscita: {corpo}");
        assert!(!corpo.contains("\"smtp_password\""), "{corpo}");
        assert!(
            corpo.contains("\"smtp_password_impostata\":true"),
            "{corpo}"
        );

        // Vuota = toglila; un host di soli spazi = nessun server.
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": " ", "smtp_password": ""}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        let a = azienda(&b, b.acme).await;
        assert_eq!(a.smtp_host, None);
        assert_eq!(a.smtp_password, None);
    }

    #[tokio::test]
    async fn una_porta_fuori_misura_si_rifiuta() {
        let b = banco().await;
        let r = modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_porta": 70000}),
        )
        .await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }

    /// La prova: 412 senza una posta dell'azienda, 404 su un'azienda altrui.
    #[tokio::test]
    async fn la_prova_vuole_la_posta_e_il_confine() {
        let b = banco().await;
        for (id, atteso) in [
            (b.acme, StatusCode::PRECONDITION_FAILED),
            (b.rossi, StatusCode::NOT_FOUND),
        ] {
            let r = prova_posta_azienda(
                State(b.s.clone()),
                Extension(amministratrice()),
                Path(id),
                Json(Prova {
                    a: "anna@acme.it".into(),
                }),
            )
            .await;
            assert_eq!(r.status(), atteso);
        }
    }

    /// La catena azienda → installazione → niente.
    #[tokio::test]
    async fn la_posta_va_dall_azienda_all_installazione() {
        let b = banco().await;
        let a = azienda(&b, b.acme).await;
        assert!(smtp_di(&a).is_none());
        assert!(
            posta_per_azienda(&b.s, &a).await.is_none(),
            "né l'una né l'altra"
        );

        std::fs::write(
            b.s.config_dir.join("smtp.yaml"),
            "host: mail.sws.it\nfrom: sws@sws.it\n",
        )
        .unwrap();
        assert_eq!(
            posta_per_azienda(&b.s, &a).await.map(|c| c.host).as_deref(),
            Some("mail.sws.it"),
            "senza la sua, quella dell'installazione"
        );

        modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": "mail.acme.it", "smtp_da": "a@acme.it"}),
        )
        .await;
        let a = azienda(&b, b.acme).await;
        let c = posta_per_azienda(&b.s, &a).await.unwrap();
        assert_eq!(c.host, "mail.acme.it", "la sua viene prima");
        assert_eq!(c.port, None, "la porta assente la mette build_transport");
    }

    /// Un server senza mittente non è una posta: non nasconde quella
    /// dell'installazione.
    #[tokio::test]
    async fn senza_mittente_non_e_una_posta() {
        let b = banco().await;
        modifica(
            &b,
            amministratrice(),
            b.acme,
            serde_json::json!({"smtp_host": "mail.acme.it"}),
        )
        .await;
        assert!(smtp_di(&azienda(&b, b.acme).await).is_none());
    }
}

/// The AI price list from the platform console: platform only, a wrong price
/// refused, only on the gateway.
#[cfg(test)]
mod ai_prices_routes {
    use super::*;
    use crate::gateway::{
        podman::Podman,
        progetti::{ComeRaggiungere, Regia},
    };

    fn user(platform: bool) -> AuthUser {
        AuthUser {
            username: "anna@acme.it".into(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: platform,
        }
    }

    /// The platform group with its guard, as the router mounts it, behind a
    /// session of `who`. Returns the base URL.
    async fn serve(s: AppState, who: AuthUser) -> String {
        let app = rotte_di_piattaforma()
            .route_layer(axum::middleware::from_fn(
                crate::router::require_amministratore_piattaforma,
            ))
            .layer(Extension(who))
            .with_state(s);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        format!("http://127.0.0.1:{port}/api/amministrazione/ai-prices")
    }

    async fn gateway_state(dir: &std::path::Path) -> AppState {
        let regia = Regia::nuova(
            Podman::nuovo(dir.join("podman.sock")),
            "immagine-di-prova",
            dir,
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );
        crate::router::build_di_prova(dir, None, Some(std::sync::Arc::new(regia)))
            .await
            .2
    }

    #[tokio::test]
    async fn a_company_admin_cannot_read_nor_write_the_prices() {
        let dir = tempfile::tempdir().unwrap();
        let url = serve(gateway_state(dir.path()).await, user(false)).await;
        let http = reqwest::Client::new();
        assert_eq!(http.get(&url).send().await.unwrap().status(), 403);
        let r = http
            .put(&url)
            .json(&serde_json::json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        let r = http.post(format!("{url}/refresh")).send().await.unwrap();
        assert_eq!(r.status(), 403);
    }

    #[tokio::test]
    async fn a_zero_price_is_refused_and_a_good_one_saved() {
        let dir = tempfile::tempdir().unwrap();
        let url = serve(gateway_state(dir.path()).await, user(true)).await;
        let http = reqwest::Client::new();
        let zero = serde_json::json!({"models": {"anthropic": {"claude-opus-5-5": {"input": 0, "output": 25}}}});
        let r = http.put(&url).json(&zero).send().await.unwrap();
        assert_eq!(r.status(), 400);
        let body: serde_json::Value = r.json().await.unwrap();
        assert_eq!(body["error"], "ai_prices_invalid");
        assert!(!dir.path().join(crate::ai::price_list::MANUAL_FILE).exists());

        let good = serde_json::json!({"models": {"anthropic": {"claude-opus-5-5": {"input": 4.5, "output": 22}}}});
        let r = http.put(&url).json(&good).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let got: serde_json::Value = http.get(&url).send().await.unwrap().json().await.unwrap();
        assert_eq!(got["manual"], good);
        let row = &got["resolved"]["models"]["anthropic"]["claude-opus-5-5"];
        assert_eq!(row["input"], 4.5);
        assert_eq!(row["origin"], "manual");
    }

    /// Off the gateway the list keeps itself up to date and is not edited.
    #[tokio::test]
    async fn manual_rows_are_saved_only_on_the_gateway() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let url = serve(s, user(true)).await;
        let good = serde_json::json!({"models": {"anthropic": {"claude-opus-5-5": {"input": 4.5, "output": 22}}}});
        let r = reqwest::Client::new()
            .put(&url)
            .json(&good)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 409);
        assert!(!dir.path().join(crate::ai::price_list::MANUAL_FILE).exists());
    }
}
