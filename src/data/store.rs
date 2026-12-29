//! The SQLite database: links, accounts, domains and webhooks.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use kakarot::{Error, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, Transaction, named_params, params};
use rusqlite_migration::{M, Migrations};

use crate::domain::{
    Account, ApiKey, Delivery, Domain, MILESTONES, Overview, Permission, Role, SiteRule, Suspended,
    Target, User, UserInfo, Webhook,
};
use crate::usecase::ports::{
    AccountRow, Accounts, Attempt, Domains, DueDelivery, Hooks, LinkFilter, LinkRow, Links,
    Reports, Reviewed, UserFilter, Users,
};
use crate::usecase::{Rules, undo_limit};

const MIGRATIONS: &[M<'_>] = &[
    M::up(include_str!("../../migrations/001_init.sql")),
    M::up(include_str!("../../migrations/002_admin.sql")),
    M::up(include_str!("../../migrations/003_safety.sql")),
    M::up(include_str!("../../migrations/004_roles.sql")),
];

/// Readers kept open for reuse; more are opened when more are needed.
const SPARE_READERS: usize = 8;

/// Finished deliveries are kept this long, in seconds.
const DELIVERY_SECS: i64 = 90 * 24 * 60 * 60;

/// The database: one writer, since SQLite has one, and any number of
/// readers beside it.
pub struct Db {
    path: std::path::PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
}

fn sql(e: rusqlite::Error) -> Error {
    Error::internal(e)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere cannot leave a connection half changed: its
    // transaction was rolled back.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn setup(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.set_prepared_statement_cache_capacity(64);
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
}

impl Db {
    /// Open the database at `path`, creating or upgrading it, with `host`
    /// as the main short domain.
    ///
    /// # Errors
    /// When the file cannot be used, or an account already verified
    /// `host` as its own domain.
    pub fn open(path: &Path, host: &str) -> Result<Db> {
        super::private_file(path)
            .map_err(|e| Error::internal_msg(format!("open {}: {e}", path.display())))?;
        let mut writer = Connection::open(path).map_err(sql)?;
        writer
            .pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))
            .map_err(sql)?;
        setup(&writer).map_err(sql)?;
        Migrations::from_slice(MIGRATIONS)
            .to_latest(&mut writer)
            .map_err(Error::internal)?;
        writer
            .execute(
                "INSERT INTO domains (id, host, token, verified_at) VALUES (1, ?1, '', 0)
                 ON CONFLICT (id) DO UPDATE SET host = excluded.host",
                [host],
            )
            .map_err(|e| Error::internal_msg(format!("use {host} as the main domain: {e}")))?;
        Ok(Db {
            path: path.to_owned(),
            writer: Mutex::new(writer),
            readers: Mutex::new(Vec::new()),
        })
    }

    fn read<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let spare = lock(&self.readers).pop();
        let conn = match spare {
            Some(c) => c,
            None => {
                let c = Connection::open_with_flags(
                    &self.path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )
                .map_err(sql)?;
                setup(&c).map_err(sql)?;
                c
            }
        };
        let out = f(&conn).map_err(sql);
        let mut readers = lock(&self.readers);
        if readers.len() < SPARE_READERS {
            readers.push(conn);
        }
        out
    }

    fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>) -> Result<T> {
        let mut conn = lock(&self.writer);
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(sql)?;
        let out = f(&tx).map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(out)
    }

    /// The bytes of its files. This does not open the database.
    #[must_use]
    pub fn bytes(&self) -> i64 {
        let mut log = self.path.clone().into_os_string();
        log.push("-wal");
        let of = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        i64::try_from(of(&self.path) + of(Path::new(&log))).unwrap_or(i64::MAX)
    }

    /// This server's random key, made on first use.
    ///
    /// # Errors
    /// When the database fails.
    pub fn secret(&self) -> Result<[u8; 32]> {
        let fresh: [u8; 32] = rand::random();
        self.write(|tx| {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES ('secret', ?1) ON CONFLICT DO NOTHING",
                [fresh],
            )?;
            tx.query_row("SELECT value FROM meta WHERE key = 'secret'", [], |r| {
                r.get(0)
            })
        })
    }

    /// Add clicks to links' totals. A link that passes a milestone gets
    /// it noted, and a delivery queued for each webhook of its owner's, or
    /// their team's.
    /// Returns whether any was queued.
    ///
    /// # Errors
    /// When the database fails.
    pub fn add_clicks(&self, clicks: &[(i64, i64)], now: i64) -> Result<bool> {
        self.write(|tx| {
            let mut queued = 0;
            for (link, n) in clicks {
                let total: Option<i64> = tx
                    .prepare_cached("UPDATE links SET clicks = clicks + ?2 WHERE id = ?1 RETURNING clicks")?
                    .query_row([link, n], |r| r.get(0))
                    .optional()?;
                let Some(total) = total else { continue };
                for m in MILESTONES.iter().filter(|m| total - n < **m && **m <= total) {
                    let made = tx.execute(
                        "INSERT INTO milestones (link_id, clicks, reached_at) VALUES (?1, ?2, ?3)
                         ON CONFLICT DO NOTHING",
                        [*link, *m, now],
                    )?;
                    if made == 0 {
                        continue;
                    }
                    queued += tx.execute(
                        "INSERT INTO webhook_deliveries (webhook_id, milestone_id, created_at, next_at)
                         SELECT w.id, ?2, ?3, ?3
                         FROM links l JOIN users o ON o.id = l.user_id
                         JOIN webhooks w ON w.user_id = o.id OR (o.role <> 'member'
                           AND w.user_id IN (SELECT id FROM users WHERE role <> 'member'))
                         WHERE l.id = ?1 AND w.deleted_at IS NULL",
                        [*link, tx.last_insert_rowid(), now],
                    )?;
                }
            }
            Ok(queued > 0)
        })
    }

    /// Remove for good what was deleted over a day ago, ended sessions
    /// and old deliveries.
    ///
    /// # Errors
    /// When the database fails.
    pub fn clean(&self, now: i64) -> Result<()> {
        let gone = undo_limit(now);
        self.write(|tx| {
            tx.execute("DELETE FROM links WHERE deleted_at < ?1", [gone])?;
            tx.execute("DELETE FROM webhooks WHERE deleted_at < ?1", [gone])?;
            tx.execute("DELETE FROM api_keys WHERE revoked_at < ?1", [gone])?;
            tx.execute(
                "DELETE FROM api_keys WHERE user_id IN (SELECT id FROM users WHERE removed_at < ?1)",
                [gone],
            )?;
            tx.execute(
                "UPDATE users SET password_hash = '' WHERE removed_at < ?1 AND password_hash <> ''",
                [gone],
            )?;
            tx.execute("DELETE FROM sessions WHERE expires_at < ?1", [now])?;
            tx.execute(
                "DELETE FROM webhook_deliveries WHERE next_at IS NULL AND created_at < ?1",
                [now - DELIVERY_SECS],
            )?;
            Ok(())
        })
    }

    /// Let the account with `email` change the server's settings, also
    /// while the server runs; false when there is no such account.
    ///
    /// # Errors
    /// When the database at `path` cannot be changed.
    pub fn make_admin(path: &Path, email: &str) -> Result<bool> {
        let conn =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
        setup(&conn).map_err(sql)?;
        let n = conn
            .execute(
                "UPDATE users SET role = 'administrator' WHERE email = ?1 AND removed_at IS NULL",
                [email],
            )
            .map_err(sql)?;
        Ok(n == 1)
    }

    /// Write a complete copy of the database to `to`, while it is in use.
    ///
    /// # Errors
    /// When `to` exists or cannot be written.
    pub fn backup(path: &Path, to: &Path) -> Result<()> {
        let conn =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(sql)?;
        setup(&conn).map_err(sql)?;
        let to = to
            .to_str()
            .ok_or_else(|| Error::internal_msg("the path is not UTF-8"))?;
        conn.execute("VACUUM INTO ?1", [to]).map_err(sql)?;
        Ok(())
    }
}

