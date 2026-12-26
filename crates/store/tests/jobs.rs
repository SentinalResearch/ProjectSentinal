//! Stored Jobs keep their order and identity.

#![allow(clippy::unwrap_used)]

use protocol::{
    Job, JobId, JobList, JobListEnd, JobListEndReason, JobSpec, JobState, ListedJob, Timestamp,
};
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
            retries: None,
            time_limit_ms: None,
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
        fingerprint: None,
        runs: Vec::new(),
        list_id: None,
        retry_at: None,
        stopping_at: None,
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

#[test]
fn the_newest_approved_list_counts_and_hands_off_is_kept() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.last_job_list().unwrap(), None);
    let list = JobList {
        id: 0,
        jobs: vec![ListedJob {
            job_id: JobId(3),
            fingerprint: "f".into(),
        }],
        approved_at: Timestamp(1),
        ends_at: Timestamp(2),
        ended: None,
    };
    let first = store.insert_job_list(&list).unwrap();
    let mut second = store.insert_job_list(&list).unwrap();
    assert!(second.id > first.id);
    second.ended = Some(JobListEnd {
        at: Timestamp(2),
        reason: JobListEndReason::Time,
    });
    store.update_job_list(&second).unwrap();
    assert_eq!(store.last_job_list().unwrap(), Some(second));

    assert!(!store.jobs_hands_off().unwrap());
    for on in [true, false, true] {
        store.set_jobs_hands_off(on).unwrap();
        assert_eq!(store.jobs_hands_off().unwrap(), on);
    }
}
