//! The rules behind [`crate::failure`]: which line proves the reason.
//!
//! They run once, when a Command ended with an error. Each returns the index
//! of a line; the most exact rule comes first.

use protocol::FailureReason::{self, *};
use regex::Regex;
use std::sync::OnceLock;

/// A program's own error message is looked for this close to the end.
const NEAR_END: usize = 20;

type Found = Option<(FailureReason, usize)>;

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        fn $name() -> Option<&'static Regex> {
            static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
            PATTERN.get_or_init(|| Regex::new($text).ok()).as_ref()
        }
    };
}

// Reasons a single line can state.
pattern!(
    gpu_memory,
    r"(?i)\b(?:cuda|mps backend|hip|gpu|xpu)\b.*out of memory|OutOfMemoryError: (?:CUDA|HIP)|CUDA_ERROR_OUT_OF_MEMORY|No available memory for the cache blocks"
);
pattern!(
    missing_module,
    r"No module named|Cannot find (?:module|package) ['\x22]|ERR_MODULE_NOT_FOUND|Can't locate \S+\.pm in @INC|no required module provides package|cannot load such file --|there is no package called"
);
pattern!(
    port_in_use,
    r"(?i)EADDRINUSE|address already in use|port \d+ is (?:already )?(?:in use|allocated)|port is already allocated"
);
pattern!(
    disk_full,
    r"(?i)no space left on device|ENOSPC|disk quota\b.*\bexceeded|not enough (?:free )?(?:disk )?space on"
);
pattern!(
    not_found,
    r"(?i)command not found|^\S+: (?:line )?\d+: \S+: not found$|unknown command:? "
);
pattern!(
    permission,
    r"(?i)\bpermission denied\b|EACCES|operation not permitted"
);
pattern!(
    missing_file,
    r"(?i)no such file or directory|ENOENT|FileNotFoundError|cannot find the (?:file|path) specified"
);

// Compilers and linkers.
pattern!(
    compiler_error,
    r"^\S[^:]*(?::\d+){1,2}: (?:fatal )?error: |^error\[E\d+\]: |\(\d+,\d+\): error TS\d+: |:\d+:\d+ - error TS\d+: |^\S+\.go:\d+:\d+: |^CMake Error at |^\S+: fatal error: "
);
pattern!(plain_rust_error, r"^error: ");
pattern!(
    linker_error,
    r"undefined reference to|^ld: (?:library|framework|cannot find|unknown)|cannot find -l|multiple definition of|^duplicate symbol "
);
pattern!(
    no_rule,
    r"\*\*\* (?:No rule to make target|missing separator|No targets)"
);

// Exceptions.
pattern!(python_header, r"Traceback \(most recent call last\):\s*$");
pattern!(
    python_syntax,
    r"^(?:SyntaxError|IndentationError|TabError): "
);
pattern!(
    stack_exception,
    r#"^(?:Uncaught |Caused by: |Exception in thread "[^"]*" )?[\w.$]*(?:Error|Exception|Throwable)(?: \[\w+\])?(?:: |$)"#
);
pattern!(stack_frame, r"^\s+at ");
pattern!(rust_panic, r"^(?:thread '.*' (?:\(\d+\) )?)?panicked at ");
pattern!(
    other_crash,
    r"^panic: |^(?:PHP )?(?:Fatal|Parse) error: |: .* \(\w+(?:Error|Exception)\)$"
);

// Tests.
pattern!(pytest_end, r"^=+ .*\b(?:failed|errors?)\b.* =+$");
pattern!(pytest_summary, r"^(?:FAILED|ERROR) \S+.* - ");
pattern!(pytest_detail, r"^E\s+\S");
pattern!(
    tests_failed,
    r"^test result: FAILED|^FAILED \((?:failures|errors)="
);

