//! Deleting a revoked Machine from the control's registry.

use crate::{Store, StoreError};
use protocol::{MachineId, Timestamp};
use rusqlite::{params, OptionalExtension};

/// What became of a request to delete a Machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineRemoval {
    /// It is gone from the registry.
    Removed,
    /// It is not revoked, so it stays.
    NotRevoked,
    /// No Machine in the registry has this ID.
    Unknown,
}

/// What the control kept about the Machine's health. Its Sessions went when it
/// was revoked; notification records go with their own retention.
const HEALTH_TABLES: [&str; 3] = ["health_samples", "health_minutes", "health_incidents"];

impl Store {
    /// Delete a revoked Machine: its name, address and health history go. Its
    /// ID and the hashes of its revoked credentials stay unlisted, so that a
    /// worker that was away still learns that it was revoked. Pairing it again
    /// lists it as new.
    pub fn remove_revoked_machine(
        &self,
        machine_id: &MachineId,
        now: Timestamp,
    ) -> Result<MachineRemoval, StoreError> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let state: Option<String> = transaction
            .query_row(
                "SELECT state FROM registry_machines WHERE machine_id = ?1 AND removed_at IS NULL",
                [&machine_id.0],
                |row| row.get(0),
            )
            .optional()?;
        match state.as_deref() {
            None => return Ok(MachineRemoval::Unknown),
            Some("REVOKED") => {}
            Some(_) => return Ok(MachineRemoval::NotRevoked),
        }
        // An older Sentinal, after a rollback, lists the row by this name.
        transaction.execute(
            "UPDATE registry_machines SET removed_at = ?2, display_name = 'Deleted Machine',
                 os = NULL, daemon_version = NULL, capabilities_json = '[]',
                 endpoint_json = NULL, last_seen = NULL
             WHERE machine_id = ?1",
            params![machine_id.0, now.0],
        )?;
        transaction.execute(
            "DELETE FROM machine_instances WHERE machine_id = ?1",
            [&machine_id.0],
        )?;
        for table in HEALTH_TABLES {
            transaction.execute(
                &format!("DELETE FROM {table} WHERE machine_id = ?1"),
                [&machine_id.0],
            )?;
        }
        transaction.commit()?;
        Ok(MachineRemoval::Removed)
    }
}
