//! Why a Command failed is kept with it, and earlier successes can be found (6.6).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::{
    ChangedOption, Command, CommandFailure, CommandId, FailureReason, FailureSource, MachineId,
    Session, SessionId, SessionState, Timestamp,
};
use store::Store;

fn store() -> Store {
    let store = Store::open_in_memory().unwrap();
    let mut session = Session::new(
        SessionId(1),
        MachineId("test-machine".into()),
        "/bin/sh",
        "/work",
        Timestamp(1),
    );
    session
        .transition(SessionState::Idle, Timestamp(2))
        .unwrap();
    store.insert_session(&session).unwrap();
    store
}

fn ended(store: &Store, id: u64, text: &str, cwd: &str, exit: i32) -> Command {
    let mut command = Command::start(
        CommandId(id),
        SessionId(1),
        MachineId("test-machine".into()),
        text,
        cwd,
        Timestamp(100),
    );
    store.insert_command(&command).unwrap();
    command.finish(exit, Timestamp(200)).unwrap();
    store.finish_command(&command).unwrap();
    command
}

#[test]
fn a_failure_is_saved_with_its_command_and_read_back_everywhere() {
    let store = store();
    let mut command = ended(&store, 1, "python train.py --lr 3", "/work", 1);
    assert_eq!(store.command(CommandId(1)).unwrap().unwrap().failure, None);
    command.failure = Some(CommandFailure {
        reason: FailureReason::OutOfGpuMemory,
        source: FailureSource::Rule,
        proof: Some("CUDA out of memory".into()),
        memory_percent: None,
        changed: vec![ChangedOption {
            option: "--lr".into(),
            now: Some("3".into()),
            before: None,
        }],
    });
    store.finish_command(&command).unwrap();

    assert_eq!(
        store.command(CommandId(1)).unwrap().as_ref(),
        Some(&command)
    );
    assert_eq!(store.history(None, 5).unwrap(), vec![command.clone()]);
    assert_eq!(store.search_commands("train", 5).unwrap(), vec![command]);
    assert!(store.command(CommandId(99)).unwrap().is_none());
}

#[test]
fn successes_are_the_same_folder_only_older_and_newest_first() {
    let store = store();
    ended(&store, 1, "make a", "/work", 0);
    ended(&store, 2, "make b", "/other", 0);
    ended(&store, 3, "make c", "/work", 2);
    ended(&store, 4, "make d", "/work", 0);
    ended(&store, 5, "make e", "/work", 0);

    assert_eq!(
        store.successes_in("/work", CommandId(5), 10).unwrap(),
        vec!["make d", "make a"]
    );
    assert_eq!(
        store.successes_in("/work", CommandId(5), 1).unwrap(),
        vec!["make d"]
    );
    assert!(store
        .successes_in("/nowhere", CommandId(5), 10)
        .unwrap()
        .is_empty());
}
