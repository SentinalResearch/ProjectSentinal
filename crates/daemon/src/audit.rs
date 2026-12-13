//! Append-only audit records for remote terminal input.

use protocol::{EventId, SessionId, Timestamp};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// Metadata recorded for one remote terminal input frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    /// When the input arrived, in Unix milliseconds.
    pub timestamp: Timestamp,
    /// Remote socket address or other client identifier.
    pub client_addr: String,
    /// Session that received the input.
    pub session_id: SessionId,
    /// Number of input bytes, excluding the frame header.
    pub byte_count: usize,
    /// Set when this record is a change of the Session's size (T3), not
    /// input; `byte_count` is then 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resize: Option<AuditResize>,
    /// The signed-in app that sent it, when one did (4.N).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<AuditDevice>,
    /// The question this input answered, for `ANSWER_PROMPT` (4.N). What
    /// was typed is never recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_event_id: Option<EventId>,
}

/// A device sign-in, as audit lines name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditDevice {
    /// The device sign-in's ID (`Settings → Account → Signed-in apps`).
    pub id: String,
    /// Its name, such as "Owner's iPhone".
    pub name: String,
}

/// Header naming the device sign-in input came through the control from.
/// A worker believes it only beside the control's own link credential.
pub const DEVICE_ID_HEADER: &str = "x-sentinal-device-id";
/// Header carrying that device's name, percent-encoded.
pub const DEVICE_NAME_HEADER: &str = "x-sentinal-device-name";
const MAX_DEVICE_TEXT: usize = 64;

impl AuditDevice {
    /// A device from its sign-in's ID and name; none unless both are sane.
    pub fn new(id: &str, name: &str) -> Option<Self> {
        let id_ok = !id.is_empty()
            && id.len() <= MAX_DEVICE_TEXT
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
        let name_ok = !name.trim().is_empty()
            && name.chars().count() <= MAX_DEVICE_TEXT
            && !name.chars().any(char::is_control);
        (id_ok && name_ok).then(|| Self {
            id: id.to_string(),
            name: name.to_string(),
        })
    }

    /// The two header values that carry this device to a worker.
    pub fn header_values(&self) -> [(&'static str, String); 2] {
        let mut name = String::new();
        for byte in self.name.bytes() {
            if byte.is_ascii_alphanumeric() || b" -_.".contains(&byte) {
                name.push(char::from(byte));
            } else {
                name.push_str(&format!("%{byte:02X}"));
            }
        }
        [
            (DEVICE_ID_HEADER, self.id.clone()),
            (DEVICE_NAME_HEADER, name),
        ]
    }

    /// The device [`Self::header_values`] carried, if they are sane.
    pub fn from_header_values(id: Option<&str>, name: Option<&str>) -> Option<Self> {
        let name = percent_decode(name?)?;
        Self::new(id?, &name)
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let high = char::from(rest.next()?).to_digit(16)?;
            let low = char::from(rest.next()?).to_digit(16)?;
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

/// Where input came from, for its audit line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InputSource {
    /// Remote socket address or other client identifier.
    pub client_addr: String,
    /// The signed-in app that sent it, when one did.
    pub device: Option<AuditDevice>,
}

impl InputSource {
    /// Input from `client_addr` with no device named.
    pub fn address(client_addr: &str) -> Self {
        Self {
            client_addr: client_addr.to_string(),
            device: None,
        }
    }
}

/// A Session size accepted from a viewer's report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditResize {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

/// Append-only JSON Lines audit log.
#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

/// Errors produced while appending an audit record.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    /// An audit filesystem operation failed.
    #[error("failed to {operation} audit log '{}': {source}", path.display())]
    File {
        /// Operation that failed.
        operation: &'static str,
        /// Audit log path.
        path: PathBuf,
        /// Filesystem error.
        source: std::io::Error,
    },
    /// An audit record could not be serialized.
    #[error("failed to serialize audit record for session {session_id}: {source}")]
    Serialize {
        /// Session being audited.
        session_id: SessionId,
        /// JSON serializer error.
        source: serde_json::Error,
    },
    /// The in-process audit lock was poisoned.
    #[error("failed to lock audit log '{}': another writer panicked", .0.display())]
    Lock(PathBuf),
}

impl AuditLog {
    /// Use `<data_dir>/audit.jsonl` as the append-only audit log.
    pub fn new(data_dir: &Path) -> Self {
        AuditLog {
            path: data_dir.join("audit.jsonl"),
            lock: Arc::new(Mutex::new(())),
        }
    }

    /// Append one record without storing the terminal bytes themselves.
    pub fn append(&self, record: &AuditRecord) -> Result<(), AuditError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| AuditError::Lock(self.path.clone()))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|source| AuditError::File {
                operation: "create parent directory for",
                path: self.path.clone(),
                source,
            })?;
        }
        let mut line = serde_json::to_vec(record).map_err(|source| AuditError::Serialize {
            session_id: record.session_id,
            source,
        })?;
        line.push(b'\n');
        crate::private_fs::append_bounded(
            &self.path,
            &line,
            crate::private_fs::AUDIT_ROTATE_BYTES,
            crate::private_fs::AUDIT_KEEP_ROTATED,
        )
        .map_err(|source| AuditError::File {
            operation: "append to",
            path: self.path.clone(),
            source,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod device_tests {
    use super::AuditDevice;

    #[test]
    fn a_device_crosses_the_proxy_intact() {
        for name in ["Owner's iPhone", "Sohith’s iPad", "Büro Mac 2"] {
            let device = AuditDevice::new("dev_0123-ab", name).unwrap();
            let [(_, id), (_, encoded)] = device.header_values();
            assert!(encoded.is_ascii() && !encoded.contains(['\r', '\n']));
            assert_eq!(
                AuditDevice::from_header_values(Some(&id), Some(&encoded)),
                Some(device)
            );
        }
    }

    #[test]
    fn odd_device_headers_are_ignored() {
        assert_eq!(
            AuditDevice::from_header_values(Some("a b"), Some("x")),
            None
        );
        assert_eq!(
            AuditDevice::from_header_values(Some("d"), Some("%0Aevil")),
            None
        );
        assert_eq!(
            AuditDevice::from_header_values(Some("d"), Some("%ZZ")),
            None
        );
        assert_eq!(AuditDevice::from_header_values(Some("d"), None), None);
        assert_eq!(
            AuditDevice::from_header_values(Some("d"), Some(&"x".repeat(65))),
            None
        );
    }
}