/// The condition that `column` is an account whose things `user` has:
/// their own, or anyone's in the team. `param` is where their id is bound.
fn had_by(user: &User, column: &str, param: &str) -> String {
    if user.role.in_team() {
        format!("{column} IN (SELECT id FROM users WHERE role <> 'member') AND {param} IS NOT NULL")
    } else {
        format!("{column} = {param}")
    }
}

/// A [`Role`] or [`Permission`] that the database cannot hold.
fn unknown(column: usize) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, "name".to_owned(), rusqlite::types::Type::Text)
}

fn role(r: &Row<'_>, column: usize) -> rusqlite::Result<Role> {
    Role::named(&r.get::<_, String>(column)?).ok_or_else(|| unknown(column))
}

fn permissions(r: &Row<'_>, column: usize) -> rusqlite::Result<Vec<Permission>> {
    r.get::<_, String>(column)?
        .split(',')
        .map(|name| Permission::named(name).ok_or_else(|| unknown(column)))
        .collect()
}

/// The columns of a [`LinkRow`], for [`link_row`].
const LINK: &str = "SELECT l.id, l.domain_id, d.host, l.code, l.target_url, l.weight, l.user_id,
    COALESCE(u.retention_days, 90), l.clicks, l.expires_at, l.password_hash, l.is_blocked, l.created_at,
    l.is_removed OR u.suspended_at IS NOT NULL
    FROM links l JOIN domains d ON d.id = l.domain_id LEFT JOIN users u ON u.id = l.user_id";

fn link_row(r: &Row<'_>) -> rusqlite::Result<LinkRow> {
    Ok(LinkRow {
        id: r.get(0)?,
        domain_id: r.get(1)?,
        host: r.get(2)?,
        code: r.get(3)?,
        url: r.get(4)?,
        weight: r.get(5)?,
        owner: r.get(6)?,
        retention_days: r.get(7)?,
        clicks: r.get(8)?,
        expires_at: r.get(9)?,
        password_hash: r.get(10)?,
        is_blocked: r.get(11)?,
        created_at: r.get(12)?,
        is_removed: r.get(13)?,
        targets: Vec::new(),
        request_id: None,
    })
}

