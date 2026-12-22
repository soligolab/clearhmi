//! The trash of companies and users, from the console (11-12-2026).
//!
//! Plan `docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md`,
//! phases C and D. Only the platform reaches these routes (maintainer's
//! choice: «solo l'amministratore di piattaforma»).
//!
//! - `GET  /api/amministrazione/aziende/:id/trash` — what goes with the
//!   company: members, projects, panels, open projects. The console shows it
//!   before it asks: it is the check the maintainer asked for.
//! - `POST /api/amministrazione/aziende/:id/trash` — `{conferma: <name>,
//!   sposta_in?: <company id>}`: the projects go in the trash with the
//!   company, or first move to another company with their panels.
//! - `POST /api/amministrazione/aziende/:id/restore`
//! - the same three for `utenti`, with the e-mail as `conferma`.
//!
//! What stays in `hmi-identita` (`trash.rs`) is who is in the trash; the
//! folders and the panels are here and in `crate::trash`.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use hmi_identita::{Azienda, Identita, TrashRefusal};
use serde::Deserialize;
use serde_json::json;

use crate::router::{AppState, AuthUser};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/amministrazione/aziende/:id/trash",
            get(company_summary).post(trash_company),
        )
        .route(
            "/api/amministrazione/aziende/:id/restore",
            post(restore_company),
        )
        .route(
            "/api/amministrazione/utenti/:id/trash",
            get(user_summary).post(trash_user),
        )
        .route(
            "/api/amministrazione/utenti/:id/restore",
            post(restore_user),
        )
}

#[allow(clippy::result_large_err)]
fn store(s: &AppState) -> Result<&Identita, Response> {
    s.identita.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "no identity store on this installation",
        )
            .into_response()
    })
}

fn failed(e: impl std::fmt::Display) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
}

fn refused(error: &str, detail: impl std::fmt::Display) -> Response {
    (
        StatusCode::CONFLICT,
        // `code` is the key of the console's text (`apiError.<code>`).
        Json(json!({ "code": error, "error": error, "detail": detail.to_string() })),
    )
        .into_response()
}

fn refusal(r: TrashRefusal) -> Response {
    match r {
        TrashRefusal::NotFound => (StatusCode::NOT_FOUND, r.to_string()).into_response(),
        TrashRefusal::Implicit => refused("implicit_company", r),
        TrashRefusal::AlreadyInTrash => refused("already_in_trash", r),
        TrashRefusal::PlatformAdmin => refused("platform_admin", r),
    }
}

/// The URL segment of a company on the gateway: `-` for the implicit one.
fn segment(a: &Azienda) -> String {
    if a.implicita {
        crate::project_registry::AZIENDA_IMPLICITA.to_string()
    } else {
        a.cartella.clone()
    }
}

#[allow(clippy::result_large_err)]
async fn company(id: &Identita, company_id: i64) -> Result<(Azienda, Vec<Azienda>), Response> {
    let all = id.elenca_aziende().await.map_err(failed)?;
    match all.iter().find(|a| a.id == company_id) {
        Some(a) => Ok((a.clone(), all)),
        None => Err((StatusCode::NOT_FOUND, "company not found").into_response()),
    }
}

/// The projects of a company folder, each with its trash state.
fn projects(s: &AppState, a: &Azienda) -> Vec<serde_json::Value> {
    if a.cartella.is_empty() {
        return vec![];
    }
    let dir = s.projects_root.join(&a.cartella);
    crate::trash::projects_in(&dir)
        .into_iter()
        .map(|n| {
            let t = crate::trash::read(&dir.join(&n));
            json!({ "nome": n, "cestino": t })
        })
        .collect()
}

async fn panels_of(s: &AppState, seg: &str) -> Option<usize> {
    let paired = s.pannelli_abbinati.as_ref()?;
    let on = match s.tunnel.as_ref() {
        Some(r) => r.collegati().await,
        None => vec![],
    };
    Some(paired.conta_di(seg, &on).0)
}

