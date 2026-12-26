//! A failed Command says why (6.6), through the pipeline a terminal uses.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64ct::{Base64, Encoding};
use daemon::{
    audit::AuditLog,
    pty::FakePty,
    session_manager::{CreateSession, SessionManager, SessionManagerConfig},
};
use protocol::{
    Command, EventId, EventKind, FailureReason, MachineId, Resource, SessionId, SessionOrigin,
    Timestamp,
};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc, time::Duration};
use store::Store;

struct Harness {
    manager: SessionManager,
    fake: Arc<FakePty>,
    dir: PathBuf,
    id: SessionId,
}

/// The fake terminal's reader blocks until it exits.
impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.fake.exit(self.id, 0);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn harness(name: &str) -> Harness {
    let dir = std::env::temp_dir().join(format!("sentinal-explain-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fake = Arc::new(FakePty::new());
    let manager = SessionManager::with_store(
        fake.clone(),
        SessionManagerConfig {
            machine_id: MachineId("m".into()),
            data_dir: dir.clone(),
            scrollback_lines: 100,
            clock: Arc::new(|| Timestamp(1_790_000_000_000)),
        },
        AuditLog::new(&dir),
        Arc::new(Store::open_in_memory().unwrap()),
    )
    .unwrap();
    let id = manager
        .create(CreateSession {
            shell: Some("/bin/zsh".into()),
            cwd: Some("/work".into()),
            cols: 80,
            rows: 24,
            origin: SessionOrigin::Watch,
            title: None,
            command: None,
            env: None,
            sandbox: false,
        })
        .await
        .unwrap()
        .id;
    Harness {
        manager,
        fake,
        dir,
        id,
    }
}

impl Harness {
    fn signal(&self, payload: &str) -> String {
        let request = self.fake.spawn_request(self.id).unwrap();
        let (_, nonce) = request
            .env
            .iter()
            .find(|(key, _)| key == "SENTINAL_OSC_NONCE")
            .unwrap();
        format!("\x1b]{payload};sentinal={nonce}\x07")
    }

    fn begin(&self, text: &str) -> String {
        let text = Base64::encode_string(text.as_bytes());
        [
            self.signal(&format!("7420;cmd={text}")),
            self.signal("133;B"),
        ]
        .concat()
    }

    fn end(&self, exit_code: i32) -> String {
        format!(
            "{}{}% ",
            self.signal(&format!("133;D;{exit_code}")),
            self.signal("133;A")
        )
    }

    fn print(&self, bytes: &str) {
        self.fake.output(self.id, bytes.as_bytes()).unwrap();
    }

    /// The `count`th Command once it ended.
    async fn ended(&self, count: usize) -> Command {
        for _ in 0..400 {
            let commands = self.manager.history(None, 50).unwrap();
            if commands.len() == count && commands[0].finished_at.is_some() {
                return commands[0].clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("Command {count} did not end");
    }

    /// A whole Command in one read, as a quick one arrives.
    async fn run(&self, count: usize, text: &str, output: &str, exit_code: i32) -> Command {
        self.print(&[&self.begin(text), output, &self.end(exit_code)].concat());
        self.ended(count).await
    }
}

const OOM: &str = "Traceback (most recent call last):\r\n  File \"train.py\", line 9, in <module>\r\ntorch.OutOfMemoryError: CUDA out of memory. Tried to allocate 2.00 GiB\r\n";

#[tokio::test]
async fn a_quick_failure_names_the_reason_its_line_and_what_changed() {
    let h = harness("quick").await;
    let worked = h
        .run(1, "python train.py --batch-size 32", "ok\r\n", 0)
        .await;
    assert_eq!(worked.failure, None);

    let command = h.run(2, "python train.py --batch-size 64", OOM, 1).await;
    let failure = command.failure.unwrap();
    assert_eq!(failure.reason, FailureReason::OutOfGpuMemory);
    assert!(failure.proof.unwrap().starts_with("torch.OutOfMemoryError"));
    assert_eq!(failure.changed.len(), 1);
    assert_eq!(failure.changed[0].before.as_deref(), Some("32"));

    // The Event has the reason and nothing the program printed.
    let events = h.manager.events(None, Some(EventId(0)), 50).unwrap();
    let last = events
        .iter()
        .rev()
        .find(|event| matches!(event.kind, EventKind::CommandFinished { .. }))
        .unwrap();
    let json = serde_json::to_string(&last.kind).unwrap();
    assert!(json.contains("OUT_OF_GPU_MEMORY") && !json.contains("allocate"));
}

#[tokio::test]
async fn output_of_the_prompt_or_an_earlier_command_is_never_the_reason() {
    let h = harness("earlier").await;
    h.run(1, "git push", "fatal: no remote\r\n", 128).await;
    h.print("fatal: drawn by the prompt\r\n");
    let command = h.run(2, "bash run.sh", "step 1\r\n", 4).await;
    let failure = command.failure.unwrap();
    assert_eq!(
        (failure.reason, failure.proof),
        (FailureReason::Unknown, None)
    );
}

#[tokio::test]
async fn ctrl_c_is_not_a_failure_to_explain() {
    let h = harness("ctrl-c").await;
    let command = h.run(1, "python train.py", "error: stopped\r\n", 130).await;
    assert_eq!(command.failure, None);
}

#[tokio::test]
async fn a_kill_after_a_memory_warning_says_how_much_was_used() {
    let h = harness("killed").await;
    h.print(&h.begin("./render"));
    for _ in 0..400 {
        if h.manager.session(h.id).unwrap().current_command.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // The signal is stored a moment after the Session shows it.
    h.print("frame 1\r\n");
    tokio::time::sleep(Duration::from_millis(50)).await;
    h.manager
        .publish_resource_high(h.id, Resource::Ram, 97.2, Timestamp(1_790_000_000_000))
        .unwrap();
    h.print(&h.end(137));
    let failure = h.ended(1).await.failure.unwrap();
    assert_eq!(failure.reason, FailureReason::Killed);
    assert_eq!(failure.memory_percent, Some(97));
}

#[tokio::test]
async fn an_answer_saves_the_failure_privately_with_secrets_hidden() {
    let h = harness("answer").await;
    let output = "API_TOKEN=abc123\r\nfatal: no remote\r\n";
    let command = h.run(1, "git push", output, 128).await;
    let path = h.dir.join("failure-answers.jsonl");
    assert!(!path.exists(), "nothing is saved without an answer");

    h.manager.rate_failure(command.id, false).unwrap();

    let saved = std::fs::read_to_string(&path).unwrap();
    let answer: serde_json::Value = serde_json::from_str(saved.trim()).unwrap();
    assert_eq!(answer["right"], false);
    assert_eq!(answer["reason"], "PROGRAM_ERROR");
    assert_eq!(answer["lines"][1], "fatal: no remote");
    assert!(!saved.contains("abc123"));
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let worked = h.run(2, "git push", "ok\r\n", 0).await;
    assert!(h.manager.rate_failure(worked.id, true).is_err());
    assert!(h
        .manager
        .rate_failure(protocol::CommandId(999), true)
        .is_err());
}
