//! A local copy of the Session's screen, so a window of any size shows it
//! correctly (option B in `docs/TERMINAL_ENGINE_OPTIONS.md`).
//!
//! The daemon's bytes are only exact on a terminal of exactly the Session's
//! size. When this window is that size, they go straight through, as before,
//! so the terminal's own scrollback and selection keep working. Otherwise
//! they are drawn into a local screen at the Session's size and this window
//! is painted from it, on the terminal's alternate screen: cropped and
//! following the cursor when the Session is larger, top-left when it is
//! smaller, with the status line on the last row when another device set
//! the size. Nothing is ever drawn at the wrong place, whatever the sizes.
//!
//! Pure: bytes in, bytes out. If the engine cannot start, it fails open to
//! pass-through with the old status line ([`SizeView`]).

use crate::session_size::SizeView;
use terminal_engine::Engine;

/// DEC modes that change what this terminal sends (keys, mouse, paste,
/// focus), mirrored from the Session while painting.
const INPUT_MODES: [u16; 12] = [
    1, 66, 1000, 1002, 1003, 1004, 1005, 1006, 1007, 1015, 1016, 2004,
];
/// Enter the alternate screen, wrap off, clear.
const ENTER: &[u8] = b"\x1b[?1049h\x1b[?7l\x1b[H\x1b[2J";
/// Leave the alternate screen, wrap on.
const LEAVE: &[u8] = b"\x1b[?1049l\x1b[?7h";

/// One attached window and its local screen.
pub(crate) struct LocalScreen {
    size: SizeView,
    engine: Option<Engine>,
    /// Painting from the local screen (on the alternate screen).
    painting: bool,
    /// The Session's cell shown in this window's top-left corner.
    pan: (u16, u16),
    /// Each window row as last painted; empty forces a full paint.
    painted: Vec<Vec<u8>>,
    /// The state of [`INPUT_MODES`] this terminal has now.
    modes: [bool; INPUT_MODES.len()],
    title: String,
    dirty: bool,
}

impl LocalScreen {
    /// A window of `window` (cols, rows) on a Session of `session` (cols,
    /// rows, whether this window set it), `None` from an old daemon.
    pub(crate) fn new(window: (u16, u16), session: Option<(u16, u16, bool)>) -> Self {
        let mut size = SizeView::new(window);
        size.session = session;
        let engine = session.and_then(|(cols, rows, _)| Engine::new(cols, rows, 0).ok());
        Self {
            size,
            engine,
            painting: false,
            pan: (0, 0),
            painted: Vec::new(),
            modes: [false; INPUT_MODES.len()],
            title: String::new(),
            dirty: false,
        }
    }

    /// This window and the Session's size.
    pub(crate) fn view(&self) -> &SizeView {
        &self.size
    }

    /// Bytes for the first screen from the daemon.
    pub(crate) fn start(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = self.frame(bytes);
        if !self.painting {
            out.extend(self.size.on_change());
            out.extend(self.size.after_frame());
        }
        out
    }

    /// Bytes for one frame from the daemon: the frame itself when passing
    /// through, else nothing yet ([`paint`](Self::paint) draws it).
    pub(crate) fn frame(&mut self, bytes: &[u8]) -> Vec<u8> {
        let Some(engine) = self.engine.as_mut() else {
            return [bytes, &self.size.after_frame()].concat();
        };
        engine.feed(bytes);
        if self.passes_through() {
            self.note_window_state();
            return [bytes, &self.size.after_frame()].concat();
        }
        let mut out = Vec::new();
        if !self.painting {
            out.extend(self.enter());
        }
        self.dirty = true;
        out
    }

    /// Whether the window needs [`paint`](Self::paint).
    pub(crate) fn needs_paint(&self) -> bool {
        self.dirty
    }

    /// The Session has a new size or owner. A daemon that sends one sends a
    /// reset and a fresh screen next.
    pub(crate) fn session_size(&mut self, cols: u16, rows: u16, owner: bool) -> Vec<u8> {
        self.size.session = Some((cols, rows, owner));
        match self.engine.as_mut() {
            Some(engine) => {
                if engine.resize(cols, rows).is_err() {
                    self.engine = None;
                }
            }
            None => self.engine = Engine::new(cols, rows, 0).ok(),
        }
        self.reconsider(false)
    }

