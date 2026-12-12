//! Real `sentinald` and two `sentinal` terminals of different sizes: each
//! shows the Session without text drawn over text (option B).
//!
//! Run with: `cargo build -p daemon --bin sentinald && cargo test -p cli --test
//! local_screen_integration -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
use terminal_engine::Engine;

/// A pseudo-terminal running `sentinal`, and what a person would see in it.
struct Window {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    writer: Box<dyn std::io::Write + Send>,
    output: mpsc::Receiver<Vec<u8>>,
    screen: Engine,
}

impl Window {
    fn spawn(program: &Path, args: &[String], env: &[(&str, &str)], cols: u16, rows: u16) -> Self {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut command = CommandBuilder::new(program);
        command.args(args);
        for (key, value) in env {
            command.env(key, value);
        }
        command.env_remove("SENTINAL_SESSION_ID");
        let child = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let (sender, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0_u8; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Window {
            master: pair.master,
            child,
            writer,
            output,
            screen: Engine::new(cols, rows, 0).unwrap(),
        }
    }

    /// Draw output until the rows satisfy `ready`.
    fn wait_for(&mut self, what: &str, ready: impl Fn(&[String]) -> bool) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let rows = self.screen.rows().unwrap().rows;
            if ready(&rows) {
                return rows;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.output.recv_timeout(remaining) {
                Ok(bytes) => self.screen.feed(&bytes),
                Err(_) => panic!("timed out waiting for {what}; rows:\n{rows:#?}"),
            }
        }
    }

    /// Type `keys` into the window.
    fn type_keys(&mut self, keys: &str) {
        self.writer.write_all(keys.as_bytes()).unwrap();
        self.writer.flush().unwrap();
    }

    /// Draw output until none comes for half a second.
    fn settle(&mut self) -> Vec<String> {
        while let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(500)) {
            self.screen.feed(&bytes);
        }
        self.screen.rows().unwrap().rows
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.screen.resize(cols, rows).unwrap();
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
    }
}

/// A full-screen program: a header, numbered body rows and a status bar
/// placed by absolute row, redrawn ten times a second at the PTY's size.
const PROGRAM: &str = r"
import shutil, sys, time
w = sys.stdout.write
w('\x1b[?1049h\x1b[H\x1b[2J')
for i in range(100000):
    c, r = shutil.get_terminal_size()
    w(f'\x1b[1;1Hheader {c}x{r} tick {i}\x1b[K')
    for y in range(2, r):
        w(f'\x1b[{y};1Hbody {y:02} tick {i}\x1b[K')
    w(f'\x1b[{r};1Hstatus bar {i}\x1b[K')
    sys.stdout.flush()
    time.sleep(0.1)
";

/// Every row of a `cols`×`rows` frame from `top` (from 1) is exactly where
/// the program put it: nothing drawn over anything.
fn clean(shown: &[String], top: usize, rows: usize) -> bool {
    shown.iter().enumerate().all(|(index, row)| {
        let at = top + index;
        let words: Vec<&str> = row.split_whitespace().collect();
        match words.as_slice() {
            ["header", _, "tick", tick] => at == 1 && tick.parse::<u32>().is_ok(),
            ["body", number, "tick", tick] => {
                number.parse() == Ok(at) && tick.parse::<u32>().is_ok()
            }
            ["status", "bar", tick] => at == rows && tick.parse::<u32>().is_ok(),
            _ => false,
        }
    })
}

/// The redraw every row comes from, when they all come from one.
fn whole_frame(shown: &[String]) -> Option<u32> {
    let ticks: Vec<u32> = shown
        .iter()
        .filter_map(|row| row.split_whitespace().last()?.parse().ok())
        .collect();
    (ticks.len() == shown.len() && ticks.iter().all(|tick| *tick == ticks[0])).then(|| ticks[0])
}

/// A `sentinald` of its own in a temporary home, stopped on drop.
struct Daemon {
    child: std::process::Child,
    root: PathBuf,
    home: PathBuf,
    url: String,
    token: PathBuf,
}

