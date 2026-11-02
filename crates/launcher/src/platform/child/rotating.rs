// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rotating logs that keep their newest output ([`super::Keep::End`]).
//!
//! The log file itself (`server.stderr.log`) holds the newest output, at
//! most one segment ([`MAX_LOG_BYTES`]). When it is full, its content is
//! copied to the next numbered segment in a sibling folder
//! (`server.stderr.segments/server.stderr.000001.log`, ...) and the log is
//! emptied in place, so a reader that holds it open is never refused a
//! rename. A rotation cuts after the last whole line that fits; only a line
//! longer than the rest of a segment is split. The log then starts with one
//! notice line naming the segments before it. The segments and the log
//! together keep at most a fixed total ([`MAX_KEPT_LOG_BYTES`]); past it the
//! oldest segment is removed, after the first 1 MiB of the first segment
//! has been saved beside the log (`server.stderr.head.log`), so the start of
//! the output is always on disk. Reading the head (when present), the
//! segments in number order and the log, each without its first line when
//! that line is a notice, gives the output in order: complete when nothing
//! was removed.
//!
//! Standard error also keeps its warnings: every line logged at `WARN` or
//! `ERROR`, and every panic header, is copied to `server.stderr.warn.log`,
//! itself rotating within [`MAX_KEPT_WARN_BYTES`], so warnings survive a
//! removed segment. It is created on the first such line.

use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// Largest size of a log file and of each of its segments.
pub const MAX_LOG_BYTES: usize = 4 * 1024 * 1024;
/// Most bytes one log keeps, its segments and the log file together: about
/// nine hours of a busy server session.
pub const MAX_KEPT_LOG_BYTES: u64 = 256 * 1024 * 1024;
/// Most bytes a warnings log keeps, its segments included.
pub const MAX_KEPT_WARN_BYTES: u64 = 32 * 1024 * 1024;
/// Oldest output saved beside a log before its first segment is removed:
/// the server's preparation and startup lines.
pub const HEAD_LOG_BYTES: usize = 1024 * 1024;
/// How a notice line, at the top of a log or segment, starts.
pub const NOTICE_PREFIX: &str = "[nfs-afterhours: ";
/// Longest unfinished line a rotation moves to the new log; a longer one
/// is split.
const LINE_CARRY_BYTES: u64 = 64 * 1024;
/// Bytes of a line read to decide whether it is a warning.
const LEVEL_PREFIX_BYTES: usize = 256;

/// How large a rotating log grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest log file and segment.
    pub segment: u64,
    /// Most bytes kept in all, at least two segments.
    pub total: u64,
}

/// The limits of every log kept from its newest output.
pub const LOG_LIMITS: Limits = Limits {
    segment: MAX_LOG_BYTES as u64,
    total: MAX_KEPT_LOG_BYTES,
};

/// The limits of a warnings log.
pub const WARN_LIMITS: Limits = Limits {
    segment: MAX_LOG_BYTES as u64,
    total: MAX_KEPT_WARN_BYTES,
};

/// `server.stderr.log` -> `server.stderr` and `log`.
fn stem_and_extension(log: &Path) -> (String, Option<String>) {
    let stem = log
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = log.extension().map(|e| e.to_string_lossy().into_owned());
    (stem, ext)
}

/// `server.stderr.log` -> `server.stderr.<infix>.log`.
fn sibling(log: &Path, infix: &str) -> PathBuf {
    let (stem, ext) = stem_and_extension(log);
    let name = match ext {
        Some(ext) => format!("{stem}.{infix}.{ext}"),
        None => format!("{stem}.{infix}"),
    };
    log.with_file_name(name)
}

/// Where a log's saved head goes: `server.stderr.log` -> `server.stderr.head.log`.
pub fn head_log_path(log: &Path) -> PathBuf {
    sibling(log, "head")
}

