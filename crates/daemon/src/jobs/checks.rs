//! What must hold before a Job may start: its folder, program, inputs, disk
//! space and code. Looking changes nothing and runs only `git`.

use protocol::{render_command_line, CodeVersion, JobSpec, ShellDialect, Timestamp};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// Less free space than this and a Job is held: training fills disks.
pub const MIN_FREE_DISK_BYTES: u64 = 5 << 30;
/// How long `git` may take on a large repository.
const GIT_TIMEOUT: Duration = Duration::from_secs(2);

/// What the checks found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Checked {
    /// Each one stops the Job.
    pub problems: Vec<String>,
    /// Worth saying, but no reason to stop.
    pub notes: Vec<String>,
    /// The code in the folder now, if it is in git.
    pub code: Option<CodeVersion>,
}

impl Checked {
    /// A check that did not finish says nothing good about a Job.
    pub fn stopped() -> Self {
        Checked {
            problems: vec!["The checks stopped unexpectedly. Check again.".into()],
            ..Checked::default()
        }
    }
}

/// What a check needs to know about this Machine.
pub struct Place<'a> {
    /// The owner's home, for `~/`.
    pub home: &'a Path,
    /// The shell Jobs run in.
    pub shell: &'a str,
    /// `PATH` of a login shell, if it could be read.
    pub search_path: Option<&'a str>,
    /// Free bytes on the disk holding a folder, if known.
    pub free_disk: &'a (dyn Fn(&Path) -> Option<u64> + Sync),
}

/// Look at everything `spec` needs.
pub fn check(spec: &JobSpec, place: &Place<'_>) -> Checked {
    let mut found = Checked::default();
    let cwd = expand(&spec.cwd, place.home);
    if !cwd.is_absolute() {
        found.problems.push(format!(
            "The folder must be a full path or start with ~/: {}",
            spec.cwd
        ));
        return found;
    }
    if !cwd.is_dir() {
        found
            .problems
            .push(format!("Folder not found: {}", spec.cwd));
        return found;
    }
    if let Err(problem) = argv(&spec.command, place.shell, spec.gpu_memory_bytes.map(|_| 0)) {
        found.problems.push(problem);
    }
    if let Some(resume) = &spec.resume {
        if let Err(problem) = argv(resume, place.shell, spec.gpu_memory_bytes.map(|_| 0)) {
            found.problems.push(format!("Resume command: {problem}"));
        }
        check_program(resume, &cwd, place, &mut found);
    }
    for input in &spec.inputs {
        if !within(&cwd, input, place.home).exists() {
            found.problems.push(format!("Input not found: {input}"));
        }
    }
    check_program(&spec.command, &cwd, place, &mut found);
    if let Some(free) = (place.free_disk)(&cwd) {
        if free < MIN_FREE_DISK_BYTES {
            found.problems.push(format!(
                "Only {} is free on this disk. A Job needs at least {}.",
                gigabytes(free),
                gigabytes(MIN_FREE_DISK_BYTES)
            ));
        }
    }
    match code_version(&cwd) {
        Ok(code) => found.code = code,
        Err(reason) => found
            .notes
            .push(format!("The code version is not known: {reason}.")),
    }
    found
}

/// The command as a Session's initial Command. The Job's line replaces the
/// interactive shell, so the Session ends with it and keeps its exit code; a
/// failure anywhere in a pipeline counts. `gpu` is the only one it sees.
pub fn argv(command: &str, shell: &str, gpu: Option<u32>) -> Result<Vec<String>, String> {
    let dialect = ShellDialect::from_shell_path(shell)
        .ok_or_else(|| format!("Jobs need bash, zsh or fish; this Machine uses {shell}."))?;
    let mut argv = vec!["exec".to_string()];
    if let Some(gpu) = gpu {
        // In the command, not the Session's environment: the owner's shell
        // files run in between and may set these. CUDA counts the fastest GPU
        // first unless told to count as `nvidia-smi` does.
        argv.extend([
            "env".to_string(),
            "CUDA_DEVICE_ORDER=PCI_BUS_ID".to_string(),
            format!("CUDA_VISIBLE_DEVICES={gpu}"),
        ]);
    }
    argv.push(shell.to_string());
    match dialect {
        ShellDialect::Bash | ShellDialect::Zsh => {
            argv.extend(["-o".to_string(), "pipefail".to_string()]);
        }
        ShellDialect::Fish if command.replace("||", "").contains('|') => {
            return Err(
                "fish returns only the last exit code of a pipeline, so a crash could look like \
                 success. Put the pipeline in a script, or run it with bash -o pipefail -c."
                    .into(),
            );
        }
        ShellDialect::Fish => {}
    }
    argv.extend(["-c".to_string(), command.to_string()]);
    render_command_line(&argv, dialect)
        .map_err(|_| "The command is too long for one line. Put it in a script.".to_string())?;
    Ok(argv)
}

