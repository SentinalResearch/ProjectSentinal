//! A daemon whose address is not on the Machine yet (Tailscale not
//! connected after login, wake or a network change) waits for it: it stays
//! up, answers on its local socket, and stops on SIGTERM. It used to exit
//! at once, so launchd restarted it in a loop and the worker lost its link.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use protocol::{Envelope, LocalRequest, LocalResponse};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn ask(socket: &Path, request: LocalRequest) -> LocalResponse {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let body = Envelope::new(request).encode().unwrap();
    stream
        .write_all(&u32::try_from(body.len()).unwrap().to_be_bytes())
        .unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut header = [0_u8; 4];
    stream
        .read_exact(&mut header)
        .expect("a reply, not early eof");
    let mut reply = vec![0_u8; u32::from_be_bytes(header) as usize];
    stream.read_exact(&mut reply).unwrap();
    Envelope::<LocalResponse>::decode(std::str::from_utf8(&reply).unwrap())
        .unwrap()
        .payload
}

#[test]
fn a_daemon_waits_for_its_address() {
    let dir = std::env::temp_dir().join(format!("sma-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let dir = dir.as_path();
    let config_dir = dir.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    let socket = dir.join("s.sock");
    let config = dir.join("daemon.toml");
    // In the Tailscale range, as the config requires, but on no Machine.
    std::fs::write(
        &config,
        format!(
            "bind = \"100.127.254.253:7420\"\ndata_dir = \"{data}\"\ntoken_file = \"{token}\"\n\
             auth_file = \"{auth}\"\nlocal_socket = \"{socket}\"\nconfig_dir = \"{config_dir}\"\n\
             isolated = true\ndevelopment = true\n",
            data = dir.join("data").display(),
            token = config_dir.join("token").display(),
            auth = config_dir.join("auth.json").display(),
            socket = socket.display(),
            config_dir = config_dir.display(),
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sentinald"))
        .env("TA_CONFIG", &config)
        .env("HOME", dir)
        .env("NO_COLOR", "1")
        .env_remove("SENTINAL_KEEPERS")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(dir.join("daemon.log")).unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !socket.exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "the daemon exited: {}",
            std::fs::read_to_string(dir.join("daemon.log")).unwrap_or_default()
        );
        assert!(Instant::now() < deadline, "no local socket");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        child.try_wait().unwrap().is_none(),
        "the daemon exited instead of waiting for its address: {}",
        std::fs::read_to_string(dir.join("daemon.log")).unwrap_or_default()
    );
    let reply = ask(&socket, LocalRequest::GetIdentity);
    assert!(matches!(reply, LocalResponse::Identity { .. }), "{reply:?}");

    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    let exited = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "SIGTERM did not stop a waiting daemon"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(exited.success(), "{exited:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sentinald_version_prints_and_starts_nothing() {
    let output = Command::new(env!("CARGO_BIN_EXE_sentinald"))
        .arg("--version")
        .env("HOME", "/nonexistent-sentinal-home")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("sentinald "), "{text:?}");
    assert!(
        output.stderr.is_empty(),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}
