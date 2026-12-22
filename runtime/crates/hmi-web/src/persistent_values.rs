//! The persistent tags (05-12-2026, plan `docs/archive/2026-12-05-tag-persistenti.md`).
//!
//! A tag with `persistent: true` keeps its last value over a restart of the
//! runtime: the value a script wrote (the last cycle of a dryer, the energy at
//! midnight) no longer goes back to the initial value.
//!
//! The decisions of the maintainer:
//! - the values are in `persistent_values.json` in the project folder on the
//!   device, out of `project.yaml` and of git, written atomically (a temporary
//!   file, then a rename). The deploy keeps it: it replaces only the design
//!   files;
//! - the file is written only when a persistent value changed, at most every
//!   [`WRITE_EVERY`], and at the close of the project and of the runtime;
//! - «Rename everywhere» moves the saved value; a value that no longer fits the
//!   type starts again from the initial value, with a warning in the log.
//!
//! How:
//! - [`start`], when the project opens: the file is read, the renames of the
//!   project applied, the entries of tags that are no longer persistent
//!   dropped, the values put back, and the writer started;
//! - the writer listens to the bus of the tags. A seeded value (timestamp 0,
//!   «never received») is not saved: it would overwrite a good value. While it
//!   runs, an entry is never dropped: during a rename the old id leaves the
//!   project a few seconds before the rename arrives, and its value must still
//!   be there to move;
//! - [`stop`]: the last write, before the tags of the project are cleared.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use hmi_core::project::TagRename;
use hmi_core::{TagDb, TagDef, TagQuality, TagState, TagValue};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;

/// The file in the project folder.
pub const FILE: &str = "persistent_values.json";

/// The shortest time between two writes: a panel stores on an SD card.
pub const WRITE_EVERY: Duration = Duration::from_secs(10);

/// What is saved of a tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub value: TagValue,
    pub quality: TagQuality,
    pub timestamp_ms: u64,
}

impl From<&TagState> for Saved {
    fn from(s: &TagState) -> Self {
        Self {
            value: s.value.clone(),
            quality: s.quality.clone(),
            timestamp_ms: s.timestamp_ms,
        }
    }
}

type Values = BTreeMap<String, Saved>;

/// Reads the file. Missing = nothing saved; unreadable = nothing, with a
/// warning (a broken file must not stop the project).
pub fn load(dir: &Path) -> Values {
    let path = dir.join(FILE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Values::new();
    };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        tracing::warn!(file = %path.display(), "persistent values: the file is not readable ({e}): they start again");
        Values::new()
    })
}

/// Writes the file atomically: a temporary file, then a rename.
pub fn save(dir: &Path, values: &Values) -> std::io::Result<()> {
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(
        &tmp,
        serde_json::to_vec(values).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&tmp, dir.join(FILE))
}

/// The renames of the project, applied to the saved values: an old id moves to
/// the new one when the new one has no value yet. They are applied in order, as
/// the historian does.
pub fn apply_renames(values: &mut Values, renames: &[TagRename]) {
    for r in renames {
        if values.contains_key(&r.to) {
            continue;
        }
        if let Some(v) = values.remove(&r.from) {
            values.insert(r.to.clone(), v);
        }
    }
}

/// The saved value as the tag needs it now: the same kind of value, or a
/// number that converts (an integer to a decimal, a whole decimal to an
/// integer). `None` = it no longer fits the type.
pub fn fit(saved: &TagValue, initial: &TagValue) -> Option<TagValue> {
    use TagValue::*;
    match (saved, initial) {
        (Bool(_), Bool(_)) | (Int(_), Int(_)) | (Float(_), Float(_)) | (Str(_), Str(_)) => {
            Some(saved.clone())
        }
        (Array(_), Array(_)) | (Struct(_), Struct(_)) => Some(saved.clone()),
        (Int(i), Float(_)) => Some(Float(*i as f64)),
        (Float(f), Int(_)) if f.fract() == 0.0 && f.is_finite() => Some(Int(*f as i64)),
        _ => None,
    }
}

/// The ids of the persistent tags.
pub fn persistent_ids(tags: &[TagDef]) -> HashSet<String> {
    tags.iter()
        .filter(|t| t.persistent)
        .map(|t| t.id.clone())
        .collect()
}

// ── The writer of the open project ─────────────────────────────────────────

