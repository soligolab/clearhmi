//! The space quota on the writes inside a project (18-12-2026, phase S3 of the
//! review of the site): the «1 GB di spazio» of the Free profile is real.
//!
//! What the maintainer decided:
//! - over the quota, only **new** writes are refused, with a message the IDE
//!   translates; nothing is deleted. Reads, deletes and the runtime's own
//!   history keep working;
//! - the history (`history/*.db`, written by the runtime of the project)
//!   counts in the used size, but it is **never** blocked: stopping it would
//!   lose plant data. So a company can go past its quota by the history alone;
//! - the check asks «already full?» **before** the write, so one write can
//!   take the space past the limit by its own size. Measuring the body first
//!   would mean reading 100 MB to refuse it; the next write is refused;
//! - the gateway can turn the refusals off (`--gateway-quota-spazio off`,
//!   `HMI_GATEWAY_QUOTA_SPAZIO=0`): the space is still measured and shown.
//!
//! **Where.** In the cloud every save of the IDE reaches the container of the
//! project through the gateway (`gateway::rotte::inoltra_al_progetto`), and the
//! container has no identity archive. So the gateway decides, before it
//! forwards, with [`scrittura_che_cresce`]. A local runtime (no gateway) keeps
//! the check where a project is born only (create, upload, duplicate).
//!
//! **The measure.** Walking the folders of a company on every save would cost,
//! so [`ricorda`] keeps the last measure for [`VALIDITA`]. It is used only
//! while it says «well below the limit» (under `SOGLIA_AVVISO`). Near or over
//! the limit every check measures again: a refusal never comes from an old
//! number, and whoever frees space can save at once. After a restart the
//! memory is empty, and the first write measures.
//!
//! **A write let through adds its size to the measure** ([`aggiungi`]): without
//! it, the 30 seconds of a measure at 10% let any number of uploads through,
//! and a loop of large images went gigabytes past the limit (review of phase
//! S3, 18-12-2026). The size is the `Content-Length` of the request. A write of
//! unknown size, and a new project (create, upload, duplicate), forget the
//! measure ([`dimentica`]): the next write measures again. The sum can only
//! be **too high** (a file written twice counts twice, a delete is not
//! subtracted), and a number too high only makes the next check measure.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::Method;
use axum::response::Response;

use crate::projects::{StatoQuota, SOGLIA_AVVISO};
use crate::router::AppState;

/// How long a measure stays good for a write that is well below the limit.
pub const VALIDITA: Duration = Duration::from_secs(30);

/// The key is the root of the projects too: two states in one process (the
/// tests) have companies with the same id.
type Misure = HashMap<(PathBuf, i64), (Instant, u64)>;

fn misure() -> &'static Mutex<Misure> {
    static M: OnceLock<Mutex<Misure>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// Keeps the measure just taken (`projects::quota_spazio` calls it).
pub fn ricorda(radice: &Path, azienda: i64, usato: u64) {
    if let Ok(mut m) = misure().lock() {
        m.insert((radice.to_path_buf(), azienda), (Instant::now(), usato));
    }
}

/// The last measure, if younger than [`VALIDITA`].
fn ricordata(radice: &Path, azienda: i64) -> Option<u64> {
    let m = misure().lock().ok()?;
    let (quando, usato) = m.get(&(radice.to_path_buf(), azienda))?;
    (quando.elapsed() < VALIDITA).then_some(*usato)
}

/// A write that grows went through: its size goes on the remembered measure,
/// so a burst of writes inside [`VALIDITA`] reaches the threshold and the next
/// check measures again. `None` (size unknown) forgets the measure. The age
/// of the measure does not change: the sum never lives longer than it.
pub fn aggiungi(radice: &Path, azienda: i64, crescita: Option<u64>) {
    let Ok(mut m) = misure().lock() else {
        return;
    };
    let chiave = (radice.to_path_buf(), azienda);
    match crescita {
        Some(n) => {
            if let Some((_, usato)) = m.get_mut(&chiave) {
                *usato = usato.saturating_add(n);
            }
        }
        None => {
            m.remove(&chiave);
        }
    }
}

/// Forgets every measure under this root: a new project grew some company by
/// a size nobody counted (`projects::rifiuta_se_piena`). The next write of
/// each company measures again; a project is born rarely, so that costs
/// little.
pub fn dimentica(radice: &Path) {
    if let Ok(mut m) = misure().lock() {
        m.retain(|(r, _), _| r != radice);
    }
}

/// The space quota refuses: always on a local runtime, on a gateway unless
/// `--gateway-quota-spazio off`.
pub fn applicata(s: &AppState) -> bool {
    s.regia.as_ref().is_none_or(|r| r.quota_spazio())
}

