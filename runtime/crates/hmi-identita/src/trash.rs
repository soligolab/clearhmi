//! The trash of companies and users (11-12-2026, plan
//! `docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md`, phases C and D).
//!
//! The maintainer: «se elimino una azienda o un utente che ha progetti fai un
//! passaggio per il cestino + 30gg di retention, giusto per sicurezza».
//!
//! - A company in the trash stays in `aziende`, with a row in `company_trash`.
//!   Its members do not see it any more; the platform still does. Its panels
//!   stay paired. After [`RETENTION`] the caller (`hmi-web`) deletes it.
//! - A user in the trash is deactivated at once (`attivo = 0`, sessions gone),
//!   with a row in `user_trash`. The companies where the user is the only
//!   member go in the trash with the user, and come back with the user.
//! - Restore takes the row away. Nothing else changes, so the company or the
//!   user is back as it was.
//!
//! The project folders are not here: `hmi-web` marks them, as it does for the
//! project trash. This module says *who*, the caller does the rest — the same
//! split as `ciclo_di_vita.rs`.

use super::*;

/// How long a company or a user stays in the trash.
pub const RETENTION: Duration = Duration::from_secs(30 * 24 * 3600);
const RETENTION_MS: u64 = 30 * 24 * 3600 * 1000;

/// Schema 10 (11-12-2026): two tables, so `Azienda` and `Utente` keep their
/// shape. A row is deleted with its company or user.
pub(crate) const TABLES_V10: &str = r#"
CREATE TABLE IF NOT EXISTS company_trash (
    company_id INTEGER PRIMARY KEY REFERENCES aziende(id) ON DELETE CASCADE,
    since_ms   INTEGER NOT NULL,
    by_user    TEXT    NOT NULL DEFAULT '',
    with_user  INTEGER
);
CREATE TABLE IF NOT EXISTS user_trash (
    user_id  INTEGER PRIMARY KEY REFERENCES utenti(id) ON DELETE CASCADE,
    since_ms INTEGER NOT NULL,
    by_user  TEXT    NOT NULL DEFAULT ''
);
"#;

/// When and by whom something went in the trash, and when it goes for good.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Trashed {
    pub since_ms: u64,
    pub by: String,
    pub expires_ms: u64,
    /// For a company: the user it went in the trash with, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_user: Option<i64>,
}

/// A company that went in the trash with a user, or a company deleted for good.
#[derive(Debug, Clone, PartialEq)]
pub struct TrashedCompany {
    pub id: i64,
    pub name: String,
    pub folder: String,
}

/// Why a company or a user cannot go in the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashRefusal {
    NotFound,
    /// The implicit company is the root of the projects: it has no folder of
    /// its own to trash.
    Implicit,
    AlreadyInTrash,
    /// A platform administrator: take the role away first.
    PlatformAdmin,
}

impl std::fmt::Display for TrashRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrashRefusal::NotFound => write!(f, "not found"),
            TrashRefusal::Implicit => {
                write!(f, "the company of this installation cannot go in the trash")
            }
            TrashRefusal::AlreadyInTrash => write!(f, "already in the trash"),
            TrashRefusal::PlatformAdmin => write!(
                f,
                "a platform administrator cannot go in the trash: take the role away first"
            ),
        }
    }
}

