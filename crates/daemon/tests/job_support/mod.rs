//! A Machine for Job tests: fake terminals, clock and GPU.

#![allow(clippy::unwrap_used, dead_code)]

use daemon::{
    audit::{AuditLog, InputSource},
    jobs::{room::Memory, JobHost, Jobs, Model, StayAwake, Stop, Tell},
    link_audit::LinkAudit,
    notifications::JobMessage,
    pty::FakePty,
    session_manager::{SessionManager, SessionManagerConfig},
};
use protocol::{
    GpuHolder, GpuUse, Job, JobId, JobProcess, JobSpec, JobState, MachineId, SessionId, Timestamp,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, Mutex,
    },
};
use store::Store;

pub const GB: u64 = 1 << 30;

/// Processes that were frozen or woken together, by PID.
pub type Held = (Tell, Vec<u32>);

pub struct Setup {
    pub host: JobHost,
    pub jobs: Jobs,
    pub sessions: SessionManager,
    pub fake: Arc<FakePty>,
    pub store: Arc<Store>,
    pub dir: PathBuf,
    pub now: Arc<AtomicI64>,
    pub left: Arc<Mutex<Vec<String>>>,
    pub used: Arc<Mutex<u64>>,
    /// How many times this Machine is being kept awake now.
    pub awake: Arc<AtomicI64>,
    /// What Jobs were told, in order.
    pub told: Arc<Mutex<Vec<Stop>>>,
    /// What the next looks at the running processes find, then the last again.
    pub processes: Arc<Mutex<Vec<Vec<JobProcess>>>>,
    /// What processes were frozen or woken, by PID, in order.
    pub held: Arc<Mutex<Vec<Held>>>,
    /// Whether a checkpoint is open for writing.
    pub writes: Arc<Mutex<Option<bool>>>,
    /// Whether the GPU does something.
    pub busy: Arc<Mutex<Option<bool>>>,
    /// The Session that holds the GPU memory in use.
    pub holder: Arc<Mutex<Option<SessionId>>>,
    /// Memory in use on a second GPU, if this Machine has one.
    pub second: Arc<Mutex<Option<u64>>>,
    /// What the owner was told, in order.
    pub messages: Arc<Mutex<Vec<JobMessage>>>,
}

struct AwakeFor(Arc<AtomicI64>);

impl StayAwake for AwakeFor {
    fn holds(&mut self) -> bool {
        true
    }
}

impl Drop for AwakeFor {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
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

pub fn setup(name: &str) -> Setup {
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
    let awake = Arc::new(AtomicI64::new(0));
    let host_awake = awake.clone();
    let told = Arc::new(Mutex::new(Vec::new()));
    let host_told = told.clone();
    let second = Arc::new(Mutex::new(None));
    let host_second = second.clone();
    let processes = Arc::new(Mutex::new(vec![vec![process(100), process(101)]]));
    let host_processes = processes.clone();
    let held = Arc::new(Mutex::new(Vec::new()));
    let host_held = held.clone();
    let writes = Arc::new(Mutex::new(Some(false)));
    let host_writes = writes.clone();
    let busy = Arc::new(Mutex::new(Some(false)));
    let host_busy = busy.clone();
    let holder = Arc::new(Mutex::new(None));
    let host_holder = holder.clone();
    let messages = Arc::new(Mutex::new(Vec::new()));
    let host_messages = messages.clone();
    let host = JobHost {
        clock,
        shell: "/bin/zsh".into(),
        home: dir.clone(),
        search_path: Arc::new(|| Some("/bin:/usr/bin".into())),
        memory: Arc::new(move || {
            let used = *host_used.lock().unwrap();
            let mut gpus = vec![GpuUse {
                index: 0,
                vram_used_bytes: used,
                vram_total_bytes: 24 * GB,
                holders: vec![GpuHolder {
                    pid: 7,
                    name: Some("llama-server".into()),
                    command: None,
                    mem_bytes: Some(used),
                    session_id: *host_holder.lock().unwrap(),
                }],
                unexplained_bytes: Some(0),
            }];
            if let Some(used) = *host_second.lock().unwrap() {
                gpus.push(GpuUse {
                    index: 1,
                    vram_used_bytes: used,
                    ..gpus[0].clone()
                });
            }
            Memory {
                gpus,
                ..Memory::default()
            }
        }),
        free_disk: Arc::new(|_| Some(500 * GB)),
        leftovers: Arc::new(move |_, _| host_left.lock().unwrap().clone()),
        signal: Arc::new(move |_, _, _, stop| host_told.lock().unwrap().push(stop)),
        processes: Arc::new(move |_, _, _| {
            let mut looks = host_processes.lock().unwrap();
            if looks.len() > 1 {
                looks.remove(0)
            } else {
                looks[0].clone()
            }
        }),
        tell: Arc::new(move |processes, tell| {
            let pids = processes.iter().map(|process| process.pid).collect();
            host_held.lock().unwrap().push((tell, pids));
            true
        }),
        writes: Arc::new(move |_, _| *host_writes.lock().unwrap()),
        gpu_busy: Arc::new(move || *host_busy.lock().unwrap()),
        model: Arc::new(|settings| match settings.recipe_id.as_deref() {
            Some("coder") => Ok(Model {
                name: "Coder".into(),
                command: "llama-server -m coder.gguf".into(),
                cwd: Some("~/work".into()),
            }),
            _ => Err("no such Recipe".into()),
        }),
        keep_awake: Arc::new(move || {
            host_awake.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(AwakeFor(host_awake.clone())))
        }),
        // This Machine's day began at 0.
        last_local: Arc::new(|now, minutes| {
            const DAY: i64 = 24 * 60 * 60_000;
            let today = now.0 / DAY * DAY + i64::from(minutes) * 60_000;
            Some(Timestamp(if today > now.0 { today - DAY } else { today }))
        }),
        tell_owner: Arc::new(move |message| {
            host_messages.lock().unwrap().push(message);
            Ok(())
        }),
        reaches: Arc::new(|| true),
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
        awake,
        told,
        processes,
        held,
        writes,
        busy,
        holder,
        second,
        messages,
    }
}

