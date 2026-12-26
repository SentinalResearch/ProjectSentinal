//! Who changed a Job or the queue, and when.

use super::Jobs;
use crate::audit::InputSource;
use protocol::JobId;
use serde::Serialize;

/// One audit line. The command never appears in it.
#[derive(Serialize)]
struct JobAudit<'a> {
    at: i64,
    kind: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    job_id: Option<JobId>,
    /// The approved list that decided it.
    #[serde(skip_serializing_if = "Option::is_none")]
    list_id: Option<u64>,
    /// The client that asked, or `None` when the queue or the Job's own end decided.
    #[serde(skip_serializing_if = "Option::is_none")]
    client_addr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<&'a crate::audit::AuditDevice>,
}

impl Jobs {
    pub(super) fn record(&self, kind: &str, job_id: JobId, by: Option<&InputSource>) {
        self.append(kind, Some(job_id), None, by);
    }

    /// A Job was started: by the owner, or because `list` was approved.
    pub(super) fn record_start(&self, id: JobId, list: Option<u64>, by: Option<&InputSource>) {
        self.append("STARTED", Some(id), list, by);
    }

    pub(super) fn record_list(&self, kind: &str, list: Option<u64>, by: Option<&InputSource>) {
        self.append(kind, None, list, by);
    }

    fn append(
        &self,
        kind: &str,
        job_id: Option<JobId>,
        list_id: Option<u64>,
        by: Option<&InputSource>,
    ) {
        self.audit.append_line(&JobAudit {
            at: (self.host.clock)().0,
            kind,
            job_id,
            list_id,
            client_addr: by.map(|by| by.client_addr.as_str()),
            device: by.and_then(|by| by.device.as_ref()),
        });
    }
}
