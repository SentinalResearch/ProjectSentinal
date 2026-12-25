//! Who changed a Job, and when.

use super::Jobs;
use crate::audit::InputSource;
use protocol::JobId;
use serde::Serialize;

/// One audit line. The command never appears in it.
#[derive(Serialize)]
struct JobAudit<'a> {
    at: i64,
    kind: &'a str,
    job_id: JobId,
    /// The client that asked, or `None` when the Job's own end decided.
    #[serde(skip_serializing_if = "Option::is_none")]
    client_addr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<&'a crate::audit::AuditDevice>,
}

impl Jobs {
    pub(super) fn record(&self, kind: &str, job_id: JobId, by: Option<&InputSource>) {
        self.audit.append_line(&JobAudit {
            at: (self.host.clock)().0,
            kind,
            job_id,
            client_addr: by.map(|by| by.client_addr.as_str()),
            device: by.and_then(|by| by.device.as_ref()),
        });
    }
}
