//! The model files and the programs for them that are already on this Machine.
//! A browser chooses between these; it can never name a path.

use protocol::{ModelEngine, ModelFile};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

/// Sentinal's own engine, which is also how it is told from `llama-server`.
const OWN_ENGINE: &str = "sentinal-engine";
const LLAMA_SERVER: &str = "llama-server";
/// Beside `PATH`, which a service starts without: where Homebrew installs.
const MORE_PROGRAM_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// Files looked at in the model folder.
const MAX_FILES: usize = 16;

/// Where to look.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The folder with model files.
    pub models: Option<PathBuf>,
    /// The folder Sentinal's own programs are in.
    pub own_programs: Option<PathBuf>,
    /// Folders that may have `llama-server`.
    pub programs: Vec<PathBuf>,
}

impl Places {
    /// The folder of model files (as `folder` in `crates/cli/src/think_download.rs`),
    /// the folder of this program, and `PATH`.
    pub fn of_this_machine() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Places {
            models: model_folder(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")),
            own_programs: std::env::current_exe()
                .ok()
                .and_then(|program| program.parent().map(Path::to_path_buf)),
            programs: std::env::split_paths(&path)
                .chain(MORE_PROGRAM_DIRS.map(PathBuf::from))
                .collect(),
        }
    }
}

fn model_folder(xdg_data: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let data = xdg_data
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let data = data.or_else(|| Some(PathBuf::from(home?).join(".local/share")))?;
    Some(data.join("sentinal-models"))
}

/// A file as it was when it was read.
type AsRead = (u64, Option<SystemTime>);

pub(super) struct Catalog {
    known: Vec<String>,
    places: Places,
    /// SHA-256 of files already read: they are over a gigabyte.
    read: Mutex<HashMap<PathBuf, (AsRead, String)>>,
}

impl Catalog {
    pub(super) fn new(known: Vec<String>) -> Self {
        Catalog {
            known,
            places: Places::default(),
            read: Mutex::default(),
        }
    }

    pub(super) fn know(&mut self, known: Vec<String>) {
        self.known = known;
    }

    pub(super) fn look_in(&mut self, places: Places) {
        self.places = places;
    }

    pub(super) fn knows(&self, hash: &str) -> bool {
        self.known.iter().any(|known| known == hash)
    }

    /// The known model files, by name, with `in_use` wherever that is.
    pub(super) fn models(&self, in_use: Option<&Path>) -> Vec<(PathBuf, ModelFile)> {
        let folder = self
            .places
            .models
            .as_ref()
            .and_then(|folder| std::fs::read_dir(folder).ok());
        let mut paths: Vec<PathBuf> = folder
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "gguf"))
            .collect();
        paths.sort();
        paths.truncate(MAX_FILES);
        if let Some(path) = in_use.filter(|path| !paths.iter().any(|known| known == path)) {
            paths.insert(0, path.to_path_buf());
        }
        paths
            .into_iter()
            .filter_map(|path| self.look_at(&path).map(|file| (path, file)))
            .collect()
    }

    fn look_at(&self, path: &Path) -> Option<ModelFile> {
        let facts = std::fs::metadata(path).ok().filter(|file| file.is_file())?;
        let as_read = (facts.len(), facts.modified().ok());
        // Held while reading, so two pages do not read the same file at once.
        let mut read = self.read.lock().ok()?;
        let known = read
            .get(path)
            .filter(|(before, _)| *before == as_read)
            .map(|(_, hash)| hash.clone());
        let id = match known {
            Some(id) => id,
            None => {
                let id = hash(path).ok()?;
                read.insert(path.to_path_buf(), (as_read, id.clone()));
                id
            }
        };
        self.knows(&id).then(|| ModelFile {
            id,
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size_bytes: facts.len(),
        })
    }

    /// What can run a model here, Sentinal's own first.
    pub(super) fn engines(&self) -> Vec<(ModelEngine, PathBuf)> {
        let own = self
            .places
            .own_programs
            .iter()
            .map(|dir| dir.join(OWN_ENGINE));
        let llama = self
            .places
            .programs
            .iter()
            .map(|dir| dir.join(LLAMA_SERVER));
        [
            (ModelEngine::Sentinal, own.collect::<Vec<_>>()),
            (ModelEngine::LlamaServer, llama.collect()),
        ]
        .into_iter()
        .filter_map(|(engine, places)| {
            let found = places
                .into_iter()
                .find(|path| path.is_absolute() && path.is_file())?;
            Some((engine, found))
        })
        .collect()
    }
}

/// Which engine a program is.
pub(super) fn engine_of(program: &str) -> ModelEngine {
    if Path::new(program)
        .file_name()
        .is_some_and(|name| name == OWN_ENGINE)
    {
        ModelEngine::Sentinal
    } else {
        ModelEngine::LlamaServer
    }
}

pub(super) fn hash(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::model_folder;
    use std::path::PathBuf;

    #[test]
    fn model_files_are_where_sentinal_think_puts_them() {
        let folder = |xdg: Option<&str>| model_folder(xdg.map(Into::into), Some("/home/me".into()));
        let usual = Some(PathBuf::from("/home/me/.local/share/sentinal-models"));
        assert_eq!(folder(None), usual);
        assert_eq!(folder(Some("not/absolute")), usual);
        assert_eq!(folder(Some("/data")), Some("/data/sentinal-models".into()));
        assert_eq!(model_folder(None, None), None);
    }
}
