//! Stored Jobs keep their order and identity.

#![allow(clippy::unwrap_used)]

use protocol::{Job, JobId, JobSpec, JobState, Timestamp};
use store::Store;

fn job(name: &str) -> Job {
    Job {
        id: JobId(0),
        spec: JobSpec {
            name: name.into(),
            cwd: "/work".into(),
            command: "true".into(),
            inputs: Vec::new(),
            after: Vec::new(),
            gpu_memory_bytes: None,
            proof: None,
        },
        state: JobState::Queued,
        reasons: Vec::new(),
        notes: Vec::new(),
        code: None,
        needs_accept: false,
        session_id: None,
        exit_code: None,
        added_at: Timestamp(1),
        started_at: None,
        ended_at: None,
        usual_ms: None,
    }
}

fn names(store: &Store) -> Vec<String> {
    let jobs = store.jobs().unwrap();
    jobs.into_iter().map(|job| job.spec.name).collect()
}

#[test]
fn jobs_keep_the_owners_order_and_never_reuse_an_id() {
    let store = Store::open_in_memory().unwrap();
    let ids: Vec<JobId> = ["a", "b", "c"]
        .iter()
        .map(|name| store.insert_job(&job(name)).unwrap().id)
        .collect();
    store.order_jobs(&[ids[2], ids[0], ids[1]]).unwrap();
    assert_eq!(names(&store), ["c", "a", "b"]);
    store.delete_job(ids[2]).unwrap();
    let next = store.insert_job(&job("d")).unwrap();
    assert!(next.id > ids[2]);
    assert_eq!(names(&store), ["a", "b", "d"]);
    assert_eq!(store.job(next.id).unwrap(), Some(next));
}

#[test]
fn only_a_started_job_counts_as_active() {
    let store = Store::open_in_memory().unwrap();
    let mut stored = store.insert_job(&job("a")).unwrap();
    for state in JobState::ALL {
        stored.state = state;
        store.update_job(&stored).unwrap();
        assert_eq!(
            store.has_active_job().unwrap(),
            state.is_active(),
            "{state:?}"
        );
    }
}

#[test]
fn changing_a_job_that_is_gone_says_so_and_leaves_the_order() {
    let store = Store::open_in_memory().unwrap();
    let a = store.insert_job(&job("a")).unwrap().id;
    let b = store.insert_job(&job("b")).unwrap().id;
    assert!(store.order_jobs(&[b, JobId(99), a]).is_err());
    assert_eq!(names(&store), ["a", "b"]);
    assert!(store.delete_job(JobId(99)).is_err());
    assert_eq!(store.job(JobId(99)).unwrap(), None);
}
