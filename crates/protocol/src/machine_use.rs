//! "I'm using this" (J4, `docs/JOB_QUEUE_J3_J5_DESIGN.md`): the owner takes a
//! Machine from its queue and gives it back.

use crate::{JobId, JobQuestion, ProtocolError, SessionId, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most values given to the model's Recipe, and the longest one in bytes.
const MAX_VALUES: usize = 32;
const MAX_VALUE_BYTES: usize = 4_096;

/// What happens when the owner takes this Machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct MachineUseSettings {
    /// The Recipe that starts the owner's model; `None` only clears the GPU.
    #[serde(default)]
    pub recipe_id: Option<String>,
    /// Values for that Recipe.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// GPU memory the model needs, in bytes, if the owner said so.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub gpu_memory_bytes: Option<u64>,
    /// Pause Jobs that use no GPU too.
    #[serde(default)]
    pub all_jobs: bool,
}

impl MachineUseSettings {
    /// Check what the types cannot.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        let long = |text: &String| text.is_empty() || text.len() > MAX_VALUE_BYTES;
        if self.recipe_id.as_ref().is_some_and(long)
            || self.values.len() > MAX_VALUES
            || self
                .values
                .iter()
                .any(|(name, value)| long(name) || value.len() > MAX_VALUE_BYTES)
        {
            return Err(ProtocolError::InvalidJob(
                "name a Recipe and at most 32 short values",
            ));
        }
        if self.gpu_memory_bytes == Some(0) {
            return Err(ProtocolError::InvalidJob(
                "GPU memory is more than zero, or left out",
            ));
        }
        Ok(())
    }
}

/// Where the hand-over is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MachineUseState {
    /// The queue starts nothing, and the GPU is being cleared.
    Clearing,
    /// The owner has the Machine.
    Yours,
    /// The model is being ended; then the queue goes on.
    GivingBack,
}

/// The owner has, or is getting, this Machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct MachineUse {
    /// Where the hand-over is.
    pub state: MachineUseState,
    /// Since when it is there.
    pub since: Timestamp,
    /// The Job that was paused for this and goes on afterwards.
    #[serde(default)]
    pub job_id: Option<JobId>,
    /// The Session the owner's model runs in.
    #[serde(default)]
    pub model: Option<SessionId>,
    /// When Sentinal began to start the model.
    #[serde(default)]
    pub model_started_at: Option<Timestamp>,
    /// When the model was told to stop.
    #[serde(default)]
    pub signalled_at: Option<Timestamp>,
    /// Since when the GPU does nothing.
    #[serde(default)]
    pub idle_since: Option<Timestamp>,
    /// When the owner was reminded that the Machine is still theirs.
    #[serde(default)]
    pub reminded_at: Option<Timestamp>,
    /// Nothing is asked again before this time.
    #[serde(default)]
    pub wait_until: Option<Timestamp>,
    /// What the owner should know.
    #[serde(default)]
    pub notes: Vec<String>,
    /// About the model; a question about a Job is with the Job.
    #[serde(default)]
    pub question: Option<JobQuestion>,
}

impl MachineUse {
    /// The owner has just asked for the Machine.
    pub fn new(now: Timestamp) -> Self {
        MachineUse {
            state: MachineUseState::Clearing,
            since: now,
            job_id: None,
            model: None,
            model_started_at: None,
            signalled_at: None,
            idle_since: None,
            reminded_at: None,
            wait_until: None,
            notes: Vec::new(),
            question: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_bounded_and_nothing_chosen_is_fine() {
        assert!(MachineUseSettings::default().validate().is_ok());
        let long = "x".repeat(MAX_VALUE_BYTES + 1);
        for broken in [
            MachineUseSettings {
                recipe_id: Some(String::new()),
                ..MachineUseSettings::default()
            },
            MachineUseSettings {
                values: BTreeMap::from([("model".into(), long)]),
                ..MachineUseSettings::default()
            },
            MachineUseSettings {
                gpu_memory_bytes: Some(0),
                ..MachineUseSettings::default()
            },
        ] {
            assert!(broken.validate().is_err(), "{broken:?}");
        }
    }
}
