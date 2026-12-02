//! Which stored Sessions changed since the last look (X17).
//!
//! The projection recorder looks at every Session twice a second. Decoding
//! every stored row each time cost more the longer a Machine kept history, so
//! the store remembers which rows were written: temporary triggers on its one
//! connection put the ID of each inserted, updated or deleted Session into a
//! temporary table, and [`Store::stored_session_changes`] reads and clears it.
//! A write from any other connection changes SQLite's `data_version`, and
//! then every Session is read again.

use crate::{lineage, readable_sessions, Store, StoreError};
use protocol::{Session, SessionId};
use rusqlite::Connection;

/// Created on every connection the store opens; temporary objects live and
/// die with it, so nothing here is a migration.
pub(crate) const TRACK_SESSION_WRITES: &str = "
CREATE TEMP TABLE IF NOT EXISTS changed_sessions (id INTEGER PRIMARY KEY NOT NULL);
CREATE TEMP TRIGGER IF NOT EXISTS changed_sessions_insert AFTER INSERT ON main.sessions
BEGIN INSERT OR IGNORE INTO changed_sessions(id) VALUES (new.id); END;
CREATE TEMP TRIGGER IF NOT EXISTS changed_sessions_update AFTER UPDATE ON main.sessions
BEGIN INSERT OR IGNORE INTO changed_sessions(id) VALUES (new.id); END;
CREATE TEMP TRIGGER IF NOT EXISTS changed_sessions_delete AFTER DELETE ON main.sessions
BEGIN INSERT OR IGNORE INTO changed_sessions(id) VALUES (old.id); END;
";

/// What changed among the stored Sessions.
#[derive(Debug, Clone, PartialEq)]
pub enum StoredSessionChanges {
    /// Every stored Session: the first look, or after another connection wrote.
    Everything(Vec<Session>),
    /// Only these rows changed since the last look.
    Some {
        /// Written Sessions, as stored now.
        changed: Vec<Session>,
        /// Deleted Sessions.
        removed: Vec<SessionId>,
    },
}

impl Store {
    /// The stored Sessions written since the previous call. Meant for one
    /// reader: each call clears what it reports.
    pub fn stored_session_changes(&self) -> Result<StoredSessionChanges, StoreError> {
        let connection = self.lock()?;
        let version: i64 = connection.query_row("PRAGMA data_version", [], |row| row.get(0))?;
        let mut seen = self
            .session_data_version
            .lock()
            .map_err(|_| StoreError::Lock)?;
        let ids = take_changed_ids(&connection)?;
        if *seen != Some(version) {
            *seen = Some(version);
            let mut statement =
                connection.prepare("SELECT json, continued_from FROM sessions ORDER BY id")?;
            let values = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(StoredSessionChanges::Everything(readable_sessions(&values)));
        }
        let mut changed = Vec::new();
        let mut removed = Vec::new();
        for id in ids {
            let id = SessionId(id);
            match lineage::session_on(&connection, id) {
                Ok(Some(session)) => changed.push(session),
                Ok(None) => removed.push(id),
                Err(error) => {
                    tracing::warn!(%error, "skipped a stored Session this build cannot read");
                }
            }
        }
        Ok(StoredSessionChanges::Some { changed, removed })
    }
}

fn take_changed_ids(connection: &Connection) -> Result<Vec<u64>, StoreError> {
    let ids = connection
        .prepare("SELECT id FROM temp.changed_sessions ORDER BY id")?
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    connection.execute("DELETE FROM temp.changed_sessions", [])?;
    Ok(ids
        .into_iter()
        .filter_map(|id| u64::try_from(id).ok())
        .collect())
}
