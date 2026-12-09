//! The local screen, checked the way a person sees it: everything the CLI
//! writes goes into a second engine the size of the window (standing in for
//! Zed's terminal), and its rows are compared with the Session's.

use super::*;
use terminal_engine::Engine;

/// The outer terminal: what the person looks at.
struct Window {
    engine: Engine,
}

impl Window {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            engine: Engine::new(cols, rows, 0).unwrap(),
        }
    }

    fn show(&mut self, bytes: &[u8]) {
        self.engine.feed(bytes);
    }

    fn rows(&self) -> Vec<String> {
        self.engine.rows().unwrap().rows
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.engine.resize(cols, rows).unwrap();
    }
}

/// The Session's own screen at its size, as the daemon keeps it.
fn session_rows(cols: u16, rows: u16, bytes: &[u8]) -> Vec<String> {
    let mut engine = Engine::new(cols, rows, 0).unwrap();
    engine.feed(bytes);
    engine.rows().unwrap().rows
}

fn crop(rows: &[String], x: usize, width: usize) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row.chars()
                .skip(x)
                .take(width)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// A program like Claude Code: output lines, then a three-line footer
/// redrawn in place (cursor up, erase, rewrite) a few times.
fn busy_program(lines: usize, redraws: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for line in 0..lines {
        out.extend_from_slice(format!("output line {line:03}\r\n").as_bytes());
    }
    out.extend_from_slice(b"\xe2\x94\x80 footer 0\r\n> prompt\r\n  status");
    for round in 1..=redraws {
        out.extend_from_slice(
            format!("\x1b[2A\r\x1b[J\u{2500} footer {round}\r\n> prompt\r\n  status").as_bytes(),
        );
    }
    out
}

#[test]
fn the_owner_at_the_sessions_size_gets_the_bytes_untouched() {
    let mut screen = LocalScreen::new((80, 24), Some((80, 24, true)));
    let mut window = Window::new(80, 24);
    let start = screen.start(b"\x1bc$ ");
    assert!(start.ends_with(b"\x1bc$ ") || start.windows(4).any(|w| w == b"\x1bc$ "));
    window.show(&start);
    let bytes = busy_program(40, 3);
    let out = screen.frame(&bytes);
    assert_eq!(out, bytes, "pass-through keeps Zed's own scrollback");
    assert!(!screen.needs_paint());
    window.show(&out);
    assert_eq!(
        window.rows(),
        session_rows(80, 24, &[b"$ ".as_slice(), &bytes].concat())
    );
}

#[test]
fn a_taller_session_shows_its_newest_rows_and_nothing_drawn_over() {
    // The laptop set 80×40; Zed's panel is 80×20.
    let mut screen = LocalScreen::new((80, 20), Some((80, 40, false)));
    let mut window = Window::new(80, 20);
    window.show(&screen.start(b""));
    let bytes = busy_program(100, 5);
    let raw = screen.frame(&bytes);
    assert!(raw.is_empty(), "nothing goes straight through: {raw:?}");
    assert!(screen.needs_paint());
    window.show(&screen.paint());
    let shown = window.rows();
    let session = session_rows(80, 40, &bytes);
    // 19 rows of the Session, newest at the bottom, then the status line.
    assert_eq!(shown[..19], session[21..40]);
    assert!(
        shown[19].starts_with("Sized for another device (80×40)"),
        "{:?}",
        shown[19]
    );
    assert!(
        shown.iter().filter(|row| row.contains("footer")).count() == 1,
        "{shown:#?}"
    );
}

#[test]
fn a_wider_session_is_cropped_and_pans_to_the_cursor() {
    let mut screen = LocalScreen::new((40, 10), Some((100, 10, false)));
    let mut window = Window::new(40, 10);
    window.show(&screen.start(b""));
    let mut bytes = Vec::new();
    for line in 0..5 {
        bytes.extend_from_slice(format!("{line}{}\r\n", "abcdefghij".repeat(9)).as_bytes());
    }
    bytes.extend_from_slice(b"\x1b[1;1Hleft edge");
    screen.frame(&bytes);
    window.show(&screen.paint());
    let session = session_rows(100, 10, &bytes);
    assert_eq!(
        window.rows()[..9],
        crop(&session, 0, 40)[..9],
        "starts at the left"
    );
    // The cursor moves past the window's right edge: the view follows it.
    screen.frame(b"\x1b[3;90HX");
    window.show(&screen.paint());
    let session = session_rows(100, 10, &[bytes.as_slice(), b"\x1b[3;90HX"].concat());
    let shown = window.rows();
    // The cursor, just after the X at column 90, is in the last column.
    assert_eq!(shown[..9], crop(&session, 51, 40)[..9]);
    assert_eq!(window.engine.cursor().unwrap(), (39, 2));
}