/// Where a standard error log's warnings go: `server.stderr.log` ->
/// `server.stderr.warn.log`.
pub fn warn_log_path(log: &Path) -> PathBuf {
    sibling(log, "warn")
}

/// The folder of a log's segments: `server.stderr.log` -> `server.stderr.segments`.
pub fn segments_dir(log: &Path) -> PathBuf {
    let (stem, _) = stem_and_extension(log);
    log.with_file_name(format!("{stem}.segments"))
}

/// Segment `number` of a log: `server.stderr.segments/server.stderr.000001.log`.
pub fn segment_path(log: &Path, number: u64) -> PathBuf {
    let (stem, ext) = stem_and_extension(log);
    let name = match ext {
        Some(ext) => format!("{stem}.{number:06}.{ext}"),
        None => format!("{stem}.{number:06}"),
    };
    segments_dir(log).join(name)
}

/// Open a new log for writing; read access lets it be copied to a segment.
pub fn open_log(path: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
}

/// Save the first [`HEAD_LOG_BYTES`] of `from`, up to the last line end
/// among them, as `head`.
fn save_head(from: &Path, head: &Path) -> io::Result<()> {
    let mut bytes = Vec::with_capacity(HEAD_LOG_BYTES);
    File::open(from)?
        .take(HEAD_LOG_BYTES as u64)
        .read_to_end(&mut bytes)?;
    let end = bytes
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(bytes.len(), |at| at + 1);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(head)?
        .write_all(&bytes[..end])
}

/// A log kept from its newest output, rotated into numbered segments.
pub struct Rotating {
    file: File,
    path: PathBuf,
    limits: Limits,
    /// Where the first segment's head is saved before it is removed.
    head: Option<PathBuf>,
    /// Bytes in the log file.
    len: u64,
    /// Bytes of the notice at the top of the log file.
    notice: u64,
    /// Bytes in the log file up to its last line end.
    line_end: u64,
    /// Number of the next segment, from 1.
    next: u64,
    /// Kept segments, oldest first: number and bytes.
    kept: VecDeque<(u64, u64)>,
    kept_bytes: u64,
    /// Bytes of removed segments.
    removed: u64,
}

impl Rotating {
    /// Rotate `file`, a new empty log at `path`.
    pub fn new(file: File, path: &Path, limits: Limits, head: Option<PathBuf>) -> Rotating {
        debug_assert!(limits.segment > 0 && limits.total >= 2 * limits.segment);
        Rotating {
            file,
            path: path.to_path_buf(),
            limits,
            head,
            len: 0,
            notice: 0,
            line_end: 0,
            next: 1,
            kept: VecDeque::new(),
            kept_bytes: 0,
            removed: 0,
        }
    }

    /// Create the log at `path` and rotate it.
    pub fn create(path: &Path, limits: Limits, head: Option<PathBuf>) -> io::Result<Rotating> {
        Ok(Rotating::new(open_log(path)?, path, limits, head))
    }

