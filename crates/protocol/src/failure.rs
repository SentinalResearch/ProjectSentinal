//! Why a Command failed: a reason from a fixed list and the output line that
//! proves it (`docs/EXPLAIN_FAILURES_DESIGN.md`).

use serde::{Deserialize, Serialize};

/// Why a Command failed. A reason from a newer release reads as `UNKNOWN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailureReason {
    /// The GPU had no room left.
    OutOfGpuMemory,
    /// The operating system or a person ended it.
    Killed,
    /// A library the program needs is not installed.
    MissingModule,
    /// A file or folder does not exist.
    MissingFile,
    /// The shell does not know the program.
    CommandNotFound,
    /// The owner may not read, write or run something.
    PermissionDenied,
    /// Another program already listens on the port.
    PortInUse,
    /// No room left on the disk.
    DiskFull,
    /// One or more tests failed.
    TestFailed,
    /// A compiler, linker or build tool stopped.
    BuildFailed,
    /// The program ended with an error of its own.
    ProgramError,
    /// The output does not say why.
    #[serde(other)]
    Unknown,
}

impl FailureReason {
    /// Every reason, for tables and tests.
    pub const ALL: [FailureReason; 12] = [
        FailureReason::OutOfGpuMemory,
        FailureReason::Killed,
        FailureReason::MissingModule,
        FailureReason::MissingFile,
        FailureReason::CommandNotFound,
        FailureReason::PermissionDenied,
        FailureReason::PortInUse,
        FailureReason::DiskFull,
        FailureReason::TestFailed,
        FailureReason::BuildFailed,
        FailureReason::ProgramError,
        FailureReason::Unknown,
    ];

    /// The reason in fixed words, safe to show anywhere; `None` for `UNKNOWN`.
    pub const fn phrase(self) -> Option<&'static str> {
        match self {
            FailureReason::OutOfGpuMemory => Some("out of GPU memory"),
            FailureReason::Killed => Some("killed"),
            FailureReason::MissingModule => Some("a module is missing"),
            FailureReason::MissingFile => Some("a file is missing"),
            FailureReason::CommandNotFound => Some("command not found"),
            FailureReason::PermissionDenied => Some("permission denied"),
            FailureReason::PortInUse => Some("the port is in use"),
            FailureReason::DiskFull => Some("the disk is full"),
            FailureReason::TestFailed => Some("a test failed"),
            FailureReason::BuildFailed => Some("the build failed"),
            FailureReason::ProgramError => Some("the program reported an error"),
            FailureReason::Unknown => None,
        }
    }
}

/// `failed: out of GPU memory`, or `failed (exit 1)` when no reason is known.
pub fn failed_text(exit_code: i32, reason: Option<FailureReason>) -> String {
    match reason.and_then(FailureReason::phrase) {
        Some(phrase) => format!("failed: {phrase}"),
        None => format!("failed (exit {exit_code})"),
    }
}

/// What named the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailureSource {
    /// A fixed rule in the watcher.
    Rule,
    /// The local model: a guess, shown as one. The reason stays `UNKNOWN`.
    Model,
    /// Something this release does not know.
    #[serde(other)]
    Other,
}

/// One option that differs from the last time the Command worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ChangedOption {
    /// The option as typed, e.g. `--batch-size`.
    pub option: String,
    /// Its value now; empty for a plain switch, `None` when it was left out.
    pub now: Option<String>,
    /// Its value when the Command last worked, in the same form.
    pub before: Option<String>,
}

/// Why a Command failed and what is different since it last worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CommandFailure {
    /// The reason.
    pub reason: FailureReason,
    /// What named it.
    pub source: FailureSource,
    /// The output line that proves it, copied, with secrets hidden. Untrusted
    /// text: shown as it is, never a link and never run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub proof: Option<String>,
    /// Memory in use on the Machine just before a `KILLED`, 0 to 100, when a
    /// high-memory warning came first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub memory_percent: Option<u8>,
    /// Options that differ from the last time it worked; empty when nothing
    /// differs or there is nothing to compare with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<ChangedOption>>", optional))]
    pub changed: Vec<ChangedOption>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_or_source_from_a_newer_release_reads_as_unknown() {
        let failure: CommandFailure =
            serde_json::from_str(r#"{"reason":"MELTED","source":"ORACLE"}"#).unwrap();
        assert_eq!(failure.reason, FailureReason::Unknown);
        assert_eq!(failure.source, FailureSource::Other);
        assert!(failure.proof.is_none() && failure.changed.is_empty());
    }

    #[test]
    fn every_known_reason_has_words_and_unknown_has_none() {
        for reason in FailureReason::ALL {
            assert_eq!(reason.phrase().is_none(), reason == FailureReason::Unknown);
        }
    }

    #[test]
    fn the_failed_text_names_the_reason_or_the_exit_code() {
        assert_eq!(
            failed_text(1, Some(FailureReason::OutOfGpuMemory)),
            "failed: out of GPU memory"
        );
        assert_eq!(
            failed_text(4, Some(FailureReason::Unknown)),
            "failed (exit 4)"
        );
        assert_eq!(failed_text(4, None), "failed (exit 4)");
    }
}
