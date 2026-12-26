//! When this Machine writes to the owner about its Jobs (J3.3,
//! `docs/JOB_QUEUE_J3_J5_DESIGN.md`).

use crate::ProtocolError;
use serde::{Deserialize, Serialize};

const MINUTES_IN_A_DAY: u16 = 24 * 60;
/// Longest wait before the reminder, in minutes: a week.
const MAX_REMIND: u32 = 7 * 24 * 60;

/// The owner's times. Questions are always sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct JobMessages {
    /// When to say that Jobs wait and no list is approved, in minutes after
    /// midnight on this Machine's clock; `None` for never.
    pub evening: Option<u16>,
    /// When to say what an approved list did; `None` for never.
    pub morning: Option<u16>,
    /// After how many minutes without GPU use to say that the Machine is still
    /// the owner's; `None` for never.
    pub remind_after: Option<u32>,
}

impl Default for JobMessages {
    fn default() -> Self {
        JobMessages {
            evening: Some(21 * 60),
            morning: Some(8 * 60),
            remind_after: Some(2 * 60),
        }
    }
}

impl JobMessages {
    /// Check what the types cannot.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        let no_time = |time: Option<u16>| time.is_some_and(|time| time >= MINUTES_IN_A_DAY);
        if no_time(self.evening) || no_time(self.morning) {
            return Err(ProtocolError::InvalidJob("a time is before 24:00"));
        }
        if self
            .remind_after
            .is_some_and(|minutes| minutes == 0 || minutes > MAX_REMIND)
        {
            return Err(ProtocolError::InvalidJob(
                "the reminder comes after 1 minute to 7 days, or never",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_in_a_day_and_each_message_can_be_off() {
        let usual = JobMessages::default();
        let off = JobMessages {
            evening: None,
            morning: None,
            remind_after: None,
        };
        assert!(usual.validate().is_ok() && off.validate().is_ok());
        for broken in [
            JobMessages {
                evening: Some(1_440),
                ..usual
            },
            JobMessages {
                morning: Some(9_999),
                ..usual
            },
            JobMessages {
                remind_after: Some(0),
                ..usual
            },
        ] {
            assert!(broken.validate().is_err(), "{broken:?}");
        }
    }
}