/// Does this request, forwarded to the container of a project, **add** to the
/// project files? `resto` is the path after `/p/<company>/<project>`.
///
/// An allow-list of the writes that grow: an operational write that is
/// refused by mistake stops a plant (a tag, an alarm acknowledgement), and that
/// costs more than a forgotten save that grows a few kilobytes past the limit.
/// Never refused, on purpose:
/// - every DELETE, and the clean-up of the history (vacuum, purge, delete a
///   tag, clean history): they free space;
/// - the settings that **free** space: the history retention
///   (`/api/project/datastores`), the backups (`/api/project/backup-config`),
///   the retention hour (`/api/project/retention-time`);
/// - the restore of a backup, the git rollback, the undo of a commit: they
///   put back what was there;
/// - tag writes, alarm acknowledgements, recipe apply, functions, the lock,
///   login and the like: they write no project file;
/// - `/api/project/last-device`: a few bytes the IDE writes on its own;
/// - the git settings (`/api/project/git/ssh-key`, `identity`).
pub fn scrittura_che_cresce(metodo: &Method, resto: &str) -> bool {
    let put = *metodo == Method::PUT || *metodo == Method::PATCH;
    let post = *metodo == Method::POST;
    if !(put || post) {
        return false;
    }
    let Some(api) = resto.trim_end_matches('/').strip_prefix("/api/") else {
        return false;
    };
    let pezzi: Vec<&str> = api.split('/').collect();
    match pezzi.as_slice() {
        ["project", "last-device" | "datastores" | "backup-config" | "retention-time"] => false,
        ["project", "git", ..] if put => false,
        // Every section save of the IDE is a PUT under `/api/project/`: tags,
        // alarms, sources, symbols, languages, the import of a zip...
        ["project", ..] if put => true,
        ["project", "tags", "import-csv"]
        | ["project", "tag-renames"]
        | ["project", "languages", "translate"]
        | ["project", "images", _]
        | ["project", "git", "commit" | "amend" | "fork" | "init"]
        | ["project", "git", "prova", "riparti"] => post,
        // A page (PUT) and the import of a page (POST).
        ["synoptics", ..] | ["boot-pages", ..] => true,
        ["faceplates", _] | ["cornici", _] | ["planimetrie", _] | ["recipes", _] => put,
        ["backups"] | ["datastores", _, "upload"] | ["reports", _, "genera"] => post,
        _ => false,
    }
}

/// The refusal of a write that grows, when the space of the company is full.
/// `segmento` is the company as the URL names it: `-` for the implicit one,
/// its folder for the others. `crescita` is the size of the write when it is
/// known (the `Content-Length`), for [`aggiungi`]. `None` = go on.
pub async fn rifiuta_scrittura_se_piena(
    s: &AppState,
    segmento: &str,
    crescita: Option<u64>,
) -> Option<Response> {
    if !applicata(s) {
        return None;
    }
    let aziende = s.identita.as_ref()?.elenca_aziende().await.ok()?;
    let azienda = if segmento == crate::project_registry::AZIENDA_IMPLICITA {
        aziende.iter().find(|a| a.implicita)?
    } else {
        aziende
            .iter()
            .find(|a| !a.implicita && a.cartella == segmento)?
    };
    // No limit, nothing to measure. Zero is a limit, the strictest one.
    let massimo = u64::try_from(azienda.max_byte?).ok()?;
    if let Some(usato) = ricordata(&s.projects_root, azienda.id) {
        let stato = StatoQuota {
            usato,
            massimo: Some(massimo),
        };
        if stato.frazione().is_some_and(|f| f < SOGLIA_AVVISO) {
            aggiungi(&s.projects_root, azienda.id, crescita);
            return None;
        }
    }
    let stato = crate::projects::quota_spazio(s, Some(azienda.id)).await?;
    if stato.piena() {
        return Some(crate::projects::risposta_spazio_pieno(&stato));
    }
    // `quota_spazio` has just remembered the measure: the write goes on top.
    aggiungi(&s.projects_root, azienda.id, crescita);
    None
}

