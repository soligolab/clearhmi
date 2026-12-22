//! The project trash (13-11-2026, plan `docs/archive/2026-11-13-cestino-dei-progetti.md`).
//!
//! The X on a project card no longer deletes: it leaves a `.cestino` mark in the
//! project folder, like the archive leaves `.archiviato` (`archivio.rs`). A
//! trashed project is hidden from the list, cannot be opened, and is deleted for
//! good [`RETENTION_DAYS`] days later by [`start`]. Until then it can be restored
//! (an archived project stays archived) or deleted at once with the usual
//! `DELETE`, which stays a real delete because remote deploy uses it on panels.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::{
    extract::{Path as UrlPath, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use tracing::{info, warn};

use crate::router::{AppState, AuthUser};

/// The mark's file name; a dot file, like the other service files of a project.
pub const MARK: &str = ".cestino";

/// How long a project stays in the trash.
pub const RETENTION_DAYS: u64 = 30;
const RETENTION_MS: u64 = RETENTION_DAYS * 24 * 3600 * 1000;

/// When and by whom a project was trashed, and when it goes for good.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Trashed {
    pub quando_ms: u64,
    #[serde(default)]
    pub da: String,
    /// Computed when read, so the 30 days live in one place only.
    #[serde(default)]
    pub scade_ms: u64,
    /// The project went in the trash with its company (11-12-2026): it comes
    /// back when the company comes back, and only then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub with_company: bool,
}

/// The mark of a project folder, if any. An unreadable mark still counts as
/// trashed, dated 0: whoever wrote it wanted the project gone.
pub fn read(dir: &Path) -> Option<Trashed> {
    let text = std::fs::read_to_string(dir.join(MARK)).ok()?;
    let mut t: Trashed = serde_json::from_str(&text).unwrap_or(Trashed {
        quando_ms: 0,
        da: String::new(),
        scade_ms: 0,
        with_company: false,
    });
    t.scade_ms = t.quando_ms + RETENTION_MS;
    Some(t)
}

pub fn is_trashed(dir: &Path) -> bool {
    dir.join(MARK).exists()
}

async fn trash_or_restore(
    s: &AppState,
    user: Option<&AuthUser>,
    azienda: &str,
    nome: &str,
    to_trash: bool,
) -> Response {
    let _switch = s.project_switch_lock.lock().await;
    let who = user.map(|u| u.username.clone());
    let p = match crate::projects::risolvi_progetto(s, user, azienda, nome).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !tokio::fs::metadata(&p.dir)
        .await
        .map(|m| m.is_dir())
        .unwrap_or(false)
    {
        return (StatusCode::NOT_FOUND, "project not found").into_response();
    }
    if !to_trash {
        match tokio::fs::remove_file(p.dir.join(MARK)).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("not restored: {e}"),
                )
                    .into_response()
            }
        }
        s.audit.log(
            "project.untrash",
            who,
            serde_json::json!({ "progetto": p.chiave }),
        );
        return Json(serde_json::json!({ "cestino": null })).into_response();
    }
    if let Ok(active) = crate::router::active_dir(s).await {
        if active == p.dir {
            return (
                StatusCode::CONFLICT,
                "the project is open: close it before trashing it",
            )
                .into_response();
        }
    }
    let mark = Trashed {
        quando_ms: hmi_core::now_ms(),
        da: who.clone().unwrap_or_default(),
        scade_ms: 0,
        with_company: false,
    };
    let text = serde_json::json!({ "quando_ms": mark.quando_ms, "da": mark.da }).to_string();
    if let Err(e) = tokio::fs::write(p.dir.join(MARK), text).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("not trashed: {e}"),
        )
            .into_response();
    }
    s.audit.log(
        "project.trash",
        who,
        serde_json::json!({ "progetto": p.chiave }),
    );
    Json(serde_json::json!({ "cestino": read(&p.dir) })).into_response()
}

/// `POST /api/projects/:azienda/:nome/trash` — the same permissions as deleting.
pub async fn trash(
    State(s): State<AppState>,
    who: Option<Extension<AuthUser>>,
    UrlPath((azienda, nome)): UrlPath<(String, String)>,
) -> Response {
    trash_or_restore(&s, who.as_ref().map(|e| &e.0), &azienda, &nome, true).await
}

/// `POST /api/projects/:azienda/:nome/untrash`
pub async fn untrash(
    State(s): State<AppState>,
    who: Option<Extension<AuthUser>>,
    UrlPath((azienda, nome)): UrlPath<(String, String)>,
) -> Response {
    trash_or_restore(&s, who.as_ref().map(|e| &e.0), &azienda, &nome, false).await
}

