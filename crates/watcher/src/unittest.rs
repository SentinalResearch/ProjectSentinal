//! Python `unittest` results (and Django's `manage.py test`, which prints the
//! same summary): `Ran N tests in …` followed by `OK` / `OK (skipped=…)` or
//! `FAILED (failures=…, errors=…, skipped=…)`.
//!
//! Failed is failures + errors + unexpected successes; passed is what ran
//! minus failed, skipped and expected failures. Reported like pytest: progress
//! in `test` units and an error when any failed. Terminal text is data.

use crate::{AdapterState, Observation, ObservationKind, WatcherAdapter};
use protocol::{Command, EventKind};

/// Counts from the last finished `unittest` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnittestState {
    /// Tests that ran, from `Ran N tests`.
    pub ran: Option<u64>,
    /// Passed, once the run's verdict line has been read.
    pub passed: Option<u64>,
    /// Failures, errors and unexpected successes.
    pub failed: Option<u64>,
    /// Skipped tests.
    pub skipped: Option<u64>,
}

/// Adapter for `unittest` Commands.
pub struct UnittestAdapter {
    state: UnittestState,
}

impl UnittestAdapter {
    pub(crate) fn new() -> Self {
        UnittestAdapter {
            state: UnittestState::default(),
        }
    }
}

/// `python -m unittest`, `manage.py test`, or a Python script named like a
/// test (`tests.py`, `test_x.py`, `unittest_demo.py`); never pytest.
fn is_unittest(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    if lower.contains("pytest") || !lower.contains("python") {
        return false;
    }
    lower.contains("unittest")
        || lower.contains("manage.py test")
        || lower.split_whitespace().any(|word| {
            let name = word.rsplit('/').next().unwrap_or(word);
            name.ends_with(".py") && name.contains("test")
        })
}

/// `Ran 141 tests in 0.412s` → 141.
fn ran(line: &str) -> Option<u64> {
    let rest = line.trim().strip_prefix("Ran ")?;
    let (number, rest) = rest.split_once(' ')?;
    if !(rest.starts_with("tests in ") || rest.starts_with("test in ")) {
        return None;
    }
    number.parse().ok()
}

/// `OK`, `OK (skipped=3)`, `FAILED (failures=1, errors=2)` → (failed, skipped, expected failures).
fn verdict(line: &str) -> Option<(u64, u64, u64)> {
    let line = line.trim();
    let details = if line == "OK" || line == "FAILED" {
        ""
    } else {
        line.strip_prefix("OK (")
            .or_else(|| line.strip_prefix("FAILED ("))?
            .strip_suffix(')')?
    };
    let (mut failed, mut skipped, mut expected) = (0u64, 0u64, 0u64);
    for part in details
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let (key, value) = part.split_once('=')?;
        let value: u64 = value.trim().parse().ok()?;
        match key.trim() {
            "failures" | "errors" | "unexpected successes" => {
                failed = failed.saturating_add(value);
            }
            "skipped" => skipped = value,
            "expected failures" => expected = value,
            _ => return None,
        }
    }
    Some((failed, skipped, expected))
}

impl WatcherAdapter for UnittestAdapter {
    fn name(&self) -> &'static str {
        "unittest"
    }

    fn matches(&self, command: &Command) -> bool {
        is_unittest(&command.text)
    }

    fn observe(&mut self, observation: &Observation) -> Vec<EventKind> {
        let ObservationKind::OutputLine(line) = &observation.kind else {
            return Vec::new();
        };
        if let Some(count) = ran(line) {
            self.state = UnittestState {
                ran: Some(count),
                ..UnittestState::default()
            };
            return Vec::new();
        }
        let (Some(total), None) = (self.state.ran, self.state.passed) else {
            return Vec::new();
        };
        let Some((failed, skipped, expected)) = verdict(line) else {
            return Vec::new();
        };
        let passed = total
            .saturating_sub(failed)
            .saturating_sub(skipped)
            .saturating_sub(expected);
        self.state.passed = Some(passed);
        self.state.failed = Some(failed);
        self.state.skipped = Some(skipped);
        let mut events = vec![EventKind::ProgressUpdated {
            current: total,
            total: Some(total),
            unit: "test".into(),
        }];
        if failed > 0 {
            events.push(EventKind::ErrorDetected {
                message: format!("unittest: {failed} failed, {passed} passed"),
            });
        }
        events
    }

    fn state(&self) -> AdapterState {
        AdapterState::Unittest(self.state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_lines() {
        assert_eq!(verdict("OK"), Some((0, 0, 0)));
        assert_eq!(verdict("OK (skipped=3)"), Some((0, 3, 0)));
        assert_eq!(
            verdict("FAILED (failures=1, errors=2, unexpected successes=1)"),
            Some((4, 0, 0))
        );
        assert_eq!(verdict("OK (expected failures=2)"), Some((0, 0, 2)));
        assert_eq!(verdict("OK computer"), None);
        assert_eq!(verdict("FAILED (reasons=1)"), None);
    }

    #[test]
    fn ran_lines() {
        assert_eq!(ran("Ran 141 tests in 0.412s"), Some(141));
        assert_eq!(ran("Ran 1 test in 0.001s"), Some(1));
        assert_eq!(ran("Ran out of memory"), None);
    }
}
