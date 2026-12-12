//! The terminal sizes a saved output log was written at, so a viewer can
//! replay it at the width the program drew for.
//!
//! `<data>/sessions/<id>.sizes` holds one line per size change,
//! `<offset> <cols> <rows>`, where `offset` is the position in the
//! decompressed log from which output was drawn at that size. Only the PTY
//! reader writes it, the same task that writes the log, so the offsets agree.

use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// The most size changes kept for one Session; later ones are not recorded.
pub(crate) const MAX_SIZE_RECORDS: usize = 4096;
/// The most size changes returned with one output page.
pub(crate) const MAX_SIZES_PER_PAGE: usize = 64;

/// From `offset` on, the output was drawn at `cols` × `rows`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeRecord {
    pub offset: u64,
    pub cols: u16,
    pub rows: u16,
}

/// `<data>/sessions/<id>.sizes`.
pub(crate) fn sizes_path(log_path: &Path) -> PathBuf {
    log_path.with_extension("").with_extension("sizes")
}

/// Every recorded size change, oldest first; malformed lines are skipped.
pub(crate) fn read_sizes(path: &Path) -> Vec<SizeRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let record = SizeRecord {
                offset: parts.next()?.parse().ok()?,
                cols: parts.next()?.parse().ok()?,
                rows: parts.next()?.parse().ok()?,
            };
            (record.cols > 0 && record.rows > 0 && parts.next().is_none()).then_some(record)
        })
        .take(MAX_SIZE_RECORDS)
        .collect()
}

/// The sizes a page `[offset, next)` needs: the size in effect at `offset`,
/// then each change inside the page. At most `MAX_SIZES_PER_PAGE`.
pub(crate) fn sizes_for_page(records: &[SizeRecord], offset: u64, next: u64) -> Vec<SizeRecord> {
    let current = records.iter().rev().find(|record| record.offset <= offset);
    current
        .into_iter()
        .chain(
            records
                .iter()
                .filter(|record| record.offset > offset && record.offset < next),
        )
        .copied()
        .take(MAX_SIZES_PER_PAGE)
        .collect()
}

/// `offset:colsxrows,…`, the `x-sentinal-output-sizes` header value.
pub(crate) fn header_value(records: &[SizeRecord]) -> String {
    records
        .iter()
        .map(|record| format!("{}:{}x{}", record.offset, record.cols, record.rows))
        .collect::<Vec<_>>()
        .join(",")
}

/// Appends size changes as the PTY reader writes the log.
pub(super) struct SizeLog {
    path: PathBuf,
    /// Decompressed bytes in the log so far.
    written: u64,
    last: Option<(u16, u16)>,
    records: usize,
}

impl SizeLog {
    /// Continue a log at `log_path`: a reclaimed terminal (T5) already has
    /// output, whose length is where the next size change starts.
    pub(super) fn open(log_path: &Path) -> Self {
        let path = sizes_path(log_path);
        let existing = read_sizes(&path);
        Self {
            written: decompressed_len(log_path),
            last: existing.last().map(|record| (record.cols, record.rows)),
            records: existing.len(),
            path,
        }
    }

    /// The terminal is `cols` × `rows` for the output that follows.
    pub(super) fn note(&mut self, cols: u16, rows: u16) {
        if cols == 0
            || rows == 0
            || self.last == Some((cols, rows))
            || self.records >= MAX_SIZE_RECORDS
        {
            return;
        }
        let appended = crate::private_fs::private_file_options()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| writeln!(file, "{} {cols} {rows}", self.written));
        match appended {
            Ok(()) => {
                self.last = Some((cols, rows));
                self.records += 1;
            }
            Err(error) => {
                tracing::warn!(path = %self.path.display(), %error, "terminal size not saved with the output");
            }
        }
    }

    /// `count` more bytes reached the log.
    pub(super) fn wrote(&mut self, count: usize) {
        self.written = self.written.saturating_add(count as u64);
    }
}

/// How many bytes `log_path` decompresses to, up to a damaged last frame.
fn decompressed_len(log_path: &Path) -> u64 {
    let Ok(file) = File::open(log_path) else {
        return 0;
    };
    if file.metadata().map(|metadata| metadata.len()).unwrap_or(0) == 0 {
        return 0;
    }
    let Ok(mut decoder) = zstd::stream::read::Decoder::new(file) else {
        return 0;
    };
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        match decoder.read(&mut buffer) {
            Ok(0) | Err(_) => return total,
            Ok(count) => total = total.saturating_add(count as u64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("size-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn record(offset: u64, cols: u16, rows: u16) -> SizeRecord {
        SizeRecord { offset, cols, rows }
    }

    #[test]
    fn a_size_change_is_recorded_at_the_bytes_written_so_far() {
        let dir = temp_dir("recorded");
        let log = dir.join("7.log.zst");
        let mut sizes = SizeLog::open(&log);
        sizes.note(120, 40);
        sizes.wrote(500);
        sizes.note(120, 40); // unchanged: nothing new
        sizes.note(54, 30);
        sizes.wrote(10);
        sizes.note(0, 30); // never a zero size
        assert_eq!(
            read_sizes(&dir.join("7.sizes")),
            vec![record(0, 120, 40), record(500, 54, 30)]
        );
    }

    #[test]
    fn a_reclaimed_log_continues_from_its_decompressed_length() {
        let dir = temp_dir("reclaimed");
        let log = dir.join("3.log.zst");
        let mut encoder =
            zstd::stream::write::Encoder::new(File::create(&log).unwrap(), 0).unwrap();
        encoder.write_all(&[b'x'; 1234]).unwrap();
        encoder.finish().unwrap();
        let mut sizes = SizeLog::open(&log);
        sizes.note(80, 24);
        sizes.note(100, 30);
        let mut again = SizeLog::open(&log);
        again.note(100, 30); // the last recorded size is remembered
        assert_eq!(
            read_sizes(&dir.join("3.sizes")),
            vec![record(1234, 80, 24), record(1234, 100, 30)]
        );
    }

    #[test]
    fn a_page_gets_the_size_in_effect_and_the_changes_inside_it() {
        let records = [
            record(0, 120, 40),
            record(500, 54, 30),
            record(900, 80, 24),
            record(2000, 100, 30),
        ];
        assert_eq!(
            sizes_for_page(&records, 600, 1000),
            vec![record(500, 54, 30), record(900, 80, 24)]
        );
        assert_eq!(sizes_for_page(&records, 0, 500), vec![record(0, 120, 40)]);
        assert_eq!(sizes_for_page(&[], 0, 500), vec![]);
        assert_eq!(
            header_value(&sizes_for_page(&records, 600, 1000)),
            "500:54x30,900:80x24"
        );
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let dir = temp_dir("malformed");
        let path = dir.join("1.sizes");
        std::fs::write(&path, "0 80 24\nnonsense\n10 0 5\n20 100 30 9\n30 90 20\n").unwrap();
        assert_eq!(
            read_sizes(&path),
            vec![record(0, 80, 24), record(30, 90, 20)]
        );
    }
}
