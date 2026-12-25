//! Resuming a finished terminal starts a new shell in the same Session: the
//! same number and name, with everything it printed still there.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use daemon::{
    audit::AuditLog,
    pty::{FakePty, PtyBackend, PtyError, PtySpawnRequest},
    session_manager::{CreateSession, SessionManager, SessionManagerConfig},
};
use protocol::{
    CaptureLevel, MachineId, Session, SessionId, SessionOrigin, SessionState, Timestamp,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc,
    },
    time::Duration,
};
use store::Store;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sentinal-resume-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manager(dir: &Path, store: &Arc<Store>, backend: Arc<dyn PtyBackend>) -> SessionManager {
    let now = Arc::new(AtomicI64::new(1_790_000_000_000));
    SessionManager::with_store(
        backend,
        SessionManagerConfig {
            machine_id: MachineId("m".into()),
            data_dir: dir.to_path_buf(),
            scrollback_lines: 1_000,
            clock: Arc::new(move || Timestamp(now.fetch_add(1, Ordering::Relaxed))),
        },
        AuditLog::new(dir),
        store.clone(),
    )
    .unwrap()
}

struct Setup {
    manager: SessionManager,
    fake: Arc<FakePty>,
    store: Arc<Store>,
    dir: PathBuf,
}

/// The test runtime waits for every PTY reader, so no fake shell may outlive
/// its test, also when a check fails.
fn end_all(fake: &FakePty, store: &Store) {
    for session in store.sessions().unwrap_or_default() {
        let _ = fake.exit(session.id, 0);
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        end_all(&self.fake, &self.store);
    }
}

fn setup(name: &str) -> Setup {
    let dir = temp_dir(name);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let fake = Arc::new(FakePty::new());
    Setup {
        manager: manager(&dir, &store, fake.clone()),
        fake,
        store,
        dir,
    }
}

