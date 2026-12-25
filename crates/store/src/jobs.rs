//! A Machine's Jobs (J2). The list's order is the table's `position`.

use crate::{to_sql_id, Store, StoreError};
use protocol::{Job, JobId, JobState};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// Add a Job at the end of the list; `job.id` is ignored and the stored one returned.
    pub fn insert_job(&self, job: &Job) -> Result<Job, StoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO jobs(position, state, json)
             VALUES ((SELECT COALESCE(MAX(position), 0) + 1 FROM jobs), ?1, '')",
            [state_name(job.state)?],
        )?;
        let id = transaction.last_insert_rowid();
        let stored = Job {
            id: JobId(u64::try_from(id).map_err(|_| StoreError::IdRange { value: 0 })?),
            ..job.clone()
        };
        transaction.execute(
            "UPDATE jobs SET json = ?1 WHERE id = ?2",
            params![serde_json::to_string(&stored)?, id],
        )?;
        transaction.commit()?;
        Ok(stored)
    }

    /// Replace a stored Job, keeping its place.
    pub fn update_job(&self, job: &Job) -> Result<(), StoreError> {
        let changed = self.lock()?.execute(
            "UPDATE jobs SET state = ?1, json = ?2 WHERE id = ?3",
            params![
                state_name(job.state)?,
                serde_json::to_string(job)?,
                to_sql_id(job.id.0)?
            ],
        )?;
        found(changed, job.id)
    }

    /// One Job.
    pub fn job(&self, id: JobId) -> Result<Option<Job>, StoreError> {
        self.lock()?
            .query_row(
                "SELECT json FROM jobs WHERE id = ?1",
                [to_sql_id(id.0)?],
                |row| row.get::<_, String>(0),
            )
            .optional()?
            .map(|json| serde_json::from_str(&json).map_err(StoreError::from))
            .transpose()
    }

    /// Every Job in list order. One this build cannot read, such as one written
    /// by a newer release before a rollback, is skipped, logged and kept.
    pub fn jobs(&self) -> Result<Vec<Job>, StoreError> {
        let connection = self.lock()?;
        let mut statement = connection.prepare("SELECT json FROM jobs ORDER BY position, id")?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .iter()
            .filter_map(|json| match serde_json::from_str(json) {
                Ok(job) => Some(job),
                Err(error) => {
                    tracing::warn!(%error, "skipped a stored Job this build cannot read");
                    None
                }
            })
            .collect())
    }

    /// Whether a Job is starting, running or finishing.
    pub fn has_active_job(&self) -> Result<bool, StoreError> {
        Ok(self.lock()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('STARTING', 'RUNNING', 'FINISHING'))",
            [],
            |row| row.get(0),
        )?)
    }

    /// Store a new order; every Job must be named.
    pub fn order_jobs(&self, ids: &[JobId]) -> Result<(), StoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        for (position, id) in (1_i64..).zip(ids) {
            let changed = transaction.execute(
                "UPDATE jobs SET position = ?1 WHERE id = ?2",
                params![position, to_sql_id(id.0)?],
            )?;
            found(changed, *id)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Take a Job off the list.
    pub fn delete_job(&self, id: JobId) -> Result<(), StoreError> {
        let changed = self
            .lock()?
            .execute("DELETE FROM jobs WHERE id = ?1", [to_sql_id(id.0)?])?;
        found(changed, id)
    }
}

fn found(changed: usize, id: JobId) -> Result<(), StoreError> {
    if changed == 0 {
        return Err(StoreError::Missing {
            kind: "job",
            id: id.0,
        });
    }
    Ok(())
}

fn state_name(state: JobState) -> Result<String, StoreError> {
    Ok(serde_json::to_value(state)?
        .as_str()
        .unwrap_or_default()
        .to_string())
}