#[test]
fn a_smaller_session_is_drawn_top_left_with_the_status_at_the_bottom() {
    let mut screen = LocalScreen::new((100, 30), Some((44, 20, false)));
    let mut window = Window::new(100, 30);
    window.show(&screen.start(b"phone owns this\r\n$ "));
    window.show(&screen.paint());
    let shown = window.rows();
    assert_eq!(shown[0], "phone owns this");
    assert_eq!(shown[1], "$");
    assert!(shown[2..29].iter().all(String::is_empty), "{shown:#?}");
    assert!(shown[29].starts_with("Sized for another device (44×20)"));
    assert_eq!(window.engine.cursor().unwrap(), (2, 1));
}

#[test]
fn only_rows_that_changed_are_painted_again() {
    let mut screen = LocalScreen::new((40, 10), Some((40, 30, false)));
    let mut window = Window::new(40, 10);
    window.show(&screen.start(&busy_program(50, 0)));
    window.show(&screen.paint());
    screen.frame(b"x");
    let again = String::from_utf8(screen.paint()).unwrap();
    // The prompt row and the cursor; not the whole window.
    assert_eq!(again.matches("\x1b[2K").count(), 1, "{again:?}");
    window.show(again.as_bytes());
    assert!(window.rows()[8].ends_with("statusx"));
}

#[test]
fn resizing_zed_while_owner_never_smears() {
    // Zed owns 80×24 and the panel is dragged to 60×16. Until the daemon's
    // new size and screen arrive, the old screen is cropped, not reflowed.
    let mut screen = LocalScreen::new((80, 24), Some((80, 24, true)));
    let mut window = Window::new(80, 24);
    window.show(&screen.start(b""));
    let bytes = busy_program(60, 2);
    window.show(&screen.frame(&bytes));
    window.resize(60, 16);
    window.show(&screen.window((60, 16)));
    // Output arrives at the old size in between.
    let more = b"\x1b[2A\r\x1b[J\xe2\x94\x80 footer 9\r\n> prompt\r\n  status";
    assert!(screen.frame(more).is_empty());
    window.show(&screen.paint());
    let session = session_rows(80, 24, &[bytes.as_slice(), more].concat());
    assert_eq!(
        window.rows(),
        crop(&session[8..24], 0, 60),
        "no status: this window owns the size"
    );
    // The daemon resizes the Session: new size, reset, a fresh screen.
    window.show(&screen.session_size(60, 16, true));
    let fresh = b"\x1bcfresh at 60x16\r\n$ ";
    window.show(&screen.frame(fresh));
    assert_eq!(window.rows(), session_rows(60, 16, fresh));
    assert!(!screen.needs_paint(), "back to pass-through");
}

#[test]
fn a_window_resized_to_the_sessions_size_is_redrawn_from_the_local_screen() {
    let mut screen = LocalScreen::new((80, 20), Some((80, 24, false)));
    let mut window = Window::new(80, 20);
    let bytes = busy_program(30, 1);
    window.show(&screen.start(&bytes));
    window.show(&screen.paint());
    // Not the owner, so no new screen comes from the daemon.
    window.resize(80, 24);
    window.show(&screen.window((80, 24)));
    assert!(!screen.needs_paint());
    assert_eq!(window.rows(), session_rows(80, 24, &bytes));
    assert!(
        !window.engine.rows().unwrap().alternate,
        "Zed's own screen again"
    );
}

#[test]
fn modes_and_title_reach_the_window_while_painting() {
    let mut screen = LocalScreen::new((40, 10), Some((80, 30, false)));
    let mut window = Window::new(40, 10);
    window.show(&screen.start(b""));
    screen.frame(b"\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[?1h\x1b]2;vim notes\x07");
    let out = screen.paint();
    window.show(&out);
    for mode in [2004, 1000, 1006, 1] {
        assert!(window.engine.dec_mode(mode).unwrap(), "mode {mode}");
    }
    assert_eq!(window.engine.title().unwrap(), "vim notes");
    screen.frame(b"\x1b[?2004l");
    window.show(&screen.paint());
    assert!(!window.engine.dec_mode(2004).unwrap());
}

