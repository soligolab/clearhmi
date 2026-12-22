//! The hot deploy (13-12-2026, plan
//! `docs/plans/2026-12-13-quattro-semi-in-una-sessione.md`, part 5).
//!
//! The deploy with a restart closes the project and opens it again: every
//! source stops, every script stops, and the PLX800 puts its outputs in the
//! safe state. The hot deploy applies the differences only, like the «online
//! change» of a PLC: a source that did not change keeps running, a script that
//! did not change keeps its `state`, a tag that did not change keeps its value.
//!
//! Two routes, on the full router and on the deploy port:
//! - `POST /api/projects/:nome/hot-deploy/preview`: the bundle is compared
//!   with the open project, and nothing changes;
//! - `POST /api/projects/:nome/hot-deploy`: the files are written and the
//!   differences applied.
//!
//! Some changes cannot go hot (see [`Refusal`]): then the answer is 409 with
//! the reasons, and the IDE offers the deploy with a restart.

use std::collections::{HashMap, HashSet};
use std::path::{Path as StdPath, PathBuf};

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use hmi_core::{GlobalScriptDef, Project, SourceDef};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::global_scripts::{script_fingerprint, script_keys, ScriptChanges};
use crate::router::AppState;

/// Why a change cannot go hot. The code is for the IDE, which says it in the
/// language of the user; the text is for the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub code: &'static str,
    pub text: String,
}

fn refusal(code: &'static str, text: impl Into<String>) -> Refusal {
    Refusal {
        code,
        text: text.into(),
    }
}

/// One source in the summary. `outputs` is true for a source that drives
/// physical outputs when it stops (the PLX800): its restart is a warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceChange {
    pub id: String,
    pub kind: String,
    pub outputs: bool,
}

/// What a hot deploy does, or did.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct HotSummary {
    pub sources_restarted: Vec<SourceChange>,
    pub sources_started: Vec<SourceChange>,
    pub sources_stopped: Vec<SourceChange>,
    pub tags_added: Vec<String>,
    pub tags_removed: Vec<String>,
    /// Type changed: removed, then seeded again with the new initial value.
    pub tags_reseeded: Vec<String>,
    pub scripts: ScriptChanges,
    pub alarms_changed: bool,
    pub functions_changed: bool,
    /// Notifications, Telegram or languages changed: the notification
    /// services restart, and with them every global script.
    pub notifications_restart: bool,
    pub energy_restart: bool,
    pub users_replaced: bool,
}

/// The answer of the preview and of the apply.
#[derive(Debug, Clone, Serialize)]
pub struct HotPlan {
    pub possible: bool,
    pub reasons: Vec<Refusal>,
    pub summary: HotSummary,
}

fn json<T: Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

fn source_change(s: &SourceDef) -> SourceChange {
    let kind = json(s)
        .get("kind")
        .and_then(|k| k.as_str())
        .unwrap_or("?")
        .to_string();
    SourceChange {
        id: crate::source_supervisor::source_id(s).to_string(),
        outputs: matches!(s, SourceDef::Plx800Io(_)),
        kind,
    }
}

/// The datastores as `open_project` sees them: an empty list is the default
/// store, injected in memory.
fn effective_datastores(p: &Project) -> serde_json::Value {
    if p.datastores.is_empty() {
        json(&vec![crate::projects::default_datastore()])
    } else {
        json(&p.datastores)
    }
}

fn size(p: &Project) -> (Option<f64>, Option<f64>) {
    p.page_layout
        .as_ref()
        .map(|l| (l.default_width, l.default_height))
        .unwrap_or((None, None))
}

fn portrait(p: &Project) -> bool {
    p.page_layout.as_ref().is_some_and(|l| l.is_portrait())
}

/// What the scripts of `new` do to the scripts of `old`, as
/// [`crate::global_scripts::GlobalScriptSupervisor::reconcile`] does it.
pub fn script_changes(old: &[GlobalScriptDef], new: &[GlobalScriptDef]) -> ScriptChanges {
    let before: HashMap<String, String> = script_keys(old)
        .into_iter()
        .map(|(k, s)| (k, script_fingerprint(s)))
        .collect();
    let mut changes = ScriptChanges::default();
    let mut seen = HashSet::new();
    for (key, s) in script_keys(new) {
        seen.insert(key.clone());
        match before.get(&key) {
            Some(fp) if *fp == script_fingerprint(s) => changes.kept.push(key),
            Some(_) => changes.restarted.push(key),
            None => changes.started.push(key),
        }
    }
    let mut stopped: Vec<String> = before.into_keys().filter(|k| !seen.contains(k)).collect();
    stopped.sort();
    changes.stopped = stopped;
    changes
}

