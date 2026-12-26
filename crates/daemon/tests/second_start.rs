//! Starting `sentinald` by mistake must not touch a running daemon's data.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn home(name: &str) -> PathBuf {
    let dir = std::fs::canonicalize(std::env::temp_dir())
        .unwrap()
        .join(format!("sst-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for part in ["data/run", "config"] {
        std::fs::create_dir_all(dir.join(part)).unwrap();
    }
    for part in ["", "data", "data/run", "config"] {
        std::fs::set_permissions(dir.join(part), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let path = |name: &str| dir.join(name).display().to_string();
    let settings = format!(
        "bind = \"127.0.0.1:0\"\ndevelopment = true\nisolated = true\ndata_dir = \"{}\"\n\
         config_dir = \"{}\"\ntoken_file = \"{}\"\nauth_file = \"{}\"\nidentity_file = \"{}\"\n\
         link_file = \"{}\"\nlocal_socket = \"{}\"\n",
        path("data"),
        path("config"),
        path("config/token"),
        path("config/auth.json"),
        path("config/id.json"),
        path("config/link.json"),
        path("data/run/s"),
    );
    std::fs::write(dir.join("daemon.toml"), settings).unwrap();
    dir
}

/// Every file below `dir` with its content.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        }
        found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
    }
    found.sort();
    found
}

fn sentinald(home: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sentinald"))
        .args(arguments)
        .env("TA_CONFIG", home.join("daemon.toml"))
        .env("HOME", home)
        .env_remove("TA_AUTH_FILE")
        .output()
        .unwrap()
}

#[test]
fn a_second_start_changes_nothing() {
    let home = home("second");
    let _running = UnixListener::bind(home.join("data/run/s")).unwrap();
    // From an older release: opening it would add the newer columns.
    std::fs::write(home.join("data/terminal-agent.sqlite3"), "").unwrap();
    let before = files(&home);

    let output = sentinald(&home, &[]);

    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(said.contains("another daemon"), "{said}");
    assert_eq!(files(&home), before);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn only_a_call_without_arguments_starts_the_daemon() {
    let home = home("arguments");
    let before = files(&home);
    for (arguments, code) in [
        (&["--help"][..], 0),
        (&["-h"], 0),
        (&["--version"], 0),
        (&["--config", "x"], 2),
        (&["start"], 2),
        (&[""], 2),
    ] {
        let output = sentinald(&home, arguments);
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        let text = [output.stdout, output.stderr].concat();
        assert!(String::from_utf8_lossy(&text).contains("sentinald"));
    }
    assert_eq!(files(&home), before);
    std::fs::remove_dir_all(home).unwrap();
}
