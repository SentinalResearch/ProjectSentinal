//! `sentinal doctor`'s live checks: is the running `sentinald` answering,
//! listening on its address, linked to the control, and has it been
//! exiting? The file checks above them say how the Machine is set up; these
//! say whether it works right now. A daemon in a restart loop is a loaded
//! service with a valid config, so only these catch it.

use protocol::{
    link::{ConnectionReport, LocalLinkState},
    LocalRequest, LocalResponse,
};
use std::{
    net::{IpAddr, SocketAddr, TcpStream},
    path::Path,
    time::{Duration, SystemTime},
};

/// Errors in the daemon's log newer than this count as exiting now.
const RECENT: Duration = Duration::from_secs(10 * 60);

/// What was found on this Machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Probe {
    /// The configured listen address.
    pub bind: Option<SocketAddr>,
    /// The daemon answered on its local socket, or why not.
    pub answers: Result<(), String>,
    /// Something accepts connections on `bind`.
    pub listening: bool,
    /// This Machine's Tailscale IPv4 address now, if Tailscale is up.
    pub tailscale: Option<IpAddr>,
    /// The link as the daemon reports it (workers only).
    pub link: Option<ConnectionReport>,
    /// A worker (not the control).
    pub worker: bool,
    /// The newest error the daemon logged when exiting, how many times in
    /// a row it ends the log, and how long ago the log last changed.
    pub last_exit: Option<(String, usize, Duration)>,
}

/// One line per live check: name, and OK detail or the problem.
pub(crate) fn describe(probe: &Probe) -> Vec<(&'static str, Result<String, String>)> {
    let mut lines = vec![("Daemon", daemon_line(probe))];
    if let Some(bind) = probe.bind {
        lines.push(("Listening", listening_line(probe, bind)));
    }
    if probe.worker && probe.answers.is_ok() {
        lines.push(("Link", link_line(probe.link.as_ref())));
    }
    if let Some(line) = exits_line(probe) {
        lines.push(("Exits", line));
    }
    lines
}

fn daemon_line(probe: &Probe) -> Result<String, String> {
    match &probe.answers {
        Ok(()) => Ok("answering".into()),
        Err(error) => Err(format!("not answering ({error}); try `sentinal restart`")),
    }
}

fn listening_line(probe: &Probe, bind: SocketAddr) -> Result<String, String> {
    if probe.listening {
        return Ok(bind.to_string());
    }
    if bind.ip().is_loopback() {
        return Err(format!("nothing accepts connections on {bind}"));
    }
    match probe.tailscale {
        None => Err(format!(
            "{} is not on this Machine: Tailscale is not connected. sentinald waits for it; connect Tailscale",
            bind.ip()
        )),
        Some(ip) if ip != bind.ip() => Err(format!(
            "sentinald is set to {} but Tailscale now has {ip}; run `sentinal setup` to update it",
            bind.ip()
        )),
        Some(_) => Err(format!(
            "nothing accepts connections on {bind}; try `sentinal restart`"
        )),
    }
}

fn link_line(link: Option<&ConnectionReport>) -> Result<String, String> {
    let Some(link) = link else {
        return Err("sentinald did not report its link".into());
    };
    let control = link.control_url.as_deref().unwrap_or("the control");
    match link.state {
        LocalLinkState::Active => Ok(format!("{control} answers")),
        LocalLinkState::NotConnected => Ok("not connected to a control".into()),
        LocalLinkState::ControlUnreachable => Err(match &link.message {
            Some(message) => format!("cannot reach {control}: {message}"),
            None => format!("cannot reach {control}"),
        }),
        LocalLinkState::Revoked => Err(format!(
            "{control} revoked this Machine; reconnect with a new code"
        )),
    }
}

/// Only when the log holds an exit: recent ones are a problem, old ones
/// are said so an earlier loop is not a mystery.
fn exits_line(probe: &Probe) -> Option<Result<String, String>> {
    let (error, times, age) = probe.last_exit.as_ref()?;
    let times = if *times > 1 {
        format!("{times} times in a row, ")
    } else {
        String::new()
    };
    let detail = format!("{times}last {} ago: {error}", ago(*age));
    Some(if *age < RECENT && probe.answers.is_err() {
        Err(format!("sentinald keeps exiting ({detail})"))
    } else {
        Ok(format!("none now; earlier {detail}"))
    })
}

fn ago(age: Duration) -> String {
    match age.as_secs() {
        0..=59 => format!("{} s", age.as_secs()),
        60..=3599 => format!("{} min", age.as_secs() / 60),
        3600..=172_799 => format!("{} h", age.as_secs() / 3600),
        seconds => format!("{} days", seconds / 86_400),
    }
}

/// The newest exit error in the daemon's stderr log: its last `Error:`
/// line, how many times it repeats at the end, and the log's age.
pub(crate) fn last_exit(log: &Path, now: SystemTime) -> Option<(String, usize, Duration)> {
    let text = std::fs::read_to_string(log).ok()?;
    let age = std::fs::metadata(log)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .unwrap_or_default();
    let (error, times) = newest_error(&text)?;
    Some((error, times, age))
}

fn newest_error(text: &str) -> Option<(String, usize)> {
    let errors: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Error: "))
        .collect();
    let last = *errors.last()?;
    let times = errors
        .iter()
        .rev()
        .take_while(|line| **line == last)
        .count();
    let short: String = last.chars().take(200).collect();
    Some((short, times))
}

/// Ask the running daemon on `socket`, and look at its address and log.
pub(crate) fn probe(
    socket: &Path,
    bind: Option<SocketAddr>,
    worker: bool,
    tailscale: Option<IpAddr>,
    log: &Path,
) -> Probe {
    let deadline = Duration::from_secs(3);
    let identity =
        crate::setup::local::local_socket_at(socket, LocalRequest::GetIdentity, deadline);
    let answers = match identity {
        Ok(LocalResponse::Identity { .. }) => Ok(()),
        Ok(other) => Err(format!("unexpected reply {other:?}")),
        Err(error) => Err(error),
    };
    let link = if worker && answers.is_ok() {
        match crate::setup::local::local_socket_at(socket, LocalRequest::ConnectionStatus, deadline)
        {
            Ok(LocalResponse::Connection { connection }) => Some(connection),
            _ => None,
        }
    } else {
        None
    };
    let listening =
        bind.is_some_and(|bind| TcpStream::connect_timeout(&bind, Duration::from_secs(2)).is_ok());
    Probe {
        bind,
        answers,
        listening,
        tailscale,
        link,
        worker,
        last_exit: last_exit(log, SystemTime::now()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