// A program's own words.
pattern!(
    own_error,
    r"(?i:^(?:fatal|error|err!|[\w./+-]+: (?:fatal )?error)(?: \([^)]*\))?: )|^npm (?:ERR!|error) (?:Missing|Could not|Invalid|enoent)|Error response from daemon: |^CONFLICT \(|^\S+: line \d+: "
);
pattern!(
    empty_words,
    r"(?i)could not compile|aborting due to|collect2: |linker command failed|recipe (?:for target )?.*failed|\*\*\* .*\bError \d+|error is not recoverable|child returned status|previous errors?\b|could not read from remote|command failed with exit code|exited with code|waiting for unfinished jobs"
);
pattern!(
    harmless,
    r"(?i)\bretry|\bretrying|\bskipp|\bignor|\bwarn|\bnot fatal|\bcontinuing|\b0 errors?\b|\bno errors?\b|\brecovered"
);

fn is(pattern: Option<&'static Regex>, line: &str) -> bool {
    pattern.is_some_and(|regex| regex.is_match(line))
}

/// A line that names a compiler error; kept in a long build.
pub(crate) fn is_compiler_error(line: &str) -> bool {
    is(compiler_error(), line)
}

/// A line that may be the real error, worth keeping when it scrolls away.
pub(crate) fn may_be_an_error(line: &str) -> bool {
    !is(harmless(), line)
        && !is(empty_words(), line)
        && (is_compiler_error(line) || is(own_error(), line) || stated(line).is_some())
}

/// Ctrl-C, Ctrl-Z, Ctrl-\ and a closed pipe: a person or the pipe ended it.
pub(crate) fn ended_by_a_person(exit_code: i32) -> bool {
    matches!(exit_code, 130 | 131 | 141 | 146 | 148)
}

/// Programs whose exit code 1 is an answer ("no match"), not a failure.
pub(crate) fn answers_with_its_exit_code(command: &str, exit_code: i32) -> bool {
    let last = command.rsplit('|').next().unwrap_or(command);
    exit_code == 1
        && matches!(
            program(last),
            "grep"
                | "egrep"
                | "rg"
                | "diff"
                | "cmp"
                | "test"
                | "["
                | "[["
                | "false"
                | "which"
                | "pgrep"
        )
}

/// The file name of the program a Command starts.
pub(crate) fn program(command: &str) -> &str {
    command
        .split_whitespace()
        .find(|word| !word.contains('='))
        .map_or("", |word| word.rsplit('/').next().unwrap_or(word))
}

/// The reason for a failure and the index of the line that proves it.
pub(crate) fn find(
    command: &str,
    exit_code: i32,
    lines: &[&str],
) -> (FailureReason, Option<usize>) {
    if exit_code == 137 {
        let line = lines.iter().rposition(|line| is_killed(line));
        return (Killed, line);
    }
    let found = tests(lines)
        .or_else(|| python(lines))
        .or_else(|| panic(lines))
        .or_else(|| stack(lines))
        .or_else(|| build(lines))
        .or_else(|| known_words(lines))
        .or_else(|| killed(lines))
        .or_else(|| own_words(command, lines));
    match (found, exit_code) {
        (Some((reason, line)), _) => (reason, Some(line)),
        (None, 127) => (CommandNotFound, None),
        (None, 126) => (PermissionDenied, None),
        (None, _) => (Unknown, None),
    }
}

/// A shell saying that a program it ran was killed, just before the end.
fn killed(lines: &[&str]) -> Found {
    let line = lines.iter().rposition(|line| is_killed(line))?;
    (line + 3 >= lines.len()).then_some((Killed, line))
}

fn is_killed(line: &str) -> bool {
    let line = line.trim();
    line == "Killed" || line.starts_with("Killed: ") || line.contains(" Killed  ")
}

/// The reason a line states in so many words.
fn stated(line: &str) -> Option<FailureReason> {
    [
        (gpu_memory(), OutOfGpuMemory),
        (missing_module(), MissingModule),
        (port_in_use(), PortInUse),
        (disk_full(), DiskFull),
        (not_found(), CommandNotFound),
        (permission(), PermissionDenied),
        (missing_file(), MissingFile),
    ]
    .into_iter()
    .find(|(pattern, _)| is(*pattern, line))
    .map(|(_, reason)| reason)
}

/// pytest: its one-line summary, else the first `E` line.
fn tests(lines: &[&str]) -> Found {
    if !lines.iter().any(|line| is(pytest_end(), line.trim())) {
        return None;
    }
    let line = lines
        .iter()
        .position(|line| is(pytest_summary(), line))
        .or_else(|| lines.iter().position(|line| is(pytest_detail(), line)))?;
    Some((stated(lines[line]).unwrap_or(TestFailed), line))
}