fn load_targets(conn: &Connection, row: &mut LinkRow) -> rusqlite::Result<()> {
    let some = |s: String| Some(s).filter(|s| !s.is_empty());
    row.targets = conn
        .prepare_cached(
            "SELECT id, target_url, country, device, weight FROM link_targets
             WHERE link_id = ?1 ORDER BY position",
        )?
        .query_map([row.id], |r| {
            Ok(Target {
                id: Some(r.get(0)?),
                url: r.get(1)?,
                country: some(r.get(2)?),
                device: some(r.get(3)?),
                weight: Some(r.get(4)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(())
}

fn links_where(
    conn: &Connection,
    rest: &str,
    params: impl rusqlite::Params,
) -> rusqlite::Result<Vec<LinkRow>> {
    let mut rows: Vec<LinkRow> = conn
        .prepare_cached(&format!("{LINK} {rest}"))?
        .query_map(params, link_row)?
        .collect::<rusqlite::Result<_>>()?;
    for row in &mut rows {
        load_targets(conn, row)?;
    }
    Ok(rows)
}

fn link_where(
    conn: &Connection,
    rest: &str,
    params: impl rusqlite::Params,
) -> rusqlite::Result<Option<LinkRow>> {
    Ok(links_where(conn, rest, params)?.into_iter().next())
}

/// Make the stored targets of a link the ones in `row`. A target that is
/// still there keeps its id, and with it its clicks.
fn save_targets(tx: &Transaction<'_>, row: &LinkRow) -> rusqlite::Result<()> {
    let mut kept: Vec<i64> = Vec::new();
    for (i, t) in row.targets.iter().enumerate() {
        let position = i64::try_from(i).unwrap_or(i64::MAX);
        let (country, device, weight) = (t.country(), t.device(), t.weight.unwrap_or(1));
        let known = match t.id {
            Some(id) if !kept.contains(&id) => {
                let n = tx.execute(
                    "UPDATE link_targets SET position = ?3, target_url = ?4, country = ?5, device = ?6, weight = ?7
                     WHERE id = ?1 AND link_id = ?2",
                    params![id, row.id, position, t.url, country, device, weight],
                )?;
                (n == 1).then_some(id)
            }
            _ => None,
        };
        let id = match known {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO link_targets (link_id, position, target_url, country, device, weight)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![row.id, position, t.url, country, device, weight],
                )?;
                tx.last_insert_rowid()
            }
        };
        kept.push(id);
    }
    let mut stored = tx.prepare_cached("SELECT id FROM link_targets WHERE link_id = ?1")?;
    let ids: Vec<i64> = stored
        .query_map([row.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids.iter().filter(|id| !kept.contains(id)) {
        tx.execute("DELETE FROM link_targets WHERE id = ?1", [id])?;
    }
    Ok(())
}

impl Links for Db {
    fn insert_link(&self, user: &User, link: &LinkRow) -> Result<Option<LinkRow>> {
        self.write(|tx| {
            if let Some(request) = &link.request_id {
                let made = link_where(
                    tx,
                    "WHERE l.user_id = ?1 AND l.request_id = ?2",
                    params![link.owner, request],
                )?;
                if made.is_some() {
                    return Ok(made);
                }
            }
            // Whoever has a link they just deleted may reuse its code,
            // but not to be rid of the admin's decision or of reports.
            tx.execute(
                &format!(
                    "DELETE FROM links WHERE domain_id = ?1 AND code = ?2 AND {} AND deleted_at IS NOT NULL
                     AND NOT is_removed AND NOT EXISTS (SELECT 1 FROM reports r WHERE r.link_id = links.id)",
                    had_by(user, "user_id", "?3")
                ),
                params![link.domain_id, link.code, user.id],
            )?;
            let n = tx.execute(
                "INSERT INTO links (domain_id, code, target_url, weight, user_id, expires_at, password_hash, created_at, request_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) ON CONFLICT DO NOTHING",
                params![
                    link.domain_id,
                    link.code,
                    link.url,
                    link.weight,
                    link.owner,
                    link.expires_at,
                    link.password_hash,
                    link.created_at,
                    link.request_id
                ],
            )?;
            if n == 0 {
                return Ok(None);
            }
            let id = tx.last_insert_rowid();
            save_targets(tx, &LinkRow { id, ..link.clone() })?;
            link_where(tx, "WHERE l.id = ?1", [id])
        })
    }

    fn link(&self, user: &User, id: i64) -> Result<Option<LinkRow>> {
        self.read(|c| {
            link_where(
                c,
                &format!(
                    "WHERE l.id = ?1 AND {} AND l.deleted_at IS NULL",
                    had_by(user, "l.user_id", "?2")
                ),
                [id, user.id],
            )
        })
    }

    fn link_at(&self, domain_id: i64, code: &str) -> Result<Option<LinkRow>> {
        self.read(|c| {
            link_where(
                c,
                "WHERE l.domain_id = ?1 AND l.code = ?2 AND l.deleted_at IS NULL",
                params![domain_id, code],
            )
        })
    }

    fn update_link(&self, link: &LinkRow) -> Result<LinkRow> {
        self.write(|tx| {
            tx.execute(
                "UPDATE links SET target_url = ?2, weight = ?3, expires_at = ?4, password_hash = ?5, is_blocked = ?6
                 WHERE id = ?1",
                params![link.id, link.url, link.weight, link.expires_at, link.password_hash, link.is_blocked],
            )?;
            save_targets(tx, link)?;
            link_where(tx, "WHERE l.id = ?1", [link.id])?.ok_or(rusqlite::Error::QueryReturnedNoRows)
        })
    }

    fn set_deleted(&self, user: &User, id: i64, at: Option<i64>) -> Result<Option<(i64, String)>> {
        self.write(|tx| {
            tx.query_row(
                &format!(
                    "UPDATE links SET deleted_at = ?3
                     WHERE id = ?1 AND {} AND (deleted_at IS NULL) = (?3 IS NOT NULL)
                     RETURNING domain_id, code",
                    had_by(user, "user_id", "?2")
                ),
                params![id, user.id, at],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
    }

    fn list_links(&self, user: &User, f: &LinkFilter) -> Result<Vec<LinkRow>> {
        let (page, order) = if f.by_clicks {
            (
                "(l.clicks, l.id) < (:clicks, :id)",
                "l.clicks DESC, l.id DESC",
            )
        } else {
            (":clicks IS NOT NULL AND l.id < :id", "l.id DESC")
        };
        let status = match f.status.as_str() {
            "blocked" => "(l.is_blocked OR l.is_removed) AND :now IS NOT NULL",
            "expired" => "NOT l.is_blocked AND NOT l.is_removed AND l.expires_at <= :now",
            "active" => {
                "NOT l.is_blocked AND NOT l.is_removed AND (l.expires_at IS NULL OR l.expires_at > :now)"
            }
            _ => ":now IS NOT NULL",
        };
        // The plus keeps SQLite from collecting all of the team's links to
        // sort them: it reads them in order until the page is full.
        let column = if user.role.in_team() {
            "+l.user_id"
        } else {
            "l.user_id"
        };
        let theirs = had_by(user, column, ":user");
        let rest = format!(
            "WHERE {theirs} AND l.deleted_at IS NULL AND {page} AND {status}
             AND (:query = '' OR instr(lower(d.host || '/' || l.code), lower(:query)) > 0
                  OR instr(lower(l.target_url), lower(:query)) > 0)
             ORDER BY {order} LIMIT :limit"
        );
        let (clicks, id) = f.after.unwrap_or((i64::MAX, i64::MAX));
        self.read(|c| {
            links_where(
                c,
                &rest,
                named_params! {
                    ":user": user.id, ":clicks": clicks, ":id": id, ":now": f.now,
                    ":query": f.query, ":limit": f.limit,
                },
            )
        })
    }

    fn overview(&self, user: &User) -> Result<(Overview, Option<LinkRow>)> {
        self.read(|c| {
            let counts = c.query_row(
                &format!(
                    "SELECT count(*), COALESCE(sum(is_blocked OR is_removed), 0) FROM links
                     WHERE {} AND deleted_at IS NULL",
                    had_by(user, "user_id", "?1")
                ),
                [user.id],
                |r| {
                    Ok(Overview {
                        links: r.get(0)?,
                        blocked: r.get(1)?,
                        ..Overview::default()
                    })
                },
            )?;
            let top = link_where(
                c,
                &format!(
                    "WHERE {} AND l.deleted_at IS NULL AND l.clicks > 0
                     ORDER BY l.clicks DESC, l.id DESC LIMIT 1",
                    had_by(user, "l.user_id", "?1")
                ),
                [user.id],
            )?;
            Ok((counts, top))
        })
    }

    fn links_after(&self, id: i64, limit: i64) -> Result<Vec<LinkRow>> {
        self.read(|c| links_where(c, "WHERE l.id > ?1 ORDER BY l.id LIMIT ?2", [id, limit]))
    }

    fn set_blocked(&self, id: i64, blocked: bool) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE links SET is_blocked = ?2 WHERE id = ?1",
                params![id, blocked],
            )?;
            Ok(())
        })
    }
}

/// A link with what the admin has to know. `rest` follows the joins.
fn reviewed_where(
    conn: &Connection,
    rest: &str,
    params: impl rusqlite::Params,
) -> rusqlite::Result<Vec<Reviewed>> {
    let found: Vec<(i64, i64, i64)> = conn
        .prepare_cached(&format!(
            "SELECT l.id, count(r.visitor), COALESCE(max(r.created_at), 0)
             FROM links l LEFT JOIN reports r ON r.link_id = l.id {rest}"
        ))?
        .query_map(params, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(found.len());
    for (id, reports, reported_at) in found {
        let Some(link) = link_where(conn, "WHERE l.id = ?1", [id])? else {
            continue;
        };
        let owner = conn
            .prepare_cached("SELECT email, role = 'administrator' FROM users WHERE id = ?1")?
            .query_row([link.owner], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (owner, owner_is_admin) = owner.unwrap_or_default();
        out.push(Reviewed {
            link,
            owner,
            owner_is_admin,
            reports,
            reported_at,
        });
    }
    Ok(out)
}

impl Reports for Db {
    fn report(&self, link: i64, visitor: &[u8; 32], now: i64) -> Result<()> {
        self.write(|tx| {
            // The link may have been deleted meanwhile.
            tx.execute(
                "INSERT INTO reports (link_id, visitor, created_at)
                 SELECT id, ?2, ?3 FROM links WHERE id = ?1 ON CONFLICT DO NOTHING",
                params![link, visitor, now],
            )?;
            Ok(())
        })
    }

    fn reviews(&self, limit: i64) -> Result<Vec<Reviewed>> {
        self.read(|c| {
            reviewed_where(
                c,
                "WHERE l.is_removed OR l.id IN (SELECT link_id FROM reports)
                 GROUP BY l.id ORDER BY count(r.visitor) DESC, l.id DESC LIMIT ?1",
                [limit],
            )
        })
    }

    fn review_at(&self, domain_id: i64, code: &str) -> Result<Option<Reviewed>> {
        self.read(|c| {
            let found = reviewed_where(
                c,
                "WHERE l.domain_id = ?1 AND l.code = ?2 GROUP BY l.id",
                params![domain_id, code],
            )?;
            Ok(found.into_iter().next())
        })
    }

    fn waiting(&self) -> Result<i64> {
        self.read(|c| {
            c.query_row("SELECT count(DISTINCT link_id) FROM reports", [], |r| {
                r.get(0)
            })
        })
    }

    fn set_removed(&self, id: i64, removed: bool) -> Result<Option<(i64, String)>> {
        self.write(|tx| {
            tx.execute("DELETE FROM reports WHERE link_id = ?1", [id])?;
            tx.query_row(
                "UPDATE links SET is_removed = ?2 WHERE id = ?1 RETURNING domain_id, code",
                params![id, removed],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
        })
    }

    fn set_suspended(&self, user: i64, at: Option<i64>) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                "UPDATE users SET suspended_at = ?2
                 WHERE id = ?1 AND (role <> 'administrator' OR ?2 IS NULL)",
                params![user, at],
            )?;
            if n == 1 && at.is_some() {
                tx.execute("DELETE FROM sessions WHERE user_id = ?1", [user])?;
                tx.execute(
                    "DELETE FROM reports WHERE link_id IN (SELECT id FROM links WHERE user_id = ?1)",
                    [user],
                )?;
            }
            Ok(n == 1)
        })
    }

    fn suspended(&self) -> Result<Vec<Suspended>> {
        self.read(|c| {
            c.prepare_cached(
                "SELECT u.id, u.email,
                        (SELECT count(*) FROM links l WHERE l.user_id = u.id AND l.deleted_at IS NULL)
                 FROM users u WHERE u.suspended_at IS NOT NULL ORDER BY u.suspended_at DESC, u.id DESC",
            )?
            .query_map([], |r| {
                Ok(Suspended {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    links: r.get(2)?,
                })
            })?
            .collect()
        })
    }

    fn sites(&self) -> Result<Vec<SiteRule>> {
        self.read(|c| {
            c.prepare_cached("SELECT host, is_allowed FROM sites ORDER BY host")?
                .query_map([], |r| {
                    Ok(SiteRule {
                        host: r.get(0)?,
                        allowed: r.get(1)?,
                    })
                })?
                .collect()
        })
    }

    fn set_site(&self, host: &str, allowed: Option<bool>) -> Result<()> {
        self.write(|tx| {
            match allowed {
                Some(allowed) => tx.execute(
                    "INSERT INTO sites (host, is_allowed) VALUES (?1, ?2)
                     ON CONFLICT (host) DO UPDATE SET is_allowed = excluded.is_allowed",
                    params![host, allowed],
                )?,
                None => tx.execute("DELETE FROM sites WHERE host = ?1", [host])?,
            };
            Ok(())
        })
    }
}

/// The rule is one byte in `meta`.
const SIGN_UP: &str = "allow_sign_up";

/// So is whether new releases are installed without asking.
const AUTO_UPDATE: &str = "auto_update";

fn save_flag(tx: &Transaction<'_>, key: &str, on: bool) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, [u8::from(on)]],
    )?;
    Ok(())
}

fn flag(conn: &Connection, key: &str) -> rusqlite::Result<Option<bool>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| {
        r.get::<_, [u8; 1]>(0)
    })
    .optional()
    .map(|v| v.map(|[on]| on == 1))
}

