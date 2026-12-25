//! Jobs with a fake terminal, clock, GPU and process list (J2).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use daemon::{
    audit::{AuditLog, InputSource},
    jobs::{room::Memory, JobError, JobHost, Jobs},
    link_audit::LinkAudit,
    pty::FakePty,
    session_manager::{SessionManager, SessionManagerConfig},
};
use protocol::{
    CodeVersion, GpuHolder, GpuUse, Job, JobId, JobSpec, JobState, MachineId, SessionId,
    SessionState, Timestamp,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, Mutex,
    },
};
use store::Store;

const GB: u64 = 1 << 30;

struct Setup {
    host: JobHost,
    jobs: Jobs,
    sessions: SessionManager,
    fake: Arc<FakePty>,
    store: Arc<Store>,
    dir: PathBuf,
    now: Arc<AtomicI64>,
    left: Arc<Mutex<Vec<String>>>,
    used: Arc<Mutex<u64>>,
}

impl Drop for Setup {
    /// The runtime waits for every PTY reader, so no fake shell may outlive its test.
    fn drop(&mut self) {
        for session in self.store.sessions().unwrap_or_default() {
            let _ = self.fake.exit(session.id, 0);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn setup(name: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("sentinal-jobs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let fake = Arc::new(FakePty::new());
    let now = Arc::new(AtomicI64::new(1_000));
    let clock_now = now.clone();
    let clock = Arc::new(move || Timestamp(clock_now.load(Ordering::SeqCst)));
    let sessions = SessionManager::with_store(
        fake.clone(),
        SessionManagerConfig {
            machine_id: MachineId("m".into()),
            data_dir: dir.join("data"),
            scrollback_lines: 100,
            clock: clock.clone(),
        },
        AuditLog::new(&dir),
        store.clone(),
    )
    .unwrap();
    let left = Arc::new(Mutex::new(Vec::new()));
    let used = Arc::new(Mutex::new(0));
    let (host_left, host_used) = (left.clone(), used.clone());
    let host = JobHost {
        clock,
        shell: "/bin/zsh".into(),
        home: dir.clone(),
        search_path: Arc::new(|| Some("/bin:/usr/bin".into())),
        memory: Arc::new(move || {
            let used = *host_used.lock().unwrap();
            Memory {
                gpus: vec![GpuUse {
                    index: 0,
                    vram_used_bytes: used,
                    vram_total_bytes: 24 * GB,
                    holders: vec![GpuHolder {
                        pid: 7,
                        name: Some("llama-server".into()),
                        command: None,
                        mem_bytes: Some(used),
                        session_id: None,
                    }],
                    unexplained_bytes: Some(0),
                }],
                ..Memory::default()
            }
        }),
        free_disk: Arc::new(|_| Some(500 * GB)),
        leftovers: Arc::new(move |_, _| host_left.lock().unwrap().clone()),
    };
    Setup {
        host: host.clone(),
        jobs: Jobs::new(
            store.clone(),
            sessions.clone(),
            host.clone(),
            LinkAudit::new(&dir, "job-audit.jsonl"),
        ),
        sessions,
        fake,
        store,
        dir,
        now,
        left,
        used,
    }
}

fn owner() -> InputSource {
    InputSource::address("127.0.0.1:9")
}

fn spec(name: &str) -> JobSpec {
    JobSpec {
        name: name.into(),
        cwd: "~/work".into(),
        command: "ls --private-flag | cat".into(),
        inputs: Vec::new(),
        after: Vec::new(),
        gpu_memory_bytes: None,
        proof: None,
    }
}

impl Setup {
    /// The Jobs as a daemon started now sees them.
    fn jobs_again(&self) -> Jobs {
        Jobs::new(
            self.store.clone(),
            self.sessions.clone(),
            self.host.clone(),
            LinkAudit::new(&self.dir, "job-audit.jsonl"),
        )
    }

    async fn add(&self, spec: JobSpec) -> JobId {
        self.jobs.add(spec, &owner()).await.unwrap();
        self.store.jobs().unwrap().last().unwrap().id
    }

    fn shown(&self, id: JobId) -> Job {
        let list = self.jobs.list().unwrap();
        list.into_iter().find(|job| job.id == id).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let list = self.jobs.list().unwrap();
        list.into_iter().map(|job| job.spec.name).collect()
    }

    /// Press start; the shell has not begun the command yet.
    async fn press_start(&self, id: JobId) -> SessionId {
        self.jobs.start(id, &owner()).await.unwrap();
        assert_eq!(self.shown(id).state, JobState::Starting);
        self.shown(id).session_id.unwrap()
    }

    /// Start, and the shell's hook reports that the command began.
    async fn start(&self, id: JobId) -> SessionId {
        let session = self.press_start(id).await;
        let request = self.fake.spawn_request(session).unwrap();
        let (_, nonce) = request
            .env
            .iter()
            .find(|(key, _)| key == "SENTINAL_OSC_NONCE")
            .unwrap();
        let marks =
            format!("\x1b]7420;cmd=bHM=;sentinal={nonce}\x07\x1b]133;B;sentinal={nonce}\x07");
        self.fake.output(session, marks.as_bytes()).unwrap();
        for _ in 0..200 {
            if self
                .sessions
                .session(session)
                .unwrap()
                .current_command
                .is_some()
            {
                self.jobs.tick().await.unwrap();
                assert_eq!(self.shown(id).state, JobState::Running);
                return session;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the command did not begin");
    }

    /// The command ends with `code`; then the queue looks.
    async fn end(&self, session: SessionId, code: i32) {
        self.fake.exit(session, code).unwrap();
        self.sessions_end(session).await;
        self.jobs.tick().await.unwrap();
    }

    async fn sessions_end(&self, session: SessionId) {
        for _ in 0..200 {
            if self.sessions.session(session).unwrap().state.is_finished() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the Session did not end");
    }
}

#[tokio::test]
async fn a_job_waits_until_the_owner_starts_it_and_is_done_when_it_exits_with_0() {
    let s = setup("life");
    let id = s.add(spec("train")).await;
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Queued);
    assert!(s.sessions.list().unwrap().is_empty(), "nothing started it");

    let session = s.start(id).await;
    let started = s.sessions.session(session).unwrap();
    assert_eq!(started.title.as_deref(), Some("train"));
    assert_eq!(started.cwd, s.dir.join("work").display().to_string());
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Running);

    s.now.store(61_000, Ordering::SeqCst);
    s.end(session, 0).await;
    let done = s.shown(id);
    assert_eq!((done.state, done.exit_code), (JobState::Done, Some(0)));
    assert_eq!(
        (done.started_at, done.ended_at),
        (Some(Timestamp(1_000)), Some(Timestamp(61_000)))
    );
    let again = s.add(spec("train again")).await;
    assert_eq!(s.shown(again).usual_ms, Some(60_000));
    s.start(again).await;
    assert_eq!(s.shown(again).usual_ms, Some(60_000), "also while it runs");
}

#[tokio::test]
async fn any_other_end_is_a_failure_with_its_reason() {
    let s = setup("fail");
    let crash = s.add(spec("crash")).await;
    let session = s.start(crash).await;
    s.end(session, 3).await;
    let failed = s.shown(crash);
    assert_eq!(
        (failed.state, failed.exit_code),
        (JobState::Failed, Some(3))
    );
    assert_eq!(failed.reasons, ["It exited with code 3."]);

    let ended = s.add(spec("ended by hand")).await;
    let session = s.start(ended).await;
    s.sessions.kill(session).unwrap();
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(ended).state, JobState::Failed);
    assert_eq!(
        s.shown(ended).reasons,
        ["Its terminal ended before the command did."]
    );
}

#[tokio::test]
async fn a_job_is_not_done_while_a_process_it_started_still_runs() {
    let s = setup("left");
    let id = s.add(spec("train")).await;
    let session = s.start(id).await;
    *s.left.lock().unwrap() = vec!["python (PID 12)".into()];
    s.end(session, 0).await;
    let finishing = s.shown(id);
    assert_eq!(finishing.state, JobState::Finishing);
    assert_eq!(finishing.reasons, ["Still running: python (PID 12)."]);
    s.left.lock().unwrap().clear();
    s.jobs.tick().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Done);
}

#[tokio::test]
async fn the_proof_file_decides_whether_a_clean_exit_counts() {
    let s = setup("proof");
    let with_proof = |name: &str| JobSpec {
        proof: Some("model.bin".into()),
        ..spec(name)
    };
    let missing = s.add(with_proof("missing")).await;
    let session = s.start(missing).await;
    s.end(session, 0).await;
    assert_eq!(s.shown(missing).state, JobState::Failed);
    assert_eq!(
        s.shown(missing).reasons,
        ["It exited with 0, but model.bin is not there."]
    );

    std::fs::write(s.dir.join("work/model.bin"), "x").unwrap();
    let made = s.add(with_proof("made")).await;
    let session = s.start(made).await;
    s.end(session, 0).await;
    assert_eq!(
        (s.shown(made).state, s.shown(made).notes),
        (JobState::Done, vec![])
    );

    s.now.store(i64::MAX / 2, Ordering::SeqCst);
    let old = s.add(with_proof("old file")).await;
    let session = s.start(old).await;
    s.end(session, 0).await;
    assert_eq!(s.shown(old).state, JobState::Done);
    assert_eq!(
        s.shown(old).notes,
        ["model.bin is older than this Job's start."]
    );
}

#[tokio::test]
async fn one_job_runs_at_a_time_even_when_two_starts_race() {
    let s = setup("race");
    let first = s.add(spec("first")).await;
    let second = s.add(spec("second")).await;
    let by = owner();
    let (a, b, c) = tokio::join!(
        s.jobs.start(first, &by),
        s.jobs.start(first, &by),
        s.jobs.start(second, &by)
    );
    assert_eq!([&a, &b, &c].iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(s.sessions.list().unwrap().len(), 1);
    let refused = s.jobs.start(second, &by).await.unwrap_err().to_string();
    assert!(refused.contains("\"first\" is still running"), "{refused}");
}

#[tokio::test]
async fn a_job_starts_only_when_its_gpu_memory_is_free() {
    let s = setup("gpu");
    let id = s
        .add(JobSpec {
            gpu_memory_bytes: Some(20 * GB),
            ..spec("train")
        })
        .await;
    *s.used.lock().unwrap() = 14 * GB;
    let waiting = s.shown(id);
    assert_eq!(waiting.state, JobState::Queued, "a busy GPU is not a fault");
    assert!(waiting.reasons[0].contains("llama-server (PID 7) holds 14 GB"));
    assert!(matches!(
        s.jobs.start(id, &owner()).await,
        Err(JobError::NotReady(_))
    ));
    assert!(s.sessions.list().unwrap().is_empty());
    *s.used.lock().unwrap() = 0;
    assert!(s.shown(id).reasons.is_empty());
    s.start(id).await;
}

#[tokio::test]
async fn a_problem_blocks_a_job_until_it_is_put_right() {
    let s = setup("blocked");
    let id = s
        .add(JobSpec {
            inputs: vec!["data".into()],
            ..spec("train")
        })
        .await;
    assert_eq!(s.shown(id).state, JobState::Blocked);
    assert_eq!(s.shown(id).reasons, ["Input not found: data"]);
    assert!(s.jobs.start(id, &owner()).await.is_err());
    std::fs::write(s.dir.join("work/data"), "x").unwrap();
    s.jobs.check_all().await.unwrap();
    assert_eq!(s.shown(id).state, JobState::Queued);
    std::fs::remove_file(s.dir.join("work/data")).unwrap();
    assert!(
        s.jobs.start(id, &owner()).await.is_err(),
        "checked again at the start"
    );
    assert_eq!(s.shown(id).state, JobState::Blocked);
}

#[tokio::test]
async fn changed_code_holds_a_job_until_the_owner_accepts_it() {
    let s = setup("code");
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(s.dir.join("work"))
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}");
    };
    git(&["init"]);
    std::fs::write(s.dir.join("work/train.py"), "1").unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "one"]);
    let id = s.add(spec("train")).await;
    let added: CodeVersion = s.shown(id).code.unwrap();
    std::fs::write(s.dir.join("work/train.py"), "2").unwrap();