fn rows_of(c: &Connection, sql: &str) -> anyhow::Result<HashMap<i64, Trashed>> {
    let mut q = c.prepare(sql)?;
    let rows = q.query_map([], |r| {
        let since = r.get::<_, i64>(1)? as u64;
        Ok((
            r.get::<_, i64>(0)?,
            Trashed {
                since_ms: since,
                by: r.get(2)?,
                expires_ms: since + RETENTION_MS,
                with_user: r.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The companies (not the implicit one) where `user_id` is the only member.
fn sole_member_of(c: &Connection, user_id: i64) -> anyhow::Result<Vec<TrashedCompany>> {
    let mut q = c.prepare(
        "SELECT a.id, a.nome, a.cartella FROM aziende a JOIN membri m ON m.azienda_id = a.id
         WHERE m.utente_id = ?1 AND a.implicita = 0
           AND (SELECT COUNT(*) FROM membri n WHERE n.azienda_id = a.id) = 1",
    )?;
    let rows = q.query_map(params![user_id], |r| {
        Ok(TrashedCompany {
            id: r.get(0)?,
            name: r.get(1)?,
            folder: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl Identita {
    /// The companies in the trash, by id.
    pub async fn trashed_companies(&self) -> anyhow::Result<HashMap<i64, Trashed>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || {
            rows_of(
                &conn.lock().unwrap(),
                "SELECT company_id, since_ms, by_user, with_user FROM company_trash",
            )
        })
        .await?
    }

    /// The users in the trash, by id.
    pub async fn trashed_users(&self) -> anyhow::Result<HashMap<i64, Trashed>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || {
            rows_of(
                &conn.lock().unwrap(),
                "SELECT user_id, since_ms, by_user, NULL FROM user_trash",
            )
        })
        .await?
    }

    /// The companies where `user_id` is the only member: they go in the trash
    /// with the user. The console shows them before it asks.
    pub async fn sole_member_companies(&self, user_id: i64) -> anyhow::Result<Vec<TrashedCompany>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || sole_member_of(&conn.lock().unwrap(), user_id)).await?
    }

    /// Puts a company in the trash.
    pub async fn trash_company(
        &self,
        id: i64,
        by: &str,
        now_ms: u64,
    ) -> anyhow::Result<Result<TrashedCompany, TrashRefusal>> {
        let conn = self.conn.clone();
        let by = by.to_string();
        task::spawn_blocking(move || -> anyhow::Result<Result<TrashedCompany, TrashRefusal>> {
            let c = conn.lock().unwrap();
            let found: Option<(String, String, bool)> = c
                .query_row(
                    "SELECT nome, cartella, implicita FROM aziende WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
                )
                .optional()?;
            let Some((name, folder, implicit)) = found else {
                return Ok(Err(TrashRefusal::NotFound));
            };
            if implicit || folder.is_empty() {
                return Ok(Err(TrashRefusal::Implicit));
            }
            let n = c.execute(
                "INSERT OR IGNORE INTO company_trash (company_id, since_ms, by_user) VALUES (?1, ?2, ?3)",
                params![id, now_ms as i64, by],
            )?;
            if n == 0 {
                return Ok(Err(TrashRefusal::AlreadyInTrash));
            }
            Ok(Ok(TrashedCompany { id, name, folder }))
        })
        .await?
    }

    /// Takes a company out of the trash. `None` = it was not there.
    pub async fn restore_company(&self, id: i64) -> anyhow::Result<Option<TrashedCompany>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Option<TrashedCompany>> {
            let c = conn.lock().unwrap();
            let found: Option<(String, String)> = c
                .query_row(
                    "SELECT a.nome, a.cartella FROM aziende a JOIN company_trash t ON t.company_id = a.id
                     WHERE a.id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((name, folder)) = found else {
                return Ok(None);
            };
            c.execute("DELETE FROM company_trash WHERE company_id = ?1", params![id])?;
            Ok(Some(TrashedCompany { id, name, folder }))
        })
        .await?
    }

    /// Puts a user in the trash: deactivated, sessions gone, and the
    /// companies where the user is the only member in the trash too. Returns
    /// those companies, for the caller to mark their projects.
    pub async fn trash_user(
        &self,
        id: i64,
        by: &str,
        now_ms: u64,
    ) -> anyhow::Result<Result<Vec<TrashedCompany>, TrashRefusal>> {
        let conn = self.conn.clone();
        let by = by.to_string();
        task::spawn_blocking(
            move || -> anyhow::Result<Result<Vec<TrashedCompany>, TrashRefusal>> {
                let mut c = conn.lock().unwrap();
                let tx = c.transaction()?;
                let found: Option<bool> = tx
                    .query_row(
                        "SELECT amministratore_piattaforma FROM utenti WHERE id = ?1",
                        params![id],
                        |r| Ok(r.get::<_, i64>(0)? != 0),
                    )
                    .optional()?;
                let Some(platform) = found else {
                    return Ok(Err(TrashRefusal::NotFound));
                };
                // The last-administrator guard of `disattiva` covers this too, and
                // more: a platform administrator in the trash would be a platform
                // administrator that nobody sees in the list of the active ones.
                if platform {
                    return Ok(Err(TrashRefusal::PlatformAdmin));
                }
                let n = tx.execute(
                "INSERT OR IGNORE INTO user_trash (user_id, since_ms, by_user) VALUES (?1, ?2, ?3)",
                params![id, now_ms as i64, by],
            )?;
                if n == 0 {
                    return Ok(Err(TrashRefusal::AlreadyInTrash));
                }
                tx.execute(
                    "UPDATE utenti SET attivo = 0, aggiornato_ms = ?1 WHERE id = ?2",
                    params![now_ms as i64, id],
                )?;
                tx.execute("DELETE FROM sessioni WHERE utente_id = ?1", params![id])?;
                let mut with = Vec::new();
                for company in sole_member_of(&tx, id)? {
                    let n = tx.execute(
                    "INSERT OR IGNORE INTO company_trash (company_id, since_ms, by_user, with_user)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![company.id, now_ms as i64, by, id],
                )?;
                    // A company already in the trash keeps its own date.
                    if n == 1 {
                        with.push(company);
                    }
                }
                tx.commit()?;
                Ok(Ok(with))
            },
        )
        .await?
    }

    /// Takes a user out of the trash, active again, with the companies that
    /// went in the trash with the user. `None` = the user was not there.
    pub async fn restore_user(&self, id: i64) -> anyhow::Result<Option<Vec<TrashedCompany>>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Option<Vec<TrashedCompany>>> {
            let mut c = conn.lock().unwrap();
            let tx = c.transaction()?;
            let n = tx.execute("DELETE FROM user_trash WHERE user_id = ?1", params![id])?;
            if n == 0 {
                return Ok(None);
            }
            tx.execute(
                "UPDATE utenti SET attivo = 1, chiuso_ms = NULL, aggiornato_ms = ?1 WHERE id = ?2",
                params![ora_ms() as i64, id],
            )?;
            let back: Vec<TrashedCompany> = {
                let mut q = tx.prepare(
                    "SELECT a.id, a.nome, a.cartella FROM aziende a JOIN company_trash t ON t.company_id = a.id
                     WHERE t.with_user = ?1",
                )?;
                let rows = q.query_map(params![id], |r| {
                    Ok(TrashedCompany {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        folder: r.get(2)?,
                    })
                })?;
                rows.collect::<Result<_, _>>()?
            };
            tx.execute("DELETE FROM company_trash WHERE with_user = ?1", params![id])?;
            tx.commit()?;
            Ok(Some(back))
        })
        .await?
    }

    /// The companies whose 30 days are over.
    pub async fn expired_companies(&self, now_ms: u64) -> anyhow::Result<Vec<TrashedCompany>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<TrashedCompany>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT a.id, a.nome, a.cartella FROM aziende a JOIN company_trash t ON t.company_id = a.id
                 WHERE t.since_ms <= ?1",
            )?;
            let limit = now_ms.saturating_sub(RETENTION_MS) as i64;
            let rows = q.query_map(params![limit], |r| {
                Ok(TrashedCompany {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    folder: r.get(2)?,
                })
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?
    }

    /// The users whose 30 days are over, still inactive. A user activated
    /// again from the console by another way is not deleted.
    pub async fn expired_users(&self, now_ms: u64) -> anyhow::Result<Vec<(i64, String)>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<(i64, String)>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT u.id, u.email FROM utenti u JOIN user_trash t ON t.user_id = u.id
                 WHERE t.since_ms <= ?1 AND u.attivo = 0 AND u.amministratore_piattaforma = 0",
            )?;
            let limit = now_ms.saturating_sub(RETENTION_MS) as i64;
            let rows = q.query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?
    }

    /// Deletes for good a company **that is in the trash**, with the accounts
    /// that signed up by themselves and belong to nothing else (the same rule
    /// as `reject_sign_up`). Returns their addresses; `None` = the company is
    /// not in the trash, and nothing is deleted.
    pub async fn delete_trashed_company(&self, id: i64) -> anyhow::Result<Option<Vec<String>>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Option<Vec<String>>> {
            let mut c = conn.lock().unwrap();
            let tx = c.transaction()?;
            let there: Option<i64> = tx
                .query_row(
                    "SELECT company_id FROM company_trash WHERE company_id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()?;
            if there.is_none() {
                return Ok(None);
            }
            let leaving: Vec<(i64, String)> = {
                let mut q = tx.prepare(
                    "SELECT u.id, u.email FROM utenti u JOIN membri m ON m.utente_id = u.id
                     WHERE m.azienda_id = ?1 AND u.da_se = 1 AND u.amministratore_piattaforma = 0
                       AND (SELECT COUNT(*) FROM membri n WHERE n.utente_id = u.id) = 1",
                )?;
                let rows = q.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            tx.execute("DELETE FROM aziende WHERE id = ?1", params![id])?;
            for (u, _) in &leaving {
                tx.execute("DELETE FROM utenti WHERE id = ?1", params![u])?;
            }
            tx.commit()?;
            Ok(Some(leaving.into_iter().map(|(_, e)| e).collect()))
        })
        .await?
    }

    /// Deletes for good a user **that is in the trash**. `false` = not there.
    pub async fn delete_trashed_user(&self, id: i64) -> anyhow::Result<bool> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<bool> {
            let c = conn.lock().unwrap();
            let n = c.execute(
                "DELETE FROM utenti WHERE id = ?1 AND attivo = 0 AND amministratore_piattaforma = 0
                   AND id IN (SELECT user_id FROM user_trash)",
                params![id],
            )?;
            Ok(n == 1)
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600 * 1000;

    async fn store() -> (Identita, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        // The first user becomes the platform administrator: one here, so the
        // users of the tests are ordinary ones.
        id.crea_utente(
            "root@x.it",
            "R",
            "unapassword",
            Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        (id, dir)
    }

    async fn user(id: &Identita, email: &str) -> i64 {
        id.crea_utente(email, "U", "unapassword", Ruolo::Sviluppatore, false)
            .await
            .unwrap()
            .id
    }

    #[tokio::test]
    async fn a_company_goes_in_the_trash_and_comes_back() {
        let (id, dir) = store().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        let t = id
            .trash_company(a.id, "admin@x.it", 1000)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(t.folder, a.cartella);
        let all = id.trashed_companies().await.unwrap();
        assert_eq!(all[&a.id].since_ms, 1000);
        assert_eq!(all[&a.id].expires_ms, 1000 + 30 * DAY);
        assert_eq!(
            id.trash_company(a.id, "admin@x.it", 2000).await.unwrap(),
            Err(TrashRefusal::AlreadyInTrash)
        );
        assert!(id.restore_company(a.id).await.unwrap().is_some());
        assert!(id.trashed_companies().await.unwrap().is_empty());
        assert!(id.restore_company(a.id).await.unwrap().is_none());
        drop(dir);
    }

    #[tokio::test]
    async fn the_implicit_company_never_goes_in_the_trash() {
        let (id, dir) = store().await;
        // The implicit company is born with the first user.
        id.assicura_azienda_implicita().await.unwrap();
        let implicit = id
            .elenca_aziende()
            .await
            .unwrap()
            .into_iter()
            .find(|a| a.implicita)
            .unwrap();
        assert_eq!(
            id.trash_company(implicit.id, "a", 1).await.unwrap(),
            Err(TrashRefusal::Implicit)
        );
        drop(dir);
    }

    #[tokio::test]
    async fn only_an_expired_company_in_the_trash_is_deleted() {
        let (id, dir) = store().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        let b = id.crea_azienda("Beta").await.unwrap();
        // Not in the trash: nothing is deleted.
        assert_eq!(id.delete_trashed_company(b.id).await.unwrap(), None);
        id.trash_company(a.id, "x", 10 * DAY)
            .await
            .unwrap()
            .unwrap();
        assert!(id.expired_companies(39 * DAY).await.unwrap().is_empty());
        let expired = id.expired_companies(40 * DAY).await.unwrap();
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].id, a.id);
        assert_eq!(id.delete_trashed_company(a.id).await.unwrap(), Some(vec![]));
        assert!(id
            .elenca_aziende()
            .await
            .unwrap()
            .iter()
            .all(|x| x.id != a.id));
        assert!(
            id.trashed_companies().await.unwrap().is_empty(),
            "the row goes with it"
        );
        drop(dir);
    }

    #[tokio::test]
    async fn a_user_goes_with_the_companies_where_alone_and_comes_back_with_them() {
        let (id, dir) = store().await;
        let mario = user(&id, "mario@x.it").await;
        let anna = user(&id, "anna@x.it").await;
        let own = id.crea_azienda("Mario").await.unwrap();
        let shared = id.crea_azienda("Shared").await.unwrap();
        id.iscrivi(own.id, mario, Ruolo::Amministratore)
            .await
            .unwrap();
        id.iscrivi(shared.id, mario, Ruolo::Sviluppatore)
            .await
            .unwrap();
        id.iscrivi(shared.id, anna, Ruolo::Amministratore)
            .await
            .unwrap();

        let alone = id.sole_member_companies(mario).await.unwrap();
        assert_eq!(alone.iter().map(|c| c.id).collect::<Vec<_>>(), vec![own.id]);

        let with = id
            .trash_user(mario, "admin@x.it", 5 * DAY)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(with.iter().map(|c| c.id).collect::<Vec<_>>(), vec![own.id]);
        let users = id.elenca().await.unwrap();
        assert!(!users.iter().find(|u| u.id == mario).unwrap().attivo);
        assert_eq!(
            id.trashed_companies().await.unwrap()[&own.id].with_user,
            Some(mario)
        );
        assert!(!id
            .trashed_companies()
            .await
            .unwrap()
            .contains_key(&shared.id));
        assert!(id.accedi("mario@x.it", "unapassword").await.is_err());

        let back = id.restore_user(mario).await.unwrap().unwrap();
        assert_eq!(back.iter().map(|c| c.id).collect::<Vec<_>>(), vec![own.id]);
        assert!(id.trashed_companies().await.unwrap().is_empty());
        assert!(id.accedi("mario@x.it", "unapassword").await.is_ok());
        drop(dir);
    }

    #[tokio::test]
    async fn a_platform_administrator_does_not_go_in_the_trash() {
        let (id, dir) = store().await;
        // The first user of the store is the platform administrator.
        let boss = id.user_by_email("root@x.it").await.unwrap().unwrap();
        assert!(boss.amministratore_piattaforma);
        assert_eq!(
            id.trash_user(boss.id, "x", 1).await.unwrap(),
            Err(TrashRefusal::PlatformAdmin)
        );
        drop(dir);
    }

    #[tokio::test]
    async fn an_expired_user_is_deleted_only_if_still_inactive() {
        let (id, dir) = store().await;
        let mario = user(&id, "mario@x.it").await;
        let anna = user(&id, "anna@x.it").await;
        id.trash_user(mario, "x", DAY).await.unwrap().unwrap();
        id.trash_user(anna, "x", DAY).await.unwrap().unwrap();
        // Anna activated again by the «deactivated» box, not by Restore.
        id.riattiva(anna).await.unwrap();
        assert!(id.expired_users(30 * DAY).await.unwrap().is_empty());
        let expired = id.expired_users(31 * DAY).await.unwrap();
        assert_eq!(expired, vec![(mario, "mario@x.it".to_string())]);
        assert!(id.delete_trashed_user(mario).await.unwrap());
        assert!(!id.delete_trashed_user(anna).await.unwrap());
        assert!(id.elenca().await.unwrap().iter().any(|u| u.id == anna));
        drop(dir);
    }
}