/// Compares the open project (`old`) with the one that arrives (`new`).
/// Pure: it reads the two projects and nothing else.
pub fn plan(old: &Project, new: &Project) -> HotPlan {
    let mut reasons = Vec::new();
    if old.meta.name != new.meta.name {
        reasons.push(refusal(
            "name",
            format!(
                "the open project is «{}», the bundle is «{}»",
                old.meta.name, new.meta.name
            ),
        ));
    }
    if size(old) != size(new) {
        reasons.push(refusal("resolution", "the page size changed"));
    }
    if portrait(old) != portrait(new) {
        reasons.push(refusal("orientation", "the screen orientation changed"));
    }
    if effective_datastores(old) != effective_datastores(new) {
        reasons.push(refusal("history", "the history configuration changed"));
    }

    let mut summary = HotSummary::default();

    // Sources: by id and configuration, as `SourceSupervisor::reload` does.
    let before: HashMap<&str, &SourceDef> = old
        .sources
        .iter()
        .filter(|s| s.enabled())
        .map(|s| (crate::source_supervisor::source_id(s), s))
        .collect();
    let mut seen = HashSet::new();
    for s in new.sources.iter().filter(|s| s.enabled()) {
        let id = crate::source_supervisor::source_id(s);
        seen.insert(id);
        match before.get(id) {
            Some(b) if json(*b) == json(s) => {}
            Some(_) => summary.sources_restarted.push(source_change(s)),
            None => summary.sources_started.push(source_change(s)),
        }
    }
    for s in old.sources.iter().filter(|s| s.enabled()) {
        if !seen.contains(crate::source_supervisor::source_id(s)) {
            summary.sources_stopped.push(source_change(s));
        }
    }

    // Tags.
    let shape = |t: &hmi_core::TagDef| json(&(&t.data_type, &t.type_ref, &t.array));
    let old_tags: HashMap<&str, &hmi_core::TagDef> =
        old.tags.iter().map(|t| (t.id.as_str(), t)).collect();
    let new_ids: HashSet<&str> = new.tags.iter().map(|t| t.id.as_str()).collect();
    for t in &new.tags {
        match old_tags.get(t.id.as_str()) {
            None => summary.tags_added.push(t.id.clone()),
            Some(o) if shape(o) != shape(t) => summary.tags_reseeded.push(t.id.clone()),
            Some(_) => {}
        }
    }
    summary.tags_removed = old
        .tags
        .iter()
        .filter(|t| !new_ids.contains(t.id.as_str()))
        .map(|t| t.id.clone())
        .collect();

    summary.alarms_changed = json(&old.alarms) != json(&new.alarms);
    summary.functions_changed = json(&old.functions) != json(&new.functions);
    summary.notifications_restart = json(&old.notifications) != json(&new.notifications)
        || json(&old.languages) != json(&new.languages);
    summary.energy_restart = old.energy != new.energy;
    summary.scripts = script_changes(&old.global_scripts, &new.global_scripts);
    if summary.notifications_restart {
        // A new Telegram channel reaches the scripts only through a restart.
        let s = &mut summary.scripts;
        let kept = std::mem::take(&mut s.kept);
        s.restarted.extend(kept);
    }

    HotPlan {
        possible: reasons.is_empty(),
        reasons,
        summary,
    }
}