// ── The projects of a company in the trash (11-12-2026) ──────────────────────
//
// Plan docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md, phases
// C and D. A company in the trash puts the same mark in each of its projects:
// hidden, not to open, deleted after 30 days by the same purge. The mark says
// `with_company`, so a restore of the company takes back only those marks,
// not the ones of a project that was in the trash already.

/// The project folders of a company folder: the folders with a `project.yaml`.
pub fn projects_in(company_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(company_dir) else {
        return vec![];
    };
    let mut names: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().join("project.yaml").is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// Marks each project of the company that is not in the trash yet. Returns
/// how many.
pub fn mark_company_projects(company_dir: &Path, by: &str, now: u64) -> usize {
    let text = serde_json::json!({ "quando_ms": now, "da": by, "with_company": true }).to_string();
    let mut n = 0;
    for name in projects_in(company_dir) {
        let dir = company_dir.join(&name);
        if is_trashed(&dir) {
            continue;
        }
        match std::fs::write(dir.join(MARK), &text) {
            Ok(()) => n += 1,
            Err(e) => warn!(project = %name, "not marked with its company: {e}"),
        }
    }
    n
}

/// Takes away the marks that came with the company. Returns how many.
pub fn unmark_company_projects(company_dir: &Path) -> usize {
    let mut n = 0;
    for name in projects_in(company_dir) {
        let dir = company_dir.join(&name);
        if read(&dir).is_some_and(|t| t.with_company)
            && std::fs::remove_file(dir.join(MARK)).is_ok()
        {
            n += 1;
        }
    }
    n
}

/// Why the projects cannot move.
#[derive(Debug, PartialEq)]
pub enum MoveRefusal {
    /// These names are in the target already (or are the folder of a company,
    /// when the target is the root): nothing moved.
    Taken(Vec<String>),
    Io(String),
}

/// Moves every project folder of `from` into `to`, the trashed ones too. All
/// or nothing for the names: a name taken in the target stops everything
/// before the first move. `reserved` are the names that cannot be used in
/// `to` (the company folders, when `to` is the root).
pub fn move_projects(
    from: &Path,
    to: &Path,
    reserved: &[String],
) -> Result<Vec<String>, MoveRefusal> {
    let names = projects_in(from);
    let taken: Vec<String> = names
        .iter()
        .filter(|n| to.join(n).exists() || reserved.contains(n))
        .cloned()
        .collect();
    if !taken.is_empty() {
        return Err(MoveRefusal::Taken(taken));
    }
    std::fs::create_dir_all(to).map_err(|e| MoveRefusal::Io(e.to_string()))?;
    let mut moved = Vec::new();
    for n in &names {
        if let Err(e) = std::fs::rename(from.join(n), to.join(n)) {
            return Err(MoveRefusal::Io(format!(
                "{n}: {e} (moved before the error: {})",
                moved.join(", ")
            )));
        }
        moved.push(n.clone());
    }
    Ok(moved)
}

/// The companies and the users whose 30 days are over. The projects marked
/// with their company went already, in the same pass: here go the company
/// rows, their folders, their panels and the accounts that belonged to
/// nothing else.
async fn purge_companies_and_users(s: &AppState, now_ms: u64) {
    let Some(id) = s.identita.as_ref() else {
        return;
    };
    for c in id.expired_companies(now_ms).await.unwrap_or_default() {
        if let Some(regia) = s.regia.as_ref() {
            for open in regia.elenco().await {
                if open.azienda == c.folder {
                    let _ = regia.chiudi(&open.riferimento).await;
                }
            }
        }
        let emails = match id.delete_trashed_company(c.id).await {
            Ok(Some(e)) => e,
            Ok(None) => continue,
            Err(e) => {
                warn!(company = %c.name, "trashed company not deleted: {e:#}");
                continue;
            }
        };
        crate::ciclo_account::togli_cartella(&s.projects_root, &c.folder).await;
        let panels = s
            .pannelli_abbinati
            .as_ref()
            .map(|a| a.remove_company(&c.folder))
            .unwrap_or_default();
        info!(company = %c.name, panels = panels.len(), "trashed company deleted after {RETENTION_DAYS} days");
        s.audit.log(
            "amministrazione.azienda_eliminata",
            None,
            serde_json::json!({ "id": c.id, "nome": c.name, "pannelli": panels, "account": emails.len() }),
        );
    }
    for (uid, email) in id.expired_users(now_ms).await.unwrap_or_default() {
        match id.delete_trashed_user(uid).await {
            Ok(true) => {
                info!(user = %email, "trashed user deleted after {RETENTION_DAYS} days");
                // The id, not the address: the account is gone.
                s.audit.log(
                    "amministrazione.utente_eliminato",
                    None,
                    serde_json::json!({ "id": uid }),
                );
            }
            Ok(false) => {}
            Err(e) => warn!(user = %email, "trashed user not deleted: {e:#}"),
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// The purge, every hour; the first one a few minutes after start, when the
/// process is up. Only where there is a project list (IDE and gateway).
pub fn start(s: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(180)).await;
        let mut t = tokio::time::interval(Duration::from_secs(3600));
        loop {
            t.tick().await;
            purge(&s, now_ms()).await;
        }
    });
}

/// Trashed projects under the projects root: `<root>/<name>` (the implicit
/// company) and `<root>/<company>/<name>`, each with its registry key.
fn trashed_under(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let Ok(level1) = std::fs::read_dir(root) else {
        return found;
    };
    for e in level1.flatten() {
        let dir = e.path();
        let Some(name) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') || !dir.is_dir() {
            continue;
        }
        if dir.join("project.yaml").exists() {
            if is_trashed(&dir) {
                let key = crate::project_registry::riferimento(
                    crate::project_registry::AZIENDA_IMPLICITA,
                    &name,
                );
                found.push((key, dir));
            }
            continue;
        }
        let Ok(level2) = std::fs::read_dir(&dir) else {
            continue;
        };
        for p in level2.flatten() {
            let pdir = p.path();
            let Some(pname) = pdir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if pname.starts_with('.') || !pdir.join("project.yaml").exists() {
                continue;
            }
            if is_trashed(&pdir) {
                found.push((crate::project_registry::riferimento(&name, pname), pdir));
            }
        }
    }
    found
}

