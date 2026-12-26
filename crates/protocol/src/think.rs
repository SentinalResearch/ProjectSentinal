//! The optional local model that points at the line causing a failure no rule
//! knows (`docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`). Private local socket only.

use crate::CommandId;
use serde::{Deserialize, Serialize};

/// What the owner turned on with `sentinal think on`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ThinkSettings {
    /// The model file, absolute.
    pub model: String,
    /// The program that runs it, absolute: `sentinal-engine` or `llama-server`.
    pub server: String,
}

/// Whether the local model is on, and what it is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ThinkStatus {
    /// The settings; `None` while it is off.
    pub settings: Option<ThinkSettings>,
    /// The program that asks the model runs now.
    pub running: bool,
    /// Failures waiting for it.
    pub waiting: u32,
    /// Why it last stopped, when that was an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub problem: Option<String>,
}

/// A failure whose reason no rule found, for the local model. Its text is
/// untrusted, with secrets hidden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct UnexplainedFailure {
    /// The Command that failed.
    pub command_id: CommandId,
    /// Its text.
    pub command: String,
    /// Its exit code.
    pub exit_code: i32,
    /// Its kept output lines, oldest first.
    pub lines: Vec<String>,
}