/// Applies `new`, already on disk in `dir`, to the running project. `old` is
/// the project that was on disk before. The caller holds
/// `project_switch_lock`.
pub async fn hot_reload_project(
    s: &AppState,
    dir: &StdPath,
    old: &Project,
    mut new: Project,
    replace_users: bool,
) -> HotSummary {
    let mut summary = plan(old, &new).summary;
    summary.users_replaced = replace_users;

    // 1. Tags: a tag whose type changed goes, and `apply_tags` seeds it again
    //    with the new initial value. The others keep their value.
    for id in &summary.tags_reseeded {
        s.db.remove(id).await;
    }
    crate::projects::apply_tags(
        &s.db,
        &s.derived_tags,
        &s.generator_tags,
        &new.tags,
        &new.types,
    )
    .await;
    // 2. History: the routes follow the tags; the renames are applied once
    //    (the store keeps the list of the renames it applied).
    let reg = s.registry.read().await.clone();
    if let Some(reg) = reg {
        if old.tag_renames != new.tag_renames {
            reg.apply_tag_renames(&new.tag_renames).await;
        }
        reg.update_routes(&new).await;
    }
    // 3. Alarms: `load` keeps the state of an alarm whose signature did not
    //    change.
    s.alarms.load(new.alarms.clone()).await;
    s.alarms.seed_inhibit_values(&s.db).await;
    // 4. Sources: the supervisor restarts only the ones that changed.
    crate::projects::resolve_mqtt_client_ids(
        &new.meta.name,
        &mut new.sources,
        &s.config_dir,
        &s.instance_id,
    );
    if new.sorgenti_da_rivedere {
        s.supervisor.reload(vec![]).await;
    } else {
        s.supervisor.reload(new.sources.clone()).await;
    }
    // 5. Functions: always, they cost nothing.
    {
        let mut map = s.functions.write().await;
        map.clear();
        for f in new.functions.iter().cloned() {
            map.insert(f.name.clone(), f);
        }
    }
    // 6. Scripts, notifications, Telegram.
    if summary.notifications_restart || !s.supervisor.is_armed() {
        crate::projects::start_project_services(
            s,
            new.notifications.clone(),
            new.global_scripts.clone(),
            new.languages.clone(),
        )
        .await;
    } else {
        s.py.set_chiavi_lingua(
            new.languages
                .entries
                .iter()
                .map(|e| e.key.clone())
                .collect(),
        );
        let current = s.script_supervisor.read().await.clone();
        match current {
            Some(sup) => {
                summary.scripts = sup.reconcile(&new.global_scripts);
            }
            None => {
                let telegram_tx = s
                    .telegram_sender
                    .read()
                    .await
                    .as_ref()
                    .map(|t| t.text_sender());
                let sup = crate::global_scripts::GlobalScriptSupervisor::start(
                    new.global_scripts.clone(),
                    s.db.clone(),
                    s.bus.clone(),
                    telegram_tx,
                    s.functions.clone(),
                    s.py.clone(),
                );
                *s.script_supervisor.write().await = Some(sup);
            }
        }
    }
    // 7. Energy, only if its section changed.
    if summary.energy_restart && !s.ide_only {
        crate::energy::stop().await;
        crate::energy::start(s.db.clone(), dir, &new).await;
    }
    // 8. Users: `swap_store` keeps the sessions of the users that did not
    //    change, and closes the others.
    if replace_users {
        if let Err(e) = s
            .auth
            .swap_store(
                dir.join("users.yaml"),
                crate::projects::build_seed_accounts(),
            )
            .await
        {
            warn!("hot deploy: users not reloaded: {e:#}");
        }
    }
    info!(
        name = %new.meta.name,
        sources_restarted = summary.sources_restarted.len(),
        tags_added = summary.tags_added.len(),
        tags_removed = summary.tags_removed.len(),
        tags_reseeded = summary.tags_reseeded.len(),
        scripts_restarted = summary.scripts.restarted.len(),
        "hot deploy applied"
    );
    crate::router::signal_project_changed(s, "hot");
    summary
}

#[derive(Debug, Deserialize)]
pub struct HotQuery {
    /// As for the upload: `false` keeps the users of the panel.
    #[serde(default)]
    pub replace_users: Option<bool>,
    /// As for the upload (19-12-2026): with `replace_users=true`, the users
    /// that the panel already has keep their password.
    #[serde(default)]
    pub keep_passwords: Option<bool>,
}

/// A temporary folder that goes away with its value.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn not_possible(reasons: Vec<Refusal>) -> Response {
    (
        StatusCode::CONFLICT,
        Json(HotPlan {
            possible: false,
            reasons,
            summary: HotSummary::default(),
        }),
    )
        .into_response()
}

fn load_project(dir: &StdPath) -> Result<Project, String> {
    Project::load(dir).map_err(|e| format!("{e:#}"))
}

