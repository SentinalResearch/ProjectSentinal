//! WebSocket client transport and interactive terminal attachment.

use crate::{
    detach::DetachDetector,
    frame::{decode_terminal_frame, encode_terminal_frame},
    local_screen::LocalScreen,
    session_size::SizeView,
};
use futures_util::{SinkExt, StreamExt};
use protocol::{ClientRequest, DaemonMessage, Envelope, ProtocolError, SessionId};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
use tokio::io::AsyncWriteExt;
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{
        client::IntoClientRequest,
        http::{header::AUTHORIZATION, HeaderValue},
        Error as WebSocketError, Message,
    },
    MaybeTlsStream, WebSocketStream,
};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// The shortest time between two paints from the local screen (60 a second).
const PAINT_INTERVAL: Duration = Duration::from_millis(16);

/// Errors returned by the CLI transport or local terminal setup.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// A token could not be read.
    #[error("failed to read token file '{}': {source}", path.display())]
    TokenFile {
        /// Token path.
        path: PathBuf,
        /// Filesystem error.
        source: std::io::Error,
    },
    /// A WebSocket request could not be constructed.
    #[error("invalid daemon WebSocket URL '{url}': {message}")]
    Url {
        /// Invalid URL.
        url: String,
        /// Parser error.
        message: String,
    },
    /// The bearer token was not a valid HTTP header value.
    #[error("invalid bearer token from '{}': {message}", path.display())]
    TokenHeader {
        /// Token path.
        path: PathBuf,
        /// Header parser error.
        message: String,
    },
    /// A WebSocket operation failed.
    #[error("daemon WebSocket failed: {0}")]
    WebSocket(#[from] WebSocketError),
    /// A protocol message could not be encoded or decoded.
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    /// The daemon returned an application error.
    #[error("daemon rejected request: {0}")]
    Daemon(String),
    /// The daemon disconnected before replying.
    #[error("daemon disconnected before replying")]
    Disconnected,
    /// A local terminal operation failed.
    #[error("failed to {operation} local terminal: {message}")]
    Terminal {
        /// Operation that failed.
        operation: &'static str,
        /// Error details.
        message: String,
    },
    /// Local standard input or output failed.
    #[error("failed to {operation} terminal bytes: {source}")]
    Io {
        /// Operation that failed.
        operation: &'static str,
        /// I/O error.
        source: std::io::Error,
    },
    /// The daemon did not deliver the initial screen before auto-wrap failed open.
    #[error("daemon did not deliver the initial screen within {} ms", .0.as_millis())]
    AttachReadyTimeout(Duration),
}

/// Whether `message` is an unsolicited observation (Metrics, Events,
/// Command updates, or a reduced-capture Session update) rather than a
/// reply. Replies to requests are never any of these.
pub fn is_observation(message: &DaemonMessage) -> bool {
    match message {
        DaemonMessage::SessionMetrics { .. }
        | DaemonMessage::MachineMetrics { .. }
        | DaemonMessage::Event { .. }
        | DaemonMessage::CommandUpdated { .. } => true,
        DaemonMessage::SessionUpdated { session } => {
            session.capture != protocol::CaptureLevel::Full
        }
        _ => false,
    }
}

/// Why an interactive attachment ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachEnd {
    /// The user detached (`Ctrl+J`) or input reached EOF; the Session keeps running.
    Detached,
    /// The Session's shell exited.
    Ended {
        /// Shell exit code, when known.
        exit_code: Option<i32>,
    },
}

/// One authenticated WebSocket connection to a daemon.
pub struct DaemonClient {
    socket: Socket,
}

impl std::fmt::Debug for DaemonClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DaemonClient")
            .finish_non_exhaustive()
    }
}