struct Running {
    values: Arc<Mutex<Values>>,
    ids: Arc<Mutex<HashSet<String>>>,
    dirty: Arc<std::sync::atomic::AtomicBool>,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

static CURRENT: LazyLock<Mutex<Option<Running>>> = LazyLock::new(Default::default);

/// When the project opens: puts the saved values back and starts the writer.
/// The tags must be seeded already (`apply_tags`). Returns how many values came
/// back.
pub async fn start(db: Arc<TagDb>, dir: &Path, tags: &[TagDef], renames: &[TagRename]) -> usize {
    stop().await;
    let ids = persistent_ids(tags);
    let mut values = load(dir);
    apply_renames(&mut values, renames);
    values.retain(|id, _| ids.contains(id));
    let mut restored = 0;
    for t in tags.iter().filter(|t| t.persistent) {
        let Some(saved) = values.get(&t.id) else {
            continue;
        };
        // `apply_tags` seeded every tag already: the value now says the type.
        let Some(initial) = db.get(&t.id).await.map(|s| s.value) else {
            continue;
        };
        match fit(&saved.value, &initial) {
            Some(v) => {
                db.restore(t.id.clone(), v, saved.quality.clone(), saved.timestamp_ms)
                    .await;
                restored += 1;
            }
            None => {
                tracing::warn!(tag = %t.id, "persistent values: the saved value does not fit the type of the tag any more: it starts from the initial value");
                values.remove(&t.id);
            }
        }
    }
    if restored > 0 {
        tracing::info!(n = restored, "persistent values: put back");
    }
    let values = Arc::new(Mutex::new(values));
    let ids = Arc::new(Mutex::new(ids));
    let dirty = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancel = CancellationToken::new();
    let task = tokio::spawn(writer(
        db.clone(),
        db.subscribe(),
        dir.to_path_buf(),
        values.clone(),
        ids.clone(),
        dirty.clone(),
        cancel.clone(),
    ));
    *CURRENT.lock().await = Some(Running {
        values,
        ids,
        dirty,
        cancel,
        task,
    });
    restored
}

/// The tags changed (a save of the Tags tab): a tag made persistent starts to be
/// saved; one no longer persistent is no longer written. Its entry stays until
/// the next opening, which drops it.
pub async fn set_tags(tags: &[TagDef]) {
    if let Some(r) = CURRENT.lock().await.as_ref() {
        *r.ids.lock().await = persistent_ids(tags);
    }
}

/// «Rename everywhere»: the saved value moves to the new id, and the tag gets it
/// back at once (the save of the tags seeded it with the initial value).
pub async fn rename(db: &TagDb, from: &str, to: &str) {
    let guard = CURRENT.lock().await;
    let Some(r) = guard.as_ref() else { return };
    let mut values = r.values.lock().await;
    let Some(saved) = values.remove(from) else {
        return;
    };
    db.restore(
        to.to_string(),
        saved.value.clone(),
        saved.quality.clone(),
        saved.timestamp_ms,
    )
    .await;
    values.insert(to.to_string(), saved);
    r.dirty.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The last write, and the writer stops. Before the tags are cleared: at the
/// close, at the change of project, at the stop of the runtime.
pub async fn stop() {
    let Some(r) = CURRENT.lock().await.take() else {
        return;
    };
    r.cancel.cancel();
    let _ = r.task.await;
}

#[allow(clippy::too_many_arguments)]
async fn writer(
    db: Arc<TagDb>,
    mut rx: broadcast::Receiver<hmi_core::TagUpdate>,
    dir: PathBuf,
    values: Arc<Mutex<Values>>,
    ids: Arc<Mutex<HashSet<String>>>,
    dirty: Arc<std::sync::atomic::AtomicBool>,
    cancel: CancellationToken,
) {
    use std::sync::atomic::Ordering;
    let mut tick = tokio::time::interval(WRITE_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                write_if_dirty(&db, &dir, &values, &ids, &dirty).await;
                return;
            }
            _ = tick.tick() => write_if_dirty(&db, &dir, &values, &ids, &dirty).await,
            u = rx.recv() => match u {
                Ok(u) => {
                    if ids.lock().await.contains(&u.id) {
                        dirty.store(true, Ordering::Relaxed);
                    }
                }
                // Some updates were missed: write anyway at the next tick.
                Err(broadcast::error::RecvError::Lagged(_)) => dirty.store(true, Ordering::Relaxed),
                Err(broadcast::error::RecvError::Closed) => {
                    write_if_dirty(&db, &dir, &values, &ids, &dirty).await;
                    return;
                }
            },
        }
    }
}

