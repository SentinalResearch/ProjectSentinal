//! X17: the store reports which stored Sessions were written.

#![allow(clippy::unwrap_used)]

use protocol::{MachineId, Session, SessionId, Timestamp};
use store::{Store, StoredSessionChanges};

fn session(id: u64) -> Session {
    Session::new(
        SessionId(id),
        MachineId("m".into()),
        "/bin/sh",
        "/",
        Timestamp(1),
    )
}

fn ids(changes: &StoredSessionChanges) -> (Vec<u64>, Vec<u64>, bool) {
    match changes {
        StoredSessionChanges::Everything(all) => {
            (all.iter().map(|s| s.id.0).collect(), vec![], true)
        }
        StoredSessionChanges::Some { changed, removed } => (
            changed.iter().map(|s| s.id.0).collect(),
            removed.iter().map(|id| id.0).collect(),
            false,
        ),
    }
}

#[test]
fn only_written_sessions_are_reported_after_the_first_look() {
    let store = Store::open_in_memory().unwrap();
    store.insert_session(&session(1)).unwrap();
    store.insert_session(&session(2)).unwrap();
    assert_eq!(
        ids(&store.stored_session_changes().unwrap()),
        (vec![1, 2], vec![], true)
    );
    assert_eq!(
        ids(&store.stored_session_changes().unwrap()),
        (vec![], vec![], false)
    );

    let mut renamed = session(2);
    renamed.title = Some("renamed".into());
    store.update_session(&renamed).unwrap();
    store.insert_session(&session(3)).unwrap();
    store.delete_sessions(&[SessionId(1)]).unwrap();
    assert_eq!(
        ids(&store.stored_session_changes().unwrap()),
        (vec![2, 3], vec![1], false)
    );
    assert_eq!(
        ids(&store.stored_session_changes().unwrap()),
        (vec![], vec![], false)
    );
}

#[test]
fn a_write_from_another_connection_means_reading_everything_again() {
    let path = std::env::temp_dir().join(format!(
        "sentinal-session-changes-{}.db",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let store = Store::open(&path).unwrap();
    store.insert_session(&session(1)).unwrap();
    assert!(ids(&store.stored_session_changes().unwrap()).2);
    assert!(!ids(&store.stored_session_changes().unwrap()).2);

    let other = Store::open(&path).unwrap();
    other.insert_session(&session(2)).unwrap();
    drop(other);
    assert_eq!(
        ids(&store.stored_session_changes().unwrap()),
        (vec![1, 2], vec![], true)
    );
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
