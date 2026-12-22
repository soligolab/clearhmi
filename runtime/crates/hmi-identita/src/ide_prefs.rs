//! The IDE preferences **of the user** (04-12-2026, plan
//! `docs/archive/2026-12-04-impostazioni-progetto-preferenze-account.md`).
//!
//! Theme, language, style, layout, icon size and keyboard shortcuts were only
//! in the browser's `localStorage`: a different set on each PC, and in the
//! cloud on each project. Here they go with the account. The store keeps one
//! JSON object per user and does not read its keys: the IDE owns the format.

use crate::Identita;
use rusqlite::{params, OptionalExtension};
use tokio::task;

/// The largest JSON text the store accepts for one user.
pub const IDE_PREFS_MAX_BYTES: usize = 32 * 1024;

impl Identita {
    /// Saves the preferences of `user_id`. `json` is the text of a JSON object.
    pub async fn set_ide_prefs(&self, user_id: i64, json: &str) -> anyhow::Result<()> {
        anyhow::ensure!(json.len() <= IDE_PREFS_MAX_BYTES, "preferences too large");
        // The web layer parses the JSON; here only the shape of an object,
        // without a JSON parser among the dependencies of this crate.
        let t = json.trim();
        anyhow::ensure!(
            t.starts_with('{') && t.ends_with('}'),
            "preferences must be a JSON object"
        );
        let conn = self.conn.clone();
        let json = json.to_string();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            c.execute(
                "INSERT OR REPLACE INTO ide_preferences (user_id, json, updated_ms)
                 VALUES (?1, ?2, CAST(strftime('%s','now') AS INTEGER) * 1000)",
                params![user_id, json],
            )?;
            Ok(())
        })
        .await?
    }

    /// The saved preferences of `user_id` as JSON text, or `None`.
    pub async fn ide_prefs(&self, user_id: i64) -> anyhow::Result<Option<String>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<_> {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            Ok(c.query_row(
                "SELECT json FROM ide_preferences WHERE user_id = ?1",
                params![user_id],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await?
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::Ruolo;

    async fn store() -> (Identita, tempfile::TempDir, i64) {
        let dir = tempfile::tempdir().unwrap();
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        let u = id
            .crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        (id, dir, u.id)
    }

    #[tokio::test]
    async fn the_preferences_are_saved_and_replaced() {
        let (id, _d, u) = store().await;
        assert_eq!(id.ide_prefs(u).await.unwrap(), None);
        id.set_ide_prefs(u, r#"{"theme":"dark"}"#).await.unwrap();
        id.set_ide_prefs(u, r#"{"theme":"light","iconSize":20}"#)
            .await
            .unwrap();
        assert_eq!(
            id.ide_prefs(u).await.unwrap().as_deref(),
            Some(r#"{"theme":"light","iconSize":20}"#)
        );
    }

    #[tokio::test]
    async fn only_a_json_object_of_a_sane_size_is_accepted() {
        let (id, _d, u) = store().await;
        assert!(id.set_ide_prefs(u, "[1,2]").await.is_err());
        assert!(id.set_ide_prefs(u, "not json").await.is_err());
        let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(IDE_PREFS_MAX_BYTES));
        assert!(id.set_ide_prefs(u, &big).await.is_err());
        // An unknown user: the foreign key refuses it.
        assert!(id.set_ide_prefs(9999, "{}").await.is_err());
        assert_eq!(id.ide_prefs(u).await.unwrap(), None);
    }
}
