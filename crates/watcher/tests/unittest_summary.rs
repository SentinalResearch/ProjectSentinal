#![allow(clippy::unwrap_used)]
//! Python `unittest` results, read exactly: `Ran N tests` then `OK` or
//! `FAILED (…)`. Passed is the arithmetic the screen-reading model gets wrong
//! (it read `Ran 141` and `FAILED (failures=1, skipped=3)` as 140 passed).

use protocol::{Command, CommandId, EventKind, MachineId, SessionId, Timestamp};
use watcher::{AdapterState, EventEngine, Observation};

fn command(text: &str) -> Command {
    Command::start(
        CommandId(1),
        SessionId(1),
        MachineId("machine".into()),
        text,
        "/work",
        Timestamp(0),
    )
}

fn run(command_text: &str, lines: &[&str]) -> (Vec<EventKind>, Option<AdapterState>) {
    let mut engine = EventEngine::new(Some(&command(command_text)), Vec::new());
    let mut events = Vec::new();
    let mut state = None;
    for (index, line) in lines.iter().enumerate() {
        let update = engine.observe(&Observation::output(
            Timestamp(i64::try_from(index).unwrap() * 1_000),
            line,
        ));
        events.extend(update.events);
        state = update.adapter_state;
    }
    (events, state)
}

fn counts(state: Option<AdapterState>) -> (u64, u64, u64) {
    match state {
        Some(AdapterState::Unittest(state)) => (
            state.passed.unwrap(),
            state.failed.unwrap(),
            state.skipped.unwrap(),
        ),
        other => panic!("expected the unittest adapter, got {other:?}"),
    }
}

#[test]
fn failures_and_skips_are_subtracted_from_the_tests_that_ran() {
    let (events, state) = run(
        "python -m unittest",
        &[
            "..F.s",
            "Ran 141 tests in 0.412s",
            "",
            "FAILED (failures=1, skipped=3)",
        ],
    );
    assert_eq!(counts(state), (137, 1, 3));
    assert!(events.contains(&EventKind::ProgressUpdated {
        current: 141,
        total: Some(141),
        unit: "test".into(),
    }));
    assert!(events
        .iter()
        .any(|event| matches!(event, EventKind::ErrorDetected { message } if message.contains("1 failed"))));
}

#[test]
fn errors_count_as_failed_and_expected_failures_are_not_passed() {
    let (_, state) = run(
        "python3 -m unittest discover -s tests",
        &[
            "Ran 20 tests in 1.1s",
            "FAILED (failures=1, errors=2, skipped=1, expected failures=1)",
        ],
    );
    assert_eq!(counts(state), (15, 3, 1));
}

#[test]
fn ok_with_and_without_skips() {
    let (events, state) = run(
        "python manage.py test",
        &["Ran 81 tests in 0.412s", "", "OK (skipped=3)"],
    );
    assert_eq!(counts(state), (78, 0, 3));
    assert!(!events
        .iter()
        .any(|event| matches!(event, EventKind::ErrorDetected { .. })));
    let (_, state) = run("python tests.py", &["Ran 1 test in 0.001s", "OK"]);
    assert_eq!(counts(state), (1, 0, 0));
}

#[test]
fn a_bare_ok_without_a_ran_line_is_not_a_result() {
    let (_, state) = run("python -m unittest", &["OK", "FAILED (failures=2)"]);
    match state {
        Some(AdapterState::Unittest(state)) => assert_eq!(state.passed, None),
        other => panic!("expected the unittest adapter, got {other:?}"),
    }
}

#[test]
fn which_commands_are_unittest() {
    for text in [
        "python -m unittest",
        "python3 unittest_demo.py",
        "python manage.py test accounts",
        "python tests/test_training.py",
    ] {
        let (_, state) = run(text, &["Ran 2 tests in 0.1s", "OK"]);
        assert_eq!(counts(state), (2, 0, 0), "{text}");
    }
    for text in [
        "pytest -q",
        "python -m pytest",
        "python train.py",
        "cargo test",
    ] {
        let (_, state) = run(text, &["Ran 2 tests in 0.1s", "OK"]);
        assert!(
            !matches!(state, Some(AdapterState::Unittest(_))),
            "{text} is not unittest"
        );
    }
}
