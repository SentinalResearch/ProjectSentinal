//! Sentinal's own model file: a separate download, once for each Machine
//! (`docs/MODEL_ENGINE_DESIGN.md`, E3).
//!
//! The list of checksums the owner signs with the model is also compiled in
//! here, so this signed program accepts exactly that file and no other.

use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// What `scripts/ship-model.sh` publishes.
const SUMS: &str = include_str!("../../../packaging/model/SHA256SUMS");
/// The GitHub release that holds the model; never a version of Sentinal.
const TAG: &str = "model-1";
const BYTES: u64 = 1_202_490_336;
/// Left free on the disk, for the database and the logs.
const SPARE: u64 = 1_000_000_000;

/// Why there is no model file.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// Nobody could be asked.
    #[error("{0} Run it in a terminal to answer, or pass --yes.")]
    Unasked(String),
    /// The owner said no.
    #[error("nothing was downloaded. A file you already have: sentinal think on --model FILE")]
    Declined,
    /// It does not fit.
    #[error("the disk has {free} free; the model needs {needed}, with 1 GB to spare")]
    Full {
        /// Free now.
        free: String,
        /// Still to download, and the spare room.
        needed: String,
    },
    /// The network or the server.
    #[error(
        "the download stopped (curl: {0}). Run the same command again; it goes on where it stopped"
    )]
    Stopped(String),
    /// GitHub answered, but not with the file.
    #[error("GitHub does not have this file now. It may not be published yet; a file you already have: sentinal think on --model FILE")]
    Missing,
    /// Another file than the one that was signed.
    #[error("the downloaded file is not the signed model, so it was deleted. Try again; if it happens twice, do not use it")]
    Wrong,
    /// The folder or the file.
    #[error("{0}: {1}")]
    File(PathBuf, std::io::Error),
}

/// One published model file.
#[derive(Debug, Clone)]
pub struct PublicModel {
    /// The file's name.
    pub name: String,
    /// Where it is.
    pub url: String,
    /// SHA-256, lowercase hex.
    pub sha256: String,
    /// Its exact size.
    pub bytes: u64,
    /// What curl may use, such as `=https`.
    pub protocols: &'static str,
}

/// Where model files go: shared by every Sentinal of this user, and in no backup.
pub fn folder() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"));
    Some(data.or_else(home)?.join("sentinal-models"))
}

impl PublicModel {
    /// The one this release was measured with.
    pub fn current() -> Self {
        let (sha256, name) = SUMS
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find(|(_, name)| name.ends_with(".gguf"))
            .unwrap_or_default();
        PublicModel {
            name: name.into(),
            url: format!(
                "https://github.com/{}/releases/download/{TAG}/{name}",
                crate::release_args::DEFAULT_RELEASE_REPO
            ),
            sha256: sha256.into(),
            bytes: BYTES,
            protocols: "=https",
        }
    }

    /// The file in `dir`. When it is not there: ask, download and check it.
    pub fn get(
        &self,
        dir: &Path,
        yes: bool,
        interactive: bool,
        input: &mut impl BufRead,
        out: &mut dyn Write,
    ) -> Result<PathBuf, DownloadError> {
        let file = dir.join(&self.name);
        if size(&file) == Some(self.bytes) {
            return Ok(file);
        }
        let question = format!(
            "The model is a separate download: {} from {} (Apache License 2.0). It goes to {}.",
            gigabytes(self.bytes),
            self.url,
            dir.display()
        );
        if !yes && !interactive {
            return Err(DownloadError::Unasked(question));
        }
        let _ = writeln!(out, "{question}");
        if !yes && !agreed(input, out) {
            return Err(DownloadError::Declined);
        }
        self.download(dir, &file)?;
        Ok(file)
    }

    fn download(&self, dir: &Path, file: &Path) -> Result<(), DownloadError> {
        use std::os::unix::fs::DirBuilderExt;
        let problem = |path: &Path| {
            let path = path.to_path_buf();
            move |error| DownloadError::File(path, error)
        };
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(problem(dir))?;
        let part = dir.join(format!("{}.part", self.name));
        let mut have = size(&part).unwrap_or(0);
        if have > self.bytes {
            std::fs::remove_file(&part).map_err(problem(&part))?;
            have = 0;
        }
        if have < self.bytes {
            let needed = self.bytes - have + SPARE;
            if let Some(free) = free_bytes(dir).filter(|free| *free < needed) {
                return Err(DownloadError::Full {
                    free: gigabytes(free),
                    needed: gigabytes(needed),
                });
            }
            self.curl(&part)?;
        }
        if hash(&part).map_err(problem(&part))? != self.sha256 {
            std::fs::remove_file(&part).map_err(problem(&part))?;
            return Err(DownloadError::Wrong);
        }
        std::fs::rename(&part, file).map_err(problem(file))
    }

    /// Goes on after what `part` already holds. The bar goes to stderr.
    fn curl(&self, part: &Path) -> Result<(), DownloadError> {
        let status = Command::new("curl")
            .args(["--proto", self.protocols, "--proto-redir", self.protocols])
            .args(["--tlsv1.2", "--fail", "--location", "--max-redirs", "3"])
            .args(["--connect-timeout", "20", "--retry", "3"])
            // Slower than 1 KB/s for a minute is a dead connection.
            .args(["--speed-limit", "1024", "--speed-time", "60"])
            .args(["--max-filesize", &self.bytes.to_string()])
            .args(["--progress-bar", "--user-agent", "sentinal-model"])
            .args(["--continue-at", "-", "--output"])
            .arg(part)
            .arg(&self.url)
            .stdin(Stdio::null())
            .status()
            .map_err(|error| DownloadError::Stopped(error.to_string()))?;
        match status.code() {
            Some(0) => Ok(()),
            // An HTTP error, such as 404.
            Some(22) => Err(DownloadError::Missing),
            _ => Err(DownloadError::Stopped(status.to_string())),
        }
    }
}

fn agreed(input: &mut impl BufRead, out: &mut dyn Write) -> bool {
    let _ = write!(out, "Download it? [y/N] ");
    let _ = out.flush();
    let mut answer = String::new();
    let _ = input.by_ref().take(64).read_line(&mut answer);
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn size(path: &Path) -> Option<u64> {
    let found = std::fs::metadata(path).ok()?;
    found.is_file().then_some(found.len())
}

fn hash(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// Free room at `dir`; `None` when `df` does not say.
fn free_bytes(dir: &Path) -> Option<u64> {
    let done = Command::new("df").arg("-Pk").arg(dir).output().ok()?;
    let text = String::from_utf8(done.stdout).ok()?;
    let blocks: u64 = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    blocks.checked_mul(1024)
}

fn gigabytes(bytes: u64) -> String {
    format!("{}.{} GB", bytes / 1_000_000_000, bytes / 100_000_000 % 10)
}
