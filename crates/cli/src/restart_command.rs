//! `sentinal restart`: restart this Machine's `sentinald` through its user
//! service (launchd or systemd) and wait until it answers again. Terminals
//! held by a keeper keep running; attached windows reconnect by attaching.

use crate::connect_command::exit;
use protocol::{LocalRequest, LocalResponse};
use std::{
    io::Write,
    net::{SocketAddr, TcpStream},
    process::Command,
    time::Duration,
};

/// How long the daemon has to answer again.
const BACK_WITHIN: Duration = Duration::from_secs(30);
/// How long to wait for it to listen on its address after it answers.
const LISTENING_WITHIN: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(200);

/// What `restart` needs from the Machine.
pub trait Service {
    /// Ask the service manager to restart `sentinald`.
    fn restart(&mut self) -> Result<(), String>;
    /// `sentinald` answers on its local socket.
    fn answers(&mut self) -> bool;
    /// Something accepts connections on `address`.
    fn listening(&mut self, address: SocketAddr) -> bool;
    /// Wait `time` between checks.
    fn sleep(&mut self, time: Duration);
}

/// Restart and report. `bind` is the configured address, `session` the
/// Session this terminal is, when it is one.
pub fn run(
    service: &mut dyn Service,
    bind: Option<SocketAddr>,
    session: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if let Some(session) = session {
        let _ = writeln!(
            out,
            "This terminal is Sentinal Session {session}: its window disconnects during the restart. \
             The terminal keeps running; reattach with `sentinal attach {session}`."
        );
    }
    let _ = writeln!(out, "Restarting sentinald…");
    if let Err(error) = service.restart() {
        let _ = writeln!(err, "sentinal: cannot restart sentinald: {error}");
        return exit::LOCAL_DAEMON;
    }
    if !wait(service, BACK_WITHIN, |service| service.answers()) {
        let _ = writeln!(
            err,
            "sentinal: sentinald did not answer within {} s; run `sentinal doctor` to see why",
            BACK_WITHIN.as_secs()
        );
        return exit::LOCAL_DAEMON;
    }
    match bind {
        Some(address)
            if !wait(service, LISTENING_WITHIN, |service| {
                service.listening(address)
            }) =>
        {
            let _ = writeln!(
                out,
                "sentinald is running, but not listening on {address} yet: is Tailscale connected? \
                 It starts listening as soon as the address is there."
            );
        }
        _ => {
            let _ = writeln!(out, "sentinald is running again.");
        }
    }
    exit::OK
}

fn wait(
    service: &mut dyn Service,
    within: Duration,
    ready: impl Fn(&mut dyn Service) -> bool,
) -> bool {
    let mut waited = Duration::ZERO;
    loop {
        if ready(service) {
            return true;
        }
        if waited >= within {
            return false;
        }
        service.sleep(POLL);
        waited += POLL;
    }
}

/// The real user service.
pub struct UserService;

impl Service for UserService {
    fn restart(&mut self) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            let uid = run_output("id", &["-u"])?;
            let target = format!("gui/{}/dev.sentinal.sentinald", uid.trim());
            if run_output("launchctl", &["kickstart", "-k", &target]).is_ok() {
                return Ok(());
            }
            // Not loaded (stopped by hand, or by a restore): load it.
            let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
            let plist = format!("{home}/Library/LaunchAgents/dev.sentinal.sentinald.plist");
            if !std::path::Path::new(&plist).exists() {
                return Err(
                    "sentinald is not installed as a service here; run `sentinal setup`".into(),
                );
            }
            run_output(
                "launchctl",
                &["bootstrap", &format!("gui/{}", uid.trim()), &plist],
            )
            .map(drop)
        } else {
            run_output("systemctl", &["--user", "restart", "sentinald.service"]).map(drop)
        }
    }

    fn answers(&mut self) -> bool {
        matches!(
            crate::setup::local::local_socket_within(
                LocalRequest::GetIdentity,
                Duration::from_secs(2)
            ),
            Ok(LocalResponse::Identity { .. })
        )
    }

    fn listening(&mut self, address: SocketAddr) -> bool {
        TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_ok()
    }

    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

fn run_output(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!("{program} {} failed: {detail}", args.join(" ")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