impl Daemon {
    fn start(sentinald: &Path, name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let port = free_port();
        let url = format!("ws://127.0.0.1:{port}/api/v1/ws");
        let token = root.join("token");
        let config = root.join("daemon.toml");
        std::fs::write(
            &config,
            format!(
                "bind = \"127.0.0.1:{port}\"\ndata_dir = \"{}\"\ntoken_file = \"{}\"\nauth_file = \"{}\"\n",
                root.join("data").display(),
                token.display(),
                root.join("auth.json").display()
            ),
        )
        .unwrap();
        let child = Command::new(sentinald)
            .env("TA_CONFIG", &config)
            .env("HOME", &home)
            .env_remove("SENTINAL_SESSION_ID")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !(token.exists() && std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()) {
            assert!(Instant::now() < deadline, "sentinald did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        Daemon {
            child,
            root,
            home,
            url,
            token,
        }
    }

    /// The arguments that point `sentinal` at this daemon.
    fn args(&self) -> Vec<String> {
        vec![
            "--url".to_string(),
            self.url.clone(),
            "--token-file".to_string(),
            self.token.display().to_string(),
        ]
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a real sentinald and pseudo-terminals"]
async fn local_screen_integration() {
    let sentinal = PathBuf::from(env!("CARGO_BIN_EXE_sentinal"));
    let sentinald = sentinal.with_file_name("sentinald");
    assert!(
        sentinald.exists(),
        "build the daemon first: cargo build -p daemon --bin sentinald"
    );
    let daemon = Daemon::start(&sentinald, "sls");
    let (url, token, home) = (
        daemon.url.clone(),
        daemon.token.clone(),
        daemon.home.clone(),
    );
    let common = daemon.args();
    let env = [("HOME", home.to_str().unwrap()), ("TERM", "xterm-256color")];

    // 1. The program runs under `sentinal watch` in a 100×30 window.
    let mut args = common.clone();
    args.extend(["watch", "--", "python3", "-u", "-c", PROGRAM].map(String::from));
    let mut laptop = Window::spawn(&sentinal, &args, &env, 100, 30);
    let shown = laptop.wait_for("the program at 100×30", |rows| {
        rows[0].starts_with("header 100x30 ")
            && rows[29].starts_with("status bar")
            && whole_frame(rows).is_some()
    });
    assert!(clean(&shown, 1, 30), "{shown:#?}");

    // 2. A smaller window attaches without typing: the Session stays
    // 100×30. It shows the newest rows, each in its place, and the status.
    let session = {
        let mut client = cli::client::DaemonClient::connect(std::slice::from_ref(&url), &token)
            .await
            .unwrap();
        match client
            .request(protocol::ClientRequest::ListSessions)
            .await
            .unwrap()
        {
            protocol::DaemonMessage::Sessions { sessions } => sessions[0].id,
            other => panic!("unexpected {other:?}"),
        }
    };
    let mut args = common.clone();
    args.extend(["attach".to_string(), session.0.to_string()]);
    let mut zed = Window::spawn(&sentinal, &args, &env, 60, 15);
    let shown = zed.wait_for("a cropped view", |rows| {
        rows[13].starts_with("status bar")
            && rows[14].starts_with("Sized for another device")
            && whole_frame(&rows[..14]).is_some()
    });
    // Rows 17..30 of the Session in rows 1..14 of the window.
    assert!(clean(&shown[..14], 17, 30), "{shown:#?}");

    // 3. The laptop window is made smaller while it owns the size: its own
    // view never smears, and settles on the program's new layout.
    laptop.resize(80, 20);
    let shown = laptop.wait_for("the program at 80×20", |rows| {
        rows[0].starts_with("header 80x20 ")
            && rows[19].starts_with("status bar")
            && whole_frame(rows).is_some()
    });
    assert!(clean(&shown, 1, 20), "{shown:#?}");
    // The small window follows the new size, still clean, once the program
    // has redrawn at it.
    let settled = whole_frame(&shown).unwrap();
    let shown = zed.wait_for("the 80×20 Session cropped", |rows| {
        rows[14].contains("(80×20)")
            && rows[13].starts_with("status bar")
            && whole_frame(&rows[..14]).is_some_and(|tick| tick >= settled)
    });
    assert!(clean(&shown[..14], 7, 20), "{shown:#?}");

    zed.child.kill().unwrap();
    laptop.child.kill().unwrap();
}

/// A prompt as long as the owner's, so `touch scripts/` ends exactly at
/// the right edge of an 84-column window.
const PROMPT: &str = "sohith@sentinal-research:~/Documents/sentinalresearch/sentinal-coder$ ";

/// Bash with a long prompt in a folder of scripts, in a window of its own.
fn bash(program: &Path, args: &[String], home: &Path, cols: u16, rows: u16) -> Window {
    let folder = home.join("coder");
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    for name in [
        "build_calib_bigger_.py",
        "fetch_corpus.py",
        "fetch_dataset.py",
        "make_calib.py",
        "train_recovery.py",
        "eval_recovery.py",
        "pack_shards.py",
        "tokenize_corpus.py",
    ] {
        std::fs::write(folder.join("scripts").join(name), "").unwrap();
    }
    let rc = home.join("bashrc");
    std::fs::write(&rc, format!("PS1='{PROMPT}'\ncd {}\n", folder.display())).unwrap();
    let mut args = args.to_vec();
    args.extend(["--noprofile", "--rcfile", rc.to_str().unwrap(), "-i"].map(String::from));
    let env = [
        ("HOME", home.to_str().unwrap()),
        ("TERM", "xterm-256color"),
        ("INPUTRC", "/dev/null"),
        ("BASH_SILENCE_DEPRECATION_WARNING", "1"),
    ];
    Window::spawn(program, &args, &env, cols, rows)
}

fn trimmed(rows: &[String]) -> Vec<String> {
    rows.iter().map(|row| row.trim_end().to_string()).collect()
}

/// Typing at a prompt that fills the line, then listing completions, shows
/// exactly what bash shows without Sentinal (the owner's Zed report).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a real sentinald and pseudo-terminals"]
async fn shell_completion_integration() {
    let sentinal = PathBuf::from(env!("CARGO_BIN_EXE_sentinal"));
    let sentinald = sentinal.with_file_name("sentinald");
    assert!(sentinald.exists(), "build the daemon first");
    let daemon = Daemon::start(&sentinald, "slc");
    let (cols, rows) = (84, 20);
    let keys = ["git status\r", "touch scripts/", "\t", "\t", "f", "\t"];

    let mut plain = bash(Path::new("/bin/bash"), &[], &daemon.home, cols, rows);
    let mut args = daemon.args();
    args.extend(["watch", "--", "/bin/bash"].map(String::from));
    let mut watched = bash(&sentinal, &args, &daemon.home, cols, rows);
    for window in [&mut plain, &mut watched] {
        window.settle();
        window.type_keys("clear\r");
        window.settle();
    }
    for key in keys {
        plain.type_keys(key);
        watched.type_keys(key);
        let expected = trimmed(&plain.settle());
        let shown = trimmed(&watched.settle());
        assert_eq!(shown, expected, "after typing {key:?}");
    }
    plain.child.kill().unwrap();
    watched.child.kill().unwrap();
}

/// The Session as the daemon has it: what a new window of `cols`×`rows`
/// shows when it attaches.
fn session_screen(sentinal: &Path, daemon: &Daemon, cols: u16, rows: u16) -> Vec<String> {
    let mut args = daemon.args();
    args.extend(["attach".to_string(), first_session(daemon)]);
    let env = [
        ("HOME", daemon.home.to_str().unwrap()),
        ("TERM", "xterm-256color"),
    ];
    let mut fresh = Window::spawn(sentinal, &args, &env, cols, rows);
    let shown = trimmed(&fresh.settle());
    fresh.child.kill().unwrap();
    shown
}

fn first_session(daemon: &Daemon) -> String {
    let runtime = tokio::runtime::Handle::current();
    let (url, token) = (daemon.url.clone(), daemon.token.clone());
    std::thread::spawn(move || {
        runtime.block_on(async {
            let mut client = cli::client::DaemonClient::connect(std::slice::from_ref(&url), &token)
                .await
                .unwrap();
            match client
                .request(protocol::ClientRequest::ListSessions)
                .await
                .unwrap()
            {
                protocol::DaemonMessage::Sessions { sessions } => sessions[0].id.0.to_string(),
                other => panic!("unexpected {other:?}"),
            }
        })
    })
    .join()
    .unwrap()
}

/// Another device set the size; the Zed window takes it over by typing,
/// and is resized while it owns it. It shows the Session as it is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a real sentinald and pseudo-terminals"]
async fn shell_takeover_integration() {
    let sentinal = PathBuf::from(env!("CARGO_BIN_EXE_sentinal"));
    let sentinald = sentinal.with_file_name("sentinald");
    assert!(sentinald.exists(), "build the daemon first");
    let daemon = Daemon::start(&sentinald, "slt");
    let mut args = daemon.args();
    args.extend(["watch", "--", "/bin/bash"].map(String::from));
    let mut zed = bash(&sentinal, &args, &daemon.home, 84, 20);
    zed.settle();
    zed.type_keys("clear\r");
    zed.settle();

    let mut args = daemon.args();
    args.extend(["attach".to_string(), first_session(&daemon)]);
    let env = [
        ("HOME", daemon.home.to_str().unwrap()),
        ("TERM", "xterm-256color"),
    ];
    let mut other = Window::spawn(&sentinal, &args, &env, 100, 30);
    other.settle();
    other.type_keys("git status\r");
    other.settle();
    zed.settle();

    for key in ["touch scripts/", "\t", "\t", "f", "\t"] {
        zed.type_keys(key);
        let shown = trimmed(&zed.settle());
        let session = session_screen(&sentinal, &daemon, 84, 20);
        assert_eq!(shown, session, "after typing {key:?}");
    }
    zed.resize(70, 18);
    zed.type_keys("\t\t");
    let shown = trimmed(&zed.settle());
    let session = session_screen(&sentinal, &daemon, 70, 18);
    assert_eq!(shown, session, "after a resize");
    other.child.kill().unwrap();
    zed.child.kill().unwrap();
}