/// Python: the last line of the final exception, not its header.
fn python(lines: &[&str]) -> Found {
    let headers = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| is(python_header(), line))
        .map(|(index, _)| index);
    let raised = headers
        .filter_map(|header| {
            let indent = indent(lines[header]);
            let after = lines[header + 1..]
                .iter()
                .position(|line| indent_at_most(line, indent))?;
            Some(header + 1 + after)
        })
        // This one only says that another process failed.
        .rfind(|line| !lines[*line].contains("ChildFailedError"));
    let line = match raised {
        Some(line) if lines.len() - line <= NEAR_END * 2 => line,
        _ => lines.iter().rposition(|line| is(python_syntax(), line))?,
    };
    if lines[line].starts_with("KeyboardInterrupt") {
        return None;
    }
    let reason = stated(lines[line]).unwrap_or(if in_tests(lines) {
        TestFailed
    } else {
        ProgramError
    });
    Some((reason, line))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn indent_at_most(line: &str, most: usize) -> bool {
    indent(line) <= most
}

fn in_tests(lines: &[&str]) -> bool {
    lines.iter().any(|line| is(tests_failed(), line))
}

/// Rust: the message, which newer versions print on the line after.
fn panic(lines: &[&str]) -> Found {
    let line = lines.iter().position(|line| is(rust_panic(), line))?;
    let line = if lines[line].ends_with(':') && line + 1 < lines.len() {
        line + 1
    } else {
        line
    };
    let reason = if in_tests(lines) {
        TestFailed
    } else {
        ProgramError
    };
    Some((reason, line))
}

/// JavaScript, Java and others: the last error above a list of `at` frames.
fn stack(lines: &[&str]) -> Found {
    let line = (0..lines.len())
        .rev()
        .find(|index| {
            is(stack_exception(), lines[*index])
                && lines
                    .iter()
                    .skip(index + 1)
                    .take(3)
                    .any(|next| is(stack_frame(), next))
        })
        .or_else(|| lines.iter().position(|line| is(other_crash(), line)))?;
    Some((stated(lines[line]).unwrap_or(ProgramError), line))
}

/// Compilers and linkers: the first error, since later ones often follow from it.
fn build(lines: &[&str]) -> Found {
    if let Some(line) = lines.iter().position(|line| is_compiler_error(line)) {
        return Some((BuildFailed, line));
    }
    // macOS names the missing symbol on the line after.
    let symbols = lines
        .iter()
        .position(|line| line.starts_with("Undefined symbols for architecture"))
        .filter(|line| line + 1 < lines.len())
        .map(|line| line + 1);
    symbols
        .or_else(|| lines.iter().position(|line| is(linker_error(), line)))
        .or_else(|| lines.iter().position(|line| is(no_rule(), line)))
        .or_else(|| {
            lines
                .iter()
                .any(|line| line.contains("could not compile"))
                .then(|| {
                    lines
                        .iter()
                        .position(|line| is(plain_rust_error(), line) && !is(empty_words(), line))
                })
                .flatten()
        })
        .map(|line| (BuildFailed, line))
}

fn near_end(lines: &[&str]) -> std::ops::Range<usize> {
    lines.len().saturating_sub(NEAR_END)..lines.len()
}

/// The last line near the end that states a known reason.
fn known_words(lines: &[&str]) -> Found {
    near_end(lines).rev().find_map(|index| {
        let line = lines[index];
        if is(harmless(), line) {
            return None;
        }
        stated(line).map(|reason| (reason, index))
    })
}

/// The first line near the end in which a program reports its own error:
/// `fatal: …`, `error: …`, or the Unix `program: message`.
fn own_words(command: &str, lines: &[&str]) -> Found {
    let prefix = format!("{}: ", program(command));
    near_end(lines)
        .find(|index| {
            let line = lines[*index];
            !is(harmless(), line)
                && !is(empty_words(), line)
                && (is(own_error(), line) || (prefix.len() > 2 && line.starts_with(&prefix)))
        })
        .map(|line| (ProgramError, line))
}
