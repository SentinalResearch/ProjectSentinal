//! Resuming a finished Session in place: a new shell under the same Session,
//! below everything the earlier one printed. Programs, shell variables and
//! open files of the earlier shell are gone; the text, name, folder, Commands
//! and Events stay.

use super::lifecycle::{rollback_prepared, Persistence, PreparedSession};
use super::saved_output::{self, SavedOutput};
use super::{
    continuation, kept, CreateSession, SessionHandle, SessionManager, SessionManagerError,
};
use protocol::{Session, SessionId};
use std::io::Write;
use std::path::Path;
use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;

/// How long the earlier shell may take to be gone after its Session ended
/// (Stop marks the Session ended before the shell is).
const SHELL_GONE: Duration = Duration::from_secs(5);
/// How long its last output may take to reach the log after that.
const LAST_OUTPUT: Duration = Duration::from_millis(500);
/// The size of a terminal whose size was never recorded.
const DEFAULT_SIZE: (u16, u16) = (80, 24);

/// Undo what a program that was cut off left set: a half-sent sequence,
/// colours, scroll region, origin mode, hidden cursor, mouse, focus and paste
/// reporting, application keys. Moves nothing.
const PLAIN_TERMINAL: &str = "\x18\x1b[0m\x1b7\x1b[r\x1b[?6l\x1b8\x1b[?7h\x1b[?25h\
\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[?1l\x1b>\x1b[4l";

/// The line between the earlier shell's text and the new one's.
const MARK: &str =
    "\r\n\x1b[2m── Resumed: a new shell. Programs from before are no longer running. ──\x1b[0m\r\n";

impl SessionManager {
    /// Start a new shell in a finished FULL Session and return it, live. Its
    /// ID, name and text stay. A Session continued by an older Sentinal is a
    /// chain; its newest part resumes. A Session that is live already (a
    /// second press) is returned as it is.
    pub async fn resume_session(
        &self,
        session_id: SessionId,
    ) -> Result<Session, SessionManagerError> {
        let _one_at_a_time = self.inner.continuation.lock().await;
        let newest = self
            .store()?
            .ordered_lineage(session_id)?
            .last()
            .map_or(session_id, |session| session.id);
        let session = self.known_session(newest)?;
        if session.capture == protocol::CaptureLevel::Full && !session.state.is_finished() {
            return Ok(session);
        }
        continuation::require_continuable(&session)?;
        continuation::validate_continuation_metadata(&session)?;

        let earlier = self.handle(session.id).ok();
        if let Some(handle) = &earlier {
            wait_until_settled(handle).await?;
        }
        let manager = self.clone();
        // Reads and may rewrite the whole log.
        tokio::task::spawn_blocking(move || manager.resume_settled(session.id, earlier))
            .await
            .map_err(|error| SessionManagerError::Resume {
                session_id: newest,
                reason: error.to_string(),
            })?
    }

    fn resume_settled(
        &self,
        id: SessionId,
        earlier: Option<Arc<SessionHandle>>,
    ) -> Result<Session, SessionManagerError> {
        if let Some(handle) = &earlier {
            handle.recording.retire(LAST_OUTPUT);
        }
        // Its keeper ended with it; the new shell has its own, or none.
        self.store()?.delete_keeper(id)?;
        // Read only now: the earlier shell has said its last about it.
        let session = self.known_session(id)?;
        let log_path = self
            .inner
            .config
            .data_dir
            .join("sessions")
            .join(format!("{}.log.zst", id.0));
        let saved =
            saved_output::load(&log_path).map_err(|source| SessionManagerError::OutputRead {
                session_id: id,
                source,
            })?;
        let (cols, rows) = saved.size.unwrap_or(DEFAULT_SIZE);
        let prepared = self.prepare(
            CreateSession {
                shell: Some(session.shell.clone()),
                cwd: Some(session.cwd.clone().into()),
                cols,
                rows,
                origin: session.origin,
                title: None,
                command: None,
                env: None,
                sandbox: session.sandbox,
            },
            None,
            None,
            None,
            Some(session),
        )?;
        if let Err(source) = go_on_below(&prepared, saved, (cols, rows)) {
            let path = prepared.log_path.clone();
            rollback_prepared(prepared);
            return Err(SessionManagerError::File {
                operation: "append to log",
                path,
                source,
            });
        }
        let session = self.publish(prepared, Persistence::Resume)?;
        tracing::info!(
            session = id.0,
            "a finished Session was resumed with a new shell"
        );
        Ok(session)
    }
}

async fn wait_until_settled(handle: &SessionHandle) -> Result<(), SessionManagerError> {
    let deadline = tokio::time::Instant::now() + SHELL_GONE;
    while !handle.settled.load(Ordering::SeqCst) {
        if tokio::time::Instant::now() >= deadline {
            return Err(SessionManagerError::Resume {
                session_id: handle.id,
                reason: "its earlier shell is still stopping; try again in a moment".into(),
            });
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(())
}

/// Draw the saved text on the new shell's screen, then the mark on the screen
/// and in the log, before any of the new shell's output reaches either.
fn go_on_below(
    prepared: &PreparedSession,
    saved: SavedOutput,
    (cols, rows): (u16, u16),
) -> std::io::Result<()> {
    let screen = &prepared.handle.screen;
    for (size, bytes) in saved.pieces {
        if let Some((cols, rows)) = size {
            screen.resize(cols, rows);
        }
        screen.feed(bytes);
    }
    screen.resize(cols, rows);

    let left = leave_programs(screen);
    screen.feed(MARK.into());
    // A frame of its own, so the log reads to its end whatever comes next.
    let mut frame = zstd::stream::write::Encoder::new(prepared.log_file.try_clone()?, 0)?;
    frame.write_all([&left, MARK].concat().as_bytes())?;
    frame.finish()?.flush()?;
    start_offset(&prepared.log_path, &prepared.log_file)
}

/// A new keeper counts its output from 0. Without this, a daemon restarted
/// before the first recorded offset would cut the log to the old one's.
fn start_offset(log_path: &Path, log: &std::fs::File) -> std::io::Result<()> {
    kept::write_offset(&kept::offset_path(log_path), 0, log.metadata()?.len())
}

/// Leave a full-screen program's screen and put the cursor below the last
/// line, so nothing already printed is written over. Returns what it drew.
fn leave_programs(screen: &crate::screen::Screen) -> String {
    let mut bytes = PLAIN_TERMINAL.to_string();
    screen.feed(PLAIN_TERMINAL.into());
    if screen.rows().is_some_and(|rows| rows.alternate) {
        bytes.push_str("\x1b[?1049l");
        screen.feed(b"\x1b[?1049l".to_vec());
    }
    if let Some(rows) = screen.rows() {
        let last = rows.rows.iter().rposition(|row| !row.is_empty());
        let below = last.unwrap_or(0).saturating_sub(usize::from(rows.cursor.1));
        if below > 0 {
            let down = format!("\x1b[{below}B");
            screen.feed(down.clone().into_bytes());
            bytes.push_str(&down);
        }
    }
    bytes
}