impl DaemonClient {
    /// Connect using the bearer token stored at `token_path`.
    pub async fn connect(
        urls: &[String],
        token_path: &std::path::Path,
    ) -> Result<Self, ClientError> {
        let mut last_error = None;
        for url in urls {
            match Self::connect_one(url, token_path).await {
                Ok(client) => return Ok(client),
                Err(error) => last_error = Some(error),
            }
        }
        Err(last_error.unwrap_or_else(|| ClientError::Url {
            url: String::new(),
            message: "no daemon URLs provided".into(),
        }))
    }

    async fn connect_one(url: &str, token_path: &std::path::Path) -> Result<Self, ClientError> {
        let token = std::fs::read_to_string(token_path)
            .map_err(|source| ClientError::TokenFile {
                path: token_path.to_path_buf(),
                source,
            })?
            .trim()
            .to_string();
        Self::connect_with(url, &token, token_path).await
    }

    /// Connect to `url` with `token` (the owner's sign-in to the control, T4.2).
    pub async fn connect_with_token(url: &str, token: &str) -> Result<Self, ClientError> {
        Self::connect_with(url, token, std::path::Path::new("owner-session")).await
    }

    async fn connect_with(
        url: &str,
        token: &str,
        token_path: &std::path::Path,
    ) -> Result<Self, ClientError> {
        let mut request = url
            .into_client_request()
            .map_err(|error| ClientError::Url {
                url: url.to_string(),
                message: error.to_string(),
            })?;
        let header = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|error| {
            ClientError::TokenHeader {
                path: token_path.to_path_buf(),
                message: error.to_string(),
            }
        })?;
        request.headers_mut().insert(AUTHORIZATION, header);
        // Nagle off: keystrokes and their echo are tiny writes.
        let (socket, _) = connect_async_with_config(request, None, true).await?;
        Ok(DaemonClient { socket })
    }

    /// Send one request and wait for the next structured daemon response.
    pub async fn request(&mut self, request: ClientRequest) -> Result<DaemonMessage, ClientError> {
        self.send_control(request).await?;
        while let Some(message) = self.socket.next().await {
            match message? {
                Message::Text(text) => {
                    let message = Envelope::<DaemonMessage>::decode(text.as_str())?.payload;
                    if !is_observation(&message) {
                        return Ok(message);
                    }
                }
                Message::Close(_) => return Err(ClientError::Disconnected),
                _ => {}
            }
        }
        Err(ClientError::Disconnected)
    }

    /// Attach this process's terminal until `Ctrl+J`, EOF, or the shell exits.
    pub async fn attach(mut self, session_id: SessionId) -> Result<AttachEnd, ClientError> {
        self.attach_inner(session_id, None, None, false, false)
            .await
    }

    /// Pick up a Session (T4): its history first, into this terminal's own
    /// scrollback, then the live screen.
    pub async fn pick_up(mut self, session_id: SessionId) -> Result<AttachEnd, ClientError> {
        self.attach_inner(session_id, None, None, false, true).await
    }

    /// Attach only if the initial screen arrives before `deadline`.
    pub async fn attach_before(
        mut self,
        session_id: SessionId,
        deadline: Duration,
        size: (u16, u16),
    ) -> Result<AttachEnd, ClientError> {
        self.attach_inner(session_id, Some(deadline), Some(size), true, false)
            .await
    }

    async fn attach_inner(
        &mut self,
        session_id: SessionId,
        ready_deadline: Option<Duration>,
        requested_size: Option<(u16, u16)>,
        auto_wrap: bool,
        history: bool,
    ) -> Result<AttachEnd, ClientError> {
        // T3: say this window's size in ATTACH. A daemon that owns the size
        // answers with SESSION_SIZE before the screen and lays the screen
        // out for this window when it is the only viewer; an older daemon
        // ignores the fields and is sized by RESIZE below, as before.
        let size = requested_size.or_else(terminal_size);
        if history {
            // A picked-up Session draws from the top of the screen: first
            // scroll what is on it into this terminal's own scrollback, so
            // nothing is drawn over and nothing is lost.
            let rows = size.map_or(24, |(_, rows)| rows);
            let mut stdout = tokio::io::stdout();
            write_all(
                &mut stdout,
                &[b"\r\n".repeat(usize::from(rows)), b"\x1b[H".to_vec()].concat(),
            )
            .await?;
        }
        self.send_control(ClientRequest::Attach {
            session_id,
            history,
            cols: size.map(|(cols, _)| cols),
            rows: size.map(|(_, rows)| rows),
            mode: size.map(|_| protocol::ViewerMode::Interactive),
        })
        .await?;
        let ready = self.receive_initial_screen(session_id);
        let (session_size, first_screen) = match ready_deadline {
            Some(deadline) => tokio::time::timeout(deadline, ready)
                .await
                .map_err(|_| ClientError::AttachReadyTimeout(deadline))??,
            None => ready.await?,
        };
        // Do not acknowledge auto-wrap until this process can safely take
        // ownership of the caller's terminal.
        let _raw = RawTerminal::enable()?;
        // The acknowledgement, sent only after this client has actually
        // received the screen snapshot: VIEWER_STATE to a daemon that owns
        // the size (it does not take the size from others), else RESIZE.
        let mut screen = LocalScreen::new(size.unwrap_or((80, 24)), session_size);
        self.send_control(acknowledgement(session_id, screen.view()))
            .await?;
        let mut stdout = tokio::io::stdout();
        let mut first = screen.start(&first_screen);
        if screen.needs_paint() {
            first.extend(screen.paint());
        }
        write_all(&mut stdout, &first).await?;
        let result = self.pump_attachment(session_id, screen).await;
        // Leave the window as we found it.
        let _ = write_all(&mut stdout, b"\x1b[?7h").await;
        if auto_wrap && result.is_err() {
            // Once acknowledged, falling back would start a second shell.
            return Ok(AttachEnd::Detached);
        }
        result
    }

    async fn pump_attachment(
        &mut self,
        session_id: SessionId,
        mut screen: LocalScreen,
    ) -> Result<AttachEnd, ClientError> {
        let mut stdin = spawn_stdin_reader();
        let mut stdout = tokio::io::stdout();
        let mut detector = DetachDetector::new();
        // T1.3: follow this window's size while attached.
        let mut resized =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change()).ok();
        // While painting from the local screen: at most one paint a frame,
        // at once when the last was long enough ago (typing stays instant).
        let mut last_paint = tokio::time::Instant::now() - PAINT_INTERVAL;
        let mut paint_at: Option<tokio::time::Instant> = None;

        loop {
            if screen.needs_paint() && paint_at.is_none() {
                paint_at = Some((last_paint + PAINT_INTERVAL).max(tokio::time::Instant::now()));
            }
            tokio::select! {
                biased;
                () = async {
                    match paint_at {
                        Some(at) => tokio::time::sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => {
                    paint_at = None;
                    last_paint = tokio::time::Instant::now();
                    write_all(&mut stdout, &screen.paint()).await?;
                }
                Some(()) = async {
                    match resized.as_mut() {
                        Some(signal) => signal.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(now) = terminal_size().filter(|now| *now != screen.view().window) {
                        let bytes = screen.window(now);
                        // To a daemon that owns the size, a report; it is
                        // applied only while this terminal sets the size.
                        self.send_control(acknowledgement(session_id, screen.view())).await?;
                        write_all(&mut stdout, &bytes).await?;
                    }
                }
                chunk = stdin.recv() => {
                    let input = match chunk {
                        Some(Ok(bytes)) => bytes,
                        Some(Err(source)) => {
                            return Err(ClientError::Io {
                                operation: "read",
                                source,
                            });
                        }
                        None => Vec::new(),
                    };
                    let count = input.len();
                    if count == 0 {
                        let trailing = detector.finish();
                        if !trailing.is_empty() {
                            self.socket.send(Message::Binary(
                                encode_terminal_frame(session_id, &trailing).into()
                            )).await?;
                        }
                        return Ok(AttachEnd::Detached);
                    }
                    let result = detector.push(&input);
                    if !result.bytes.is_empty() {
                        let bytes = screen.input(&result.bytes);
                        self.socket.send(Message::Binary(
                            encode_terminal_frame(session_id, &bytes).into()
                        )).await?;
                    }
                    if result.detach {
                        self.send_control(ClientRequest::Detach { session_id }).await?;
                        return Ok(AttachEnd::Detached);
                    }
                }
                message = self.socket.next() => {
                    let Some(message) = message else {
                        return Err(ClientError::Disconnected);
                    };
                    match message? {
                        Message::Binary(frame) => {
                            let (frame_session, bytes) = decode_terminal_frame(&frame)
                                .map_err(|error| ClientError::Daemon(error.to_string()))?;
                            if frame_session == session_id {
                                write_all(&mut stdout, &screen.frame(bytes)).await?;
                            }
                        }
                        Message::Text(text) => {
                            let message = Envelope::<DaemonMessage>::decode(text.as_str())?.payload;
                            match message {
                                DaemonMessage::Error { message, .. } => {
                                    return Err(ClientError::Daemon(message));
                                }
                                // `sentinal detach` inside the Session: let go,
                                // exactly as the detach key does.
                                DaemonMessage::DetachRequested { session_id: asked }
                                    if asked == session_id =>
                                {
                                    self.send_control(ClientRequest::Detach { session_id }).await?;
                                    return Ok(AttachEnd::Detached);
                                }
                                // T3: the size, then a fresh screen at it.
                                DaemonMessage::SessionSize { session_id: sized, cols, rows, owner }
                                    if sized == session_id =>
                                {
                                    write_all(&mut stdout, &screen.session_size(cols, rows, owner)).await?;
                                }
                                // The shell exited: there is nothing left to show.
                                DaemonMessage::SessionUpdated { session }
                                    if session.id == session_id && session.state.is_finished() =>
                                {
                                    return Ok(AttachEnd::Ended { exit_code: session.exit_code });
                                }
                                _ => {}
                            }
                        }
                        Message::Close(_) => return Err(ClientError::Disconnected),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Wait for the first screen. Returns the Session's size when the
    /// daemon sent one first (T3), `None` from an older daemon, and the
    /// screen's bytes.
    async fn receive_initial_screen(
        &mut self,
        session_id: SessionId,
    ) -> Result<(Option<(u16, u16, bool)>, Vec<u8>), ClientError> {
        let mut size = None;
        while let Some(message) = self.socket.next().await {
            match message? {
                Message::Binary(frame) => {
                    let (frame_session, bytes) = decode_terminal_frame(&frame)
                        .map_err(|error| ClientError::Daemon(error.to_string()))?;
                    if frame_session == session_id {
                        return Ok((size, bytes.to_vec()));
                    }
                }
                Message::Text(text) => {
                    match Envelope::<DaemonMessage>::decode(text.as_str())?.payload {
                        DaemonMessage::Error { message, .. } => {
                            return Err(ClientError::Daemon(message));
                        }
                        DaemonMessage::SessionSize {
                            session_id: sized,
                            cols,
                            rows,
                            owner,
                        } if sized == session_id => size = Some((cols, rows, owner)),
                        _ => {}
                    }
                }
                Message::Close(_) => return Err(ClientError::Disconnected),
                _ => {}
            }
        }
        Err(ClientError::Disconnected)
    }

    async fn send_control(&mut self, request: ClientRequest) -> Result<(), ClientError> {
        let text = Envelope::new(request).encode()?;
        self.socket.send(Message::Text(text.into())).await?;
        Ok(())
    }
}

/// Read terminal input on a plain thread. Unlike `tokio::io::stdin`, a read
/// still pending when the shell ends does not keep the process alive: std
/// threads do not block process exit, while Tokio's blocking pool does.
fn spawn_stdin_reader() -> tokio::sync::mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (sender, receiver) = tokio::sync::mpsc::channel(16);
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buffer = [0_u8; 4096];
        loop {
            let result =
                std::io::Read::read(&mut stdin, &mut buffer).map(|count| buffer[..count].to_vec());
            let finished = !matches!(&result, Ok(bytes) if !bytes.is_empty());
            if sender.blocking_send(result).is_err() || finished {
                return;
            }
        }
    });
    receiver
}

struct RawTerminal {
    previous: String,
}

impl RawTerminal {
    fn enable() -> Result<Self, ClientError> {
        let output = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .output()
            .map_err(|error| terminal_error("read mode", error))?;
        if !output.status.success() {
            return Err(ClientError::Terminal {
                operation: "read mode",
                message: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        let previous = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let status = Command::new("stty")
            .args(["raw", "-echo"])
            .status()
            .map_err(|error| terminal_error("enable raw mode", error))?;
        if !status.success() {
            return Err(ClientError::Terminal {
                operation: "enable raw mode",
                message: format!("stty exited with {status}"),
            });
        }
        Ok(RawTerminal { previous })
    }
}

/// What a program in the Session may have left the local terminal in, undone
/// on any exit from attach (T1.3): leave the alternate screen, show the
/// cursor, mouse reporting and bracketed paste off, attributes reset.
pub const RESTORE_TERMINAL: &[u8] =
    b"\x1b[?1049l\x1b[?25h\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[0m";

impl Drop for RawTerminal {
    fn drop(&mut self) {
        let mut out = std::io::stdout();
        let _ = std::io::Write::write_all(&mut out, RESTORE_TERMINAL);
        let _ = std::io::Write::flush(&mut out);
        let _ = Command::new("stty").arg(&self.previous).status();
    }
}

/// How this window reports its size: `VIEWER_STATE` to a daemon that owns
/// the size (T3), else the old `RESIZE`. Never `active`: in a terminal,
/// typing is what makes this viewer the one that sets the size.
fn acknowledgement(session_id: SessionId, view: &SizeView) -> ClientRequest {
    let (cols, rows) = view.window;
    if view.session.is_some() {
        ClientRequest::ViewerState {
            session_id,
            cols,
            rows,
            active: false,
        }
    } else {
        ClientRequest::Resize {
            session_id,
            cols,
            rows,
        }
    }
}

async fn write_all(stdout: &mut tokio::io::Stdout, bytes: &[u8]) -> Result<(), ClientError> {
    if bytes.is_empty() {
        return Ok(());
    }
    stdout
        .write_all(bytes)
        .await
        .map_err(|source| ClientError::Io {
            operation: "write",
            source,
        })?;
    stdout.flush().await.map_err(|source| ClientError::Io {
        operation: "flush",
        source,
    })
}

/// Current terminal size as `(cols, rows)`, or `None` when unknown or 0x0.
pub fn terminal_size() -> Option<(u16, u16)> {
    let output = Command::new("stty")
        .arg("size")
        .stdin(Stdio::inherit())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut values = text.split_whitespace();
    let rows: u16 = values.next()?.parse().ok()?;
    let cols: u16 = values.next()?.parse().ok()?;
    // A 0x0 report means the size is unknown; never send it as a resize.
    (cols > 0 && rows > 0).then_some((cols, rows))
}

fn terminal_error(operation: &'static str, error: std::io::Error) -> ClientError {
    ClientError::Terminal {
        operation,
        message: error.to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::RawTerminal;
    use std::io::IsTerminal;

    #[test]
    #[ignore = "requires a real controlling terminal"]
    fn raw_terminal_integration() {
        if !std::io::stdin().is_terminal() {
            eprintln!("raw_terminal_integration requires a controlling terminal");
            return;
        }
        let terminal = RawTerminal::enable().unwrap();
        drop(terminal);
    }
}
