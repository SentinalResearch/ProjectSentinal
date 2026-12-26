//! Command and Event persistence queries.

use crate::{to_sql_id, Store, StoreError};
use protocol::{
    Command, CommandClass, CommandFailure, CommandId, Event, EventId, EventKind, MachineId,
    SessionId, Timestamp,
};
use rusqlite::{params, Connection, Row};

/// Commands [`Store::successes_in`] looks back over, so one lookup stays quick.
const LOOK_BACK: i64 = 20_000;

impl Store {
    /// Insert a newly started Command.
    pub fn insert_command(&self, command: &Command) -> Result<(), StoreError> {
        self.lock()?.execute(
            "INSERT INTO commands(id, session_id, machine_id, text, cwd, started_at, finished_at, exit_code, class, failure_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                to_sql_id(command.id.0)?,
                to_sql_id(command.session_id.0)?,
                command.machine_id.0,
                command.text,
                command.cwd,
                command.started_at.0,
                command.finished_at.map(|value| value.0),
                command.exit_code,
                class_json(command.class)?,
                failure_json(command.failure.as_ref())?,
            ],
        )?;
        Ok(())
    }

    /// Persist a Command's completion fields and final text.
    pub fn finish_command(&self, command: &Command) -> Result<(), StoreError> {
        let changed = self.lock()?.execute(
            "UPDATE commands SET text=?1, cwd=?2, finished_at=?3, exit_code=?4, class=?5, failure_json=?6 WHERE id=?7",
            params![
                command.text,
                command.cwd,
                command.finished_at.map(|value| value.0),
                command.exit_code,
                class_json(command.class)?,
                failure_json(command.failure.as_ref())?,
                to_sql_id(command.id.0)?,
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::Missing {
                kind: "command",
                id: command.id.0,
            });
        }
        Ok(())
    }

    /// Return recent Commands, optionally restricted to one Session.
    pub fn history(
        &self,
        session: Option<SessionId>,
        limit: u32,
    ) -> Result<Vec<Command>, StoreError> {
        let connection = self.lock()?;
        let (sql, session_id) = match session {
            Some(id) => (
                "SELECT id, session_id, machine_id, text, cwd, started_at, finished_at, exit_code, class, failure_json
                 FROM commands WHERE session_id=?1 ORDER BY started_at DESC, id DESC LIMIT ?2",
                Some(to_sql_id(id.0)?),
            ),
            None => (
                "SELECT id, session_id, machine_id, text, cwd, started_at, finished_at, exit_code, class, failure_json
                 FROM commands ORDER BY started_at DESC, id DESC LIMIT ?2",
                None,
            ),
        };
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map(params![session_id, limit], command_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Search Command text through SQLite FTS5.
    pub fn search_commands(&self, query: &str, limit: u32) -> Result<Vec<Command>, StoreError> {
        if query.trim().is_empty() {
            return self.history(None, limit);
        }
        let quoted = format!("\"{}\"", query.trim().replace('"', "\"\""));
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT c.id, c.session_id, c.machine_id, c.text, c.cwd, c.started_at, c.finished_at, c.exit_code, c.class, c.failure_json
             FROM commands_fts f JOIN commands c ON c.id=f.rowid
             WHERE commands_fts MATCH ?1 ORDER BY c.started_at DESC, c.id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![quoted, limit], command_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// One Command by its ID.
    pub fn command(&self, id: CommandId) -> Result<Option<Command>, StoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, session_id, machine_id, text, cwd, started_at, finished_at, exit_code, class, failure_json
             FROM commands WHERE id=?1",
        )?;
        let mut rows = statement.query_map([to_sql_id(id.0)?], command_from_row)?;
        Ok(rows.next().transpose()?)
    }

    /// The texts of successful Commands in `cwd` older than `before`, newest
    /// first. Only the last [`LOOK_BACK`] Commands are looked at.
    pub fn successes_in(
        &self,
        cwd: &str,
        before: CommandId,
        limit: u32,
    ) -> Result<Vec<String>, StoreError> {
        let connection = self.lock()?;
        let before = to_sql_id(before.0)?;
        let mut statement = connection.prepare(
            "SELECT text FROM commands
             WHERE id<?1 AND id>?2 AND cwd=?3 AND exit_code=0 ORDER BY id DESC LIMIT ?4",
        )?;
        let rows = statement.query_map(
            params![before, before.saturating_sub(LOOK_BACK), cwd, limit],
            |row| row.get(0),
        )?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Insert one structured Event.
    pub fn insert_event(&self, event: &Event) -> Result<(), StoreError> {
        let connection = self.lock()?;
        insert_event_on(&connection, event)
    }

    /// Return Events with IDs greater than `after`, ordered oldest first.
    pub fn events_since(&self, after: EventId) -> Result<Vec<Event>, StoreError> {
        self.events(None, Some(after), u32::MAX)
    }

    /// The newest question a Session asked, among its latest `within` Events.
    pub fn last_question(
        &self,
        session: SessionId,
        within: u32,
    ) -> Result<Option<Event>, StoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, session_id, command_id, at, kind_json FROM events
             WHERE session_id=?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![to_sql_id(session.0)?, within], event_from_row)?;
        Ok(readable_rows(rows, "events")?
            .into_iter()
            .find(|event| matches!(event.kind, EventKind::WaitingForInput { .. })))
    }

    /// Return a bounded Event page, optionally filtered by Session and ID.
    pub fn events(
        &self,
        session: Option<SessionId>,
        after: Option<EventId>,
        limit: u32,
    ) -> Result<Vec<Event>, StoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, session_id, command_id, at, kind_json FROM events
             WHERE (?1 IS NULL OR session_id=?1) AND id>?2 ORDER BY id LIMIT ?3",
        )?;
        let session = session.map(|id| to_sql_id(id.0)).transpose()?;
        let after = to_sql_id(after.unwrap_or(EventId(0)).0)?;
        let rows = statement.query_map(params![session, after, limit], event_from_row)?;
        readable_rows(rows, "events")
    }
}

