//! The optional local model that points at the line causing a failure no rule
//! knows (`docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`).
//!
//! Paths and the output of Commands stay on the private local socket. A
//! signed-in browser gets [`LocalModel`]: it may choose between what the
//! Machine already has, and never names a file or a program.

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

/// What runs the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ModelEngine {
    /// `sentinal-engine`, installed with Sentinal.
    Sentinal,
    /// The owner's own `llama-server`.
    LlamaServer,
}

/// A model file on the Machine that this release was measured with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ModelFile {
    /// Its SHA-256, lowercase hex.
    pub id: String,
    /// The file's name, without its folder.
    pub name: String,
    /// Its size.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
}

/// Which model the owner wants, and what runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ModelChoice {
    /// The [`ModelFile::id`] of a file the Machine has.
    pub model: String,
    /// What runs it.
    pub engine: ModelEngine,
}

/// How far a test question is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ModelTryState {
    /// The model has not answered yet.
    Waiting,
    /// It answered.
    Answered,
    /// It could not answer.
    Failed,
}

/// A test question and its answer. The question itself is not repeated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ModelTry {
    /// The number the browser gave it.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    /// How far it is.
    pub state: ModelTryState,
    /// The line that shows the cause, from 1; `None` when no line does.
    pub line: Option<u32>,
    /// How long the model took, without loading.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub took_ms: Option<u64>,
}

/// The local model of a Machine, as a signed-in browser sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct LocalModel {
    /// Whether it is on.
    pub on: bool,
    /// The [`ModelFile::id`] in use; `None` when off or when the file is gone.
    pub model: Option<String>,
    /// What runs it; `None` when off.
    pub engine: Option<ModelEngine>,
    /// It is loaded, or loading.
    pub running: bool,
    /// Failures waiting for it.
    pub waiting: u32,
    /// Why it last stopped, when that was an error.
    pub problem: Option<String>,
    /// The known model files on this Machine.
    pub models: Vec<ModelFile>,
    /// What can run them on this Machine.
    pub engines: Vec<ModelEngine>,
    /// The latest test questions, oldest first.
    pub tries: Vec<ModelTry>,
}
