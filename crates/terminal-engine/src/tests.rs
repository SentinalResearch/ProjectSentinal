//! The parts of the engine the CLI paints a window from.

use super::*;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn plain(bytes: &[u8]) -> String {
    // Drop SGR sequences: what the row says, not how it looks.
    let mut out = String::new();
    let mut chars = text(bytes)
        .chars()
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn a_row_is_cut_to_the_columns_asked_with_its_colours() {
    let mut engine = Engine::new(20, 3, 0).unwrap();
    engine.feed(b"ab\x1b[31mred\x1b[0m plain\r\nsecond row");
    let row = engine.styled_row(0, 2, 6).unwrap();
    assert_eq!(plain(&row), "red pl");
    assert!(
        text(&row).contains("\x1b[38;5;1m"),
        "palette colour kept: {row:?}"
    );
    assert_eq!(plain(&engine.styled_row(1, 0, 6).unwrap()), "second");
}

#[test]
fn rows_and_columns_past_the_screen_are_blank() {
    let mut engine = Engine::new(10, 2, 0).unwrap();
    engine.feed(b"hello");
    assert_eq!(plain(&engine.styled_row(0, 10, 5).unwrap()), "");
    assert_eq!(plain(&engine.styled_row(5, 0, 5).unwrap()), "");
    assert_eq!(plain(&engine.styled_row(0, 3, 50).unwrap()), "lo");
    assert_eq!(plain(&engine.styled_row(0, 0, 0).unwrap()), "");
}

#[test]
fn a_row_never_holds_a_line_break() {
    let mut engine = Engine::new(5, 3, 0).unwrap();
    engine.feed(b"wrapped line");
    for y in 0..3 {
        let row = engine.styled_row(y, 0, 5).unwrap();
        assert!(!row.contains(&b'\n') && !row.contains(&b'\r'), "{row:?}");
    }
    assert_eq!(plain(&engine.styled_row(1, 0, 5).unwrap()), "ed li");
}

#[test]
fn size_cursor_modes_and_title_are_read_back() {
    let mut engine = Engine::new(30, 4, 0).unwrap();
    assert_eq!(engine.size().unwrap(), (30, 4));
    engine.feed(b"\x1b[3;5H\x1b[?1h\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b]2;build\x07");
    assert_eq!(engine.cursor().unwrap(), (4, 2));
    assert!(engine.dec_mode(1).unwrap());
    assert!(engine.dec_mode(2004).unwrap());
    assert!(engine.dec_mode(1006).unwrap());
    assert!(engine.dec_mode(25).unwrap(), "cursor shown by default");
    engine.feed(b"\x1b[?25l");
    assert!(!engine.dec_mode(25).unwrap());
    assert_eq!(engine.title().unwrap(), "build");
}