    /// This window has a new size.
    pub(crate) fn window(&mut self, window: (u16, u16)) -> Vec<u8> {
        self.size.window = window;
        self.reconsider(true)
    }

    /// Input from this terminal, for the Session: mouse reports point at
    /// the cell shown under the pointer.
    pub(crate) fn input(&self, bytes: &[u8]) -> Vec<u8> {
        if !self.painting || self.pan == (0, 0) {
            return bytes.to_vec();
        }
        shift_mouse_reports(bytes, self.pan)
    }

    /// Bytes that bring the window up to date with the local screen.
    pub(crate) fn paint(&mut self) -> Vec<u8> {
        self.dirty = false;
        let Some(engine) = self.engine.as_ref() else {
            return Vec::new();
        };
        if !self.painting {
            return Vec::new();
        }
        let (cols, rows) = engine.size().unwrap_or((1, 1));
        let (width, height) = self.size.window;
        let status = self.size.status();
        let (view, status_row) = match status {
            Some(_) if height >= 2 => (height - 1, Some(height - 1)),
            _ => (height, None),
        };
        let cursor = engine.cursor().unwrap_or((0, 0));
        self.pan = (
            follow(self.pan.0, cursor.0, width, cols),
            follow(self.pan.1, cursor.1, view, rows),
        );
        let mut out = b"\x1b[?2026h".to_vec();
        if self.painted.len() != usize::from(height) {
            self.painted = vec![b"-".to_vec(); usize::from(height)];
            out.extend_from_slice(b"\x1b[0m\x1b[H\x1b[2J");
        }
        for y in 0..height {
            // Erase first: erasing after a full-width row would take its
            // last character, where the cursor stops with wrap off.
            let mut line = b"\x1b[0m\x1b[2K".to_vec();
            if Some(y) == status_row {
                let text: String = status
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .take(usize::from(width))
                    .collect();
                line.extend(format!("\x1b[7m{text}").as_bytes());
            } else {
                line.extend(
                    engine
                        .styled_row(self.pan.1.saturating_add(y), self.pan.0, width)
                        .unwrap_or_default(),
                );
            }
            line.extend_from_slice(b"\x1b[0m");
            let slot = &mut self.painted[usize::from(y)];
            if *slot != line {
                out.extend(format!("\x1b[{};1H", y + 1).as_bytes());
                out.extend_from_slice(&line);
                *slot = line;
            }
        }
        for (index, mode) in INPUT_MODES.iter().enumerate() {
            let on = engine.dec_mode(*mode).unwrap_or(false);
            if on != self.modes[index] {
                out.extend(format!("\x1b[?{mode}{}", if on { 'h' } else { 'l' }).as_bytes());
                self.modes[index] = on;
            }
        }
        let title = engine.title().unwrap_or_default();
        if title != self.title {
            out.extend(format!("\x1b]0;{title}\x07").as_bytes());
            self.title = title;
        }
        let shown = cursor.0 >= self.pan.0
            && cursor.0 - self.pan.0 < width
            && cursor.1 >= self.pan.1
            && cursor.1 - self.pan.1 < view;
        if shown {
            out.extend(
                format!(
                    "\x1b[{};{}H",
                    cursor.1 - self.pan.1 + 1,
                    cursor.0 - self.pan.0 + 1
                )
                .as_bytes(),
            );
        }
        let visible = shown && engine.dec_mode(25).unwrap_or(true);
        out.extend_from_slice(if visible { b"\x1b[?25h" } else { b"\x1b[?25l" });
        out.extend_from_slice(b"\x1b[?2026l");
        out
    }

    /// Pass through exactly when this window is the Session's size.
    fn passes_through(&self) -> bool {
        match self.size.session {
            Some((cols, rows, _)) => (cols, rows) == self.size.window,
            None => true,
        }
    }

