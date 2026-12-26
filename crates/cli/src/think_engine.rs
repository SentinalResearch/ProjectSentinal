//! Sentinal's own model program, `sentinal-engine` (`engine/engine.cpp`).
//!
//! It is asked over its standard input and output, so there is no port and no
//! key. It can only answer with a line number.

use crate::think_model::{question, threads, ModelError, SYSTEM};
use protocol::UnexplainedFailure;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

/// The program's file name, which is how it is told from `llama-server`.
pub const PROGRAM: &str = "sentinal-engine";
/// The engine itself gives up after 20 seconds and says so.
const ANSWER_DEADLINE: Duration = Duration::from_secs(25);
const START_DEADLINE: Duration = Duration::from_secs(90);
/// What follows a question: the model's turn, with its answer begun.
const TAIL: &str = "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n{\"line\":";

/// Memory needed beside the model file: what it works with (measured: 1 GB) and
/// some for everything else on the Machine.
const ROOM: u64 = 1_800_000_000;

/// A loaded engine; it ends when this is dropped.
pub struct Engine {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    _child: Child,
}

impl Engine {
    /// Whether `program` is Sentinal's own engine.
    pub fn is(program: &str) -> bool {
        Path::new(program)
            .file_name()
            .is_some_and(|name| name == PROGRAM)
    }

    /// Start `program`, or the faster one beside it that this processor can
    /// run, with `file`, and wait until it is loaded.
    pub async fn start(program: &str, file: &Path) -> Result<Self, ModelError> {
        if !runs_here() {
            let old = "needs a processor with AVX2, FMA, F16C and BMI2";
            return Err(ModelError::Server(old.into()));
        }
        room_for(file)?;
        let mut command = Command::new(best(Path::new(program), avx512()));
        command
            .arg("--model")
            .arg(file)
            .args(["--threads", &threads().to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // Apple's memory is shared, so its graphics part takes nothing from a
        // training run.
        if cfg!(target_os = "macos") {
            command.arg("--gpu");
        }
        let mut child = command
            .spawn()
            .map_err(|error| ModelError::Server(format!("did not start: {error}")))?;
        let gone = || ModelError::Server("has no input or output".into());
        let mut engine = Engine {
            input: child.stdin.take().ok_or_else(gone)?,
            output: BufReader::new(child.stdout.take().ok_or_else(gone)?),
            _child: child,
        };
        let head = format!("<|im_start|>system\n{SYSTEM}<|im_end|>\n<|im_start|>user\n");
        let first = format!("start {} {}\n{head}{TAIL}", head.len(), TAIL.len());
        match engine.say(&first, START_DEADLINE).await?.as_str() {
            "ready" => Ok(engine),
            other => Err(ModelError::Server(format!(
                "did not load: {}",
                other.trim_start_matches("error ")
            ))),
        }
    }

    /// The line of `failure` that shows the cause, from 1.
    pub async fn ask(&mut self, failure: &UnexplainedFailure) -> Result<Option<u32>, ModelError> {
        let (question, left_out) = question(failure);
        let lines = failure.lines.len() - left_out;
        let message = format!("ask {} {lines}\n{question}", question.len());
        let reply = self.say(&message, ANSWER_DEADLINE).await?;
        if let Some(reason) = reply.strip_prefix("error ") {
            return Err(ModelError::Unanswered(reason.into()));
        }
        let line: usize = reply
            .strip_prefix("line ")
            .and_then(|number| number.parse().ok())
            .filter(|line| *line <= lines)
            .ok_or_else(|| ModelError::Server("gave an unexpected answer".into()))?;
        Ok((line > 0)
            .then(|| u32::try_from(line + left_out).ok())
            .flatten())
    }

    /// Send one message and read the one line that answers it. After an error
    /// here the engine is of no more use: a late answer would look like the next.
    async fn say(&mut self, message: &str, deadline: Duration) -> Result<String, ModelError> {
        let exchange = async {
            self.input.write_all(message.as_bytes()).await?;
            self.input.flush().await?;
            let mut line = String::new();
            (&mut self.output).take(1_000).read_line(&mut line).await?;
            Ok::<_, std::io::Error>(line)
        };
        match tokio::time::timeout(deadline, exchange).await {
            Ok(Ok(line)) if line.ends_with('\n') => Ok(line.trim_end().to_owned()),
            Ok(Ok(_)) => Err(ModelError::Server("ended".into())),
            Ok(Err(error)) => Err(ModelError::Server(format!("ended: {error}"))),
            Err(_) => Err(ModelError::Server("took too long".into())),
        }
    }
}

/// Whether this processor has what every engine is built for.
fn runs_here() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// Whether it also has what `sentinal-engine-avx512` is built for.
fn avx512() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512cd")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512vnni");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// `program`, or its AVX-512 build when that is installed and can run.
fn best(program: &Path, avx512: bool) -> PathBuf {
    let faster = program.with_file_name(format!("{PROGRAM}-avx512"));
    if avx512 && faster.is_file() {
        faster
    } else {
        program.to_path_buf()
    }
}

/// Refuse a model that would push other programs out of memory. Only Linux
/// says how much is available; a Mac shrinks and swaps by itself.
fn room_for(file: &Path) -> Result<(), ModelError> {
    let (Ok(model), Ok(memory)) = (
        std::fs::metadata(file),
        std::fs::read_to_string("/proc/meminfo"),
    ) else {
        return Ok(());
    };
    short_of(model.len() + ROOM, &memory).map_or(Ok(()), |why| Err(ModelError::Server(why)))
}

/// What to say when `/proc/meminfo` shows less than `needed` bytes available.
fn short_of(needed: u64, meminfo: &str) -> Option<String> {
    let available: u64 = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse::<u64>()
        .ok()?
        * 1024;
    let tenths = |bytes: u64| format!("{}.{}", bytes / 1_000_000_000, bytes / 100_000_000 % 10);
    (available < needed).then(|| {
        format!(
            "was not started: it needs {} GB of free memory and {} GB are free",
            tenths(needed),
            tenths(available)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_that_does_not_fit_is_not_started() {
        let info = "MemTotal:  4000000 kB\nMemFree: 100 kB\nMemAvailable:    2000000 kB\n";
        let why = short_of(3_000_000_000, info).unwrap_or_default();
        assert!(
            why.contains("needs 3.0 GB") && why.contains("2.0 GB are free"),
            "{why}"
        );
        assert_eq!(short_of(2_000_000_000, info), None);
        // A system that does not say is not a reason to refuse.
        assert_eq!(short_of(u64::MAX, "MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn the_faster_build_is_used_only_where_it_is_installed_and_runs() {
        let dir = std::env::temp_dir().join(format!("sbest-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let program = dir.join(PROGRAM);
        assert_eq!(best(&program, true), program, "not installed");
        let faster = dir.join("sentinal-engine-avx512");
        assert!(std::fs::write(&faster, "").is_ok());
        assert_eq!(best(&program, true), faster);
        assert_eq!(best(&program, false), program, "an older processor");
        let _ = std::fs::remove_dir_all(dir);
    }
}