/// What both routes do first: the open project, its folder, and the project
/// of the bundle, read from a temporary folder.
async fn prepare(
    s: &AppState,
    nome: &str,
    body: &Bytes,
    replace_users: Option<bool>,
) -> Result<(PathBuf, Project, Project), Response> {
    let Ok(dir) = crate::router::active_dir(s).await else {
        return Err(not_possible(vec![refusal(
            "no_project",
            "no project is open on the panel",
        )]));
    };
    let safe = match crate::projects::safe_project_name(nome) {
        Ok(n) => n,
        Err(m) => return Err((StatusCode::BAD_REQUEST, m).into_response()),
    };
    if dir.file_name().and_then(|n| n.to_str()) != Some(safe.as_str()) {
        return Err(not_possible(vec![refusal(
            "name",
            format!(
                "the open project is «{}», not «{safe}»",
                dir.file_name().and_then(|n| n.to_str()).unwrap_or_default()
            ),
        )]));
    }
    let old = load_project(&dir).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("the open project does not load: {e}"),
        )
            .into_response()
    })?;
    let mut archive = crate::zip_limits::open(body.as_ref())
        .map_err(|e| (StatusCode::BAD_REQUEST, e).into_response())?;
    let tmp = TempDir(std::env::temp_dir().join(format!(
        "sws-hot-{}-{}",
        std::process::id(),
        hmi_core::now_ms()
    )));
    tokio::fs::create_dir_all(&tmp.0)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response())?;
    crate::projects::extract_bundle_into(&mut archive, &tmp.0, replace_users)
        .await
        .map_err(|(c, m)| (c, m).into_response())?;
    let new = load_project(&tmp.0).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("project.yaml of the bundle: {e}"),
        )
            .into_response()
    })?;
    Ok((dir, old, new))
}

/// `POST /api/projects/:nome/hot-deploy/preview` — what a hot deploy of this
/// bundle would do. Changes nothing.
pub async fn preview(
    State(s): State<AppState>,
    Path(nome): Path<String>,
    Query(q): Query<HotQuery>,
    body: Bytes,
) -> Response {
    let (_, old, new) = match prepare(&s, &nome, &body, q.replace_users).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut p = plan(&old, &new);
    p.summary.users_replaced = q.replace_users != Some(false);
    let code = if p.possible {
        StatusCode::OK
    } else {
        StatusCode::CONFLICT
    };
    (code, Json(p)).into_response()
}

