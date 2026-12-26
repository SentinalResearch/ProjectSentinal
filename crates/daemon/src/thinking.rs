//! Failures no rule explains, for the optional local model (6.6 step 2).
//!
//! Off unless the owner turned it on. The daemon only keeps a short list and
//! starts `sentinal think run`, a separate program that asks the model and
//! ends when it is quiet. Nothing here waits for it, and without it nothing
//! changes (`docs/EXPLAIN_FAILURES_MODEL_DESIGN.md`).

mod audit;
mod browser;
mod catalog;
mod tries;

use crate::{audit::InputSource, link_audit::LinkAudit, private_fs};
use catalog::Catalog;
pub use catalog::Places;
use nix::{
    sys::signal::{killpg, Signal},
    unistd::Pid,
};
use protocol::{CommandId, ThinkSettings, ThinkStatus, UnexplainedFailure};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, MutexGuard},
};
use tokio::sync::{watch, Notify};
pub use tries::Question;

/// Failures kept for the model; the oldest gives way.
const MAX_WAITING: usize = 8;
const SETTINGS_FILE: &str = "think.json";
const LOG_FILE: &str = "think.log";
/// The model files this release was measured with.
const KNOWN_MODELS: &[&str] = &[
    // Sentinal's Qwen3.5 2B, round 4, Q4_K_M (docs/progress/small-model-night-1.md).
    "2c5ed68f1990989e30c7849d9417df211fb3cd2a716b79b2e3203a3e2aec8cbf",
    // The same weights as Q4_0: faster on a processor (docs/MODEL_ENGINE_DESIGN.md, E0).
    "800ec73f7237cf92649bd98465d334356b73d54332b0a57ebc64983be9cccf30",
];