    let refused = s.jobs.start(id, &owner()).await.unwrap_err().to_string();
    assert!(
        refused.contains("is now") && refused.contains("uncommitted"),
        "{refused}"
    );
    let held = s.shown(id);
    assert_eq!((held.state, held.needs_accept), (JobState::Blocked, true));
    assert_eq!(
        held.code,
        Some(added),
        "the Job keeps the code it was added with"
    );

    s.jobs.accept(id, &owner()).await.unwrap();
    let accepted = s.shown(id);
    assert_eq!(
        (accepted.state, accepted.needs_accept),
        (JobState::Queued, false)
    );
    assert!(accepted.code.unwrap().dirty);
    s.start(id).await;
}

#[tokio::test]
async fn a_job_waits_for_the_ones_before_it_and_a_failed_one_blocks_it() {
    let s = setup("after");
    let data = s.add(spec("data")).await;
    let after = |name: &str| JobSpec {
        after: vec![data],
        ..spec(name)
    };
    let train = s.add(after("train")).await;
    assert_eq!(s.shown(train).reasons, ["Waits for \"data\"."]);
    assert!(s.jobs.start(train, &owner()).await.is_err());
    let session = s.start(data).await;
    s.end(session, 1).await;
    let blocked = s.shown(train);
    assert_eq!(
        (blocked.state, blocked.needs_accept),
        (JobState::Blocked, true)
    );
    assert_eq!(blocked.reasons, ["\"data\", which goes first, failed."]);
    assert!(s.jobs.start(train, &owner()).await.is_err());
    assert!(matches!(
        s.jobs.remove(data, &owner()).await,
        Err(JobError::Needed { .. })
    ));
    s.jobs.accept(train, &owner()).await.unwrap();
    assert_eq!(s.shown(train).state, JobState::Queued);
    s.jobs.remove(data, &owner()).await.unwrap();
    s.start(train).await;
    assert!(matches!(
        s.jobs.add(after("late"), &owner()).await,
        Err(JobError::Unknown(id)) if id == data
    ));
}