async fn close_open_projects(s: &AppState, folder: &str) -> usize {
    let Some(regia) = s.regia.as_ref() else {
        return 0;
    };
    let mut n = 0;
    for open in regia.elenco().await {
        if open.azienda == folder {
            match regia.chiudi(&open.riferimento).await {
                Ok(()) => n += 1,
                Err(e) => tracing::warn!(project = %open.riferimento, "not closed: {e:#}"),
            }
        }
    }
    n
}

/// The e-mails of the members of a company, active or not.
async fn members(id: &Identita, company_id: i64) -> Vec<String> {
    let mut out = Vec::new();
    for u in id.elenca().await.unwrap_or_default() {
        let of = id.aziende_di(u.id).await.unwrap_or_default();
        if of.iter().any(|(a, _)| *a == company_id) {
            out.push(u.email);
        }
    }
    out
}

// ── Companies ────────────────────────────────────────────────────────────────

async fn company_summary(State(s): State<AppState>, Path(company_id): Path<i64>) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let (a, _) = match company(id, company_id).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    let seg = segment(&a);
    let open = match s.regia.as_ref() {
        Some(r) => Some(r.aperti_di(&a.cartella).await),
        None => None,
    };
    let trashed = id.trashed_companies().await.unwrap_or_default();
    Json(json!({
        "id": a.id,
        "nome": a.nome,
        "implicita": a.implicita,
        "utenti": members(id, a.id).await,
        "progetti": projects(&s, &a),
        "pannelli": panels_of(&s, &seg).await,
        "aperti": open,
        "cestino": trashed.get(&a.id),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct TrashCompany {
    /// The name of the company, typed again.
    conferma: String,
    /// Move the projects (and the panels) here first, instead of the trash.
    #[serde(default)]
    sposta_in: Option<i64>,
}

async fn trash_company(
    State(s): State<AppState>,
    Extension(who): Extension<AuthUser>,
    Path(company_id): Path<i64>,
    Json(req): Json<TrashCompany>,
) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let (a, all) = match company(id, company_id).await {
        Ok(x) => x,
        Err(r) => return r,
    };
    if req.conferma.trim() != a.nome.trim() {
        return refused(
            "name_does_not_match",
            "type the name of the company to confirm",
        );
    }
    if a.implicita || a.cartella.is_empty() {
        return refusal(TrashRefusal::Implicit);
    }
    let trashed = id.trashed_companies().await.unwrap_or_default();
    if trashed.contains_key(&a.id) {
        return refusal(TrashRefusal::AlreadyInTrash);
    }
    let _switch = s.project_switch_lock.lock().await;
    close_open_projects(&s, &a.cartella).await;
    let from = s.projects_root.join(&a.cartella);

    // First the move, if asked: all the names or none.
    let mut moved: Vec<String> = vec![];
    let mut panels_moved: Vec<String> = vec![];
    if let Some(target_id) = req.sposta_in {
        let Some(target) = all.iter().find(|x| x.id == target_id) else {
            return (StatusCode::NOT_FOUND, "target company not found").into_response();
        };
        if target.id == a.id || trashed.contains_key(&target.id) {
            return refused(
                "bad_target",
                "the projects go to another company, not in the trash",
            );
        }
        let to = if target.cartella.is_empty() {
            s.projects_root.as_ref().clone()
        } else {
            s.projects_root.join(&target.cartella)
        };
        // In the root a project cannot take the name of a company folder.
        let reserved: Vec<String> = if target.cartella.is_empty() {
            all.iter()
                .filter(|x| !x.cartella.is_empty())
                .map(|x| x.cartella.clone())
                .collect()
        } else {
            vec![]
        };
        let (f, t) = (from.clone(), to.clone());
        match tokio::task::spawn_blocking(move || crate::trash::move_projects(&f, &t, &reserved))
            .await
        {
            Ok(Ok(names)) => moved = names,
            Ok(Err(crate::trash::MoveRefusal::Taken(names))) => {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({
                        "code": "names_taken",
                        "error": "names_taken",
                        "detail": "these projects have a name that the target company uses already: rename them first",
                        "nomi": names.join(", "),
                    })),
                )
                    .into_response()
            }
            Ok(Err(crate::trash::MoveRefusal::Io(e))) => return failed(e),
            Err(e) => return failed(e),
        }
        for n in &moved {
            s.known_projects
                .remove(&crate::project_registry::riferimento(&a.cartella, n))
                .await;
        }
        if let Some(paired) = s.pannelli_abbinati.as_ref() {
            panels_moved = paired
                .move_company(&a.cartella, &segment(target))
                .unwrap_or_default();
        }
        s.audit.log(
            "amministrazione.progetti_spostati",
            Some(who.username.clone()),
            json!({ "da": a.id, "a": target.id, "progetti": moved, "pannelli": panels_moved }),
        );
    }

    let now = hmi_core::now_ms();
    match id.trash_company(a.id, &who.username, now).await {
        Ok(Ok(_)) => {}
        Ok(Err(r)) => return refusal(r),
        Err(e) => return failed(e),
    }
    let f = from.clone();
    let by = who.username.clone();
    let marked =
        tokio::task::spawn_blocking(move || crate::trash::mark_company_projects(&f, &by, now))
            .await
            .unwrap_or(0);
    tracing::info!(company = %a.nome, marked, moved = moved.len(), "company in the trash");
    s.audit.log(
        "amministrazione.azienda_cestinata",
        Some(who.username.clone()),
        json!({ "id": a.id, "nome": a.nome, "progetti_nel_cestino": marked, "progetti_spostati": moved.len() }),
    );
    let trashed = id.trashed_companies().await.unwrap_or_default();
    Json(json!({
        "cestino": trashed.get(&a.id),
        "progetti_nel_cestino": marked,
        "progetti_spostati": moved,
        "pannelli_spostati": panels_moved,
    }))
    .into_response()
}

