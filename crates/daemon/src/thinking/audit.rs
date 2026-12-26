//! Who turned the local model on or off, or chose another, and when.

use super::{catalog, Thinking};
use crate::audit::{AuditDevice, InputSource};
use protocol::ModelEngine;
use serde::Serialize;
use std::{path::Path, time::SystemTime};

pub(super) const FILE: &str = "model-audit.jsonl";

/// One audit line. Test questions are never written anywhere.
#[derive(Serialize)]
struct ModelAudit<'a> {
    at: u64,
    kind: &'static str,
    /// The model file's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine: Option<ModelEngine>,
    /// The client that asked, or `None` for `sentinal think` on this Machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    client_addr: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device: Option<&'a AuditDevice>,
}

impl Thinking {
    /// Write down the setting as it is now.
    pub(super) fn record(&self, by: Option<&InputSource>) {
        let settings = self.lock().and_then(|state| state.settings.clone());
        let at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        self.audit.append_line(&ModelAudit {
            at,
            kind: if settings.is_some() {
                "TURNED_ON"
            } else {
                "TURNED_OFF"
            },
            model: settings.as_ref().and_then(|settings| {
                let name = Path::new(&settings.model).file_name()?;
                Some(name.to_string_lossy().into_owned())
            }),
            engine: settings
                .as_ref()
                .map(|settings| catalog::engine_of(&settings.server)),
            client_addr: by.map(|by| by.client_addr.as_str()),
            device: by.and_then(|by| by.device.as_ref()),
        });
    }
}