/// `~/` made absolute.
pub fn expand(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if path == "~" => home.to_path_buf(),
        None => PathBuf::from(path),
    }
}

/// A path the owner gave relative to the Job's folder.
pub fn within(cwd: &Path, path: &str, home: &Path) -> PathBuf {
    cwd.join(expand(path, home))
}

/// When a file last changed, in the wall clock's milliseconds.
pub fn modified(path: &Path) -> Option<Timestamp> {
    let at = path.metadata().ok()?.modified().ok()?;
    let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok().map(Timestamp)
}

/// Bytes as the owner reads them.
pub fn gigabytes(bytes: u64) -> String {
    let value = bytes as f64 / (1_u64 << 30) as f64;
    if value >= 10.0 || value.fract() < 0.05 {
        format!("{value:.0} GB")
    } else {
        format!("{value:.1} GB")
    }
}

fn check_program(command: &str, cwd: &Path, place: &Place<'_>, found: &mut Checked) {
    let Some(program) = first_program(command) else {
        return;
    };
    if program.contains('/') {
        let path = within(cwd, program, place.home);
        if !path.is_file() {
            found.problems.push(format!("Program not found: {program}"));
        } else if !executable(&path) {
            found
                .problems
                .push(format!("Not allowed to run as a program: {program}"));
        }
        return;
    }
    let Some(search_path) = place.search_path else {
        return;
    };
    let listed = std::env::split_paths(search_path)
        .map(|dir| dir.join(program))
        .any(|path| path.is_file() && executable(&path));
    if !listed {
        // An interactive shell may still know it: an alias, or conda's PATH.
        let text = format!(
            "{program} is not on your login PATH. It may still be set up in your shell's own file."
        );
        // The command to resume with usually starts the same program.
        if !found.notes.contains(&text) {
            found.notes.push(text);
        }
    }
}