    /// Append output, rotating as often as needed.
    pub fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let room =
                usize::try_from(self.limits.segment.saturating_sub(self.len)).unwrap_or(usize::MAX);
            if bytes.len() <= room {
                return self.put(bytes);
            }
            if let Some(at) = bytes[..room].iter().rposition(|&byte| byte == b'\n') {
                // Fill the log up to the last line end that fits.
                self.put(&bytes[..=at])?;
                bytes = &bytes[at + 1..];
                self.rotate(self.len)?;
            } else if self.line_end > self.notice && self.len - self.line_end <= LINE_CARRY_BYTES {
                // Rotate after the last whole line; the unfinished one
                // moves to the new log.
                self.rotate(self.line_end)?;
            } else {
                // A line longer than the room left: split it at the bound.
                self.put(&bytes[..room])?;
                bytes = &bytes[room..];
                self.rotate(self.len)?;
            }
        }
        Ok(())
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        if let Some(at) = bytes.iter().rposition(|&byte| byte == b'\n') {
            self.line_end = self.len + at as u64 + 1;
        }
        self.len += bytes.len() as u64;
        Ok(())
    }

    /// Copy the first `cut` bytes of the log file to the next segment and
    /// keep only the rest, at most [`LINE_CARRY_BYTES`], behind a notice
    /// when the cut ends a line. Removes the oldest segments first while
    /// the new one would exceed the total.
    fn rotate(&mut self, cut: u64) -> io::Result<()> {
        self.file.flush()?;
        while !self.kept.is_empty()
            && self.kept_bytes + cut + self.limits.segment > self.limits.total
        {
            self.remove_oldest()?;
        }
        let number = self.next;
        if number == 1 {
            std::fs::create_dir_all(segments_dir(&self.path))?;
        }
        let mut segment = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(segment_path(&self.path, number))?;
        self.file.seek(SeekFrom::Start(0))?;
        let copied = io::copy(&mut Read::by_ref(&mut self.file).take(cut), &mut segment)?;
        segment.flush()?;
        let mut carry = Vec::new();
        Read::by_ref(&mut self.file)
            .take(LINE_CARRY_BYTES)
            .read_to_end(&mut carry)?;
        if copied != cut || cut + carry.len() as u64 != self.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the log was shorter than written",
            ));
        }
        self.kept.push_back((number, cut));
        self.kept_bytes += cut;
        self.next += 1;
        let at_line_end = cut == self.line_end;
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        (self.len, self.notice, self.line_end) = (0, 0, 0);
        // After a split line the log continues that line: no notice.
        if at_line_end {
            let notice = self.notice_line();
            if (notice.len() as u64) < self.limits.segment / 2 {
                self.put(notice.as_bytes())?;
                self.notice = self.len;
            }
        }
        self.put(&carry)
    }

    fn remove_oldest(&mut self) -> io::Result<()> {
        let Some((number, bytes)) = self.kept.pop_front() else {
            return Ok(());
        };
        let path = segment_path(&self.path, number);
        if number == 1
            && let Some(head) = &self.head
        {
            save_head(&path, head)?;
        }
        std::fs::remove_file(&path)?;
        self.kept_bytes -= bytes;
        self.removed += bytes;
        Ok(())
    }

    fn notice_line(&self) -> String {
        let name = |path: PathBuf| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let (first, last) = match (self.kept.front(), self.kept.back()) {
            (Some(&(first, _)), Some(&(last, _))) => (first, last),
            _ => return String::new(),
        };
        let mut notice = format!(
            "{NOTICE_PREFIX}earlier output is in {}, {} to {}",
            name(segments_dir(&self.path)),
            name(segment_path(&self.path, first)),
            name(segment_path(&self.path, last)),
        );
        if self.removed > 0 {
            notice.push_str(&format!(
                "; {} older bytes were removed to keep this log within {}",
                self.removed,
                size(self.limits.total)
            ));
            if let Some(head) = &self.head {
                notice.push_str(&format!(
                    ", the first {} MiB are in {}",
                    HEAD_LOG_BYTES / (1024 * 1024),
                    name(head.clone())
                ));
            }
        }
        notice.push_str("]\n");
        notice
    }
}

/// A size for a notice: whole MiB, else bytes.
fn size(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else {
        format!("{bytes} bytes")
    }
}