#[tokio::test]
async fn a_job_keeps_waiting_for_one_this_version_cannot_read() {
    let s = setup("unreadable");
    let data = s.add(spec("data")).await;
    let train = s
        .add(JobSpec {
            after: vec![data],
            ..spec("train")
        })
        .await;
    // The store leaves out a Job a newer release wrote, so it is missing here.
    s.store.delete_job(data).unwrap();
    let waits = ["Waits for Job 1, which this version of Sentinal cannot read."];
    assert_eq!(s.shown(train).reasons, waits);
    assert!(s.jobs.start(train, &owner()).await.is_err());
    s.jobs.accept(train, &owner()).await.unwrap();
    assert_eq!(
        s.shown(train).reasons,
        waits,
        "accepting does not forget it"
    );
}

#[tokio::test]
async fn the_owner_orders_cancels_and_removes() {
    let s = setup("order");
    let a = s.add(spec("a")).await;
    let b = s.add(spec("b")).await;
    let c = s.add(spec("c")).await;
    s.jobs.move_before(c, Some(a)).await.unwrap();
    assert_eq!(s.names(), ["c", "a", "b"]);
    s.jobs.move_before(a, None).await.unwrap();
    assert_eq!(s.names(), ["c", "b", "a"]);
    s.jobs.move_before(a, Some(a)).await.unwrap();

    let session = s.start(b).await;
    assert_eq!(s.names(), ["b", "c", "a"], "the running one comes first");
    assert!(matches!(
        s.jobs.move_before(b, None).await,
        Err(JobError::Started(_))
    ));
    assert!(matches!(
        s.jobs.remove(b, &owner()).await,
        Err(JobError::NotOver(_))
    ));
    s.jobs.cancel(b, &owner()).await.unwrap();
    assert_eq!(s.shown(b).state, JobState::Cancelled);
    assert_eq!(
        s.sessions.session(session).unwrap().state,
        SessionState::Interrupted
    );
    s.jobs.tick().await.unwrap();
    assert_eq!(
        s.shown(b).state,
        JobState::Cancelled,
        "its end changes nothing"
    );
    assert!(matches!(
        s.jobs.cancel(b, &owner()).await,
        Err(JobError::Over(_))
    ));

    s.jobs.cancel(c, &owner()).await.unwrap();
    s.jobs.remove(b, &owner()).await.unwrap();
    assert_eq!(s.names(), ["a", "c"]);
    assert_eq!(s.sessions.list().unwrap().len(), 1, "its Session stays");
    assert!(matches!(
        s.jobs.start(b, &owner()).await,
        Err(JobError::Unknown(_))
    ));
}