fn request() -> CreateSession {
    CreateSession {
        shell: Some("/bin/sh".into()),
        cwd: Some("/tmp".into()),
        cols: 100,
        rows: 30,
        origin: SessionOrigin::Ui,
        title: Some("Training notes".into()),
        command: None,
        env: None,
        sandbox: false,
    }
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(
            std::time::Instant::now() < deadline,
            "never happened: {what}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn on_screen(manager: &SessionManager, id: SessionId, text: &str) -> bool {
    let lines = manager.scrollback(id).unwrap();
    lines.iter().any(|line| line.contains(text))
}

impl Setup {
    /// A Session that printed `text` and ended with `code`.
    async fn ended(&self, text: &str, code: i32) -> Session {
        let session = self.manager.create(request()).await.unwrap();
        self.print(session.id, text).await;
        self.end(session.id, code).await
    }

    async fn print(&self, id: SessionId, text: &str) {
        self.fake
            .output(id, format!("{text}\r\n").as_bytes())
            .unwrap();
        until(text, || on_screen(&self.manager, id, text)).await;
    }

    async fn end(&self, id: SessionId, code: i32) -> Session {
        self.fake.exit(id, code).unwrap();
        until("the Session ends", || {
            self.manager.session(id).unwrap().state.is_finished()
        })
        .await;
        self.manager.session(id).unwrap()
    }

    fn log(&self, id: SessionId) -> PathBuf {
        self.dir.join("sessions").join(format!("{}.log.zst", id.0))
    }

    fn saved(&self, id: SessionId) -> String {
        saved(&self.manager, id)
    }
}

fn saved(manager: &SessionManager, id: SessionId) -> String {
    let page = manager.replay_output(id, 0, 1024 * 1024).unwrap();
    assert_eq!(page.warning, None, "the saved output reads to its end");
    String::from_utf8_lossy(&page.bytes).into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_session_goes_on_with_its_text() {
    let setup = setup("same");
    let ended = setup.ended("epoch 3 loss 0.21", 3).await;
    assert_eq!(ended.exit_code, Some(3));

    let resumed = setup.manager.resume_session(ended.id).await.unwrap();

    assert_eq!(resumed.id, ended.id);
    assert_eq!(resumed.title, ended.title);
    assert_eq!(resumed.created_at, ended.created_at);
    assert_eq!((resumed.shell, resumed.cwd), (ended.shell, ended.cwd));
    assert_eq!(resumed.state, SessionState::Idle);
    assert_eq!(resumed.exit_code, None);
    assert_eq!(resumed.continued_from, None);
    assert!(resumed.updated_at > ended.updated_at);
    assert_eq!(setup.manager.list().unwrap().len(), 1, "no second Session");
    let stored = setup.store.session(ended.id).unwrap().unwrap();
    assert_eq!(stored.state, SessionState::Idle);

    // The old text is on the screen a viewer attaches to, above the mark.
    let lines = setup.manager.scrollback(ended.id).unwrap();
    let old = lines.iter().position(|line| line.contains("epoch 3"));
    let mark = lines.iter().position(|line| line.contains("Resumed"));
    assert!(old.unwrap() < mark.unwrap(), "{lines:?}");

    // The new shell writes below it, and nothing was typed for the owner.
    assert!(setup.fake.input(ended.id).unwrap().is_empty());
    setup.print(ended.id, "after the restart").await;
    setup.end(ended.id, 0).await;
    let saved = setup.saved(ended.id);
    assert!(saved.find("epoch 3") < saved.find("Resumed"), "{saved:?}");
    assert!(saved.find("Resumed") < saved.find("after the restart"));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_resumed_again_and_again() {
    let setup = setup("again");
    let id = setup.ended("run 0", 0).await.id;
    for run in 1..4 {
        assert_eq!(setup.manager.resume_session(id).await.unwrap().id, id);
        setup.print(id, &format!("run {run}")).await;
        setup.end(id, 0).await;
    }
    let saved = setup.saved(id);
    for run in 0..4 {
        assert_eq!(saved.matches(&format!("run {run}")).count(), 1, "{saved:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_press_returns_the_running_session() {
    let setup = setup("twice");
    let id = setup.ended("once", 0).await.id;
    let (first, second) = tokio::join!(
        setup.manager.resume_session(id),
        setup.manager.resume_session(id)
    );
    assert_eq!(first.unwrap().pid, second.unwrap().pid);
    setup.end(id, 0).await;
    assert_eq!(setup.saved(id).matches("Resumed").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn text_survives_a_restart_of_sentinal_before_the_resume() {
    let setup = setup("restart");
    let id = setup.ended("from before", 0).await.id;
    let fake = Arc::new(FakePty::new());
    let later = manager(&setup.dir, &setup.store, fake.clone());

    later.resume_session(id).await.unwrap();

    let (text, size) = (on_screen(&later, id, "from before"), fake.size(id).unwrap());
    end_all(&fake, &setup.store);
    assert!(text, "the old text is on the new screen");
    assert_eq!(size, (100, 30), "it opens at its old size");
}

#[tokio::test(flavor = "multi_thread")]
async fn output_after_a_damaged_end_can_still_be_read() {
    let setup = setup("damaged");
    let id = setup.ended("readable text", 0).await.id;
    // A crash: the last frame of the log was never finished.
    let log = setup.log(id);
    let mut bytes = std::fs::read(&log).unwrap();
    let mut open = zstd::encode_all(&b"never finished\r\n"[..], 0).unwrap();
    open.truncate(open.len() - 5);
    bytes.extend(open);
    std::fs::write(&log, bytes).unwrap();

    setup.manager.resume_session(id).await.unwrap();
    setup.print(id, "written later").await;
    setup.end(id, 0).await;

    let saved = setup.saved(id);
    assert!(saved.contains("readable text") && saved.contains("written later"));
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_saved_output_does_not_stop_a_resume() {
    let setup = setup("missing");
    let id = setup.ended("pruned", 0).await.id;
    std::fs::remove_file(setup.log(id)).unwrap();
    setup.manager.resume_session(id).await.unwrap();
    setup.print(id, "fresh").await;
    setup.end(id, 0).await;
    assert!(setup.saved(id).contains("fresh"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_screen_program_does_not_keep_the_screen() {
    let setup = setup("alternate");
    let session = setup.manager.create(request()).await.unwrap();
    setup.print(session.id, "typed before vim").await;
    // Alternate screen, hidden cursor, mouse and paste modes: never undone.
    let vim = b"\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?2004hIN VIM";
    setup.fake.output(session.id, vim).unwrap();
    until("vim draws", || {
        on_screen(&setup.manager, session.id, "IN VIM")
    })
    .await;
    setup.end(session.id, 1).await;

    setup.manager.resume_session(session.id).await.unwrap();

    assert!(on_screen(&setup.manager, session.id, "typed before vim"));
    assert!(!on_screen(&setup.manager, session.id, "IN VIM"));
    let screen = setup.manager.attach(session.id).unwrap().screen;
    let screen = String::from_utf8_lossy(&screen).into_owned();
    for mode in ["\x1b[?1049h", "\x1b[?25l", "\x1b[?1000h", "\x1b[?2004h"] {
        assert!(!screen.contains(mode), "{mode:?} is still set: {screen:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_session_shows_again_when_resumed() {
    let setup = setup("hidden");
    let id = setup.ended("tidy", 0).await.id;
    setup.manager.dismiss(id).unwrap();
    assert_eq!(
        setup.manager.resume_session(id).await.unwrap().dismissed_at,
        None
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_part_resumes_the_newest_one() {
    let setup = setup("chain");
    let first = setup.ended("part one", 0).await.id;
    let second = setup.manager.continue_session(first).await.unwrap().id;
    assert_ne!(first, second);
    setup.print(second, "part two").await;
    setup.end(second, 0).await;

    let resumed = setup.manager.resume_session(first).await.unwrap();

    assert_eq!(resumed.id, second);
    assert_eq!(resumed.continued_from, Some(first));
    assert_eq!(setup.manager.list().unwrap().len(), 2);
}

#[derive(Debug)]
struct FailingPty;

impl PtyBackend for FailingPty {
    fn spawn(&self, request: &PtySpawnRequest) -> Result<daemon::pty::SpawnedPty, PtyError> {
        Err(PtyError::Operation {
            operation: "spawn",
            session_id: request.session_id,
            message: "injected failure".into(),
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shell_that_cannot_start_leaves_everything_as_it_was() {
    let setup = setup("failing");
    let id = setup.ended("precious", 0).await.id;
    let before = setup.store.session(id).unwrap().unwrap();
    let text = setup.saved(id);
    let later = manager(&setup.dir, &setup.store, Arc::new(FailingPty));

    assert!(later.resume_session(id).await.is_err());

    assert_eq!(setup.store.session(id).unwrap().unwrap(), before);
    assert_eq!(saved(&later, id), text);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_full_terminal_can_be_resumed() {
    let setup = setup("reduced");
    let mut session = Session::new(
        SessionId(8),
        MachineId("m".into()),
        "/bin/sh",
        "/work",
        Timestamp(1),
    );
    session.origin = SessionOrigin::ShellHook;
    session.capture = CaptureLevel::Commands;
    session.state = SessionState::Interrupted;
    setup.store.insert_session(&session).unwrap();
    let error = setup.manager.resume_session(session.id).await.unwrap_err();
    assert!(error.to_string().contains("COMMANDS"), "{error}");
}
