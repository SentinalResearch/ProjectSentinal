//! Checkpoints a running Command has saved, and whether it could be stopped
//! without losing its work (J1, `docs/JOB_QUEUE_DESIGN.md`).
//!
//! Reads folder listings only: never a file's contents, and it changes nothing.

use protocol::{CheckpointSeen, PauseCheck, PauseVerdict, SessionId, Timestamp};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const SUFFIXES: [&str; 5] = ["pt", "pth", "ckpt", "safetensors", "keras"];
/// Folders that hold programs, not a run's results.
const SKIPPED: [&str; 5] = [
    "node_modules",
    "target",
    "venv",
    "site-packages",
    "__pycache__",
];
const MAX_DEPTH: usize = 5;
const MAX_ENTRIES: usize = 20_000;
/// A checkpoint untouched for this long is no longer being written.
const SETTLED_MS: i64 = 10_000;

/// A running Command to look at.
#[derive(Debug, Clone, PartialEq)]
pub struct RunningCommand {
    /// The Session it runs in.
    pub session_id: SessionId,
    /// Its text, when Sentinal saw it start.
    pub text: Option<String>,
    /// The folder it runs in.
    pub cwd: String,
    /// When it started.
    pub started_at: Timestamp,
    /// Whether its output looks like training.
    pub training: bool,
}

/// Judge one Command from its folder on disk.
pub fn check(command: &RunningCommand, now: Timestamp) -> PauseCheck {
    let result = |verdict, checkpoint, unknown_reason: Option<&str>| PauseCheck {
        session_id: command.session_id,
        verdict,
        unknown_reason: unknown_reason.map(str::to_owned),
        started_at: command.started_at,
        checkpoint,
        gpu_mem_bytes: None,
    };
    if command
        .text
        .as_deref()
        .is_some_and(watcher::is_model_server)
    {
        return result(PauseVerdict::Server, None, None);
    }
    match below(Path::new(&command.cwd), command.started_at) {
        Err(reason) => result(PauseVerdict::Unknown, None, Some(reason)),
        Ok(Saved {
            newest: Some(checkpoint),
            ..
        }) => {
            let settled = now.0.saturating_sub(checkpoint.saved_at.0) >= SETTLED_MS;
            let verdict = if settled && checkpoint.size_bytes > 0 {
                PauseVerdict::CheckpointSaved
            } else {
                PauseVerdict::CheckpointSaving
            };
            result(verdict, Some(checkpoint), None)
        }
        Ok(_) => result(PauseVerdict::NoCheckpoint, None, None),
    }
}

/// Checkpoints saved below a folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Saved {
    /// The newest one.
    pub newest: Option<CheckpointSeen>,
    /// When the one before it was saved: their distance is the usual wait.
    pub before: Option<Timestamp>,
}

/// The checkpoints below `root` that changed at or after `since`, or why they
/// cannot be known.
pub fn below(root: &Path, since: Timestamp) -> Result<Saved, &'static str> {
    if !root.is_absolute() {
        return Err("its folder is not known");
    }
    if root.parent().is_none() || std::env::var_os("HOME").is_some_and(|home| root == home) {
        // The whole home folder or disk: other programs' files would match.
        return Err("it was started in a folder too broad to search");
    }
    let scan = scan(root, since).ok_or("its folder cannot be read")?;
    if scan.stopped_early && scan.saved.newest.is_none() {
        return Err("its folder has too many files to search");
    }
    Ok(scan.saved)
}

struct Scan {
    saved: Saved,
    stopped_early: bool,
}

/// The newest checkpoint changed at or after `since` below `root`; `None` if
/// `root` cannot be read. Symbolic links are not followed.
fn scan(root: &Path, since: Timestamp) -> Option<Scan> {
    fs::read_dir(root).ok()?;
    let mut found = HashMap::<PathBuf, (i64, u64)>::new();
    let mut pending = vec![(root.to_path_buf(), 0_usize)];
    let mut seen = 0_usize;
    let mut stopped_early = false;
    'folders: while let Some((folder, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                stopped_early = true;
                break 'folders;
            }
            let (path, name) = (entry.path(), entry.file_name());
            let Some(name) = name.to_str() else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !name.starts_with('.') && !SKIPPED.contains(&name) && depth < MAX_DEPTH {
                    pending.push((path, depth + 1));
                }
                continue;
            }
            let model_file = path
                .extension()
                .and_then(|suffix| suffix.to_str())
                .is_some_and(|suffix| SUFFIXES.contains(&suffix));
            if !kind.is_file() || !model_file {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let Some(changed) = metadata
                .modified()
                .ok()
                .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                .and_then(|since_epoch| i64::try_from(since_epoch.as_millis()).ok())
            else {
                continue;
            };
            if changed < since.0 {
                continue;
            }
            let (at, size) = found.entry(checkpoint_of(&path, root)).or_default();
            *at = (*at).max(changed);
            *size = size.saturating_add(metadata.len());
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by(|(path, (at, _)), (other, (other_at, _))| other_at.cmp(at).then(other.cmp(path)));
    let before = found.get(1).map(|(_, (at, _))| Timestamp(*at));
    let newest = found
        .into_iter()
        .next()
        .map(|(path, (at, size))| CheckpointSeen {
            path: path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace(|character: char| character.is_control(), " "),
            saved_at: Timestamp(at),
            size_bytes: size,
        });
    Some(Scan {
        saved: Saved { newest, before },
        stopped_early,
    })
}