/// The program a line starts, when that is plain to see. A shell word or
/// anything quoted or expanded is left alone rather than guessed at.
fn first_program(command: &str) -> Option<&str> {
    const SHELL_WORDS: &[&str] = &[
        ".", ":", "[", "[[", "alias", "case", "cd", "echo", "eval", "exec", "export", "false",
        "for", "function", "if", "pushd", "set", "source", "test", "time", "true", "ulimit",
        "umask", "unset", "until", "while",
    ];
    let word = command
        .split_whitespace()
        .find(|word| !is_assignment(word))?;
    let plain = word
        .strip_prefix("~/")
        .unwrap_or(word)
        .chars()
        .all(|c| c.is_alphanumeric() || "-_./+@:,%".contains(c));
    (plain && !SHELL_WORDS.contains(&word)).then_some(word)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

/// The commit checked out in `cwd`, or `None` when it is not in git.
fn code_version(cwd: &Path) -> Result<Option<CodeVersion>, String> {
    let (ok, commit) = git(cwd, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
    let commit = commit.trim().to_string();
    if !ok || commit.is_empty() {
        return Ok(None);
    }
    // Untracked files are left out: a Job's own output would count as a change.
    let (clean, _) = git(cwd, &["diff", "--quiet", "--no-ext-diff", "HEAD", "--"])?;
    Ok(Some(CodeVersion {
        commit,
        dirty: !clean,
    }))
}

fn git(cwd: &Path, args: &[&str]) -> Result<(bool, String), String> {
    // A repository may name a helper for `git` to run; looking needs none.
    let mut child = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "git could not be run".to_string())?;
    let deadline = Instant::now() + GIT_TIMEOUT;
    // Neither command prints more than one line, so its pipe cannot fill.
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("git took too long".into());
            }
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|_| "git could not be read".to_string())?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sentinal-job-check-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn spec(cwd: &Path, command: &str) -> JobSpec {
        JobSpec {
            name: "job".into(),
            cwd: cwd.display().to_string(),
            command: command.into(),
            ..JobSpec::default()
        }
    }

    fn look(spec: &JobSpec, free: u64) -> Checked {
        check(
            spec,
            &Place {
                home: Path::new("/nonexistent-home"),
                shell: "/bin/zsh",
                search_path: Some("/bin:/usr/bin"),
                free_disk: &|_| Some(free),
            },
        )
    }

    const PLENTY: u64 = 500 << 30;

    #[test]
    fn a_job_with_everything_in_place_has_no_problems() {
        let dir = folder("ready");
        std::fs::write(dir.join("data.txt"), "x").unwrap();
        let mut job = spec(&dir, "CUDA_VISIBLE_DEVICES=0 ls data.txt | cat");
        job.inputs = vec!["data.txt".into()];
        assert_eq!(look(&job, PLENTY), Checked::default());
    }

    #[test]
    fn each_missing_thing_is_named() {
        let dir = folder("missing");
        std::fs::write(dir.join("notes.sh"), "x").unwrap();
        let mut job = spec(&dir, "./train.sh");
        job.inputs = vec!["data".into()];
        assert_eq!(
            look(&job, 1 << 30).problems,
            [
                "Input not found: data",
                "Program not found: ./train.sh",
                "Only 1 GB is free on this disk. A Job needs at least 5 GB."
            ]
        );
        assert_eq!(
            look(&spec(&dir, "./notes.sh"), PLENTY).problems,
            ["Not allowed to run as a program: ./notes.sh"]
        );
        assert_eq!(
            look(&spec(&dir.join("gone"), "ls"), PLENTY).problems,
            [format!("Folder not found: {}", dir.join("gone").display())]
        );
        assert!(look(&spec(Path::new("work"), "ls"), PLENTY).problems[0].contains("full path"));
    }

    #[test]
    fn a_program_only_the_interactive_shell_may_know_is_a_note_not_a_stop() {
        let found = look(&spec(&folder("conda"), "no-such-tool-here --x"), PLENTY);
        assert!(found.problems.is_empty());
        assert!(found.notes[0].starts_with("no-such-tool-here is not on your login PATH"));
    }

    #[test]
    fn shell_words_and_quoted_programs_are_not_guessed_at() {
        for line in [
            "cd a && ls",
            "\"$PY\" x",
            "for i in 1; do ls; done",
            "$(x)",
            "A=1",
        ] {
            assert_eq!(first_program(line), None, "{line}");
        }
        assert_eq!(first_program("A=1 B=2 python -m x"), Some("python"));
        assert_eq!(first_program("~/bin/run"), Some("~/bin/run"));
    }

    #[test]
    fn a_pipeline_reports_its_failure_or_is_refused() {
        let line = "python train.py | tee log.txt";
        assert_eq!(
            argv(line, "/bin/zsh", None).unwrap(),
            ["exec", "/bin/zsh", "-o", "pipefail", "-c", line]
        );
        assert!(argv(line, "/usr/bin/fish", None)
            .unwrap_err()
            .contains("pipeline"));
        assert!(argv("a || b", "/usr/bin/fish", None).is_ok());
        assert!(argv("ls", "/bin/tcsh", None).is_err());
        assert!(argv(&"'".repeat(700), "/bin/zsh", None).is_err());
    }

    #[test]
    fn the_code_version_is_the_commit_and_whether_tracked_files_changed() {
        let dir = folder("git");
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "{args:?}");
        };
        run(&["init"]);
        assert_eq!(code_version(&dir), Ok(None), "no commit yet");
        std::fs::write(dir.join("train.py"), "1").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "one"]);
        let first = code_version(&dir).unwrap().unwrap();
        assert_eq!((first.commit.len(), first.dirty), (40, false));
        std::fs::write(dir.join("checkpoint.pt"), "made by a run").unwrap();
        assert_eq!(code_version(&dir), Ok(Some(first.clone())));
        std::fs::write(dir.join("train.py"), "2").unwrap();
        let changed = code_version(&dir).unwrap().unwrap();
        assert_eq!(
            (changed.commit == first.commit, changed.dirty),
            (true, true)
        );
    }
}
