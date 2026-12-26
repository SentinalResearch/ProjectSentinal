//! What a Machine's Jobs learn from the Machine. Tests give their own answers.

use super::{
    processes::{self, Tell},
    room::Memory,
    Stop,
};
use crate::{
    insights::MachineInsights,
    notifications::{JobMessage, NotificationService},
    pty::PtyBackend,
    recipes::RecipeCatalog,
    session_manager::Clock,
};
use protocol::{JobProcess, MachineUseSettings, SessionId, Timestamp};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

/// Free bytes on the disk holding a folder, if known.
type FreeDisk = dyn Fn(&Path) -> Option<u64> + Send + Sync;

/// Freezes or wakes processes; false when one could not be told.
pub type TellProcesses = Arc<dyn Fn(&[JobProcess], Tell) -> bool + Send + Sync>;
/// The command of the owner's model, or why there is none.
pub type FindModel = Arc<dyn Fn(&MachineUseSettings) -> Result<Model, String> + Send + Sync>;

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
    /// Tells what a Session started to stop, given its shell's PID and whether
    /// that shell still runs.
    pub signal: Arc<dyn Fn(SessionId, Option<u32>, bool, Stop) + Send + Sync>,
    /// Everything a Session started that still runs, parents first, given its
    /// shell's PID and whether that shell still runs.
    pub processes: Arc<dyn Fn(SessionId, Option<u32>, bool) -> Vec<JobProcess> + Send + Sync>,
    /// Freezes or wakes exactly these processes; false when one refused.
    pub tell: TellProcesses,
    /// Whether one of these processes writes at or below a path, if known.
    pub writes: Arc<Writes>,
    /// Whether a GPU does something now, if known.
    pub gpu_busy: Arc<dyn Fn() -> Option<bool> + Send + Sync>,
    /// The owner's model, as a command to run.
    pub model: FindModel,
    /// Holds off idle sleep.
    pub keep_awake: super::KeepAwake,
    /// When this Machine's clock last showed a time, in minutes after midnight.
    pub last_local: Arc<LastLocal>,
    /// Hands a message to the owner's phone or browser.
    pub tell_owner: Arc<dyn Fn(JobMessage) -> Result<(), String> + Send + Sync>,
    /// Whether such a message can leave this Machine.
    pub reaches: Arc<dyn Fn() -> bool + Send + Sync>,
}

type LastLocal = dyn Fn(Timestamp, u16) -> Option<Timestamp> + Send + Sync;

type Writes = dyn Fn(&[JobProcess], &Path) -> Option<bool> + Send + Sync;

/// What starts the owner's model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// Its name.
    pub name: String,
    /// One line of shell.
    pub command: String,
    /// The folder it runs in; the home folder when left out.
    pub cwd: Option<String>,
}

/// The Recipe the owner chose, filled in.
fn model(recipes: &RecipeCatalog, settings: &MachineUseSettings) -> Result<Model, String> {
    let id = settings.recipe_id.as_deref().unwrap_or_default();
    let recipe = recipes.get(id).map_err(|error| error.to_string())?;
    let command = recipe
        .render(&settings.values)
        .map_err(|error| format!("the Recipe \"{}\" is not complete: {error}", recipe.name))?;
    Ok(Model {
        name: recipe.name,
        command,
        // It may be only a label.
        cwd: recipe
            .project
            .filter(|project| project.starts_with('/') || project.starts_with("~/")),
    })
}

impl JobHost {
    /// The real Machine. `socket` is this daemon's own, which tells its
    /// Sessions from those of another daemon here.
    pub fn system(
        clock: Clock,
        insights: MachineInsights,
        recipes: RecipeCatalog,
        socket: String,
        notifications: NotificationService,
    ) -> Self {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let login_shell = shell.clone();
        let (own_socket, members_socket) = (socket.clone(), socket.clone());
        let gpu = insights.clone();
        let teller = notifications.clone();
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
            signal: Arc::new(move |session, shell, shell_runs, stop| {
                signal(session, shell, shell_runs, &own_socket, stop);
            }),
            processes: Arc::new(move |session, shell, shell_runs| {
                processes::members(session, shell, shell_runs, &members_socket)
                    .into_iter()
                    .map(|member| member.process)
                    .collect()
            }),
            tell: Arc::new(processes::tell),
            writes: Arc::new(processes::writes),
            gpu_busy: Arc::new(move || gpu.gpu_busy()),
            model: Arc::new(move |settings| model(&recipes, settings)),
            keep_awake: Arc::new(super::awake::system),
            last_local: Arc::new(super::messages::last_local),
            tell_owner: Arc::new(move |message| teller.tell(message)),
            reaches: Arc::new(move || notifications.reaches()),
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

/// Tell a Job's processes to stop. The first signal goes where Ctrl-C would
/// go; the later ones to everything the Session started.
fn signal(session: SessionId, shell: Option<u32>, shell_runs: bool, socket: &str, stop: Stop) {
    use nix::{
        sys::signal::{kill, Signal},
        unistd::{getpgid, Pid as UnixPid},
    };
    let name = match stop {
        Stop::Ask => Signal::SIGINT,
        Stop::Insist => Signal::SIGTERM,
        Stop::Force => Signal::SIGKILL,
    };
    let mut members: Vec<UnixPid> = processes::members(session, shell, shell_runs, socket)
        .iter()
        .filter_map(|member| i32::try_from(member.process.pid).ok())
        .map(UnixPid::from_raw)
        .collect();
    if stop == Stop::Ask && shell_runs {
        let group = shell.and_then(|shell| i32::try_from(shell).ok());
        members.retain(|pid| getpgid(Some(*pid)).is_ok_and(|of| Some(of.as_raw()) == group));
    }
    for pid in members {
        // It may be gone already, which is what was wanted.
        let _ = kill(pid, name);
    }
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

    #[test]
    fn a_stop_reaches_the_shells_session_and_nothing_else() {
        // The shell ignores INT and TERM, as a hung program may.
        let start = |line: &str| {
            std::process::Command::new("perl")
                .args(["-MPOSIX", "-e", "POSIX::setsid(); $|=1; exec @ARGV"])
                .args(["/bin/sh", "-c", line])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        };
        let line = "trap '' INT TERM; echo up; while :; do /bin/sleep 0.1; done";
        let mut job = start(line);
        let mut other = start(line);
        for child in [&mut job, &mut other] {
            let mut up = [0_u8; 3];
            std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut up).unwrap();
        }
        let tell = |stop| {
            signal(
                SessionId(u64::MAX),
                Some(job.id()),
                true,
                "/run/x.sock",
                stop,
            )
        };
        tell(Stop::Ask);
        tell(Stop::Insist);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(job.try_wait().unwrap(), None, "it ignores both");
        signal(
            SessionId(u64::MAX),
            Some(job.id()),
            true,
            "/run/x.sock",
            Stop::Force,
        );
        let ended = job.wait().unwrap();
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&ended),
            Some(9)
        );
        assert_eq!(other.try_wait().unwrap(), None);
        other.kill().unwrap();
        other.wait().unwrap();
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
