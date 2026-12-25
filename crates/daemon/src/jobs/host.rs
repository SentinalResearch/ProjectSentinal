//! What a Machine's Jobs learn from the Machine. Tests give their own answers.

use super::room::Memory;
use crate::{insights::MachineInsights, pty::PtyBackend, session_manager::Clock};
use protocol::SessionId;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

/// Free bytes on the disk holding a folder, if known.
type FreeDisk = dyn Fn(&Path) -> Option<u64> + Send + Sync;

/// This Machine, as Jobs see it.
#[derive(Clone)]
pub struct JobHost {
    /// The time.
    pub clock: Clock,
    /// The shell Jobs run in.
    pub shell: String,
    /// The owner's home folder.
    pub home: PathBuf,
    /// `PATH` of a login shell.
    pub search_path: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// GPU and system memory now.
    pub memory: Arc<dyn Fn() -> Memory + Send + Sync>,
    /// Free bytes on the disk holding a folder.
    pub free_disk: Arc<FreeDisk>,
    /// Names of the processes a Session started that still run, given its
    /// shell's PID.
    pub leftovers: Arc<dyn Fn(SessionId, Option<u32>) -> Vec<String> + Send + Sync>,
}

impl JobHost {
    /// The real Machine. `socket` is this daemon's own, which tells its
    /// Sessions from those of another daemon here.
    pub fn system(clock: Clock, insights: MachineInsights, socket: String) -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let login_shell = shell.clone();
        JobHost {
            clock,
            shell,
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/")),
            search_path: Arc::new(move || {
                crate::pty::RealPty
                    .login_env(&login_shell)?
                    .into_iter()
                    .find(|(name, _)| name == "PATH")
                    .map(|(_, value)| value)
            }),
            memory: Arc::new(move || {
                let mut system = System::new();
                system.refresh_memory();
                Memory {
                    gpus: insights.gpus(),
                    free_system_bytes: free_memory(system.total_memory(), system.used_memory()),
                    shared: cfg!(target_os = "macos"),
                }
            }),
            free_disk: Arc::new(free_disk),
            leftovers: Arc::new(move |session, shell| leftovers(session, shell, &socket)),
        }
    }
}

/// The same figures as the Machine page. `System::available_memory` counts
/// compressed memory as used twice on macOS and can say almost nothing is free.
fn free_memory(total: u64, used: u64) -> Option<u64> {
    (total > 0).then(|| total.saturating_sub(used))
}

fn free_disk(folder: &Path) -> Option<u64> {
    let folder = folder.canonicalize().ok()?;
    sysinfo::Disks::new_with_refreshed_list()
        .list()
        .iter()
        .filter(|disk| folder.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
        .map(sysinfo::Disk::available_space)
}

/// Every process below a Session inherits its ID, also one that left its
/// terminal. macOS hides the environment of its own programs, so a process
/// still in the terminal session its shell led counts too.
fn leftovers(session: SessionId, shell: Option<u32>, socket: &str) -> Vec<String> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
    );
    // While that session has members its ID is not given out again; a living
    // leader means the ID is somebody else's by now.
    let led = shell
        .map(Pid::from_u32)
        .filter(|shell| system.process(*shell).is_none());
    let ours = format!("SENTINAL_SESSION_ID={}", session.0);
    let theirs = format!("{}=", protocol::local::SOCKET_ENV);
    let mut names: Vec<String> = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .filter(|process| process.status() != ProcessStatus::Zombie)
        .filter(|process| {
            if led.is_some() && process.session_id() == led {
                return true;
            }
            let environ = process.environ();
            environ.iter().any(|entry| *entry == *ours)
                && environ
                    .iter()
                    .filter_map(|entry| entry.to_str()?.strip_prefix(&theirs))
                    .all(|other| other == socket)
        })
        .map(|process| {
            format!(
                "{} (PID {})",
                process.name().to_string_lossy(),
                process.pid()
            )
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_process_left_by_this_daemons_session_is_found_and_another_daemons_is_not() {
        let session = SessionId(u64::from(std::process::id()) + 9_000_000);
        let start = |socket: &str| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "jobs::host::tests::sit_still"])
                .env("SENTINAL_SESSION_ID", session.0.to_string())
                .env(protocol::local::SOCKET_ENV, socket)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut ours = start("/run/ours.sock");
        let mut other = start("/run/other.sock");
        let found = leftovers(session, None, "/run/ours.sock");
        for child in [&mut ours, &mut other] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with(&format!("(PID {})", ours.id())));
        assert!(leftovers(session, None, "/run/ours.sock").is_empty());
    }

    #[test]
    fn a_system_program_left_in_the_shells_terminal_session_is_found() {
        // The shell leads a session of its own, as it does in a terminal.
        let child = std::process::Command::new("perl")
            .args(["-MPOSIX", "-e", "POSIX::setsid(); exec @ARGV"])
            .args(["/bin/sh", "-c", "/bin/sleep 30 >/dev/null 2>&1 & echo $!"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let shell = child.id();
        let output = child.wait_with_output().unwrap();
        let sleeper = String::from_utf8(output.stdout).unwrap();
        let sleeper: i32 = sleeper.trim().parse().unwrap();
        let found = leftovers(SessionId(u64::MAX), Some(shell), "/run/ours.sock");
        nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(sleeper),
            nix::sys::signal::Signal::SIGKILL,
        )
        .unwrap();
        // It may still be the shell that is about to become `sleep`.
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with(&format!("(PID {sleeper})")));
    }

    /// The process the first test starts: it waits until it is killed.
    #[test]
    #[ignore = "helper process"]
    fn sit_still() {
        let _ = std::io::stdin().read_line(&mut String::new());
    }

    #[test]
    fn free_memory_is_what_is_not_used_and_unknown_without_a_reading() {
        assert_eq!(free_memory(16, 11), Some(5));
        assert_eq!(free_memory(16, 17), Some(0));
        assert_eq!(free_memory(0, 0), None);
    }

    #[test]
    fn free_disk_space_is_known_for_a_real_folder_only() {
        assert!(free_disk(&std::env::temp_dir()).is_some());
        assert_eq!(free_disk(Path::new("/no/such/folder")), None);
    }
}