async fn restore_company(
    State(s): State<AppState>,
    Extension(who): Extension<AuthUser>,
    Path(company_id): Path<i64>,
) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let back = match id.restore_company(company_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return refused("not_in_trash", "the company is not in the trash"),
        Err(e) => return failed(e),
    };
    let n = unmark(&s, &back.folder).await;
    s.audit.log(
        "amministrazione.azienda_ripristinata",
        Some(who.username.clone()),
        json!({ "id": back.id, "nome": back.name, "progetti": n }),
    );
    Json(json!({ "progetti_ripristinati": n })).into_response()
}

async fn unmark(s: &AppState, folder: &str) -> usize {
    if folder.is_empty() {
        return 0;
    }
    let dir = s.projects_root.join(folder);
    tokio::task::spawn_blocking(move || crate::trash::unmark_company_projects(&dir))
        .await
        .unwrap_or(0)
}

// ── Users ────────────────────────────────────────────────────────────────────

async fn user_summary(State(s): State<AppState>, Path(user_id): Path<i64>) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let Some(u) = id
        .elenca()
        .await
        .unwrap_or_default()
        .into_iter()
        .find(|u| u.id == user_id)
    else {
        return (StatusCode::NOT_FOUND, "user not found").into_response();
    };
    let all = id.elenca_aziende().await.unwrap_or_default();
    let alone = id.sole_member_companies(u.id).await.unwrap_or_default();
    let mut with = Vec::new();
    for c in &alone {
        let Some(a) = all.iter().find(|a| a.id == c.id) else {
            continue;
        };
        with.push(json!({
            "id": a.id,
            "nome": a.nome,
            "progetti": projects(&s, a).len(),
            "pannelli": panels_of(&s, &segment(a)).await,
        }));
    }
    let of = id.aziende_di(u.id).await.unwrap_or_default().len();
    let trashed = id.trashed_users().await.unwrap_or_default();
    Json(json!({
        "id": u.id,
        "email": u.email,
        "amministratore_piattaforma": u.amministratore_piattaforma,
        "aziende_con_lui": with,
        "altre_aziende": of.saturating_sub(alone.len()),
        "cestino": trashed.get(&u.id),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct TrashUser {
    /// The e-mail of the user, typed again.
    conferma: String,
}

async fn trash_user(
    State(s): State<AppState>,
    Extension(who): Extension<AuthUser>,
    Path(user_id): Path<i64>,
    Json(req): Json<TrashUser>,
) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let Some(u) = id
        .elenca()
        .await
        .unwrap_or_default()
        .into_iter()
        .find(|u| u.id == user_id)
    else {
        return (StatusCode::NOT_FOUND, "user not found").into_response();
    };
    if !req.conferma.trim().eq_ignore_ascii_case(u.email.trim()) {
        return refused(
            "email_does_not_match",
            "type the e-mail of the user to confirm",
        );
    }
    if u.email.eq_ignore_ascii_case(&who.username) {
        return refused("yourself", "you cannot put yourself in the trash");
    }
    let now = hmi_core::now_ms();
    let with = match id.trash_user(u.id, &who.username, now).await {
        Ok(Ok(w)) => w,
        Ok(Err(r)) => return refusal(r),
        Err(e) => return failed(e),
    };
    let _switch = s.project_switch_lock.lock().await;
    let mut marked = 0;
    for c in &with {
        close_open_projects(&s, &c.folder).await;
        if c.folder.is_empty() {
            continue;
        }
        let dir = s.projects_root.join(&c.folder);
        let by = who.username.clone();
        marked += tokio::task::spawn_blocking(move || {
            crate::trash::mark_company_projects(&dir, &by, now)
        })
        .await
        .unwrap_or(0);
    }
    s.audit.log(
        "amministrazione.utente_cestinato",
        Some(who.username.clone()),
        json!({ "id": u.id, "aziende": with.iter().map(|c| c.id).collect::<Vec<_>>(), "progetti": marked }),
    );
    Json(json!({
        "aziende": with.iter().map(|c| json!({"id": c.id, "nome": c.name})).collect::<Vec<_>>(),
        "progetti_nel_cestino": marked,
    }))
    .into_response()
}

async fn restore_user(
    State(s): State<AppState>,
    Extension(who): Extension<AuthUser>,
    Path(user_id): Path<i64>,
) -> Response {
    let id = match store(&s) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let back = match id.restore_user(user_id).await {
        Ok(Some(b)) => b,
        Ok(None) => return refused("not_in_trash", "the user is not in the trash"),
        Err(e) => return failed(e),
    };
    let mut n = 0;
    for c in &back {
        n += unmark(&s, &c.folder).await;
    }
    s.audit.log(
        "amministrazione.utente_ripristinato",
        Some(who.username.clone()),
        json!({ "id": user_id, "aziende": back.iter().map(|c| c.id).collect::<Vec<_>>(), "progetti": n }),
    );
    Json(json!({ "aziende": back.len(), "progetti_ripristinati": n })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(dir: &std::path::Path, name: &str) {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(dir.join(name).join("project.yaml"), "meta: {name: x}\n").unwrap();
    }

    async fn body(r: Response) -> (StatusCode, serde_json::Value) {
        let st = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (st, serde_json::from_slice(&b).unwrap_or_default())
    }

    fn admin() -> Extension<AuthUser> {
        Extension(AuthUser {
            username: "root@x.it".into(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: true,
        })
    }

    /// The way of the console: the summary, a wrong name, the trash, the
    /// members who lose the company, the restore.
    #[tokio::test]
    async fn a_company_goes_in_the_trash_with_its_projects_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        id.crea_utente(
            "root@x.it",
            "R",
            "password-lunga",
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        let mario = id
            .crea_utente(
                "mario@x.it",
                "M",
                "password-lunga",
                hmi_identita::Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap();
        id.iscrivi(acme.id, mario.id, hmi_identita::Ruolo::Amministratore)
            .await
            .unwrap();
        s.identita = Some(id.clone());
        let folder = s.projects_root.join(&acme.cartella);
        project(&folder, "bench");

        let (st, v) = body(company_summary(State(s.clone()), Path(acme.id)).await).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["utenti"], json!(["mario@x.it"]));
        assert_eq!(v["progetti"][0]["nome"], "bench");
        assert!(v["cestino"].is_null());

        let ask = |name: &str| {
            Json(TrashCompany {
                conferma: name.into(),
                sposta_in: None,
            })
        };
        let (st, v) =
            body(trash_company(State(s.clone()), admin(), Path(acme.id), ask("Acm")).await).await;
        assert_eq!(
            (st, v["error"].as_str()),
            (StatusCode::CONFLICT, Some("name_does_not_match"))
        );
        assert!(!crate::trash::is_trashed(&folder.join("bench")));

        let (st, v) =
            body(trash_company(State(s.clone()), admin(), Path(acme.id), ask("Acme")).await).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        assert_eq!(v["progetti_nel_cestino"], 1);
        assert!(crate::trash::is_trashed(&folder.join("bench")));
        let member = AuthUser {
            username: "mario@x.it".into(),
            amministratore_piattaforma: false,
            ..admin().0
        };
        let theirs = crate::projects::appartenenze_di(&s, Some(&member)).await;
        assert!(
            theirs.ids.is_empty(),
            "the member does not see the company any more"
        );

        let (st, _) = body(restore_company(State(s.clone()), admin(), Path(acme.id)).await).await;
        assert_eq!(st, StatusCode::OK);
        assert!(!crate::trash::is_trashed(&folder.join("bench")));
        assert_eq!(
            crate::projects::appartenenze_di(&s, Some(&member))
                .await
                .ids,
            vec![acme.id]
        );
    }

    /// The other way: the projects move to another company before the trash.
    #[tokio::test]
    async fn the_projects_move_to_another_company_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        id.crea_utente(
            "root@x.it",
            "R",
            "password-lunga",
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        let own = id.crea_azienda("Mario").await.unwrap();
        let pixsys = id.crea_azienda("Pixsys").await.unwrap();
        s.identita = Some(id.clone());
        project(&s.projects_root.join(&own.cartella), "bench");
        project(&s.projects_root.join(&pixsys.cartella), "other");

        let req = Json(TrashCompany {
            conferma: "Mario".into(),
            sposta_in: Some(pixsys.id),
        });
        let (st, v) = body(trash_company(State(s.clone()), admin(), Path(own.id), req).await).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        assert_eq!(v["progetti_spostati"], json!(["bench"]));
        assert_eq!(v["progetti_nel_cestino"], 0);
        let moved = s.projects_root.join(&pixsys.cartella).join("bench");
        assert!(moved.join("project.yaml").exists() && !crate::trash::is_trashed(&moved));
        assert!(id.trashed_companies().await.unwrap().contains_key(&own.id));
    }

    /// After 30 days the purge takes the company, its folder and its projects.
    #[tokio::test]
    async fn the_purge_deletes_a_company_after_30_days() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        id.crea_utente(
            "root@x.it",
            "R",
            "password-lunga",
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        let acme = id.crea_azienda("Acme").await.unwrap();
        s.identita = Some(id.clone());
        let folder = s.projects_root.join(&acme.cartella);
        project(&folder, "bench");
        let req = Json(TrashCompany {
            conferma: "Acme".into(),
            sposta_in: None,
        });
        let (st, _) =
            body(trash_company(State(s.clone()), admin(), Path(acme.id), req).await).await;
        assert_eq!(st, StatusCode::OK);
        let now = hmi_core::now_ms();

        crate::trash::purge(&s, now + 29 * 24 * 3600 * 1000).await;
        assert!(folder.join("bench").exists(), "29 days: still there");
        crate::trash::purge(&s, now + 31 * 24 * 3600 * 1000).await;
        assert!(!folder.exists(), "the folder of the company went");
        assert!(id
            .elenca_aziende()
            .await
            .unwrap()
            .iter()
            .all(|a| a.id != acme.id));
    }

    /// A user with a company of their own: both go, both come back.
    #[tokio::test]
    async fn a_user_takes_the_company_where_alone_to_the_trash_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::router::stato_di_prova(dir.path()).await;
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        id.crea_utente(
            "root@x.it",
            "R",
            "password-lunga",
            hmi_identita::Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        let mario = id
            .crea_utente(
                "mario@x.it",
                "M",
                "password-lunga",
                hmi_identita::Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let own = id.crea_azienda("Mario").await.unwrap();
        id.iscrivi(own.id, mario.id, hmi_identita::Ruolo::Amministratore)
            .await
            .unwrap();
        s.identita = Some(id.clone());
        let folder = s.projects_root.join(&own.cartella);
        project(&folder, "bench");

        let (_, v) = body(user_summary(State(s.clone()), Path(mario.id)).await).await;
        assert_eq!(v["aziende_con_lui"][0]["progetti"], 1);

        // Not yourself.
        let root = id.user_by_email("root@x.it").await.unwrap().unwrap();
        let req = Json(TrashUser {
            conferma: "root@x.it".into(),
        });
        let (st, _) = body(trash_user(State(s.clone()), admin(), Path(root.id), req).await).await;
        assert_eq!(st, StatusCode::CONFLICT);

        let req = Json(TrashUser {
            conferma: "MARIO@x.it".into(),
        });
        let (st, v) = body(trash_user(State(s.clone()), admin(), Path(mario.id), req).await).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        assert_eq!(v["progetti_nel_cestino"], 1);
        assert!(crate::trash::is_trashed(&folder.join("bench")));

        let (st, v) = body(restore_user(State(s.clone()), admin(), Path(mario.id)).await).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["progetti_ripristinati"], 1);
        assert!(!crate::trash::is_trashed(&folder.join("bench")));
        assert!(id.accedi("mario@x.it", "password-lunga").await.is_ok());
    }

    #[test]
    fn marks_come_and_go_with_the_company_only() {
        let d = tempfile::tempdir().unwrap();
        let c = d.path().join("acme");
        project(&c, "one");
        project(&c, "two");
        // «two» was in the trash before the company.
        std::fs::write(
            c.join("two").join(crate::trash::MARK),
            r#"{"quando_ms":5,"da":"anna"}"#,
        )
        .unwrap();
        assert_eq!(crate::trash::mark_company_projects(&c, "admin", 100), 1);
        assert!(crate::trash::read(&c.join("one")).unwrap().with_company);
        assert!(!crate::trash::read(&c.join("two")).unwrap().with_company);
        assert_eq!(crate::trash::unmark_company_projects(&c), 1);
        assert!(!crate::trash::is_trashed(&c.join("one")));
        assert!(
            crate::trash::is_trashed(&c.join("two")),
            "its own trash stays"
        );
    }

    #[test]
    fn a_move_is_all_or_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("a"), d.path().join("b"));
        project(&from, "one");
        project(&from, "two");
        project(&to, "two");
        assert_eq!(
            crate::trash::move_projects(&from, &to, &[]),
            Err(crate::trash::MoveRefusal::Taken(vec!["two".into()]))
        );
        assert!(from.join("one").exists(), "nothing moved");
        std::fs::remove_dir_all(to.join("two")).unwrap();
        // In the root, the folder of a company is a taken name.
        assert_eq!(
            crate::trash::move_projects(&from, &to, &["one".to_string()]),
            Err(crate::trash::MoveRefusal::Taken(vec!["one".into()]))
        );
        assert_eq!(
            crate::trash::move_projects(&from, &to, &[]).unwrap(),
            vec!["one".to_string(), "two".to_string()]
        );
        assert!(to.join("one/project.yaml").exists() && !from.join("one").exists());
    }
}