/// The size a request declares, for [`rifiuta_scrittura_se_piena`]. `None`
/// without a readable `Content-Length` (a chunked body): the measure is then
/// forgotten, never trusted.
pub fn crescita_dichiarata(intestazioni: &axum::http::HeaderMap) -> Option<u64> {
    intestazioni
        .get(axum::http::header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::scrittura_che_cresce;
    use axum::http::Method;

    /// The remembered measure grows with each write let through, a write of
    /// unknown size forgets it, and a new project forgets every company of the
    /// root (review of phase S3, 18-12-2026).
    #[test]
    fn the_remembered_measure_grows_and_is_forgotten() {
        use super::{aggiungi, dimentica, ricorda, ricordata};
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        ricorda(r, 1, 100);
        ricorda(r, 2, 5);
        aggiungi(r, 1, Some(50));
        assert_eq!(ricordata(r, 1), Some(150));
        // Nothing remembered: nothing to add to, nothing invented.
        aggiungi(r, 3, Some(50));
        assert_eq!(ricordata(r, 3), None);
        aggiungi(r, 1, None);
        assert_eq!(ricordata(r, 1), None);
        assert_eq!(ricordata(r, 2), Some(5));
        dimentica(r);
        assert_eq!(ricordata(r, 2), None);
    }

    #[test]
    fn the_declared_size_is_read_or_unknown() {
        use axum::http::{header, HeaderMap, HeaderValue};
        let mut h = HeaderMap::new();
        assert_eq!(super::crescita_dichiarata(&h), None);
        h.insert(header::CONTENT_LENGTH, HeaderValue::from_static("1234"));
        assert_eq!(super::crescita_dichiarata(&h), Some(1234));
        h.insert(header::CONTENT_LENGTH, HeaderValue::from_static("molti"));
        assert_eq!(super::crescita_dichiarata(&h), None);
    }

    #[test]
    fn the_saves_of_the_ide_grow() {
        for (m, p) in [
            (Method::PUT, "/api/synoptics/main"),
            (Method::POST, "/api/synoptics/import"),
            (Method::PUT, "/api/project/tags"),
            (Method::PUT, "/api/project/simboli"),
            (Method::PUT, "/api/project/import"),
            (Method::PUT, "/api/project/anteprima"),
            (Method::PUT, "/api/project/logica-plc"),
            (Method::POST, "/api/project/tags/import-csv"),
            (Method::POST, "/api/project/images/logo.png"),
            (Method::POST, "/api/project/git/commit"),
            (Method::POST, "/api/project/git/fork"),
            (Method::PUT, "/api/boot-pages/avvio"),
            (Method::PUT, "/api/boot-pages/avvio/png"),
            (Method::PUT, "/api/faceplates/motore"),
            (Method::PUT, "/api/cornici/base"),
            (Method::PUT, "/api/planimetrie/piano-terra"),
            (Method::PUT, "/api/recipes/r1"),
            (Method::POST, "/api/backups"),
            (Method::POST, "/api/datastores/storico/upload"),
            (Method::POST, "/api/reports/mensile/genera"),
        ] {
            assert!(
                scrittura_che_cresce(&m, p),
                "{m} {p} must be refused over quota"
            );
        }
    }

    #[test]
    fn what_frees_space_or_runs_the_plant_is_never_refused() {
        for (m, p) in [
            // Reads and deletes.
            (Method::GET, "/api/synoptics/main"),
            (Method::DELETE, "/api/synoptics/main"),
            (Method::DELETE, "/api/project/images/logo.png"),
            (Method::DELETE, "/api/backups/b1"),
            // The plant.
            (Method::PUT, "/api/tags/temperatura"),
            (Method::POST, "/api/alarms/a1/ack"),
            (Method::POST, "/api/recipes/r1/apply"),
            (Method::POST, "/api/script/run/accendi"),
            (Method::POST, "/api/auth/refresh"),
            (Method::POST, "/api/project/lock"),
            (Method::POST, "/api/project/lock/release"),
            (Method::PUT, "/api/project/last-device"),
            // The tools that free space.
            (Method::PUT, "/api/project/datastores"),
            (Method::PUT, "/api/project/backup-config"),
            (Method::PUT, "/api/project/retention-time"),
            (Method::POST, "/api/datastores/storico/vacuum"),
            (Method::POST, "/api/datastores/storico/purge"),
            (Method::POST, "/api/datastores/storico/delete-tag"),
            (Method::POST, "/api/datastores/storico/clean-history"),
            (Method::POST, "/api/backups/b1/restore"),
            (Method::POST, "/api/project/rollback"),
            (Method::POST, "/api/project/git/undo-commit"),
            // A rename moves, it does not add.
            (Method::POST, "/api/project/images/logo.png/rename"),
            (Method::PUT, "/api/project/git/identity"),
            // Not the API, not a write.
            (Method::PUT, "/"),
            (Method::POST, "/ws/tags"),
        ] {
            assert!(
                !scrittura_che_cresce(&m, p),
                "{m} {p} must never be refused"
            );
        }
    }
}