#[tokio::test]
async fn a_start_the_daemon_did_not_finish_is_held_and_never_repeated() {
    let s = setup("crash");
    let id = s.add(spec("train")).await;
    let mut cut_short = s.store.job(id).unwrap().unwrap();
    cut_short.state = JobState::Starting;
    cut_short.started_at = Some(Timestamp(5));
    s.store.update_job(&cut_short).unwrap();

    s.jobs.recover().unwrap();
    s.jobs.tick().await.unwrap();
    s.jobs.check_all().await.unwrap();
    let held = s.shown(id);
    assert_eq!((held.state, held.needs_accept), (JobState::Blocked, true));
    assert!(held.reasons[0].contains("may have run"));
    assert!(s.jobs.start(id, &owner()).await.is_err());
    s.jobs.accept(id, &owner()).await.unwrap();
    s.start(id).await;
}

#[tokio::test]
async fn a_job_whose_command_was_never_typed_is_held_after_a_restart() {
    let s = setup("untyped");
    let id = s.add(spec("train")).await;
    let session = s.press_start(id).await;
    s.now.fetch_add(60_000, Ordering::SeqCst);
    s.jobs.tick().await.unwrap();
    assert_eq!(
        s.shown(id).state,
        JobState::Starting,
        "a slow shell may take its time"
    );

    // A new daemon has the terminal back, but not the line to type into it.
    let restarted = s.jobs_again();
    restarted.recover().unwrap();
    restarted.tick().await.unwrap();
    assert_eq!(
        s.shown(id).state,
        JobState::Starting,
        "its report may still arrive"
    );
    s.now.fetch_add(10_000, Ordering::SeqCst);
    restarted.tick().await.unwrap();
    let held = s.shown(id);
    assert_eq!((held.state, held.needs_accept), (JobState::Blocked, true));
    assert_eq!(held.session_id, None);
    assert!(s.sessions.session(session).unwrap().state.is_finished());
}