/// Why the local model could not be turned on or off.
#[derive(Debug, thiserror::Error)]
pub enum ThinkingError {
    /// A path is not usable.
    #[error("{0}")]
    Refused(String),
    /// Failures hold output, so no other program gets them.
    #[error("only the program sentinald started for the local model may ask this")]
    Stranger,
    /// The settings file could not be changed.
    #[error("could not save the setting: {0}")]
    Save(#[from] std::io::Error),
    /// A thread failed while holding the state.
    #[error("the state of the local model is unusable; restart sentinald")]
    Lock,
}

#[derive(Default)]
struct State {
    settings: Option<ThinkSettings>,
    waiting: VecDeque<UnexplainedFailure>,
    /// Handed to the program, until it answers.
    handed: Option<UnexplainedFailure>,
    /// The program asking the model, while it runs.
    program: Option<u32>,
    problem: Option<String>,
    tries: tries::Tries,
}

/// The list and the setting, shared by every Session.
pub struct Thinking {
    data_dir: PathBuf,
    catalog: Catalog,
    audit: LinkAudit,
    state: Mutex<State>,
    changed: Notify,
}

impl Thinking {
    /// Read the setting from `data_dir`; off when there is none or it is unreadable.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(SETTINGS_FILE);
        let settings = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| tracing::warn!(path = %path.display(), %error, "the local model stays off"))
                .ok(),
            Err(_) => None,
        };
        Thinking {
            data_dir: data_dir.to_path_buf(),
            catalog: Catalog::new(KNOWN_MODELS.iter().map(ToString::to_string).collect()),
            audit: LinkAudit::new(data_dir, audit::FILE),
            state: Mutex::new(State {
                settings,
                ..State::default()
            }),
            changed: Notify::new(),
        }
    }

    /// Accept only these model files (SHA-256, lowercase hex); for tests.
    pub fn with_known_models(mut self, models: Vec<String>) -> Self {
        self.catalog.know(models);
        self
    }

    /// Where to look for model files and for what runs them.
    pub fn with_places(mut self, places: Places) -> Self {
        self.catalog.look_in(places);
        self
    }

    /// Turn it on after checking both files, or off. Reads the whole model file.
    pub fn set(&self, settings: Option<ThinkSettings>) -> Result<ThinkStatus, ThinkingError> {
        self.set_by(settings, None)
    }

    /// The same, for a browser when `by` says which. Every change is audited.
    fn set_by(
        &self,
        settings: Option<ThinkSettings>,
        by: Option<&InputSource>,
    ) -> Result<ThinkStatus, ThinkingError> {
        let path = self.data_dir.join(SETTINGS_FILE);
        match &settings {
            Some(settings) => {
                check_program(&settings.server)?;
                self.check_model(&settings.model)?;
                save(&path, settings)?;
            }
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(error.into())
                }
                _ => {}
            },
        }
        {
            let mut state = self.lock().ok_or(ThinkingError::Lock)?;
            state.settings = settings;
            state.waiting.clear();
            state.handed = None;
            state.problem = None;
            state.tries = tries::Tries::default();
        }
        self.record(by);
        self.changed.notify_one();
        self.status().ok_or(ThinkingError::Lock)
    }

    fn check_model(&self, model: &str) -> Result<(), ThinkingError> {
        let refused = |why: String| ThinkingError::Refused(format!("model '{model}' {why}"));
        if !Path::new(model).is_absolute() {
            return Err(refused("is not an absolute path".into()));
        }
        let hash = catalog::hash(Path::new(model))
            .map_err(|error| refused(format!("cannot be read: {error}")))?;
        if self.catalog.knows(&hash) {
            Ok(())
        } else {
            Err(refused(
                "is not one this Sentinal was tested with (its SHA-256 is unknown)".into(),
            ))
        }
    }

    /// The setting and what is going on.
    pub fn status(&self) -> Option<ThinkStatus> {
        self.lock().map(|state| ThinkStatus {
            settings: state.settings.clone(),
            running: state.program.is_some(),
            waiting: u32::try_from(state.waiting.len()).unwrap_or(u32::MAX),
            problem: state.problem.clone(),
        })
    }

    /// Keep a failure for the model; nothing when it is off.
    pub(crate) fn offer(&self, failure: UnexplainedFailure) {
        let Some(mut state) = self.lock() else { return };
        if state.settings.is_none() || failure.lines.is_empty() {
            return;
        }
        if state.waiting.len() == MAX_WAITING {
            state.waiting.pop_front();
        }
        state.waiting.push_back(failure);
        drop(state);
        self.changed.notify_one();
    }

    /// Whether `caller` is the program started here.
    pub(crate) fn started_here(&self, caller: Option<u32>) -> Result<(), ThinkingError> {
        let state = self.lock().ok_or(ThinkingError::Lock)?;
        if caller.is_some() && caller == state.program {
            Ok(())
        } else {
            Err(ThinkingError::Stranger)
        }
    }

    /// Hand out the next failure. One not answered before this is dropped.
    pub fn next(&self) -> Option<UnexplainedFailure> {
        let mut state = self.lock()?;
        state.tries.give_up_handed();
        state.handed = state.waiting.pop_front();
        // A real failure goes before a test question.
        state.handed.clone().or_else(|| state.tries.next())
    }

    /// Take the answer to a test question; false when it is about a real failure.
    pub fn answered_try(
        &self,
        id: CommandId,
        line: Option<u32>,
        failed: bool,
        took_ms: Option<u64>,
    ) -> bool {
        self.lock()
            .is_some_and(|mut state| state.tries.answer(id, line, failed, took_ms))
    }

    /// The failure handed out last, if it is this one; each is answered once.
    pub(crate) fn answered(&self, command_id: CommandId) -> Option<UnexplainedFailure> {
        self.lock()?
            .handed
            .take_if(|failure| failure.command_id == command_id)
    }

    /// Run `program think run` whenever failures wait, until shutdown.
    pub async fn supervise(
        self: Arc<Self>,
        program: PathBuf,
        socket: PathBuf,
        mut shutdown: watch::Receiver<bool>,
    ) {
        loop {
            let wanted = self
                .lock()
                .is_some_and(|state| !state.waiting.is_empty() || state.tries.waiting());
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
                if let Err(problem) = ended {
                    // Not again for the same failures: it would fail again.
                    tracing::warn!(%problem, "the local model stopped");
                    state.waiting.clear();
                    state.handed = None;
                    state.tries.fail_all();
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

    fn lock(&self) -> Option<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| tracing::error!("local model state lock poisoned"))
            .ok()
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

fn check_program(server: &str) -> Result<(), ThinkingError> {
    use std::os::unix::fs::PermissionsExt;
    let path = Path::new(server);
    let runs = path.is_absolute()
        && std::fs::metadata(path)
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0);
    if runs {
        Ok(())
    } else {
        Err(ThinkingError::Refused(format!(
            "'{server}' is not a program at an absolute path"
        )))
    }
}

fn save(path: &Path, settings: &ThinkSettings) -> std::io::Result<()> {
    use std::io::Write;
    let next = path.with_extension("json.new");
    let _ = std::fs::remove_file(&next);
    let mut file = private_fs::private_file_options()
        .write(true)
        .create_new(true)
        .open(&next)?;
    file.write_all(&serde_json::to_vec_pretty(settings)?)?;
    file.sync_all()?;
    std::fs::rename(&next, path)
}
