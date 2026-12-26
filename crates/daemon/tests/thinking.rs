//! The optional local model's part in the daemon (6.6 step 2): what is handed
//! out, which answers are taken, and what happens when its program fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64ct::{Base64, Encoding};
use daemon::{
    audit::AuditLog,
    pty::FakePty,
    session_manager::{CreateSession, SessionManager, SessionManagerConfig},
    thinking::Thinking,
};
use protocol::{
    Command, FailureReason, FailureSource, LocalErrorCode, LocalRequest, LocalResponse, MachineId,
    SessionId, SessionOrigin, ThinkSettings, Timestamp,
};
use sha2::{Digest, Sha256};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use store::Store;

const MODEL: &[u8] = b"a model file";
const QUOTA: &str = "host a ok\r\npush refused, quota reached\r\nAPI_TOKEN=abc123\r\n";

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

fn thinking(dir: &Path) -> Thinking {
    let known = Sha256::digest(MODEL);
    let known = known.iter().map(|byte| format!("{byte:02x}")).collect();
    Thinking::load(dir).with_known_models(vec![known])
}

async fn harness(name: &str) -> Harness {
    let dir = std::env::temp_dir().join(format!("sentinal-think-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("model.gguf"), MODEL).unwrap();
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
    .unwrap()
    .with_thinking(thinking(&dir));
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
    fn settings(&self) -> ThinkSettings {
        ThinkSettings {
            model: self.dir.join("model.gguf").display().to_string(),
            server: "/bin/sh".into(),
        }
    }

    fn turn_on(&self) {
        self.manager
            .thinking()
            .set(Some(self.settings()))
            .expect("turned on");
    }

    async fn run(&self, count: usize, output: &str, exit_code: i32) -> Command {
        let request = self.fake.spawn_request(self.id).unwrap();
        let nonce = &request
            .env
            .iter()
            .find(|(key, _)| key == "SENTINAL_OSC_NONCE")
            .unwrap()
            .1;
        let signal = |payload: &str| format!("\x1b]{payload};sentinal={nonce}\x07");
        let text = Base64::encode_string(b"./sync.sh --token=hunter22");
        let bytes = [
            signal(&format!("7420;cmd={text}")),
            signal("133;B"),
            output.to_string(),
            signal(&format!("133;D;{exit_code}")),
            signal("133;A"),
        ]
        .concat();
        self.fake.output(self.id, bytes.as_bytes()).unwrap();
        for _ in 0..400 {
            let commands = self.manager.history(None, 50).unwrap();
            if commands.len() == count && commands[0].finished_at.is_some() {
                return commands[0].clone();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("Command {count} did not end");
    }

    /// Run a program in place of `sentinal think run`.
    fn supervise(&self, script: &str) -> tokio::sync::watch::Sender<bool> {
        let program = self.dir.join("program");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (stop, stopped) = tokio::sync::watch::channel(false);
        tokio::spawn(
            self.manager
                .thinking()
                .supervise(program, self.dir.join("socket"), stopped),
        );
        stop
    }

    async fn until(&self, what: &str, done: impl Fn(&protocol::ThinkStatus) -> bool) {
        for _ in 0..1_000 {
            if done(&self.manager.thinking().status().unwrap()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("not in time: {what}");
    }
}

#[tokio::test]
async fn nothing_is_handed_out_until_the_owner_turns_it_on() {
    let h = harness("off").await;
    let failure = h.run(1, QUOTA, 4).await.failure.unwrap();
    assert_eq!(failure.reason, FailureReason::Unknown);
    assert_eq!(h.manager.thinking().next(), None);

    h.turn_on();
    h.run(2, QUOTA, 4).await;
    h.manager.thinking().set(None).unwrap();
    assert_eq!(h.manager.thinking().next(), None);
    assert!(!h.dir.join("think.json").exists());
}

#[tokio::test]
async fn an_answer_is_a_line_the_daemon_copies_itself() {
    let h = harness("answer").await;
    h.turn_on();
    let command = h.run(1, QUOTA, 4).await;
    let mut viewer = h.manager.attach(h.id).unwrap();
    let asked = h.manager.thinking().next().unwrap();
    assert_eq!((asked.command_id, asked.exit_code), (command.id, 4));
    assert_eq!(asked.lines[1], "push refused, quota reached");
    let handed = serde_json::to_string(&asked).unwrap();
    assert!(!handed.contains("abc123") && !handed.contains("hunter22"));

    h.manager.answer_failure(command.id, Some(2)).unwrap();
    let saved = h.manager.history(None, 1).unwrap().remove(0);
    let failure = saved.failure.unwrap();
    assert_eq!(failure.source, FailureSource::Model);
    assert_eq!(failure.reason, FailureReason::Unknown);
    assert_eq!(
        failure.proof.as_deref(),
        Some("push refused, quota reached")
    );

    // Open pages hear of it.
    let told = async {
        loop {
            if let protocol::DaemonMessage::CommandUpdated { command } =
                viewer.structured.recv().await.unwrap()
            {
                if command
                    .failure
                    .is_some_and(|failure| failure.proof.is_some())
                {
                    return;
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), told)
        .await
        .unwrap();

    // Each failure is answered once, so a proof is never replaced.
    assert!(h.manager.answer_failure(command.id, Some(1)).is_err());
    h.manager.rate_failure(command.id, true).unwrap();
    let answers = std::fs::read_to_string(h.dir.join("failure-answers.jsonl")).unwrap();
    assert!(answers.contains("\"source\":\"MODEL\""));
}

#[tokio::test]
async fn wrong_late_and_empty_answers_change_nothing() {
    let h = harness("wrong").await;
    h.turn_on();
    let mut last = None;
    for (count, line) in [(1, Some(0)), (2, Some(4)), (3, Some(u32::MAX)), (4, None)] {
        let command = h.run(count, QUOTA, 4).await;
        assert!(h.manager.answer_failure(command.id, Some(2)).is_err());
        assert_eq!(h.manager.thinking().next().unwrap().command_id, command.id);
        let answer = h.manager.answer_failure(command.id, line);
        assert_eq!(answer.is_ok(), line.is_none());
        last = Some(command.id);
    }
    // The next one was handed out, so an answer about this one is too late.
    let next = h.run(5, QUOTA, 4).await;
    assert_eq!(h.manager.thinking().next().unwrap().command_id, next.id);
    assert!(h.manager.answer_failure(last.unwrap(), Some(2)).is_err());
    for command in h.manager.history(None, 50).unwrap() {
        let failure = command.failure.unwrap();
        assert_eq!((failure.proof, failure.source), (None, FailureSource::Rule));
    }
}

#[tokio::test]
async fn failures_a_rule_explains_are_never_handed_out() {
    let h = harness("rule").await;
    h.turn_on();
    h.run(1, "fatal: no remote\r\n", 128).await;
    assert_eq!(h.manager.thinking().next(), None);
}

#[tokio::test]
async fn only_the_program_the_daemon_started_gets_output() {
    let h = harness("stranger").await;
    h.turn_on();
    let command = h.run(1, QUOTA, 4).await;
    for caller_pid in [None, Some(std::process::id())] {
        for request in [
            LocalRequest::NextFailure { caller_pid },
            LocalRequest::AnswerFailure {
                command_id: command.id,
                line: Some(2),
                caller_pid,
            },
        ] {
            assert!(matches!(
                h.manager.handle_local(request),
                LocalResponse::Error {
                    code: LocalErrorCode::Forbidden,
                    ..
                }
            ));
        }
    }
    assert!(h.manager.thinking().next().is_some());
}

#[tokio::test]
async fn an_unknown_model_or_a_missing_server_is_refused_and_it_stays_off() {
    let h = harness("refused").await;
    let good = h.settings();
    let other = h.dir.join("other.gguf");
    std::fs::write(&other, "another").unwrap();
    for settings in [
        ThinkSettings {
            model: other.display().to_string(),
            ..good.clone()
        },
        ThinkSettings {
            model: "model.gguf".into(),
            ..good.clone()
        },
        ThinkSettings {
            server: "/no/such/server".into(),
            ..good.clone()
        },
        ThinkSettings {
            server: good.model.clone(),
            ..good.clone()
        },
    ] {
        assert!(h.manager.thinking().set(Some(settings)).is_err());
    }
    assert_eq!(h.manager.thinking().status().unwrap().settings, None);

    h.turn_on();
    let file = h.dir.join("think.json");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // It stays on after a restart.
    assert_eq!(thinking(&h.dir).status().unwrap().settings, Some(good));
    std::fs::write(&file, "{ broken").unwrap();
    assert_eq!(thinking(&h.dir).status().unwrap().settings, None);
}

#[tokio::test]
async fn a_program_that_fails_is_reported_and_not_started_again_for_the_same_failure() {
    let h = harness("dead").await;
    h.turn_on();
    let _stop = h.supervise(
        "echo start >> \"$(dirname \"$0\")/starts\"; echo 'sentinal think: no room' >&2; exit 3",
    );
    let command = h.run(1, QUOTA, 4).await;
    h.until("the problem", |status| status.problem.is_some())
        .await;
    let problem = h.manager.thinking().status().unwrap().problem;
    assert_eq!(problem.as_deref(), Some("no room"), "its own reason");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let starts = std::fs::read_to_string(h.dir.join("starts")).unwrap();
    assert_eq!(starts.lines().count(), 1);
    assert_eq!(h.manager.thinking().status().unwrap().waiting, 0);
    // The failure itself is as before.
    assert_eq!(command.failure.unwrap().reason, FailureReason::Unknown);

    h.run(2, QUOTA, 4).await;
    for _ in 0..1_000 {
        if std::fs::read_to_string(h.dir.join("starts"))
            .unwrap()
            .lines()
            .count()
            == 2
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("not started for a new failure");
}

#[tokio::test]
async fn turning_it_off_ends_the_program_and_what_it_started() {
    let h = harness("ends").await;
    h.turn_on();
    let _stop = h.supervise("sleep 60 & echo $! > \"$(dirname \"$0\")/child\"; wait");
    h.run(1, QUOTA, 4).await;
    let child = h.dir.join("child");
    for _ in 0..1_000 {
        if std::fs::read_to_string(&child).is_ok_and(|pid| pid.ends_with('\n')) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let pid = std::fs::read_to_string(&child).unwrap();
    h.until("running", |status| status.running).await;
    h.manager.thinking().set(None).unwrap();
    h.until("stopped", |status| !status.running).await;
    for _ in 0..1_000 {
        let alive = std::process::Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&alive.stdout).trim().to_string();
        if state.is_empty() || state.starts_with('Z') {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the server it started is still there");
}