fn save_rules(tx: &Transaction<'_>, rules: Rules) -> rusqlite::Result<()> {
    save_flag(tx, SIGN_UP, rules.sign_up)
}

fn any_account(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |r| r.get(0))
}

impl Accounts for Db {
    fn has_accounts(&self) -> Result<bool> {
        self.read(any_account)
    }

    fn insert_admin(
        &self,
        email: &str,
        password_hash: &str,
        retention_days: i32,
        rules: Rules,
        now: i64,
    ) -> Result<Option<User>> {
        self.write(|tx| {
            if any_account(tx)? {
                return Ok(None);
            }
            tx.execute(
                "INSERT INTO users (email, password_hash, retention_days, role, created_at)
                 VALUES (?1, ?2, ?3, 'administrator', ?4)",
                params![email, password_hash, retention_days, now],
            )?;
            let id = tx.last_insert_rowid();
            save_rules(tx, rules)?;
            Ok(Some(User {
                id,
                email: email.to_owned(),
                role: Role::Administrator,
                key: None,
            }))
        })
    }

    fn rules(&self) -> Result<Option<Rules>> {
        self.read(|c| Ok(flag(c, SIGN_UP)?.map(|sign_up| Rules { sign_up })))
    }

    fn set_rules(&self, rules: Rules) -> Result<()> {
        self.write(|tx| save_rules(tx, rules))
    }