    /// Passing through, this terminal sees what the local screen sees.
    fn note_window_state(&mut self) {
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        for (index, mode) in INPUT_MODES.iter().enumerate() {
            self.modes[index] = engine.dec_mode(*mode).unwrap_or(false);
        }
        self.title = engine.title().unwrap_or_default();
    }

    fn enter(&mut self) -> Vec<u8> {
        self.painting = true;
        self.painted.clear();
        let rows = self.size.window.1;
        let view = if self.size.status().is_some() && rows >= 2 {
            rows - 1
        } else {
            rows
        };
        // Start at the left edge with the newest rows at the bottom: the
        // cursor or the last row with text, whichever is lower. The cursor
        // moves the view from there.
        let newest = self.engine.as_ref().and_then(|engine| {
            let screen = engine.rows().ok()?;
            let written = screen.rows.iter().rposition(|row| !row.is_empty());
            let written = written.and_then(|row| u16::try_from(row).ok());
            Some(written.map_or(screen.cursor.1, |row| row.max(screen.cursor.1)))
        });
        self.pan = (0, newest.map_or(0, |row| (row + 1).saturating_sub(view)));
        ENTER.to_vec()
    }

    /// After a change of size: pass through or paint. `redraw`: no fresh
    /// screen is coming from the daemon, so a window that passes through
    /// again is drawn from the local screen.
    fn reconsider(&mut self, redraw: bool) -> Vec<u8> {
        if self.engine.is_none() {
            let mut out = if self.painting {
                LEAVE.to_vec()
            } else {
                Vec::new()
            };
            self.painting = false;
            self.dirty = false;
            out.extend(self.size.on_change());
            return out;
        }
        if self.passes_through() {
            if !self.painting {
                return self.size.on_change();
            }
            self.painting = false;
            self.dirty = false;
            let mut out = LEAVE.to_vec();
            out.extend(self.size.on_change());
            if redraw {
                if let Some(snapshot) = self.engine.as_ref().and_then(|e| e.snapshot(None).ok()) {
                    out.extend_from_slice(b"\x1bc");
                    out.extend(snapshot);
                }
                self.note_window_state();
            }
            return out;
        }
        let mut out = Vec::new();
        if self.painting {
            self.painted.clear();
            self.pan = (0, self.pan.1);
        } else {
            out.extend(self.enter());
        }
        out.extend(self.paint());
        out
    }
}

/// The first shown cell along one axis, moved as little as possible so
/// `cursor` is in view.
fn follow(pan: u16, cursor: u16, view: u16, total: u16) -> u16 {
    if total <= view || view == 0 {
        return 0;
    }
    let max = total - view;
    let mut pan = pan.min(max);
    if cursor < pan {
        pan = cursor;
    } else if cursor >= pan + view {
        pan = cursor + 1 - view;
    }
    pan.min(max)
}

/// `bytes` with every SGR mouse report (`ESC [ < b ; x ; y M|m`) moved by
/// `pan` cells.
fn shift_mouse_reports(bytes: &[u8], pan: (u16, u16)) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(start) = find(rest, b"\x1b[<") {
        out.extend_from_slice(&rest[..start]);
        let body = &rest[start + 3..];
        let Some(end) = body.iter().position(|b| *b == b'M' || *b == b'm') else {
            out.extend_from_slice(&rest[start..]);
            return out;
        };
        let fields: Vec<&[u8]> = body[..end].split(|b| *b == b';').collect();
        let number = |field: &[u8]| std::str::from_utf8(field).ok()?.parse::<u32>().ok();
        match (
            fields.as_slice(),
            fields.get(1).and_then(|f| number(f)),
            fields.get(2).and_then(|f| number(f)),
        ) {
            ([button, _, _], Some(x), Some(y)) => {
                out.extend_from_slice(b"\x1b[<");
                out.extend_from_slice(button);
                out.extend(
                    format!(";{};{}", x + u32::from(pan.0), y + u32::from(pan.1)).as_bytes(),
                );
                out.push(body[end]);
            }
            _ => out.extend_from_slice(&rest[start..start + 3 + end + 1]),
        }
        rest = &body[end + 1..];
    }
    out.extend_from_slice(rest);
    out
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