#[tokio::test]
async fn a_running_job_whose_session_is_only_in_the_store_is_caught_up() {
    let s = setup("restart");
    let id = s.add(spec("train")).await;
    let session = s.start(id).await;
    let after_restart = SessionManager::new(
        Arc::new(FakePty::new()),
        SessionManagerConfig {
            machine_id: MachineId("m".into()),
            data_dir: s.dir.join("data"),
            scrollback_lines: 100,
            clock: Arc::new(|| Timestamp(9_000)),
        },
        AuditLog::new(&s.dir),
    );
    s.store
        .interrupt_orphaned_sessions(Timestamp(9_000))
        .unwrap();
    let jobs = Jobs::new(
        s.store.clone(),
        after_restart,
        JobHost::system(
            Arc::new(|| Timestamp(9_000)),
            daemon::insights::MachineInsights::new(
                daemon::insights::HostFacts::detect("127.0.0.1:1".into(), Timestamp(1)),
                None,
            ),
            "/nowhere.sock".into(),
        ),
        LinkAudit::new(&s.dir, "job-audit.jsonl"),
    );
    jobs.recover().unwrap();
    jobs.tick().await.unwrap();
    let job = s.store.job(id).unwrap().unwrap();
    assert_eq!(
        (job.state, job.session_id),
        (JobState::Failed, Some(session))
    );
}

#[tokio::test]
async fn every_change_is_audited_without_the_command() {
    let s = setup("audit");
    let id = s.add(spec("train")).await;
    let session = s.start(id).await;
    s.end(session, 0).await;
    s.jobs.remove(id, &owner()).await.unwrap();
    let text = std::fs::read_to_string(s.dir.join("job-audit.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let kinds: Vec<_> = lines
        .iter()
        .map(|line| line["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["ADDED", "STARTED", "DONE", "REMOVED"]);
    assert_eq!(lines[1]["client_addr"], "127.0.0.1:9");
    assert!(lines[2].get("client_addr").is_none(), "the Job's own end");
    assert!(!text.contains("private-flag"));
}