async fn write_if_dirty(
    db: &TagDb,
    dir: &Path,
    values: &Mutex<Values>,
    ids: &Mutex<HashSet<String>>,
    dirty: &std::sync::atomic::AtomicBool,
) {
    if !dirty.swap(false, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let ids = ids.lock().await.clone();
    let mut values = values.lock().await;
    for id in &ids {
        // A seeded value («never received») is not saved over a good one.
        if let Some(state) = db.get(id).await.filter(|s| s.timestamp_ms != 0) {
            values.insert(id.clone(), Saved::from(&state));
        }
    }
    if let Err(e) = save(dir, &values) {
        tracing::warn!(dir = %dir.display(), "persistent values: not written ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rename(from: &str, to: &str) -> TagRename {
        serde_json::from_value(serde_json::json!({ "id": "r", "from": from, "to": to })).unwrap()
    }

    fn tag(yaml: &str) -> TagDef {
        serde_yaml::from_str(yaml).unwrap()
    }

    /// The whole way: a script writes, the project closes, it opens again on a
    /// new runtime and the value is back, with its timestamp. A tag that is not
    /// persistent starts again from the initial value.
    #[tokio::test]
    async fn a_value_survives_the_close_and_the_opening() {
        let d = tempfile::tempdir().unwrap();
        let tags = vec![
            tag("{ id: dryer.last_kwh, data_type: f64, persistent: true }"),
            tag("{ id: power, data_type: f64 }"),
        ];
        let db = Arc::new(TagDb::new(64));
        for t in &tags {
            db.semina(t.id.clone(), t.initial_value()).await;
        }
        start(db.clone(), d.path(), &tags, &[]).await;
        db.set(
            "dryer.last_kwh".into(),
            TagValue::Float(1.25),
            TagQuality::Good,
        )
        .await;
        db.set("power".into(), TagValue::Float(400.0), TagQuality::Good)
            .await;
        // Let the writer see the updates, then close.
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        stop().await;
        let saved = load(d.path());
        assert!(saved.contains_key("dryer.last_kwh"));
        assert!(
            !saved.contains_key("power"),
            "only the persistent tags are saved"
        );
        let ts = saved["dryer.last_kwh"].timestamp_ms;
        assert!(ts > 0);

        let db2 = Arc::new(TagDb::new(64));
        for t in &tags {
            db2.semina(t.id.clone(), t.initial_value()).await;
        }
        assert_eq!(start(db2.clone(), d.path(), &tags, &[]).await, 1);
        let back = db2.get("dryer.last_kwh").await.unwrap();
        assert_eq!(
            (back.value, back.quality, back.timestamp_ms),
            (TagValue::Float(1.25), TagQuality::Good, ts)
        );
        assert_eq!(
            db2.get("power").await.unwrap().timestamp_ms,
            0,
            "not persistent: seeded"
        );
        stop().await;
    }

    #[test]
    fn a_value_fits_its_type_or_goes() {
        use TagValue::*;
        assert_eq!(fit(&Int(3), &Float(0.0)), Some(Float(3.0)));
        assert_eq!(fit(&Float(4.0), &Int(0)), Some(Int(4)));
        assert_eq!(fit(&Float(4.5), &Int(0)), None);
        assert_eq!(fit(&Str("a".into()), &Bool(false)), None);
        assert_eq!(fit(&Bool(true), &Bool(false)), Some(Bool(true)));
    }

    #[test]
    fn a_rename_moves_the_value_and_does_not_overwrite() {
        let saved = |v: i64| Saved {
            value: TagValue::Int(v),
            quality: TagQuality::Good,
            timestamp_ms: 1,
        };
        let mut values: Values = [
            ("a".to_string(), saved(1)),
            ("c".to_string(), saved(3)),
            ("d".to_string(), saved(4)),
        ]
        .into_iter()
        .collect();
        apply_renames(&mut values, &[rename("a", "b"), rename("c", "d")]);
        assert_eq!(values.get("b"), Some(&saved(1)));
        assert!(!values.contains_key("a"));
        assert_eq!(
            values.get("d"),
            Some(&saved(4)),
            "the new id keeps its own value"
        );
    }

    #[test]
    fn the_file_is_written_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        let mut values = Values::new();
        values.insert(
            "dryer.last_on".into(),
            Saved {
                value: TagValue::Float(1.5),
                quality: TagQuality::Good,
                timestamp_ms: 42,
            },
        );
        save(d.path(), &values).unwrap();
        assert_eq!(load(d.path()), values);
        assert!(!d.path().join(format!("{FILE}.tmp")).exists());
        std::fs::write(d.path().join(FILE), "not json").unwrap();
        assert!(
            load(d.path()).is_empty(),
            "a broken file starts again, it does not stop the project"
        );
    }
}
