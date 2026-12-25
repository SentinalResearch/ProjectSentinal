//! Deleting a revoked Machine from the control's list (owner only).

use super::{not_found, ControlFailure, ControlService};
use protocol::{link::LinkFailureCode, MachineId};
use store::MachineRemoval;

impl ControlService {
    /// Delete one revoked Machine. Nothing changes on the Machine itself, and
    /// it still learns that it was revoked if it was away until now.
    pub fn remove_revoked(&self, machine_id: &MachineId) -> Result<(), ControlFailure> {
        let now = (self.clock)();
        match self
            .store
            .remove_revoked_machine(machine_id, now)
            .map_err(ControlFailure::internal)?
        {
            MachineRemoval::Removed => {}
            MachineRemoval::Unknown => return Err(not_found()),
            MachineRemoval::NotRevoked => {
                return Err(ControlFailure::new(
                    409,
                    LinkFailureCode::InvalidRequest,
                    "revoke this Machine before deleting it",
                ))
            }
        }
        self.audit.machine(now, "DELETED", machine_id, None);
        self.notify_registry_changed();
        Ok(())
    }
}