    fn auto_update(&self) -> Result<bool> {
        self.read(|c| Ok(flag(c, AUTO_UPDATE)?.unwrap_or(false)))
    }

    fn set_auto_update(&self, on: bool) -> Result<()> {
        self.write(|tx| save_flag(tx, AUTO_UPDATE, on))
    }

    fn insert_account(&self, email: &str, password_hash: &str, now: i64) -> Result<Option<User>> {
        self.write(|tx| {
            let n = tx.execute(
                "INSERT INTO users (email, password_hash, created_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                params![email, password_hash, now],
            )?;
            Ok((n == 1).then(|| User {
                id: tx.last_insert_rowid(),
                email: email.to_owned(),
                role: Role::Member,
                key: None,
            }))
        })
    }

    fn account_by_email(&self, email: &str) -> Result<Option<AccountRow>> {
        self.read(|c| {
            c.query_row(
                "SELECT id, email, password_hash, retention_days, role, suspended_at IS NOT NULL
                 FROM users WHERE email = ?1 AND removed_at IS NULL",
                [email],
                |r| {
                    let (email, role): (String, Role) = (r.get(1)?, role(r, 4)?);
                    Ok(AccountRow {
                        user: User {
                            id: r.get(0)?,
                            email: email.clone(),
                            role,
                            key: None,
                        },
                        password_hash: r.get(2)?,
                        account: Account {
                            email,
                            retention_days: r.get(3)?,
                            is_admin: role == Role::Administrator,
                            waiting_reports: 0,
                            role: role.name().to_owned(),
                        },
                        is_suspended: r.get(5)?,
                    })
                },
            )
            .optional()
        })
    }

    fn account(&self, user: i64) -> Result<Option<Account>> {
        self.read(|c| {
            c.query_row(
                "SELECT email, retention_days, role FROM users WHERE id = ?1",
                [user],
                |r| {
                    let role = role(r, 2)?;
                    Ok(Account {
                        email: r.get(0)?,
                        retention_days: r.get(1)?,
                        is_admin: role == Role::Administrator,
                        waiting_reports: 0,
                        role: role.name().to_owned(),
                    })
                },
            )
            .optional()
        })
    }

