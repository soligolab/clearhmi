//! Two `users.yaml` side by side: the one of the panel and the one that
//! arrives from the IDE (plan `docs/archive/2026-12-19-utenti-password-del-pannello.md`).
//!
//! Collaudo of the dev.53 on the TC620, 19-12-2026: «Invia solo gli utenti»
//! replaced the password of `admin` on the panel with the one of the IDE
//! project, without a word, and the IDE could not connect any more. These
//! functions let the panel say what would change, and keep its own passwords
//! when the user asks so. They never give a password hash back.

use serde::Serialize;

use super::{StoredUser, UserFile};

/// What changes for one user if the incoming file replaces the panel one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserDiff {
    pub username: String,
    /// Only in the incoming file: the user arrives on the panel.
    pub added: bool,
    /// Only on the panel: the user goes.
    pub removed: bool,
    /// On both sides, with a different password hash.
    pub password_differs: bool,
    /// On both sides: the incoming file asks a password change at the next
    /// login and the panel does not.
    pub must_change_arrives: bool,
    /// The other fields that differ: `role`, `allowed_zones`, `remote_access`,
    /// `display_name`, `session_ttl_secs`.
    pub fields: Vec<&'static str>,
}

fn parse(text: &str) -> anyhow::Result<UserFile> {
    if text.trim().is_empty() {
        return Ok(UserFile::default());
    }
    serde_yaml::from_str::<UserFile>(text).map_err(|e| anyhow::anyhow!("parse users.yaml: {e}"))
}

fn other_fields(a: &StoredUser, b: &StoredUser) -> Vec<&'static str> {
    let mut f = Vec::new();
    if a.role != b.role {
        f.push("role");
    }
    if a.allowed_zones != b.allowed_zones {
        f.push("allowed_zones");
    }
    if a.remote_access != b.remote_access {
        f.push("remote_access");
    }
    if a.display_name != b.display_name {
        f.push("display_name");
    }
    if a.session_ttl_secs != b.session_ttl_secs {
        f.push("session_ttl_secs");
    }
    f
}

/// The users that change, in the order of the incoming file, then the users
/// that go. A user with nothing different is not in the list.
pub fn compare_user_files(device: &str, incoming: &str) -> anyhow::Result<Vec<UserDiff>> {
    let device = parse(device)?;
    let incoming = parse(incoming)?;
    let mut out = Vec::new();
    for u in &incoming.users {
        let diff = match device.users.iter().find(|d| d.username == u.username) {
            None => UserDiff {
                username: u.username.clone(),
                added: true,
                removed: false,
                password_differs: false,
                must_change_arrives: false,
                fields: Vec::new(),
            },
            Some(d) => UserDiff {
                username: u.username.clone(),
                added: false,
                removed: false,
                password_differs: d.password_hash != u.password_hash,
                must_change_arrives: u.must_change_password && !d.must_change_password,
                fields: other_fields(d, u),
            },
        };
        if diff.added
            || diff.password_differs
            || diff.must_change_arrives
            || !diff.fields.is_empty()
        {
            out.push(diff);
        }
    }
    for d in &device.users {
        if !incoming.users.iter().any(|u| u.username == d.username) {
            out.push(UserDiff {
                username: d.username.clone(),
                added: false,
                removed: true,
                password_differs: false,
                must_change_arrives: false,
                fields: Vec::new(),
            });
        }
    }
    Ok(out)
}

/// The incoming file, but every user that the panel already has keeps the
/// password hash and the «change password» flag of the panel. Users, roles,
/// zones, remote access and names come from the incoming file.
pub fn keep_device_passwords(device: &str, incoming: &str) -> anyhow::Result<String> {
    let device = parse(device)?;
    let mut incoming = parse(incoming)?;
    for u in &mut incoming.users {
        if let Some(d) = device.users.iter().find(|d| d.username == u.username) {
            if d.password_hash != u.password_hash {
                u.password_hash = d.password_hash.clone();
                u.updated_at_ms = d.updated_at_ms;
            }
            u.must_change_password = d.must_change_password;
        }
    }
    serde_yaml::to_string(&incoming).map_err(|e| anyhow::anyhow!("serialise users.yaml: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: &str = "users:
- username: admin
  password_hash: HASH-PANEL
  role: Admin
  must_change_password: false
  created_at_ms: 1
  updated_at_ms: 10
- username: old
  password_hash: HASH-OLD
  role: Operator
";

    const IDE: &str = "users:
- username: admin
  password_hash: HASH-IDE
  role: Admin
  must_change_password: true
  created_at_ms: 1
  updated_at_ms: 20
  display_name: Mauro
  remote_access: true
- username: new
  password_hash: HASH-NEW
  role: Operator
";

    #[test]
    fn the_comparison_says_what_changes_and_never_a_hash() {
        let d = compare_user_files(PANEL, IDE).unwrap();
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].username, "admin");
        assert!(d[0].password_differs && d[0].must_change_arrives && !d[0].added);
        assert_eq!(d[0].fields, vec!["remote_access", "display_name"]);
        assert!(d[1].added && d[1].username == "new");
        assert!(d[2].removed && d[2].username == "old");
        let text = serde_yaml::to_string(&d).unwrap();
        assert!(!text.contains("HASH"), "{text}");
    }

    #[test]
    fn a_user_equal_on_both_sides_is_not_in_the_list() {
        assert!(compare_user_files(PANEL, PANEL).unwrap().is_empty());
    }

    #[test]
    fn keeping_the_passwords_keeps_hash_and_change_flag_of_the_panel() {
        let merged = keep_device_passwords(PANEL, IDE).unwrap();
        let f: UserFile = serde_yaml::from_str(&merged).unwrap();
        assert_eq!(f.users.len(), 2, "the users are those of the project");
        let admin = &f.users[0];
        assert_eq!(admin.password_hash, "HASH-PANEL");
        assert!(!admin.must_change_password);
        assert_eq!(admin.updated_at_ms, 10);
        assert!(admin.remote_access, "the other fields arrive");
        assert_eq!(admin.display_name.as_deref(), Some("Mauro"));
        assert_eq!(
            f.users[1].password_hash, "HASH-NEW",
            "a new user brings its password"
        );
        assert!(compare_user_files(&merged, IDE)
            .unwrap()
            .iter()
            .all(|d| !d.removed));
        assert!(compare_user_files(PANEL, &merged)
            .unwrap()
            .iter()
            .all(|d| !d.password_differs && !d.must_change_arrives));
    }

    #[test]
    fn an_empty_panel_file_takes_the_incoming_file_as_it_is() {
        let merged = keep_device_passwords("", IDE).unwrap();
        let f: UserFile = serde_yaml::from_str(&merged).unwrap();
        assert_eq!(f.users[0].password_hash, "HASH-IDE");
    }
}
