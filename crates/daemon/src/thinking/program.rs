//! Runs `sentinal think run`, the program that asks the model, while something waits.

use super::{Thinking, LOG_FILE};
use crate::private_fs;
use nix::{
    sys::signal::{killpg, Signal},
    unistd::Pid,
};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};
use tokio::sync::watch;

impl Thinking {
    /// Run `program think run` whenever failures wait, until shutdown.
    pub async fn supervise(
        self: Arc<Self>,
        program: PathBuf,
        socket: PathBuf,
        mut shutdown: watch::Receiver<bool>,
    ) {
        loop {
            let wanted = self.lock().is_some_and(|state| {
                !state.waiting.is_empty() || state.tries.waiting() || state.test.is_some()
            });
            if !wanted {
                tokio::select! {
                    () = self.changed.notified() => continue,
                    _ = shutdown.changed() => return,
                }
            }
            let ended = self.run_once(&program, &socket, &mut shutdown).await;
            if let Some(mut state) = self.lock() {
                state.program = None;
                state.tries.give_up_handed();
                // One that ended between two questions goes on.
                if state.test.as_ref().is_some_and(|test| test.is_asking()) {
                    state.test = None;
                }
                if let Err(problem) = ended {
                    // Not again for the same failures: it would fail again.
                    tracing::warn!(%problem, "the local model stopped");
                    state.waiting.clear();
                    state.handed = None;
                    state.tries.fail_all();
                    state.test = None;
                    state.problem = Some(problem);
                }
            }
            if *shutdown.borrow() {
                return;
            }
        }
    }

    async fn run_once(
        &self,
        program: &Path,
        socket: &Path,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Result<(), String> {
        let log_path = self.data_dir.join(LOG_FILE);
        let log = private_fs::private_file_options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&log_path)
            .map_err(|error| format!("cannot write {}: {error}", log_path.display()))?;
        let mut child = tokio::process::Command::new(program)
            .args(["think", "run"])
            .env("SENTINAL_SOCKET", socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            // Its own group, so the model server it starts ends with it.
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("cannot start {}: {error}", program.display()))?;
        let group = child.id();
        let started_with = self.lock().and_then(|state| state.settings.clone());
        if let Some(mut state) = self.lock() {
            state.program = group;
            state.problem = None;
        }
        let ended = loop {
            tokio::select! {
                status = child.wait() => break match status {
                    Ok(status) if status.success() => Ok(()),
                    Ok(status) => Err(why_it_ended(status, &log_path)),
                    Err(error) => Err(error.to_string()),
                },
                () = self.changed.notified() => {
                    // Turned off, or another model.
                    if self.lock().is_none_or(|state| state.settings != started_with) {
                        break Ok(());
                    }
                }
                _ = shutdown.changed() => break Ok(()),
            }
        };
        end_group(group);
        // After a normal end this returns at once.
        let _ = child.wait().await;
        ended
    }
}

/// The program's own last words, which never hold output of a Command.
fn why_it_ended(status: std::process::ExitStatus, log: &Path) -> String {
    let text = std::fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    match text.lines().rev().find(|line| !line.trim().is_empty()) {
        Some(last) => last
            .trim_start_matches("sentinal think: ")
            .chars()
            .filter(|c| !c.is_control())
            .take(300)
            .collect(),
        None => format!("it ended with {status}"),
    }
}

fn end_group(leader: Option<u32>) {
    if let Some(group) = leader.and_then(|pid| i32::try_from(pid).ok()) {
        // Gone already is fine.
        let _ = killpg(Pid::from_raw(group), Signal::SIGKILL);
    }
}

/// Memory of what `leader` started: the program that has the model loaded.
pub(super) fn memory_of_children(leader: u32) -> Option<u64> {
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing()
            .with_memory()
            .without_tasks(),
    );
    let leader = sysinfo::Pid::from_u32(leader);
    let bytes = system
        .processes()
        .values()
        .filter(|process| process.parent() == Some(leader))
        .map(sysinfo::Process::memory)
        .sum();
    (bytes > 0).then_some(bytes)
}