    fn set_password(&self, user: i64, password_hash: &str, keep: Option<&[u8; 32]>) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE users SET password_hash = ?2 WHERE id = ?1",
                params![user, password_hash],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash IS NOT ?2",
                params![user, keep],
            )?;
            Ok(())
        })
    }

    fn set_retention(&self, user: i64, days: i32) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE users SET retention_days = ?2 WHERE id = ?1",
                params![user, days],
            )?;
            Ok(())
        })
    }

    fn insert_session(&self, token: &[u8; 32], user: i64, expires_at: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
                params![token, user, expires_at],
            )?;
            Ok(())
        })
    }

    fn session(&self, token: &[u8; 32], now: i64) -> Result<Option<(User, i64)>> {
        self.read(|c| {
            c.prepare_cached(
                "SELECT u.id, u.email, s.expires_at, u.role FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.suspended_at IS NULL
                   AND u.removed_at IS NULL",
            )?
            .query_row(params![token, now], |r| {
                let user = User {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    role: role(r, 3)?,
                    key: None,
                };
                Ok((user, r.get(2)?))
            })
            .optional()
        })
    }

    fn extend_session(&self, token: &[u8; 32], expires_at: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE sessions SET expires_at = ?2 WHERE token_hash = ?1",
                params![token, expires_at],
            )?;
            Ok(())
        })
    }

    fn delete_session(&self, token: &[u8; 32]) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM sessions WHERE token_hash = ?1", [token])?;
            Ok(())
        })
    }

    fn insert_key(&self, user: i64, key: &ApiKey, hash: &[u8; 32]) -> Result<ApiKey> {
        self.write(|tx| {
            tx.execute(
                "INSERT INTO api_keys (user_id, name, prefix, key_hash, created_at, permissions)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    user,
                    key.name,
                    key.prefix,
                    hash,
                    key.created_at,
                    key.permissions.join(",")
                ],
            )?;
            Ok(ApiKey {
                id: tx.last_insert_rowid(),
                ..key.clone()
            })
        })
    }

    fn keys(&self, user: i64) -> Result<Vec<ApiKey>> {
        self.read(|c| {
            c.prepare_cached(
                "SELECT id, name, prefix, last_used_at, created_at, permissions FROM api_keys
                 WHERE user_id = ?1 AND revoked_at IS NULL ORDER BY id DESC",
            )?
            .query_map([user], |r| {
                Ok(ApiKey {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    prefix: r.get(2)?,
                    last_used_at: r.get(3)?,
                    created_at: r.get(4)?,
                    permissions: r
                        .get::<_, String>(5)?
                        .split(',')
                        .map(str::to_owned)
                        .collect(),
                })
            })?
            .collect()
        })
    }

    fn set_key_revoked(&self, user: i64, id: i64, at: Option<i64>) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                "UPDATE api_keys SET revoked_at = ?3
                 WHERE id = ?1 AND user_id = ?2 AND (revoked_at IS NULL) = (?3 IS NOT NULL)",
                params![id, user, at],
            )?;
            Ok(n == 1)
        })
    }

    fn use_key(&self, hash: &[u8; 32], now: i64) -> Result<Option<User>> {
        let found = self.read(|c| {
            c.prepare_cached(
                "SELECT u.id, u.email, k.id, k.last_used_at, u.role, k.permissions FROM api_keys k JOIN users u ON u.id = k.user_id
                 WHERE k.key_hash = ?1 AND k.revoked_at IS NULL AND u.suspended_at IS NULL
                   AND u.removed_at IS NULL",
            )?
            .query_row([hash], |r| {
                let user = User {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    role: role(r, 4)?,
                    key: Some(permissions(r, 5)?),
                };
                Ok((user, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
            })
            .optional()
        })?;
        let Some((user, key, used)) = found else {
            return Ok(None);
        };
        // Once a minute is precise enough to show, and saves writes.
        if now - used >= 60 {
            self.write(|tx| {
                tx.execute(
                    "UPDATE api_keys SET last_used_at = ?2 WHERE id = ?1",
                    [key, now],
                )
            })?;
        }
        Ok(Some(user))
    }
}

/// A user of [`UserInfo`], in the order users are listed.
const USER: &str = "SELECT u.id, u.email, u.role,
    (SELECT count(*) FROM links l WHERE l.user_id = u.id AND l.deleted_at IS NULL),
    u.created_at, u.suspended_at IS NOT NULL,
    CASE u.role WHEN 'administrator' THEN 0 WHEN 'operator' THEN 1 WHEN 'viewer' THEN 2 ELSE 3 END AS place
    FROM users u WHERE u.removed_at IS NULL";

fn user_row(r: &Row<'_>) -> rusqlite::Result<UserInfo> {
    Ok(UserInfo {
        id: r.get(0)?,
        email: r.get(1)?,
        role: r.get(2)?,
        links: r.get(3)?,
        created_at: r.get(4)?,
        suspended: r.get(5)?,
    })
}

fn user_with(conn: &Connection, id: i64) -> rusqlite::Result<Option<UserInfo>> {
    conn.prepare_cached(&format!("{USER} AND u.id = ?1"))?
        .query_row([id], user_row)
        .optional()
}

/// The condition that `?1` still is an administrator, checked in the same
/// transaction as the change: two who remove each other leave one.
const BY_ADMIN: &str = "EXISTS (SELECT 1 FROM users
    WHERE id = ?1 AND role = 'administrator' AND removed_at IS NULL)";

impl Users for Db {
    fn sharing(&self, user: &User) -> Result<Vec<i64>> {
        self.read(|c| {
            c.prepare_cached(&format!(
                "SELECT id FROM users WHERE {}",
                had_by(user, "id", "?1")
            ))?
            .query_map([user.id], |r| r.get(0))?
            .collect()
        })
    }

