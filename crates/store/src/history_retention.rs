//! Age limit for stored history (X16).
//!
//! Events, Commands and minute metrics grew forever, and so did the control's
//! notification decisions. Past the age limit:
//!
//! - a finished Session keeps its row (it stays in lists and search by name),
//!   but its Events, Commands, metrics and notification records go, as its
//!   saved log already does under `[storage]`;
//! - minute metrics of any scope go;
//! - the control's notification decisions go, with their finished push
//!   deliveries. Anything still waiting to be delivered stays.
//!
//! Nothing of a running Session is touched. Rows go in small batches, each
//! its own transaction, so the daemon is never held up for long.

use crate::{session_delete::raise_id_floors, Store, StoreError};
use protocol::Timestamp;
use rusqlite::params;

/// Rows deleted per transaction.
const BATCH_ROWS: i64 = 2_000;

/// What one pass deleted.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HistoryPruneReport {
    /// Finished Sessions whose history was removed.
    pub sessions: u64,
    /// Events deleted.
    pub events: u64,
    /// Commands deleted.
    pub commands: u64,
    /// Minute metric rows deleted.
    pub metric_minutes: u64,
    /// Control notification decisions deleted (with their push deliveries).
    pub notification_intents: u64,
}

impl HistoryPruneReport {
    /// True when nothing was deleted.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Store {
    /// Delete history older than `before` (see the module notes).
    pub fn prune_history(&self, before: Timestamp) -> Result<HistoryPruneReport, StoreError> {
        let mut report = HistoryPruneReport::default();
        let old_finished: Vec<i64> = {
            let connection = self.lock()?;
            let mut statement = connection.prepare(
                "SELECT id FROM sessions
                 WHERE state IN ('COMPLETED','FAILED','INTERRUPTED') AND updated_at < ?1
                   AND (EXISTS (SELECT 1 FROM events WHERE session_id = sessions.id)
                     OR EXISTS (SELECT 1 FROM commands WHERE session_id = sessions.id)
                     OR EXISTS (SELECT 1 FROM metrics_raw WHERE session_id = sessions.id)
                     OR EXISTS (SELECT 1 FROM metrics_minute WHERE session_id = sessions.id)
                     OR EXISTS (SELECT 1 FROM notification_intent_outbox WHERE session_id = sessions.id))
                 ORDER BY id",
            )?;
            let ids = statement
                .query_map([before.0], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            ids
        };
        for session_id in old_finished {
            self.prune_session_history(session_id, &mut report)?;
            report.sessions += 1;
        }
        report.metric_minutes += self.delete_in_batches(
            "DELETE FROM metrics_minute WHERE rowid IN (
                SELECT rowid FROM metrics_minute WHERE minute_at < ?1 LIMIT ?2)",
            before.0,
        )?;
        self.delete_in_batches(
            "DELETE FROM push_deliveries WHERE id IN (
                SELECT d.id FROM push_deliveries d
                JOIN control_notification_intents i ON i.id = d.control_intent_id
                WHERE i.created_at < ?1 AND d.state NOT IN ('QUEUED','RETRYING')
                LIMIT ?2)",
            before.0,
        )?;
        report.notification_intents += self.delete_in_batches(
            "DELETE FROM control_notification_intents WHERE id IN (
                SELECT id FROM control_notification_intents i
                WHERE created_at < ?1
                  AND NOT EXISTS (SELECT 1 FROM push_deliveries d WHERE d.control_intent_id = i.id)
                LIMIT ?2)",
            before.0,
        )?;
        Ok(report)
    }

    fn prune_session_history(
        &self,
        session_id: i64,
        report: &mut HistoryPruneReport,
    ) -> Result<(), StoreError> {
        {
            let mut connection = self.lock()?;
            let transaction = connection.transaction()?;
            // Events may be referenced by notification records; those go first.
            for table in [
                "notification_deliveries",
                "notification_intent_outbox",
                "metrics_raw",
                "metrics_minute",
            ] {
                transaction.execute(
                    &format!("DELETE FROM {table} WHERE session_id=?1"),
                    params![session_id],
                )?;
            }
            transaction.commit()?;
        }
        report.events += self.delete_in_batches(
            "DELETE FROM events WHERE id IN (
                SELECT id FROM events WHERE session_id=?1 LIMIT ?2)",
            session_id,
        )?;
        report.commands += self.delete_in_batches(
            "DELETE FROM commands WHERE id IN (
                SELECT id FROM commands WHERE session_id=?1 LIMIT ?2)",
            session_id,
        )?;
        Ok(())
    }

    /// Run `sql` (`?1` = `value`, `?2` = batch size) until it deletes nothing,
    /// one transaction per batch. Event and Command IDs are never reused.
    fn delete_in_batches(&self, sql: &str, value: i64) -> Result<u64, StoreError> {
        let mut total = 0;
        loop {
            let mut connection = self.lock()?;
            let transaction = connection.transaction()?;
            raise_id_floors(&transaction)?;
            let removed = transaction.execute(sql, params![value, BATCH_ROWS])?;
            transaction.commit()?;
            total += removed as u64;
            if removed == 0 {
                return Ok(total);
            }
        }
    }
}