pub(crate) fn insert_event_on(connection: &Connection, event: &Event) -> Result<(), StoreError> {
    connection.execute(
        "INSERT INTO events(id, session_id, command_id, at, kind_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            to_sql_id(event.id.0)?,
            to_sql_id(event.session_id.0)?,
            event.command_id.map(|id| to_sql_id(id.0)).transpose()?,
            event.at.0,
            serde_json::to_string(&event.kind)?,
        ],
    )?;
    Ok(())
}

pub(crate) fn command_from_row(row: &Row<'_>) -> rusqlite::Result<Command> {
    // A class from a newer release reads as no class (X15).
    let class = row
        .get::<_, Option<String>>(8)?
        .and_then(|json| serde_json::from_str::<CommandClass>(&json).ok());
    // The same for an explanation this release cannot read.
    let failure = row
        .get::<_, Option<String>>(9)?
        .and_then(|json| serde_json::from_str::<CommandFailure>(&json).ok());
    Ok(Command {
        id: CommandId(from_sql_id(row.get(0)?)?),
        session_id: SessionId(from_sql_id(row.get(1)?)?),
        machine_id: MachineId(row.get(2)?),
        text: row.get(3)?,
        cwd: row.get(4)?,
        started_at: Timestamp(row.get(5)?),
        finished_at: row.get::<_, Option<i64>>(6)?.map(Timestamp),
        exit_code: row.get(7)?,
        class,
        failure,
    })
}

pub(crate) fn event_from_row(row: &Row<'_>) -> rusqlite::Result<Event> {
    let kind_json: String = row.get(4)?;
    let kind: EventKind = serde_json::from_str(&kind_json)
        .map_err(|error| unreadable(Box::new(UnreadableRow(error))))?;
    Ok(Event {
        id: EventId(from_sql_id(row.get(0)?)?),
        session_id: SessionId(from_sql_id(row.get(1)?)?),
        command_id: row
            .get::<_, Option<i64>>(2)?
            .map(from_sql_id)
            .transpose()?
            .map(CommandId),
        at: Timestamp(row.get(3)?),
        kind,
    })
}

fn class_json(class: Option<CommandClass>) -> Result<Option<String>, StoreError> {
    class
        .map(|value| serde_json::to_string(&value).map_err(StoreError::from))
        .transpose()
}

fn failure_json(failure: Option<&CommandFailure>) -> Result<Option<String>, StoreError> {
    failure
        .map(|value| serde_json::to_string(value).map_err(StoreError::from))
        .transpose()
}

fn from_sql_id(value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })
}

/// A stored value this build cannot decode, such as an Event kind written by a
/// newer release before a rollback (T0.12). Queries skip such rows.
#[derive(Debug)]
pub(crate) struct UnreadableRow(serde_json::Error);

impl std::fmt::Display for UnreadableRow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "unreadable stored value: {}", self.0)
    }
}

impl std::error::Error for UnreadableRow {}

fn unreadable(error: Box<UnreadableRow>) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, error)
}

/// A stored value this build cannot decode, as a row error that
/// [`readable_rows`] skips.
pub(crate) fn unreadable_json(error: serde_json::Error) -> rusqlite::Error {
    unreadable(Box::new(UnreadableRow(error)))
}

/// True for an error from a value this build cannot decode.
pub(crate) fn is_unreadable(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::FromSqlConversionFailure(_, _, inner)
        if inner.downcast_ref::<UnreadableRow>().is_some())
}

/// Decode stored JSON values, skipping (and logging) any this build cannot
/// read, such as one a newer release wrote before a rollback (X15).
pub(crate) fn readable_json<T: serde::de::DeserializeOwned>(
    values: &[String],
    what: &'static str,
) -> Vec<T> {
    let decoded: Vec<T> = values
        .iter()
        .filter_map(|json| serde_json::from_str(json).ok())
        .collect();
    let skipped = values.len() - decoded.len();
    if skipped > 0 {
        tracing::warn!(skipped, what, "skipped stored rows this build cannot read");
    }
    decoded
}

/// Collect query rows, skipping (and logging) rows this build cannot decode;
/// any other error still fails the query.
pub(crate) fn readable_rows<T>(
    rows: impl Iterator<Item = rusqlite::Result<T>>,
    what: &'static str,
) -> Result<Vec<T>, StoreError> {
    let mut kept = Vec::new();
    let mut skipped = 0_usize;
    for row in rows {
        match row {
            Ok(value) => kept.push(value),
            Err(error) if is_unreadable(&error) => skipped += 1,
            Err(error) => return Err(error.into()),
        }
    }
    if skipped > 0 {
        tracing::warn!(skipped, what, "skipped stored rows this build cannot read");
    }
    Ok(kept)
}