    fn users(&self, f: &UserFilter) -> Result<Vec<UserInfo>> {
        let (place, id) = f.after.unwrap_or((-1, 0));
        let limit = i64::try_from(f.limit).unwrap_or(i64::MAX);
        self.read(|c| {
            c.prepare_cached(&format!(
                "{USER} AND (?1 = '' OR instr(lower(u.email), lower(?1)) > 0) AND (place, u.id) > (?2, ?3)
                 ORDER BY place, u.id LIMIT ?4"
            ))?
            .query_map(params![f.query, place, id, limit], user_row)?
            .collect()
        })
    }

    fn user(&self, id: i64) -> Result<Option<UserInfo>> {
        self.read(|c| user_with(c, id))
    }

    fn add_user(
        &self,
        email: &str,
        role: Role,
        password_hash: &str,
        now: i64,
    ) -> Result<Option<UserInfo>> {
        self.write(|tx| {
            let id: Option<i64> = tx
                .query_row(
                    "INSERT INTO users (email, password_hash, role, created_at) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (email) DO UPDATE SET password_hash = excluded.password_hash,
                       role = excluded.role, created_at = excluded.created_at, removed_at = NULL
                     WHERE removed_at IS NOT NULL AND suspended_at IS NULL
                     RETURNING id",
                    params![email, password_hash, role.name(), now],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(id) = id else { return Ok(None) };
            tx.execute("DELETE FROM api_keys WHERE user_id = ?1", [id])?;
            user_with(tx, id)
        })
    }

    fn set_role(&self, by: i64, id: i64, role: Role) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                &format!(
                    "UPDATE users SET role = ?3 WHERE id = ?2 AND id <> ?1 AND removed_at IS NULL AND {BY_ADMIN}"
                ),
                params![by, id, role.name()],
            )?;
            Ok(n == 1)
        })
    }

    fn remove_user(&self, by: i64, id: i64, now: i64) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                &format!(
                    "UPDATE users SET removed_at = ?3 WHERE id = ?2 AND id <> ?1 AND removed_at IS NULL AND {BY_ADMIN}"
                ),
                [by, id, now],
            )?;
            if n == 1 {
                tx.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
            }
            Ok(n == 1)
        })
    }

    fn restorable(&self, id: i64, since: i64) -> Result<Option<Role>> {
        self.read(|c| {
            c.query_row(
                "SELECT role FROM users WHERE id = ?1 AND removed_at >= ?2",
                [id, since],
                |r| role(r, 0),
            )
            .optional()
        })
    }

    fn restore_user(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute("UPDATE users SET removed_at = NULL WHERE id = ?1", [id])?;
            Ok(())
        })
    }
}

fn domain_where(
    conn: &Connection,
    rest: &str,
    params: impl rusqlite::Params,
) -> rusqlite::Result<Vec<Domain>> {
    conn.prepare_cached(&format!(
        "SELECT d.id, d.host, d.verified_at IS NOT NULL, d.token, d.checked_at, d.problem,
                (SELECT count(*) FROM links l WHERE l.domain_id = d.id AND l.deleted_at IS NULL)
         FROM domains d {rest}"
    ))?
    .query_map(params, |r| {
        let (host, token): (String, String) = (r.get(1)?, r.get(3)?);
        Ok(Domain {
            id: r.get(0)?,
            verified: r.get(2)?,
            record_name: format!("_short.{host}"),
            record_value: format!("short-verify={token}"),
            host,
            checked_at: r.get(4)?,
            problem: r.get(5)?,
            links: r.get(6)?,
        })
    })?
    .collect()
}

impl Domains for Db {
    fn verified_hosts(&self) -> Result<Vec<(String, i64)>> {
        self.read(|c| {
            c.prepare_cached("SELECT host, id FROM domains WHERE verified_at IS NOT NULL")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
    }

    fn domains(&self, user: &User) -> Result<Vec<Domain>> {
        let theirs = had_by(user, "d.user_id", "?1");
        self.read(|c| domain_where(c, &format!("WHERE {theirs} ORDER BY d.id"), [user.id]))
    }

    fn insert_domain(&self, user: i64, host: &str, token: &str) -> Result<Option<Domain>> {
        self.write(|tx| {
            let n = tx.execute(
                "INSERT INTO domains (user_id, host, token) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                params![user, host, token],
            )?;
            if n == 0 {
                return Ok(None);
            }
            let id = tx.last_insert_rowid();
            Ok(domain_where(tx, "WHERE d.id = ?1", [id])?.into_iter().next())
        })
    }

    fn set_domain_problem(&self, id: i64, now: i64, problem: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE domains SET checked_at = ?2, problem = ?3 WHERE id = ?1",
                params![id, now, problem],
            )?;
            Ok(())
        })
    }

    fn domain_holder(&self, host: &str) -> Result<Option<Domain>> {
        self.read(|c| {
            let all = domain_where(c, "WHERE d.host = ?1 AND d.verified_at IS NOT NULL", [host])?;
            Ok(all.into_iter().next())
        })
    }

    fn take_domain(&self, id: i64, now: i64, problem: &str) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE domains SET verified_at = NULL, checked_at = ?2, problem = ?3
                 WHERE id != ?1 AND host = (SELECT host FROM domains WHERE id = ?1)",
                params![id, now, problem],
            )?;
            tx.execute(
                "UPDATE domains SET verified_at = ?2, checked_at = ?2, problem = ''
                 WHERE id = ?1",
                [id, now],
            )?;
            Ok(())
        })
    }

    fn delete_domain(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "DELETE FROM links WHERE domain_id = ?1 AND deleted_at IS NOT NULL",
                [id],
            )?;
            tx.execute("DELETE FROM domains WHERE id = ?1", [id])?;
            Ok(())
        })
    }
}