#[test]
fn a_hidden_cursor_stays_hidden() {
    let mut screen = LocalScreen::new((40, 10), Some((80, 30, false)));
    let mut window = Window::new(40, 10);
    window.show(&screen.start(b"\x1b[?25l"));
    window.show(&screen.paint());
    assert!(!window.engine.dec_mode(25).unwrap());
}

#[test]
fn mouse_clicks_land_on_the_cell_shown() {
    let mut screen = LocalScreen::new((40, 10), Some((100, 40, false)));
    screen.start(b"\x1b[40;100H");
    screen.paint();
    // The view shows columns 61..100 and rows 32..40 (1-based).
    assert_eq!(screen.input(b"\x1b[<0;1;1M"), b"\x1b[<0;61;32M");
    assert_eq!(screen.input(b"a\x1b[<64;5;3mb"), b"a\x1b[<64;65;34mb");
    assert_eq!(screen.input(b"plain"), b"plain");
}

#[test]
fn input_passes_untouched_at_the_sessions_size() {
    let mut screen = LocalScreen::new((80, 24), Some((80, 24, true)));
    screen.start(b"");
    assert_eq!(screen.input(b"\x1b[<0;1;1M"), b"\x1b[<0;1;1M");
}

#[test]
fn an_old_daemon_that_never_sends_a_size_is_passed_through() {
    let mut screen = LocalScreen::new((80, 24), None);
    assert!(screen.start(b"hello").starts_with(b"hello"));
    assert_eq!(screen.frame(b"more"), b"more");
    assert!(!screen.needs_paint());
}

#[test]
fn taking_over_leaves_the_painted_view_for_the_daemons_screen() {
    let mut screen = LocalScreen::new((80, 20), Some((80, 40, false)));
    let mut window = Window::new(80, 20);
    window.show(&screen.start(&busy_program(50, 1)));
    window.show(&screen.paint());
    assert!(window.engine.rows().unwrap().alternate);
    // Typing here: the daemon makes this window the owner at its size.
    window.show(&screen.session_size(80, 20, true));
    let fresh = b"\x1bcfresh\r\n$ ";
    window.show(&screen.frame(fresh));
    assert!(!window.engine.rows().unwrap().alternate);
    assert_eq!(window.rows(), session_rows(80, 20, fresh));
}

/// A full-screen program on a 80×40 Session: a header, body rows and a
/// status bar placed by absolute row, as editors and agent interfaces do.
fn full_screen_program() -> Vec<u8> {
    let mut out = b"\x1b[?1049h\x1b[H\x1b[2J".to_vec();
    out.extend_from_slice(b"\x1b[1;1Hheader");
    for row in 2..=38 {
        out.extend(format!("\x1b[{row};1Hbody {row:02}").as_bytes());
    }
    out.extend_from_slice(b"\x1b[40;1H-- INSERT -- status bar\x1b[39;1H> typed");
    out
}

#[test]
fn absolute_rows_past_a_shorter_window_pile_up_without_the_local_screen() {
    // What `sentinal watch` did before: the bytes straight into Zed.
    let mut raw = Window::new(80, 20);
    raw.show(&full_screen_program());
    let bottom = raw.rows()[19].clone();
    assert_ne!(bottom, "> typed", "rows 20..40 all land on the last row");
    assert!(
        bottom.starts_with("> typed") && bottom.contains("bar"),
        "{bottom:?}"
    );

    let mut screen = LocalScreen::new((80, 20), Some((80, 40, false)));
    let mut window = Window::new(80, 20);
    window.show(&screen.start(&full_screen_program()));
    window.show(&screen.paint());
    let session = session_rows(80, 40, &full_screen_program());
    assert_eq!(
        window.rows()[..19],
        session[21..40],
        "rows 22..40, each in its place"
    );
}

#[test]
fn wide_characters_cut_by_the_edge_do_not_shift_the_row() {
    let mut screen = LocalScreen::new((10, 5), Some((30, 5, false)));
    let mut window = Window::new(10, 5);
    // 中 spans columns 9 and 10 (from 1): cut by the window's right edge.
    window.show(&screen.start(b"abcdefgh\xe4\xb8\xadxyz\r\nnext row"));
    window.show(&screen.paint());
    let shown = window.rows();
    assert!(shown[0].starts_with("abcdefgh"), "{shown:?}");
    assert!(shown[0].chars().count() <= 10);
    assert_eq!(shown[1], "next row");
}
