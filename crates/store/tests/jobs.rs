//! Stored Jobs keep their order and identity.

#![allow(clippy::unwrap_used)]

use protocol::{
    Event, EventId, EventKind, Job, JobId, JobList, JobListEnd, JobListEndReason, JobProgress,
    JobSpec, JobState, ListedJob, MachineUse, MachineUseSettings, SessionId, Timestamp,
};
use store::Store;

fn job(name: &str) -> Job {
    Job {
        id: JobId(0),
        spec: JobSpec {
            name: name.into(),
            cwd: "/work".into(),
            command: "true".into(),
            ..JobSpec::default()
        },
        state: JobState::Queued,
        ..Job::new(JobSpec::default(), Timestamp(1))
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

#[test]
fn a_machine_use_and_its_settings_are_kept_apart() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.machine_use().unwrap(), Default::default());
    let in_use = MachineUse::new(Timestamp(5));
    store.set_machine_use(Some(&in_use)).unwrap();
    let settings = MachineUseSettings {
        recipe_id: Some("coder".into()),
        ..MachineUseSettings::default()
    };
    store.set_machine_use_settings(&settings).unwrap();
    assert_eq!(
        store.machine_use().unwrap(),
        (settings.clone(), Some(in_use))
    );
    store.set_machine_use(None).unwrap();
    assert_eq!(store.machine_use().unwrap(), (settings, None));
}

#[test]
fn the_last_count_of_a_session_is_its_own_newest_one() {
    let store = Store::open_in_memory().unwrap();
    let count = |id, session, current| Event {
        id: EventId(id),
        session_id: SessionId(session),
        command_id: None,
        at: Timestamp(1),
        kind: EventKind::ProgressUpdated {
            current,
            total: Some(100),
            unit: "step".into(),
        },
    };
    assert_eq!(store.last_progress(SessionId(1)).unwrap(), None);
    for event in [count(1, 1, 10), count(2, 1, 20), count(3, 2, 99)] {
        store.insert_event(&event).unwrap();
    }
    assert_eq!(
        store.last_progress(SessionId(1)).unwrap(),
        Some(JobProgress {
            current: 20,
            unit: "step".into()
        })
    );
}

#[test]
fn the_times_of_messages_and_what_was_said_are_kept_apart() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.job_messages().unwrap(), Default::default());
    let said = store::JobsSaid {
        evening: Some(Timestamp(5)),
        asked: vec![(0, 9)],
        ..Default::default()
    };
    store.set_jobs_said(&said).unwrap();
    let times = protocol::JobMessages {
        morning: None,
        ..Default::default()
    };
    store.set_job_messages(&times).unwrap();
    assert_eq!(store.job_messages().unwrap(), (times, said.clone()));
    store.set_jobs_said(&Default::default()).unwrap();
    assert_eq!(store.job_messages().unwrap().0, times);
}

#[test]
fn only_a_session_of_an_approved_list_is_a_listed_job() {
    let store = Store::open_in_memory().unwrap();
    let mut job = store
        .insert_job(&Job::new(Default::default(), Timestamp(1)))
        .unwrap();
    job.session_id = Some(SessionId(4));
    store.update_job(&job).unwrap();
    assert_eq!(store.listed_job_of(SessionId(4)).unwrap(), None);
    job.list_id = Some(1);
    store.update_job(&job).unwrap();
    assert_eq!(store.listed_job_of(SessionId(4)).unwrap(), Some(job));
    assert_eq!(store.listed_job_of(SessionId(5)).unwrap(), None);
}