impl Hooks for Db {
    fn insert_hook(&self, user: i64, url: &str, secret: &str, now: i64) -> Result<Option<Webhook>> {
        self.write(|tx| {
            let n = tx.execute(
                "INSERT INTO webhooks (user_id, url, secret, created_at)
                 SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS
                   (SELECT 1 FROM webhooks WHERE user_id = ?1 AND url = ?2 AND deleted_at IS NULL)",
                params![user, url, secret, now],
            )?;
            Ok((n == 1).then(|| Webhook {
                id: tx.last_insert_rowid(),
                url: url.to_owned(),
                failing: false,
                created_at: now,
            }))
        })
    }

    fn hooks(&self, user: &User) -> Result<Vec<Webhook>> {
        self.read(|c| {
            c.prepare_cached(&format!(
                "SELECT w.id, w.url, w.created_at, COALESCE(
                   (SELECT d.delivered_at IS NULL FROM webhook_deliveries d
                    WHERE d.webhook_id = w.id AND d.attempts > 0 ORDER BY d.id DESC LIMIT 1), 0)
                 FROM webhooks w WHERE {} AND w.deleted_at IS NULL ORDER BY w.id DESC",
                had_by(user, "w.user_id", "?1")
            ))?
            .query_map([user.id], |r| {
                Ok(Webhook {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    created_at: r.get(2)?,
                    failing: r.get(3)?,
                })
            })?
            .collect()
        })
    }

    fn set_hook_deleted(&self, user: &User, id: i64, at: Option<i64>) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                &format!(
                    "UPDATE webhooks SET deleted_at = ?3
                     WHERE id = ?1 AND {} AND (deleted_at IS NULL) = (?3 IS NOT NULL)",
                    had_by(user, "user_id", "?2")
                ),
                params![id, user.id, at],
            )?;
            Ok(n == 1)
        })
    }

    fn deliveries(&self, user: &User) -> Result<Vec<Delivery>> {
        self.read(|c| {
            c.prepare_cached(&format!(
                "SELECT d.id, COALESCE(o.host || '/' || l.code, ''), COALESCE(m.clicks, 0), d.attempts,
                        d.response_status, d.error, d.created_at, COALESCE(d.next_at, 0),
                        d.delivered_at IS NOT NULL, w.url
                 FROM webhook_deliveries d
                 JOIN webhooks w ON w.id = d.webhook_id
                 LEFT JOIN milestones m ON m.id = d.milestone_id
                 LEFT JOIN links l ON l.id = m.link_id
                 LEFT JOIN domains o ON o.id = l.domain_id
                 WHERE {} ORDER BY d.id DESC LIMIT 50",
                had_by(user, "w.user_id", "?1")
            ))?
            .query_map([user.id], |r| {
                let (next_at, delivered): (i64, bool) = (r.get(7)?, r.get(8)?);
                let status = match (delivered, next_at) {
                    (true, _) => "delivered",
                    (false, 0) => "failed",
                    (false, _) => "waiting",
                };
                Ok(Delivery {
                    id: r.get(0)?,
                    link: r.get(1)?,
                    clicks: r.get(2)?,
                    status: status.to_owned(),
                    attempts: r.get(3)?,
                    response_status: r.get(4)?,
                    error: r.get(5)?,
                    created_at: r.get(6)?,
                    next_at,
                    url: r.get(9)?,
                })
            })?
            .collect()
        })
    }

    fn queue_test(&self, user: &User, webhook: i64, now: i64) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                &format!(
                    "INSERT INTO webhook_deliveries (webhook_id, created_at, next_at)
                     SELECT id, ?3, ?3 FROM webhooks WHERE id = ?1 AND {} AND deleted_at IS NULL",
                    had_by(user, "user_id", "?2")
                ),
                [webhook, user.id, now],
            )?;
            Ok(n == 1)
        })
    }

    fn requeue(&self, user: &User, delivery: i64, now: i64) -> Result<bool> {
        self.write(|tx| {
            let n = tx.execute(
                &format!(
                    "UPDATE webhook_deliveries SET next_at = ?3, attempts = 0
                     WHERE id = ?1 AND next_at IS NULL AND delivered_at IS NULL
                       AND webhook_id IN (SELECT id FROM webhooks WHERE {} AND deleted_at IS NULL)",
                    had_by(user, "user_id", "?2")
                ),
                [delivery, user.id, now],
            )?;
            Ok(n == 1)
        })
    }

    fn due(&self, now: i64, limit: i64) -> Result<Vec<DueDelivery>> {
        self.read(|c| {
            c.prepare_cached(
                "SELECT d.id, w.url, w.secret, d.attempts, COALESCE(l.code, ''), COALESCE(o.host, ''),
                        COALESCE(l.id, 0), COALESCE(m.clicks, 0), COALESCE(m.reached_at, d.created_at)
                 FROM webhook_deliveries d
                 JOIN webhooks w ON w.id = d.webhook_id
                 LEFT JOIN milestones m ON m.id = d.milestone_id
                 LEFT JOIN links l ON l.id = m.link_id
                 LEFT JOIN domains o ON o.id = l.domain_id
                 WHERE d.next_at <= ?1 AND w.deleted_at IS NULL ORDER BY d.next_at LIMIT ?2",
            )?
            .query_map([now, limit], |r| {
                Ok(DueDelivery {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    secret: r.get(2)?,
                    attempts: r.get(3)?,
                    code: r.get(4)?,
                    host: r.get(5)?,
                    link_id: r.get(6)?,
                    clicks: r.get(7)?,
                    reached_at: r.get(8)?,
                })
            })?
            .collect()
        })
    }

    fn attempted(&self, a: &Attempt, now: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE webhook_deliveries
                 SET attempts = attempts + 1, response_status = ?2, error = ?3, next_at = ?4,
                     delivered_at = CASE WHEN ?3 = '' THEN ?5 END
                 WHERE id = ?1",
                params![a.id, a.status, a.error, a.next_at, now],
            )?;
            Ok(())
        })
    }
}