pub fn process(pid: u32) -> JobProcess {
    JobProcess {
        pid,
        started_at: Timestamp(1),
        name: "python".into(),
    }
}

pub fn owner() -> InputSource {
    InputSource::address("127.0.0.1:9")
}

pub fn spec(name: &str) -> JobSpec {
    JobSpec {
        name: name.into(),
        cwd: "~/work".into(),
        command: "ls --private-flag | cat".into(),
        ..JobSpec::default()
    }
}

impl Setup {
    /// The Jobs as a daemon started now sees them.
    pub fn jobs_again(&self) -> Jobs {
        Jobs::new(
            self.store.clone(),
            self.sessions.clone(),
            self.host.clone(),
            LinkAudit::new(&self.dir, "job-audit.jsonl"),
        )
    }

    pub async fn add(&self, spec: JobSpec) -> JobId {
        self.jobs.add(spec, &owner()).await.unwrap();
        self.store.jobs().unwrap().last().unwrap().id
    }

    pub fn shown(&self, id: JobId) -> Job {
        let list = self.jobs.list().unwrap();
        list.into_iter().find(|job| job.id == id).unwrap()
    }

    pub fn names(&self) -> Vec<String> {
        let list = self.jobs.list().unwrap();
        list.into_iter().map(|job| job.spec.name).collect()
    }

    /// Press start; the shell has not begun the command yet.
    pub async fn press_start(&self, id: JobId) -> SessionId {
        self.jobs.start(id, &owner()).await.unwrap();
        assert_eq!(self.shown(id).state, JobState::Starting);
        self.shown(id).session_id.unwrap()
    }

    /// Start, and the shell's hook reports that the command began.
    pub async fn start(&self, id: JobId) -> SessionId {
        let session = self.press_start(id).await;
        self.report_started(id, session).await;
        session
    }

    /// The shell's hook reports that the command of a started Job began.
    pub async fn report_started(&self, id: JobId, session: SessionId) {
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
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the command did not begin");
    }

    /// The command ends with `code`; then the queue looks.
    pub async fn end(&self, session: SessionId, code: i32) {
        self.fake.exit(session, code).unwrap();
        self.sessions_end(session).await;
        self.jobs.tick().await.unwrap();
    }

    pub async fn sessions_end(&self, session: SessionId) {
        for _ in 0..200 {
            if self.sessions.session(session).unwrap().state.is_finished() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("the Session did not end");
    }
}