/// One purge pass, with the time coming from outside (tests).
pub async fn purge(s: &AppState, now_ms: u64) {
    for (key, dir) in trashed_under(&s.projects_root) {
        let Some(t) = read(&dir) else { continue };
        if t.scade_ms > now_ms {
            continue;
        }
        let _switch = s.project_switch_lock.lock().await;
        if crate::router::active_dir(s).await.ok().as_deref() == Some(dir.as_path()) {
            continue;
        }
        match crate::projects::remove_project_dir(s, &key, &dir).await {
            Ok(()) => {
                info!(progetto = %key, "trashed project deleted after {RETENTION_DAYS} days");
                s.audit.log(
                    "project.purge",
                    None,
                    serde_json::json!({ "progetto": key, "nel_cestino_da_ms": t.quando_ms }),
                );
            }
            Err(e) => warn!(progetto = %key, "trashed project not deleted: {e}"),
        }
    }
    purge_companies_and_users(s, now_ms).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_read_even_when_damaged() {
        let d = std::env::temp_dir().join(format!("sws-trash-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(read(&d).is_none() && !is_trashed(&d));
        std::fs::write(d.join(MARK), r#"{"quando_ms":5,"da":"mauro"}"#).unwrap();
        assert_eq!(
            read(&d),
            Some(Trashed {
                quando_ms: 5,
                da: "mauro".into(),
                scade_ms: 5 + RETENTION_MS,
                with_company: false
            })
        );
        std::fs::write(d.join(MARK), "damaged").unwrap();
        assert!(is_trashed(&d) && read(&d).is_some());
        std::fs::remove_dir_all(&d).ok();
    }

    #[tokio::test]
    async fn the_purge_deletes_only_what_expired() {
        let dir = std::env::temp_dir().join(format!("sws-trash-purge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = crate::router::stato_di_prova(&dir).await;
        let root = s.projects_root.clone();
        let make = |p: PathBuf, trashed_ms: Option<u64>| {
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("project.yaml"), "name: x\n").unwrap();
            if let Some(ms) = trashed_ms {
                std::fs::write(p.join(MARK), format!(r#"{{"quando_ms":{ms}}}"#)).unwrap();
            }
            p
        };
        let now = 100 * 24 * 3600 * 1000;
        let old = make(root.join("vecchio"), Some(now - RETENTION_MS - 1));
        let young = make(root.join("acme").join("recente"), Some(now - 1000));
        let old_company = make(root.join("acme").join("scaduto"), Some(0));
        let alive = make(root.join("vivo"), None);
        purge(&s, now).await;
        assert!(!old.exists() && !old_company.exists(), "expired: gone");
        assert!(young.exists(), "not yet 30 days");
        assert!(alive.exists(), "not in the trash");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
