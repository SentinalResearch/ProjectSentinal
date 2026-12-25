//! Machine page data: host and daemon facts, per-Session processes, and
//! Machine-wide metric history.

use crate::{link::ConnectionReport, SessionId, Timestamp};
use serde::{Deserialize, Serialize};

/// Host, daemon, and link facts for one Machine's detail page.
///
/// Holds no secret: the link report names the link only by its opaque ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct MachineDetails {
    /// Hostname as the operating system reports it.
    pub hostname: String,
    /// Operating system name and version, e.g. `"macOS 26.6.2"`.
    pub os_version: Option<String>,
    /// Kernel version, if known.
    pub kernel_version: Option<String>,
    /// Version of the running `sentinald`.
    pub daemon_version: String,
    /// When this daemon process started.
    pub started_at: Timestamp,
    /// Address the daemon API is bound to.
    pub bind: String,
    /// This Machine's link to a control, if the daemon has a link manager.
    pub link: Option<ConnectionReport>,
    /// Latest sampled process tree of each live Session.
    pub processes: Vec<SessionProcesses>,
    /// Who holds each GPU's memory (J1); empty without an NVIDIA GPU or from
    /// an older daemon.
    #[serde(default)]
    pub gpus: Vec<GpuUse>,
    /// Whether stopping each training or GPU Command now would lose its work (J1).
    #[serde(default)]
    pub pause_checks: Vec<PauseCheck>,
}

/// One GPU's memory and the processes holding it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GpuUse {
    /// Zero-based GPU index on the Machine.
    pub index: u32,
    /// Memory in use, in bytes, as the driver reports it.
    pub vram_used_bytes: u64,
    /// Total memory, in bytes.
    pub vram_total_bytes: u64,
    /// Processes using this GPU, largest known memory first.
    pub holders: Vec<GpuHolder>,
    /// Memory in use that no listed process accounts for. `None` when a
    /// process's memory is not reported, so it cannot be worked out.
    pub unexplained_bytes: Option<u64>,
}

/// One process using a GPU.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GpuHolder {
    /// Operating system process ID.
    pub pid: u32,
    /// Executable name, if the process is visible to the daemon.
    pub name: Option<String>,
    /// What was run, bounded, with secret-shaped values hidden.
    pub command: Option<String>,
    /// GPU memory in bytes, if the driver reports it.
    pub mem_bytes: Option<u64>,
    /// The Session this process belongs to, if any.
    pub session_id: Option<SessionId>,
}

/// What stopping a running Command now would cost, from what Sentinal can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PauseVerdict {
    /// A checkpoint was saved since it started and is no longer changing.
    /// Whether the program can resume from it is not known.
    CheckpointSaved,
    /// The newest checkpoint is still being written.
    CheckpointSaving,
    /// No checkpoint was found since it started.
    NoCheckpoint,
    /// A model server, which has no progress to lose.
    Server,
    /// Sentinal could not look; `PauseCheck::unknown_reason` says why.
    Unknown,
}

/// A checkpoint file or folder found on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CheckpointSeen {
    /// Path below the Command's folder.
    pub path: String,
    /// When its newest file last changed.
    pub saved_at: Timestamp,
    /// Size of its model files, in bytes.
    pub size_bytes: u64,
}

/// Whether one running Command could be stopped without losing its work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PauseCheck {
    /// The Session running the Command.
    pub session_id: SessionId,
    /// What Sentinal can tell.
    pub verdict: PauseVerdict,
    /// Why the verdict is `UNKNOWN`.
    pub unknown_reason: Option<String>,
    /// When the Command started.
    pub started_at: Timestamp,
    /// The newest checkpoint since then, if one was found.
    pub checkpoint: Option<CheckpointSeen>,
    /// GPU memory its processes hold, which a plain freeze would keep.
    pub gpu_mem_bytes: Option<u64>,
}

/// The busiest processes under one Session's root process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct SessionProcesses {
    /// The Session whose process tree this is.
    pub session_id: SessionId,
    /// Processes ordered by CPU use, highest first.
    pub processes: Vec<ProcessSummary>,
}

/// One process under a Session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProcessSummary {
    /// Operating system process ID.
    pub pid: u32,
    /// Parent process ID, if known.
    pub parent_pid: Option<u32>,
    /// Executable name.
    pub name: String,
    /// CPU use as a percentage of one core.
    pub cpu_percent: f32,
    /// Resident memory in bytes.
    pub rss_bytes: u64,
    /// GPU memory in bytes, if known.
    pub gpu_mem_bytes: Option<u64>,
    /// What was run, bounded, with secret-shaped values hidden (F5).
    #[serde(default)]
    pub command: Option<String>,
}

/// How far back a Machine metrics history request reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MetricRange {
    /// The last hour.
    Hour,
    /// The last 24 hours.
    Day,
    /// The last 7 days.
    Week,
}

impl MetricRange {
    /// Length of the range in milliseconds.
    pub const fn span_ms(self) -> i64 {
        match self {
            MetricRange::Hour => 60 * 60 * 1_000,
            MetricRange::Day => 24 * 60 * 60 * 1_000,
            MetricRange::Week => 7 * 24 * 60 * 60 * 1_000,
        }
    }

    /// Bucket width so each range returns at most a few hundred points.
    pub const fn bucket_ms(self) -> i64 {
        match self {
            MetricRange::Hour => 15 * 1_000,
            MetricRange::Day => 5 * 60 * 1_000,
            MetricRange::Week => 30 * 60 * 1_000,
        }
    }
}

/// Machine-wide averages over one bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct MachineMetricPoint {
    /// Start of the bucket.
    pub at: Timestamp,
    /// Average Machine CPU use as a percentage.
    pub cpu_percent: f32,
    /// Average RAM in use, in bytes.
    pub ram_used_bytes: u64,
    /// Total RAM, in bytes.
    pub ram_total_bytes: u64,
    /// Average highest-GPU utilisation, if a GPU was sampled.
    pub gpu_percent: Option<f32>,
    /// Average VRAM in use, in bytes, if a GPU was sampled.
    pub vram_used_bytes: Option<u64>,
    /// Total VRAM, in bytes, if a GPU was sampled.
    pub vram_total_bytes: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_range_returns_a_bounded_number_of_points() {
        for range in [MetricRange::Hour, MetricRange::Day, MetricRange::Week] {
            let points = range.span_ms() / range.bucket_ms();
            assert!((200..=400).contains(&points), "{range:?}: {points}");
        }
    }

    #[test]
    fn details_from_a_daemon_before_j1_still_read() {
        let details: MachineDetails = serde_json::from_str(
            r#"{"hostname":"pop-os","os_version":null,"kernel_version":null,
                "daemon_version":"2.14.0","started_at":1,"bind":"127.0.0.1:1","link":null,
                "processes":[{"session_id":1,"processes":[{"pid":2,"parent_pid":1,
                "name":"python","cpu_percent":1.0,"rss_bytes":3,"gpu_mem_bytes":null}]}]}"#,
        )
        .unwrap();
        assert!(details.gpus.is_empty() && details.pause_checks.is_empty());
        assert_eq!(details.processes[0].processes[0].command, None);
    }
}
