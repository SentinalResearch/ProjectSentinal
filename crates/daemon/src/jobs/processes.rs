//! A Job's processes on this Machine: which they are, holding them still and
//! waking them, and whether one is writing a file (J4).

use nix::{
    errno::Errno,
    sys::signal::{kill, Signal},
    unistd::Pid as UnixPid,
};
use protocol::{JobProcess, SessionId, Timestamp};
use std::path::Path;
use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, UpdateKind};

/// What a freeze and its end tell a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tell {
    /// Hold still. No program can refuse.
    Freeze,
    /// Go on.
    Wake,
}

/// One process of a Session.
pub(super) struct Member {
    pub(super) process: JobProcess,
    parent: Option<u32>,
}

/// Everything a Session of the daemon at `socket` started that still runs,
/// parents first. `shell` led its terminal session; `shell_runs` says whether
/// that PID is still the shell's.
pub(super) fn members(
    session: SessionId,
    shell: Option<u32>,
    shell_runs: bool,
    socket: &str,
) -> Vec<Member> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
    );
    let leader = shell.map(Pid::from_u32);
    // Its PID is the shell's while that runs, and nobody's once it is gone.
    let leads = leader.filter(|leader| shell_runs || system.process(*leader).is_none());
    let ours = format!("SENTINAL_SESSION_ID={}", session.0);
    let daemon = format!("{}={socket}", protocol::local::SOCKET_ENV);
    let found = system
        .processes()
        .values()
        .filter(|process| process.thread_kind().is_none())
        .filter(|process| process.status() != ProcessStatus::Zombie)
        .filter(|process| process.pid().as_u32() > 1)
        .filter(|process| process.pid().as_u32() != std::process::id())
        .filter(|process| {
            let has = |wanted: &str| process.environ().iter().any(|entry| *entry == *wanted);
            // Both must match: a wrong guess here would end somebody's work.
            (leads.is_some() && process.session_id() == leads) || (has(&ours) && has(&daemon))
        })
        .map(|process| Member {
            process: JobProcess {
                pid: process.pid().as_u32(),
                started_at: started_at(process),
                name: process.name().to_string_lossy().into_owned(),
            },
            parent: process.parent().map(Pid::as_u32),
        })
        .collect();
    parents_first(found)
}

/// A process that starts others is before them, so that once it holds still it
/// starts no more.
fn parents_first(mut left: Vec<Member>) -> Vec<Member> {
    left.sort_by_key(|member| (member.process.started_at, member.process.pid));
    let mut ordered: Vec<Member> = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let waiting: Vec<u32> = left.iter().map(|member| member.process.pid).collect();
        let (ready, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|member| {
            member
                .parent
                .is_none_or(|parent| parent == member.process.pid || !waiting.contains(&parent))
        });
        if ready.is_empty() {
            // No real process tree has a circle; take them as they are.
            ordered.extend(rest);
            break;
        }
        ordered.extend(ready);
        left = rest;
    }
    ordered
}

fn started_at(process: &sysinfo::Process) -> Timestamp {
    let seconds = i64::try_from(process.start_time()).unwrap_or(0);
    Timestamp(seconds.saturating_mul(1_000))
}

/// Tell exactly these processes. One that is gone, or whose PID is another
/// program's by now, is left out. False when one could not be told.
pub(super) fn tell(processes: &[JobProcess], tell: Tell) -> bool {
    let pids: Vec<Pid> = processes
        .iter()
        .map(|process| Pid::from_u32(process.pid))
        .collect();
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&pids),
        true,
        ProcessRefreshKind::nothing(),
    );
    let signal = match tell {
        Tell::Freeze => Signal::SIGSTOP,
        Tell::Wake => Signal::SIGCONT,
    };
    let mut told = true;
    for process in processes {
        let same = system
            .process(Pid::from_u32(process.pid))
            .is_some_and(|now| started_at(now) == process.started_at);
        let Some(pid) = i32::try_from(process.pid)
            .ok()
            .filter(|pid| same && *pid > 1)
        else {
            continue;
        };
        told &= matches!(
            kill(UnixPid::from_raw(pid), signal),
            Ok(()) | Err(Errno::ESRCH)
        );
    }
    told
}

/// Whether one of these processes has a file at or below `path` open for
/// writing; `None` when that cannot be seen.
pub(super) fn writes(processes: &[JobProcess], path: &Path) -> Option<bool> {
    // The system names open files by their real path.
    let path = path.canonicalize().ok()?;
    if cfg!(target_os = "linux") {
        written_on_linux(processes, &path)
    } else {
        written_by_lsof(processes, &path)
    }
}

/// `/proc` lists each open file and, in octal, how it was opened.
fn written_on_linux(processes: &[JobProcess], path: &Path) -> Option<bool> {
    let mut seen = processes.is_empty();
    for process in processes {
        let folder = std::path::PathBuf::from(format!("/proc/{}", process.pid));
        let Ok(files) = std::fs::read_dir(folder.join("fd")) else {
            // It ended, which is fine, or it may not be looked into.
            if folder.exists() {
                return None;
            }
            continue;
        };
        seen = true;
        for file in files.flatten() {
            if !std::fs::read_link(file.path()).is_ok_and(|target| target.starts_with(path)) {
                continue;
            }
            let info =
                std::fs::read_to_string(folder.join("fdinfo").join(file.file_name())).ok()?;
            let flags = info
                .lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .and_then(|flags| u32::from_str_radix(flags.trim(), 8).ok())?;
            if flags & 0o3 != 0 {
                return Some(true);
            }
        }
    }
    seen.then_some(false)
}

