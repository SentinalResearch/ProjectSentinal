//! A Machine's Jobs (J2). The list's order is the table's `position`.

use crate::{to_sql_id, Store, StoreError};
use protocol::{
    Job, JobId, JobList, JobMessages, JobProgress, JobState, MachineUse, MachineUseSettings,
    SessionId, Timestamp,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Approved lists kept; older ones are deleted.
const KEPT_JOB_LISTS: i64 = 100;

/// What this Machine has written to the owner about its Jobs, so that nothing
/// is said twice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JobsSaid {
    /// The evening that was dealt with.
    pub evening: Option<Timestamp>,
    /// The morning that was dealt with.
    pub morning: Option<Timestamp>,
    /// Jobs that ended up to here were in a summary.
    pub reported_to: Option<Timestamp>,
    /// Open questions that were sent: the Job (0 for the owner's model) and
    /// the question.
    pub asked: Vec<(u64, u64)>,
}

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

    /// Whether a Job has started and is not over.
    pub fn has_active_job(&self) -> Result<bool, StoreError> {
        Ok(self.lock()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN
                 ('STARTING', 'RUNNING', 'PAUSING', 'PAUSED', 'RESUMING', 'FINISHING'))",
            [],
            |row| row.get(0),
        )?)
    }

    /// Whether a failed Job waits to be tried again.
    pub fn has_job_retry(&self) -> Result<bool, StoreError> {
        Ok(self.lock()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('QUEUED', 'BLOCKED')
                           AND json_extract(json, '$.retry_at') IS NOT NULL)",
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

    /// Store a newly approved list; `list.id` is ignored and the stored one returned.
    pub fn insert_job_list(&self, list: &JobList) -> Result<JobList, StoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        transaction.execute("INSERT INTO job_lists(json) VALUES ('')", [])?;
        let id = transaction.last_insert_rowid();
        let stored = JobList {
            id: u64::try_from(id).map_err(|_| StoreError::IdRange { value: 0 })?,
            ..list.clone()
        };
        transaction.execute(
            "UPDATE job_lists SET json = ?1 WHERE id = ?2",
            params![serde_json::to_string(&stored)?, id],
        )?;
        transaction.execute(
            "DELETE FROM job_lists WHERE id <= ?1",
            [id - KEPT_JOB_LISTS],
        )?;
        transaction.commit()?;
        Ok(stored)
    }

    /// Replace a stored list, such as when it is over.
    pub fn update_job_list(&self, list: &JobList) -> Result<(), StoreError> {
        let changed = self.lock()?.execute(
            "UPDATE job_lists SET json = ?1 WHERE id = ?2",
            params![serde_json::to_string(list)?, to_sql_id(list.id)?],
        )?;
        if changed == 0 {
            return Err(StoreError::Missing {
                kind: "job list",
                id: list.id,
            });
        }
        Ok(())
    }

    /// The list approved last. One this build cannot read starts nothing.
    pub fn last_job_list(&self) -> Result<Option<JobList>, StoreError> {
        let json: Option<String> = self
            .lock()?
            .query_row(
                "SELECT json FROM job_lists ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(json.and_then(|json| {
            serde_json::from_str(&json)
                .inspect_err(|error| {
                    tracing::warn!(%error, "ignored an approved list this build cannot read");
                })
                .ok()
        }))
    }

    /// Whether the owner told the queue to start nothing.
    pub fn jobs_hands_off(&self) -> Result<bool, StoreError> {
        Ok(self
            .lock()?
            .query_row("SELECT hands_off FROM job_queue WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or(false))
    }

    /// Keep what the owner told the queue.
    pub fn set_jobs_hands_off(&self, on: bool) -> Result<(), StoreError> {
        self.lock()?.execute(
            "INSERT INTO job_queue(id, hands_off) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET hands_off = excluded.hands_off",
            [on],
        )?;
        Ok(())
    }

    /// What "I'm using this" does, and the use that is going on. A use this
    /// build cannot read counts as none, and the queue goes on.
    pub fn machine_use(&self) -> Result<(MachineUseSettings, Option<MachineUse>), StoreError> {
        let row: Option<(String, Option<String>)> = self
            .lock()?
            .query_row(
                "SELECT settings, in_use FROM machine_use WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((settings, in_use)) = row else {
            return Ok(Default::default());
        };
        let unreadable = |error: &serde_json::Error| {
            tracing::warn!(%error, "ignored a Machine use this build cannot read");
        };
        Ok((
            serde_json::from_str(&settings)
                .inspect_err(unreadable)
                .unwrap_or_default(),
            in_use.and_then(|json| serde_json::from_str(&json).inspect_err(unreadable).ok()),
        ))
    }

    /// Keep what the owner chose for "I'm using this".
    pub fn set_machine_use_settings(
        &self,
        settings: &MachineUseSettings,
    ) -> Result<(), StoreError> {
        self.lock()?.execute(
            "INSERT INTO machine_use(id, settings) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET settings = excluded.settings",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    /// Keep where the hand-over of this Machine is; `None` when it is over.
    pub fn set_machine_use(&self, in_use: Option<&MachineUse>) -> Result<(), StoreError> {
        let json = in_use.map(serde_json::to_string).transpose()?;
        self.lock()?.execute(
            "INSERT INTO machine_use(id, settings, in_use) VALUES (1, '{}', ?1)
             ON CONFLICT(id) DO UPDATE SET in_use = excluded.in_use",
            [json],
        )?;
        Ok(())
    }

    /// When to write to the owner, and what was said. What this build cannot
    /// read counts as the usual times and nothing said.
    pub fn job_messages(&self) -> Result<(JobMessages, JobsSaid), StoreError> {
        let row: Option<(String, String)> = self
            .lock()?
            .query_row(
                "SELECT settings, said FROM job_messages WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (settings, said) = row.unwrap_or_default();
        Ok((
            serde_json::from_str(&settings).unwrap_or_default(),
            serde_json::from_str(&said).unwrap_or_default(),
        ))
    }

    /// Keep when to write to the owner.
    pub fn set_job_messages(&self, settings: &JobMessages) -> Result<(), StoreError> {
        self.lock()?.execute(
            "INSERT INTO job_messages(id, settings, said) VALUES (1, ?1, '{}')
             ON CONFLICT(id) DO UPDATE SET settings = excluded.settings",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    /// Keep what was said.
    pub fn set_jobs_said(&self, said: &JobsSaid) -> Result<(), StoreError> {
        let usual = serde_json::to_string(&JobMessages::default())?;
        self.lock()?.execute(
            "INSERT INTO job_messages(id, settings, said) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET said = excluded.said",
            [usual, serde_json::to_string(said)?],
        )?;
        Ok(())
    }

    /// The Job a Session is a run of, if an approved list started it.
    pub fn listed_job_of(&self, session: SessionId) -> Result<Option<Job>, StoreError> {
        let json: Option<String> = self
            .lock()?
            .query_row(
                "SELECT json FROM jobs WHERE json_extract(json, '$.session_id') = ?1
                 AND json_extract(json, '$.list_id') IS NOT NULL",
                [to_sql_id(session.0)?],
                |row| row.get(0),
            )
            .optional()?;
        Ok(json.and_then(|json| serde_json::from_str(&json).ok()))
    }

    /// The last count a Session's output showed, such as step 1200.
    pub fn last_progress(&self, session: SessionId) -> Result<Option<JobProgress>, StoreError> {
        let found = self
            .lock()?
            .query_row(
                "SELECT json_extract(kind_json, '$.current'), json_extract(kind_json, '$.unit')
                 FROM events
                 WHERE session_id = ?1 AND json_extract(kind_json, '$.type') = 'PROGRESS_UPDATED'
                 ORDER BY id DESC LIMIT 1",
                [to_sql_id(session.0)?],
                |row| Ok((row.get::<_, i64>(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(found.map(|(current, unit)| JobProgress {
            current: u64::try_from(current).unwrap_or(0),
            unit,
        }))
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