/// Whether a line, from its first bytes, is a warning: the level after the
/// timestamp of a tracing line is `WARN` or `ERROR`, or it is a panic
/// header (`thread 'main' panicked at ...`).
fn is_warning(prefix: &[u8]) -> bool {
    if prefix.starts_with(b"thread '") {
        return prefix.windows(9).any(|w| w == b"panicked ");
    }
    let mut words = prefix
        .split(|&byte| byte == b' ')
        .filter(|word| !word.is_empty());
    let stamp = words.next().unwrap_or_default();
    let level = words.next().unwrap_or_default();
    let level = level.strip_suffix(b"\n").unwrap_or(level);
    let level = level.strip_suffix(b"\r").unwrap_or(level);
    stamp.first().is_some_and(u8::is_ascii_digit)
        && stamp.contains(&b'T')
        && (level == b"WARN" || level == b"ERROR")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineState {
    /// Reading the first bytes of a line.
    Deciding,
    /// A warning: the rest of the line is kept.
    Keep,
    /// Not a warning: the rest of the line is skipped.
    Skip,
}

/// Copies the warning lines of a stream, whole, to a lazily created
/// rotating log. Holds at most [`LEVEL_PREFIX_BYTES`] of a line.
pub struct Warnings {
    path: PathBuf,
    log: Option<Rotating>,
    prefix: Vec<u8>,
    state: LineState,
}

impl Warnings {
    /// Warnings of the log at `log`, kept in its `.warn` sibling.
    pub fn of(log: &Path) -> Warnings {
        Warnings {
            path: warn_log_path(log),
            log: None,
            prefix: Vec::with_capacity(LEVEL_PREFIX_BYTES),
            state: LineState::Deciding,
        }
    }

    fn emit(&mut self, bytes: &[u8]) -> io::Result<()> {
        let log = match &mut self.log {
            Some(log) => log,
            None => self
                .log
                .insert(Rotating::create(&self.path, WARN_LIMITS, None)?),
        };
        log.write(bytes)
    }

    /// Read more of the stream.
    pub fn feed(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let end = bytes
                .iter()
                .position(|&byte| byte == b'\n')
                .map_or(bytes.len(), |at| at + 1);
            let (mut piece, rest) = bytes.split_at(end);
            bytes = rest;
            let line_ends = piece.last() == Some(&b'\n');
            if self.state == LineState::Deciding {
                let take = piece.len().min(LEVEL_PREFIX_BYTES - self.prefix.len());
                self.prefix.extend_from_slice(&piece[..take]);
                piece = &piece[take..];
                if self.prefix.len() == LEVEL_PREFIX_BYTES || line_ends {
                    self.decide()?;
                }
            }
            if self.state == LineState::Keep && !piece.is_empty() {
                self.emit(piece)?;
            }
            if line_ends {
                self.state = LineState::Deciding;
            }
        }
        Ok(())
    }

    fn decide(&mut self) -> io::Result<()> {
        let prefix = std::mem::take(&mut self.prefix);
        self.state = if is_warning(&prefix) {
            self.emit(&prefix)?;
            LineState::Keep
        } else {
            LineState::Skip
        };
        self.prefix = prefix;
        self.prefix.clear();
        Ok(())
    }

    /// The stream ended: keep an unterminated last warning.
    pub fn finish(&mut self) -> io::Result<()> {
        if self.state == LineState::Deciding && !self.prefix.is_empty() {
            self.decide()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Limits = Limits {
        segment: 1024,
        total: 4 * 1024,
    };

    /// `count` numbered lines, `line 0000000\n` and so on, 13 bytes each.
    fn numbered(from: usize, count: usize) -> Vec<u8> {
        (from..from + count)
            .flat_map(|n| format!("line {n:07}\n").into_bytes())
            .collect()
    }

    /// The bytes of a log read back in order: head, segments, log, each
    /// without a leading notice line. Also checks every file's bound.
    fn read_back(log: &Path, limits: Limits) -> (Vec<u8>, Vec<PathBuf>) {
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(segments_dir(log)) {
            let mut found: Vec<_> = entries.map(|e| e.unwrap().path()).collect();
            found.sort();
            files.extend(found);
        }
        files.push(log.to_path_buf());
        let mut bytes = Vec::new();
        let mut total = 0;
        for file in &files {
            let text = std::fs::read(file).unwrap();
            assert!(text.len() as u64 <= limits.segment, "{}", file.display());
            total += text.len() as u64;
            let body = if text.starts_with(NOTICE_PREFIX.as_bytes()) {
                let end = text.iter().position(|&b| b == b'\n').unwrap() + 1;
                &text[end..]
            } else {
                &text[..]
            };
            bytes.extend_from_slice(body);
        }
        assert!(total <= limits.total, "{total} bytes kept");
        (bytes, files)
    }

    #[test]
    fn segments_and_the_log_hold_all_output_in_order_until_the_total() {
        let dir = crate::testing::scratch("rotate-all");
        let path = dir.join("server.stderr.log");
        let mut log = Rotating::create(&path, SMALL, Some(head_log_path(&path))).unwrap();
        // 2.5 KiB in chunks of 100 bytes: two rotations, nothing removed.
        let output = numbered(0, 200);
        for chunk in output.chunks(100) {
            log.write(chunk).unwrap();
        }
        let (bytes, files) = read_back(&path, SMALL);
        assert_eq!(bytes, output, "complete and in order");
        assert_eq!(files.len(), 3, "{files:?}");
        assert_eq!(files[0], segment_path(&path, 1));
        assert_eq!(
            files[0],
            dir.join("server.stderr.segments")
                .join("server.stderr.000001.log")
        );
        // Every segment ends with a whole line and the log names them.
        for file in &files[..2] {
            assert!(std::fs::read(file).unwrap().ends_with(b"\n"));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with(
                "[nfs-afterhours: earlier output is in server.stderr.segments, \
                 server.stderr.000001.log to server.stderr.000002.log]\n"
            ),
            "{text}"
        );
        assert!(!head_log_path(&path).exists(), "nothing removed yet");
        drop(log);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn past_the_total_the_oldest_segments_go_and_the_head_is_saved_once() {
        let dir = crate::testing::scratch("rotate-total");
        let path = dir.join("server.stderr.log");
        let head = head_log_path(&path);
        let mut log = Rotating::create(&path, SMALL, Some(head.clone())).unwrap();
        // 13 KiB: over three times the total.
        let lines = 1000;
        for chunk in numbered(0, lines).chunks(4096) {
            log.write(chunk).unwrap();
        }
        let (bytes, files) = read_back(&path, SMALL);
        let text = String::from_utf8(bytes).unwrap();
        let numbers: Vec<usize> = text
            .lines()
            .map(|line| line.strip_prefix("line ").unwrap().parse().unwrap())
            .collect();
        assert_eq!(
            numbers.last(),
            Some(&(lines - 1)),
            "the newest line is kept"
        );
        assert!(numbers.windows(2).all(|w| w[1] == w[0] + 1), "no gap");
        assert!(numbers[0] > 0 && files.len() == 4, "{files:?}");
        assert!(!segment_path(&path, 1).exists());
        // The head: whole lines from the very start.
        let saved = std::fs::read_to_string(&head).unwrap();
        assert!(saved.starts_with("line 0000000\n") && saved.ends_with('\n'));
        let notice = std::fs::read_to_string(&path).unwrap();
        let notice = notice.lines().next().unwrap();
        assert!(notice.contains("older bytes were removed to keep this log within 4096 bytes"));
        assert!(notice.ends_with("the first 1 MiB are in server.stderr.head.log]"));
        drop(log);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unfinished_line_moves_to_the_new_log_so_segments_end_with_whole_lines() {
        let dir = crate::testing::scratch("rotate-carry");
        let path = dir.join("server.stderr.log");
        let mut log = Rotating::create(&path, SMALL, None).unwrap();
        // A chunk that ends mid-line, then the rest of that line, which no
        // longer fits: the rotation cuts after the last whole line.
        let mut first = vec![b'a'; 1000];
        first.push(b'\n');
        first.extend(vec![b'b'; 10]);
        log.write(&first).unwrap();
        let mut rest = vec![b'b'; 40];
        rest.push(b'\n');
        log.write(&rest).unwrap();
        let segment = std::fs::read(segment_path(&path, 1)).unwrap();
        assert_eq!(segment.len(), 1001);
        assert!(segment.ends_with(b"a\n"));
        let text = std::fs::read_to_string(&path).unwrap();
        let (notice, body) = text.split_once('\n').unwrap();
        assert!(notice.starts_with(NOTICE_PREFIX), "{notice}");
        assert_eq!(body, format!("{}\n", "b".repeat(50)));
        let (bytes, _) = read_back(&path, SMALL);
        assert_eq!(bytes, [first, rest].concat());
        drop(log);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_line_longer_than_a_segment_is_split_without_a_notice_inside_it() {
        let dir = crate::testing::scratch("rotate-long");
        let path = dir.join("game.stdout.log");
        let mut log = Rotating::create(&path, SMALL, None).unwrap();
        let mut output = b"short\n".to_vec();
        output.extend(vec![b'x'; 2500]);
        output.extend_from_slice(b"\nafter\n");
        log.write(&output).unwrap();
        let (bytes, files) = read_back(&path, SMALL);
        assert_eq!(bytes, output);
        assert_eq!(files.len(), 4, "{files:?}");
        // The segment after the first starts with the notice; the split
        // continuations do not.
        let second = std::fs::read(segment_path(&path, 2)).unwrap();
        assert!(second.starts_with(NOTICE_PREFIX.as_bytes()));
        let third = std::fs::read(segment_path(&path, 3)).unwrap();
        assert!(third.starts_with(b"xxx"));
        drop(log);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn warning_lines_are_recognized_by_their_level() {
        assert!(is_warning(
            b"2026-11-02T15:52:59.257894Z  WARN nfs_server::diagnostics: unsupported"
        ));
        assert!(is_warning(
            b"2026-11-02T15:52:59Z ERROR nfs_server: failed\n"
        ));
        assert!(is_warning(b"thread 'main' panicked at src/main.rs:1:1:"));
        for other in [
            &b"2026-11-02T15:52:59.257894Z  INFO nfs_server: WARN in a message"[..],
            b"WARN without a timestamp",
            b"  2026 WARN",
            b"",
            b"note: run with `RUST_BACKTRACE=1`",
        ] {
            assert!(!is_warning(other), "{}", String::from_utf8_lossy(other));
        }
    }

    #[test]
    fn warnings_are_copied_whole_across_chunk_boundaries() {
        let dir = crate::testing::scratch("warnings");
        let path = dir.join("server.stderr.log");
        let long = format!(
            "2026-11-02T15:52:16Z  WARN nfs_server::world: owned world frame refused {}\n",
            "x".repeat(600)
        );
        let stream = format!(
            "2026-11-02T15:52:15Z  INFO nfs_server: started\n{long}\
             2026-11-02T15:52:17Z DEBUG nfs_server: quiet\n\
             2026-11-02T15:52:18Z ERROR nfs_server: failed\n\
             thread 'world' panicked at src/world.rs:1:1:\nboom\n\
             2026-11-02T15:52:19Z  WARN nfs_server: unterminated"
        );
        let mut warnings = Warnings::of(&path);
        for chunk in stream.as_bytes().chunks(7) {
            warnings.feed(chunk).unwrap();
        }
        warnings.finish().unwrap();
        let kept = std::fs::read_to_string(warn_log_path(&path)).unwrap();
        assert_eq!(
            kept,
            format!(
                "{long}2026-11-02T15:52:18Z ERROR nfs_server: failed\n\
                 thread 'world' panicked at src/world.rs:1:1:\n\
                 2026-11-02T15:52:19Z  WARN nfs_server: unterminated"
            )
        );
        // A stream without warnings creates no file.
        let quiet = dir.join("game.stderr.log");
        let mut none = Warnings::of(&quiet);
        none.feed(b"plain output\n").unwrap();
        none.finish().unwrap();
        assert!(!warn_log_path(&quiet).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