/// `POST /api/projects/:nome/hot-deploy` — writes the bundle over the open
/// project and applies the differences. 409 with the reasons when it cannot
/// go hot: then nothing is written.
pub async fn apply(
    State(s): State<AppState>,
    Path(nome): Path<String>,
    Query(q): Query<HotQuery>,
    body: Bytes,
) -> Response {
    let _switch = s.project_switch_lock.lock().await;
    // Q30: the files of the open project change, as for any write of it.
    let check = {
        let _write = s.project_write_lock.lock().await;
        let (dir, old, new) = match prepare(&s, &nome, &body, q.replace_users).await {
            Ok(v) => v,
            Err(r) => return r,
        };
        let p = plan(&old, &new);
        if !p.possible {
            return not_possible(p.reasons);
        }
        // The users of the panel before anything is written, for
        // `keep_passwords` (19-12-2026).
        let keep_passwords = q.replace_users == Some(true) && q.keep_passwords == Some(true);
        let users_before = if keep_passwords {
            crate::projects::users_file_on_disk(&dir).await
        } else {
            String::new()
        };
        // The design files go first, as in the deploy with a restart
        // (`DELETE …?preserve_state=true`): history, backups, recipes and
        // certificates stay.
        if let Err(e) = crate::projects::clear_design_artifacts(&dir).await {
            warn!("hot deploy: clear design files: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "cannot clear design files",
            )
                .into_response();
        }
        let mut archive = match crate::zip_limits::open(body.as_ref()) {
            Ok(a) => a,
            Err(e) => return (StatusCode::BAD_REQUEST, e).into_response(),
        };
        let names =
            match crate::projects::extract_bundle_into(&mut archive, &dir, q.replace_users).await {
                Ok(n) => n,
                Err((c, m)) => return (c, m).into_response(),
            };
        if keep_passwords && names.iter().any(|n| n == "users.yaml") {
            crate::projects::keep_panel_passwords_in(&dir, &users_before).await;
        }
        if crate::projects::deve_svuotare_utenti(
            q.replace_users,
            names.iter().any(|n| n == "users.yaml"),
        ) {
            let _ = tokio::fs::remove_file(dir.join("users.yaml")).await;
        }
        load_project(&dir).map(|n| (dir, old, n))
    };
    let (dir, old, new) = match check {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("project.yaml written but not loaded: {e}"),
            )
                .into_response()
        }
    };
    let summary = hot_reload_project(&s, &dir, &old, new, q.replace_users != Some(false)).await;
    s.audit.log(
        "project.hot_deploy",
        None,
        serde_json::json!({ "progetto": nome }),
    );
    Json(HotPlan {
        possible: true,
        reasons: vec![],
        summary,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(extra: &str) -> Project {
        serde_yaml::from_str(&format!("meta: {{ name: p, version: '1' }}\n{extra}")).unwrap()
    }

    const BASE: &str = r#"
tags:
  - { id: a, data_type: f64 }
  - { id: b, data_type: bool }
  - { id: c, data_type: i32 }
sources:
  - kind: host
    id: h1
    poll_interval_ms: 1000
global_scripts:
  - { id: s1, trigger: { kind: startup }, code: "x = 1" }
  - { id: s2, trigger: { kind: startup }, code: "y = 1" }
"#;

    #[test]
    fn the_same_project_changes_nothing() {
        let p = plan(&project(BASE), &project(BASE));
        assert!(p.possible);
        let s = p.summary;
        assert!(s.sources_restarted.is_empty() && s.sources_started.is_empty());
        assert!(s.tags_added.is_empty() && s.tags_removed.is_empty());
        assert!(s.tags_reseeded.is_empty());
        assert_eq!(s.scripts.kept, ["s1", "s2"]);
        assert!(!s.alarms_changed && !s.notifications_restart && !s.energy_restart);
    }

    #[test]
    fn tags_are_added_removed_and_reseeded_when_their_type_changes() {
        let new = BASE
            .replace("{ id: b, data_type: bool }", "{ id: b, data_type: i32 }")
            .replace("{ id: c, data_type: i32 }", "{ id: d, data_type: i32 }");
        let s = plan(&project(BASE), &project(&new)).summary;
        assert_eq!(s.tags_added, ["d"]);
        assert_eq!(s.tags_removed, ["c"]);
        assert_eq!(s.tags_reseeded, ["b"]);
    }

    #[test]
    fn only_the_changed_scripts_and_sources_restart() {
        let new = BASE
            .replace("code: \"y = 1\"", "code: \"y = 2\"")
            .replace("poll_interval_ms: 1000", "poll_interval_ms: 2000");
        let s = plan(&project(BASE), &project(&new)).summary;
        assert_eq!(s.scripts.kept, ["s1"]);
        assert_eq!(s.scripts.restarted, ["s2"]);
        assert_eq!(s.sources_restarted.len(), 1);
        assert_eq!(s.sources_restarted[0].id, "h1");
        assert!(!s.sources_restarted[0].outputs);
    }

    #[test]
    fn new_notifications_restart_every_script() {
        let new = format!("{BASE}notifications: {{ smtp: null }}\n");
        let s = plan(&project(BASE), &project(&new)).summary;
        assert!(s.notifications_restart);
        assert!(s.scripts.kept.is_empty());
        assert_eq!(s.scripts.restarted, ["s1", "s2"]);
    }

    #[test]
    fn size_orientation_history_and_name_refuse_the_hot_deploy() {
        let old = project(&format!(
            "{BASE}page_layout: {{ size_mode: fixed, default_width: 800, default_height: 480 }}\n"
        ));
        let bigger = project(&format!(
            "{BASE}page_layout: {{ size_mode: fixed, default_width: 1024, default_height: 600 }}\n"
        ));
        let p = plan(&old, &bigger);
        assert!(!p.possible);
        assert_eq!(p.reasons[0].code, "resolution");

        let turned = project(&format!(
            "{BASE}page_layout: {{ size_mode: fixed, default_width: 800, default_height: 480, orientation: portrait }}\n"
        ));
        assert_eq!(plan(&old, &turned).reasons[0].code, "orientation");

        let history = project(&format!(
            "{BASE}datastores:\n  - {{ id: other, label: d, backend: {{ kind: sqlite, path: o.db }} }}\n"
        ));
        assert_eq!(plan(&project(BASE), &history).reasons[0].code, "history");

        let mut renamed = project(BASE);
        renamed.meta.name = "q".into();
        assert_eq!(plan(&project(BASE), &renamed).reasons[0].code, "name");
    }

    #[test]
    fn the_default_store_written_out_is_the_same_history() {
        let explicit = project(&format!(
            "{BASE}datastores:\n  - {}\n",
            serde_json::to_string(&crate::projects::default_datastore()).unwrap()
        ));
        assert!(plan(&project(BASE), &explicit).possible);
    }

    fn bundle(project_yaml: &str) -> Bytes {
        use std::io::Write;
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("manifest.json", opts).unwrap();
            z.write_all(br#"{"name":"p","format_version":1}"#).unwrap();
            z.start_file("project.yaml", opts).unwrap();
            z.write_all(project_yaml.as_bytes()).unwrap();
            z.start_file("synoptics/home.yaml", opts).unwrap();
            z.write_all(b"name: home\nobjects: []\n").unwrap();
            z.finish().unwrap();
        }
        Bytes::from(buf)
    }

    const LIVE: &str = "meta: { name: p, version: '1' }\ntags:\n  - { id: a, data_type: f64 }\n  - { id: b, data_type: f64 }\n";

    /// The route end to end: an unchanged tag keeps its value, a changed
    /// type starts again from the new initial value, a new tag appears, the
    /// design files change, and the history stays.
    #[tokio::test]
    async fn the_hot_deploy_keeps_what_did_not_change() {
        let root = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(root.path()).await;
        let dir = root.path().join("p");
        std::fs::create_dir_all(dir.join("history")).unwrap();
        std::fs::create_dir_all(dir.join("synoptics")).unwrap();
        std::fs::write(dir.join("project.yaml"), LIVE).unwrap();
        std::fs::write(dir.join("synoptics/old.yaml"), "name: old\nobjects: []\n").unwrap();
        std::fs::write(dir.join("history/keep.txt"), "history").unwrap();
        let r =
            crate::projects::open_project_implicito(State(s.clone()), None, Path("p".into())).await;
        assert_eq!(r.status(), StatusCode::OK);
        s.db.set(
            "a".into(),
            hmi_core::TagValue::Float(42.0),
            hmi_core::TagQuality::Good,
        )
        .await;
        s.db.set(
            "b".into(),
            hmi_core::TagValue::Float(7.0),
            hmi_core::TagQuality::Good,
        )
        .await;

        let new = LIVE.replace("{ id: b, data_type: f64 }", "{ id: b, data_type: bool }")
            + "  - { id: c, data_type: i32 }\n";
        let q = || {
            Query(HotQuery {
                replace_users: Some(false),
                keep_passwords: None,
            })
        };

        let r = preview(State(s.clone()), Path("p".into()), q(), bundle(&new)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(
            std::fs::read_to_string(dir.join("project.yaml"))
                .unwrap()
                .contains("f64 }\n  - { id: b, data_type: f64"),
            "the preview writes nothing"
        );

        let r = apply(State(s.clone()), Path("p".into()), q(), bundle(&new)).await;
        assert_eq!(r.status(), StatusCode::OK);
        let snap = s.db.snapshot().await;
        assert_eq!(
            snap["a"].value,
            hmi_core::TagValue::Float(42.0),
            "unchanged: same value"
        );
        assert_eq!(
            snap["b"].value,
            hmi_core::TagValue::Bool(false),
            "new type: new initial value"
        );
        assert!(snap.contains_key("c"), "the new tag is there");
        assert!(dir.join("synoptics/home.yaml").exists());
        assert!(
            !dir.join("synoptics/old.yaml").exists(),
            "the design files are replaced"
        );
        assert!(dir.join("history/keep.txt").exists(), "the history stays");
        assert_eq!(
            s.project_dir.read().await.as_deref(),
            Some(dir.as_path()),
            "the project stays open"
        );

        // Another project name: refused, nothing written.
        let r = apply(State(s.clone()), Path("q".into()), q(), bundle(&new)).await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
    }
}
