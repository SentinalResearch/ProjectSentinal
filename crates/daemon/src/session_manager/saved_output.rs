//! Getting a finished Session's saved output ready for a new shell to go on
//! with: the end of it to draw again, and a log more output can follow.

use super::size_log::{read_sizes, sizes_path, SizeRecord};
use super::SessionManagerError;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

/// The most saved output drawn again: far more than the lines a screen keeps.
const TAIL_BYTES: usize = 4 * 1024 * 1024;

/// Output and the size it was drawn at.
pub(super) type Piece = (Option<(u16, u16)>, Vec<u8>);

/// The end of a Session's saved output.
#[derive(Debug, Default)]
pub(super) struct SavedOutput {
    /// The last output, from the start of a line, in the pieces it was drawn
    /// in: each at one size (`None` when no size was recorded).
    pub(super) pieces: Vec<Piece>,
    /// The size the terminal last had.
    pub(super) size: Option<(u16, u16)>,
}

/// A log's length now.
pub(super) fn length(file: &File, path: &Path) -> Result<u64, SessionManagerError> {
    file.metadata()
        .map(|metadata| metadata.len())
        .map_err(|source| SessionManagerError::File {
            operation: "read log",
            path: path.to_path_buf(),
            source,
        })
}

/// Read the end of the log at `path`, and repair a log whose last frame a
/// crash left open: output written after such a frame could not be read.
pub(super) fn load(path: &Path) -> std::io::Result<SavedOutput> {
    let sizes = read_sizes(&sizes_path(path));
    let size = sizes.last().map(|record| (record.cols, record.rows));
    let file = match File::open(path) {
        Ok(file) => file,
        // Pruned to save disk space, or never written.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SavedOutput {
                pieces: Vec::new(),
                size,
            })
        }
        Err(error) => return Err(error),
    };
    let mut tail = Vec::new();
    let (total, damaged) = decode(file, |bytes| {
        tail.extend_from_slice(bytes);
        if tail.len() > 2 * TAIL_BYTES {
            tail.drain(..tail.len() - TAIL_BYTES);
        }
        Ok(())
    })?;
    if damaged {
        rewrite(path)?;
    }
    if tail.len() > TAIL_BYTES {
        tail.drain(..tail.len() - TAIL_BYTES);
    }
    if (tail.len() as u64) < total {
        // Not from the middle of a line, or of a colour code.
        let line = tail.iter().position(|byte| *byte == b'\n').unwrap_or(0);
        tail.drain(..line);
    }
    let start = total - tail.len() as u64;
    Ok(SavedOutput {
        pieces: pieces(&tail, start, &sizes),
        size,
    })
}

/// Pass every readable byte of a compressed log to `sink`; returns how many
/// there were and whether the log ended in a damaged frame.
fn decode(
    file: File,
    mut sink: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> std::io::Result<(u64, bool)> {
    if file.metadata()?.len() == 0 {
        return Ok((0, false));
    }
    let mut decoder = zstd::stream::read::Decoder::new(file)?;
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        match decoder.read(&mut buffer) {
            Ok(0) => return Ok((total, false)),
            Ok(count) => {
                sink(&buffer[..count])?;
                total += count as u64;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Ok((total, true)),
        }
    }
}

/// Write the readable part of the log at `path` again as one whole frame.
fn rewrite(path: &Path) -> std::io::Result<()> {
    let temporary = path.with_extension("zst.tmp");
    let file = crate::private_fs::private_file_options()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&temporary)?;
    let mut encoder = zstd::stream::write::Encoder::new(file, 0)?;
    decode(File::open(path)?, |bytes| encoder.write_all(bytes))?;
    encoder.finish()?.sync_all()?;
    std::fs::rename(&temporary, path)
}

/// `tail`, which starts at `start` in the output, cut where the size changed.
fn pieces(tail: &[u8], start: u64, sizes: &[SizeRecord]) -> Vec<Piece> {
    let mut size = sizes
        .iter()
        .rev()
        .find(|record| record.offset <= start)
        .map(|record| (record.cols, record.rows));
    let mut pieces = Vec::new();
    let mut from = 0;
    for record in sizes.iter().filter(|record| record.offset > start) {
        let to = usize::try_from(record.offset - start)
            .unwrap_or(usize::MAX)
            .min(tail.len());
        if to > from {
            pieces.push((size, tail[from..to].to_vec()));
            from = to;
        }
        size = Some((record.cols, record.rows));
    }
    if from < tail.len() {
        pieces.push((size, tail[from..].to_vec()));
    }
    pieces
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn log(name: &str, frames: &[&[u8]]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("saved-output-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("5.log.zst");
        let bytes: Vec<u8> = frames
            .iter()
            .flat_map(|frame| zstd::encode_all(*frame, 0).unwrap())
            .collect();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn output_is_cut_where_the_size_changed() {
        let path = log("sizes", &[b"wide\r\n", b"narrow\r\n"]);
        std::fs::write(sizes_path(&path), "0 120 40\n6 54 30\n").unwrap();
        let saved = load(&path).unwrap();
        assert_eq!(saved.size, Some((54, 30)));
        assert_eq!(
            saved.pieces,
            vec![
                (Some((120, 40)), b"wide\r\n".to_vec()),
                (Some((54, 30)), b"narrow\r\n".to_vec()),
            ]
        );
    }

    #[test]
    fn long_output_keeps_its_end_from_the_start_of_a_line() {
        let line = b"0123456789abcdef0123456789abcde\n";
        let output = line.repeat(TAIL_BYTES * 3 / line.len());
        let saved = load(&log("long", &[&output, b"last\r\n"])).unwrap();
        let tail = &saved.pieces[0].1;
        assert!(tail.len() <= TAIL_BYTES && tail.len() > TAIL_BYTES - 64);
        assert!(tail.starts_with(b"\n0123") && tail.ends_with(b"\nlast\r\n"));
    }

    #[test]
    fn a_log_a_crash_left_open_is_made_whole() {
        let path = log("open", &[b"whole\r\n"]);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd, 0x24]);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(load(&path).unwrap().pieces[0].1, b"whole\r\n");
        let repaired = std::fs::read(&path).unwrap();
        assert_eq!(zstd::decode_all(&repaired[..]).unwrap(), b"whole\r\n");
    }

    #[test]
    fn an_empty_or_missing_log_has_nothing_to_draw() {
        let path = log("empty", &[]);
        assert!(load(&path).unwrap().pieces.is_empty());
        std::fs::remove_file(&path).unwrap();
        assert!(load(&path).unwrap().pieces.is_empty());
    }
}