/// Files in a folder named `checkpoint-500` are one checkpoint; any other
/// file is its own.
fn checkpoint_of(file: &Path, root: &Path) -> PathBuf {
    file.parent()
        .filter(|parent| *parent != root)
        .filter(|parent| {
            parent
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().starts_with("checkpoint-"))
        })
        .unwrap_or(file)
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, SystemTime},
    };

    static NEXT: AtomicU32 = AtomicU32::new(0);
    const STARTED: i64 = 1_790_000_000_000;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "sentinal-checkpoints-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn file(&self, name: &str, bytes: usize, at: i64) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![0_u8; bytes]).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(at as u64))
                .unwrap();
        }

        fn check(&self, now: i64) -> PauseCheck {
            check(
                &command(&self.0.to_string_lossy(), "python train.py"),
                Timestamp(now),
            )
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn command(cwd: &str, text: &str) -> RunningCommand {
        RunningCommand {
            session_id: SessionId(1),
            text: Some(text.into()),
            cwd: cwd.into(),
            started_at: Timestamp(STARTED),
            training: true,
        }
    }

    #[test]
    fn the_newest_checkpoint_folder_is_one_checkpoint() {
        let folder = Folder::new();
        folder.file("out/checkpoint-1/model.safetensors", 5, STARTED + 1_000);
        folder.file("out/checkpoint-2/model.safetensors", 7, STARTED + 60_000);
        folder.file("out/checkpoint-2/optimizer.pt", 3, STARTED + 61_000);
        let result = folder.check(STARTED + 100_000);
        assert_eq!(result.verdict, PauseVerdict::CheckpointSaved);
        assert_eq!(
            result.checkpoint,
            Some(CheckpointSeen {
                path: "out/checkpoint-2".into(),
                saved_at: Timestamp(STARTED + 61_000),
                size_bytes: 10,
            })
        );
    }

    #[test]
    fn a_checkpoint_still_changing_or_empty_is_not_called_saved() {
        let folder = Folder::new();
        folder.file("model.pt", 5, STARTED + 60_000);
        assert_eq!(
            folder.check(STARTED + 60_000 + SETTLED_MS - 1).verdict,
            PauseVerdict::CheckpointSaving
        );
        assert_eq!(
            folder.check(STARTED + 60_000 + SETTLED_MS).verdict,
            PauseVerdict::CheckpointSaved
        );
        let empty = Folder::new();
        empty.file("model.pt", 0, STARTED + 1);
        assert_eq!(
            empty.check(STARTED + 900_000).verdict,
            PauseVerdict::CheckpointSaving
        );
    }

    #[test]
    fn files_from_before_the_command_and_from_packages_do_not_count() {
        let folder = Folder::new();
        folder.file("pretrained.safetensors", 5, STARTED - 1);
        folder.file("venv/lib/weights.pt", 5, STARTED + 5);
        folder.file(".cache/weights.pt", 5, STARTED + 5);
        folder.file("notes.txt", 5, STARTED + 5);
        let result = folder.check(STARTED + 900_000);
        assert_eq!(result.verdict, PauseVerdict::NoCheckpoint);
        assert_eq!(result.checkpoint, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_not_followed() {
        let (folder, elsewhere) = (Folder::new(), Folder::new());
        elsewhere.file("model.pt", 5, STARTED + 5);
        std::os::unix::fs::symlink(&elsewhere.0, folder.0.join("link")).unwrap();
        assert_eq!(
            folder.check(STARTED + 900_000).verdict,
            PauseVerdict::NoCheckpoint
        );
    }

    #[test]
    fn a_folder_sentinal_cannot_search_is_unknown_with_a_reason() {
        for cwd in ["", "work/run", "/", "/no/such/folder/here"] {
            let result = check(&command(cwd, "python train.py"), Timestamp(STARTED));
            assert_eq!(result.verdict, PauseVerdict::Unknown, "{cwd}");
            assert!(result.unknown_reason.is_some(), "{cwd}");
        }
    }

    #[test]
    fn a_model_server_has_nothing_to_lose() {
        let result = check(
            &command("/", "vllm serve Qwen/Qwen3-8B"),
            Timestamp(STARTED),
        );
        assert_eq!(result.verdict, PauseVerdict::Server);
    }
}