/// macOS answers this only through its own tool.
fn written_by_lsof(processes: &[JobProcess], path: &Path) -> Option<bool> {
    let pids: Vec<String> = processes
        .iter()
        .map(|process| process.pid.to_string())
        .collect();
    let output = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-w", "-Fan", "-p", &pids.join(",")])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    // It lists each process it can look into, whatever it exits with.
    text.starts_with('p').then(|| lists_writer(&text, path))
}

/// `lsof -Fan`: a line for each field, first how a file is open, then its name.
fn lists_writer(text: &str, path: &Path) -> bool {
    let mut writing = false;
    for line in text.lines() {
        if let Some(access) = line.strip_prefix('a') {
            writing = access.starts_with(['w', 'u']);
        } else if let Some(name) = line.strip_prefix('n') {
            if writing && Path::new(name).starts_with(path) {
                return true;
            }
        } else {
            writing = false;
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        process::{Child, Command, Stdio},
        time::Duration,
    };

    const SOCKET: &str = "/run/processes-test.sock";

    /// A terminal's shell that leads its own session, as a real one does.
    struct Shell {
        child: Child,
        lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
    }

    impl Shell {
        fn run(script: &str) -> Self {
            let mut child = Command::new("perl")
                .args(["-MPOSIX", "-e", "POSIX::setsid(); exec @ARGV"])
                .args(["/bin/sh", "-c", script])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let lines = BufReader::new(child.stdout.take().unwrap()).lines();
            Shell { child, lines }
        }

        fn line(&mut self) -> String {
            self.lines.next().unwrap().unwrap()
        }

        fn members(&self) -> Vec<JobProcess> {
            members(SessionId(u64::MAX), Some(self.child.id()), true, SOCKET)
                .into_iter()
                .map(|member| member.process)
                .collect()
        }
    }

    impl Drop for Shell {
        fn drop(&mut self) {
            for process in self.members() {
                let _ = kill(UnixPid::from_raw(process.pid as i32), Signal::SIGKILL);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[test]
    fn a_frozen_job_does_nothing_until_it_is_woken() {
        let script = "i=0; while :; do i=$((i+1)); echo $i > \"$0\"; /bin/sleep 0.02; done";
        let file = std::env::temp_dir().join(format!("sentinal-freeze-{}", std::process::id()));
        let script = script.replace("\"$0\"", &format!("'{}'", file.display()));
        let shell = Shell::run(&format!("({script}) & echo up; wait"));
        let mut shell = shell;
        assert_eq!(shell.line(), "up");
        let count = || std::fs::read_to_string(&file).unwrap_or_default();
        std::thread::sleep(Duration::from_millis(150));

        let mut held = Vec::new();
        for _ in 0..5 {
            let now = shell.members();
            if now == held {
                break;
            }
            held = now;
            assert!(tell(&held, Tell::Freeze));
        }
        assert_eq!(held[0].pid, shell.child.id(), "parents first");
        std::thread::sleep(Duration::from_millis(50));
        let still = count();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(count(), still, "it holds still");
        assert!(tell(&held, Tell::Wake));
        std::thread::sleep(Duration::from_millis(300));
        assert_ne!(count(), still, "it goes on");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_pid_that_belongs_to_another_program_now_is_not_touched() {
        let mut shell = Shell::run("echo up; while :; do echo tick; /bin/sleep 0.02; done");
        assert_eq!(shell.line(), "up");
        let older: Vec<_> = shell
            .members()
            .into_iter()
            .map(|process| JobProcess {
                started_at: Timestamp(process.started_at.0 - 5_000),
                ..process
            })
            .collect();
        assert!(!older.is_empty());
        assert!(tell(&older, Tell::Freeze));
        for _ in 0..20 {
            assert_eq!(shell.line(), "tick");
        }
    }

    #[test]
    fn a_file_open_for_writing_is_seen_and_one_only_read_is_not() {
        let folder = std::env::temp_dir().join(format!("sentinal-writes-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("checkpoint-1")).unwrap();
        let file = folder.join("checkpoint-1/model.pt");
        std::fs::File::create(&file)
            .unwrap()
            .write_all(b"x")
            .unwrap();
        let open = |how: &str| {
            let mut shell = Shell::run(&format!(
                "exec 9{how}'{}'; echo up; /bin/sleep 30",
                file.display()
            ));
            assert_eq!(shell.line(), "up");
            shell
        };
        let writer = open(">>");
        assert_eq!(
            writes(&writer.members(), &folder.join("checkpoint-1")),
            Some(true)
        );
        drop(writer);
        let reader = open("<");
        assert_eq!(
            writes(&reader.members(), &folder.join("checkpoint-1")),
            Some(false)
        );
        assert_eq!(
            writes(&reader.members(), Path::new("/no/such/folder")),
            None
        );
        drop(reader);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_child_never_comes_before_its_parent() {
        let member = |pid, parent, at| Member {
            process: JobProcess {
                pid,
                started_at: Timestamp(at),
                name: String::new(),
            },
            parent,
        };
        // The PIDs went around, and all started in the same second.
        let ordered = parents_first(vec![
            member(5, Some(90), 1),
            member(7, Some(5), 1),
            member(90, Some(1), 1),
            member(3, Some(7), 1),
        ]);
        let pids: Vec<u32> = ordered.iter().map(|member| member.process.pid).collect();
        assert_eq!(pids, [90, 5, 7, 3]);
    }
}
