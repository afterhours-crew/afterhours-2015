// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The shared gate of installed-content tests (feature `synthetic` for the
//! tests of this crate's users). Every installed test asks [`game_dir`] for
//! `AFTERHOURS_GAME_DIR`; without it the test prints the skip text and returns
//! early, as before, so a passing test log alone does not show that the
//! installation was read.
//!
//! On the first successful open in a test process, that is a set directory
//! whose `NFS16.exe` hashes to the supported build, [`game_dir`] writes one
//! marker line ([`marker_line`]) to the process's standard output. The line is
//! written through the stdout handle itself, not `print!`, so the test
//! harness's per-test output capture does not hold it: it reaches the log of a
//! passing run with or without `--nocapture`. It is preceded by a line break so
//! that it stays a whole line even when the harness has written a test name
//! without its result yet. The executable is hashed once per process and the
//! result cached; an unset directory, a missing or unreadable executable or
//! another build prints no marker. An unset directory keeps the early return;
//! a set directory is returned in every case, as before, so a test on another
//! build still fails in the loaders that refuse it.
use crate::{BUILDER_REVISION, EXECUTABLE};
use std::borrow::Cow;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The environment variable naming the installation.
pub const GAME_DIR_VARIABLE: &str = "AFTERHOURS_GAME_DIR";
/// Printed (captured, as before) by a test that returns early.
pub const SKIP_TEXT: &str = "skipped: AFTERHOURS_GAME_DIR is not set";
/// The marker's fixed start; the rest is `dir=<path> nfs16_sha256=<64 lower
/// hex> builder_revision=<n>`.
pub const MARKER_PREFIX: &str = "installed content: ";

/// The marker line, without a line break.
pub fn marker_line(dir: &Path, nfs16_sha256: &str, builder_revision: u64) -> String {
    format!(
        "{MARKER_PREFIX}dir={} nfs16_sha256={nfs16_sha256} builder_revision={builder_revision}",
        dir.display()
    )
}

/// The fields of a marker line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Marker<'a> {
    pub dir: &'a str,
    pub nfs16_sha256: &'a str,
    pub builder_revision: u64,
}

/// Parse a marker line as the readiness gate's regex does:
/// `^installed content: dir=(.+) nfs16_sha256=([0-9a-f]{64}) builder_revision=([0-9]+)$`.
pub fn parse_marker(line: &str) -> Option<Marker<'_>> {
    let rest = line.strip_prefix(MARKER_PREFIX)?.strip_prefix("dir=")?;
    let (rest, revision) = rest.rsplit_once(" builder_revision=")?;
    let (dir, sha) = rest.rsplit_once(" nfs16_sha256=")?;
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if dir.is_empty()
        || line.contains(['\r', '\n'])
        || sha.len() != 64
        || !sha.bytes().all(hex)
        || revision.is_empty()
        || !revision.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(Marker {
        dir,
        nfs16_sha256: sha,
        builder_revision: revision.parse().ok()?,
    })
}

/// The outcome of the first open in a process.
#[derive(Debug)]
struct Opened {
    dir: PathBuf,
    marker: Option<String>,
}

/// Opens the game directory once and decides the marker. The process uses one
/// [`Gate`] for the supported build; tests construct their own.
#[derive(Debug)]
pub struct Gate {
    supported_sha256: Cow<'static, str>,
    opened: OnceLock<Option<Opened>>,
}

impl Gate {
    pub const fn new(supported_sha256: Cow<'static, str>) -> Self {
        Self {
            supported_sha256,
            opened: OnceLock::new(),
        }
    }

    /// The game directory, or None when `dir` yields none. Only the first call
    /// reads `dir` and the executable; `marker` receives the marker line at
    /// most once, on that call, and `warn` the reason no marker was written.
    pub fn open(
        &self,
        dir: impl FnOnce() -> Option<OsString>,
        marker: impl FnOnce(&str),
        warn: impl FnOnce(&str),
    ) -> Option<PathBuf> {
        self.opened
            .get_or_init(|| {
                let dir = PathBuf::from(dir()?);
                let hashed = if dir.display().to_string().contains(['\r', '\n']) {
                    Err(format!("the path {dir:?} would break the marker line"))
                } else {
                    Ok(crate::fingerprint::hash_file(
                        &dir,
                        EXECUTABLE,
                        crate::fingerprint::MAX_EXECUTABLE_BYTES,
                    ))
                };
                let line = match hashed {
                    Err(reason) => Err(reason),
                    Ok(Ok(Some(input))) if input.sha256 == self.supported_sha256 => {
                        Ok(marker_line(&dir, &input.sha256, BUILDER_REVISION))
                    }
                    Ok(Ok(Some(input))) => Err(format!(
                        "{} SHA-256 {} is not the supported build",
                        dir.join(EXECUTABLE).display(),
                        input.sha256
                    )),
                    Ok(Ok(None)) => Err(format!("{} is missing", dir.join(EXECUTABLE).display())),
                    Ok(Err(error)) => Err(format!(
                        "{} could not be hashed: {error}",
                        dir.join(EXECUTABLE).display()
                    )),
                };
                let written = match line {
                    Ok(line) => {
                        marker(&line);
                        Some(line)
                    }
                    Err(reason) => {
                        warn(&format!(
                            "WARN installed_fixture: {GAME_DIR_VARIABLE} is set but no marker is written: {reason}"
                        ));
                        None
                    }
                };
                Some(Opened {
                    dir,
                    marker: written,
                })
            })
            .as_ref()
            .map(|opened| opened.dir.clone())
    }

    /// The marker line this gate wrote, if any.
    pub fn marker(&self) -> Option<&str> {
        self.opened.get()?.as_ref()?.marker.as_deref()
    }
}

static GATE: Gate = Gate::new(Cow::Borrowed(nfs_services::SUPPORTED_BUILD_SHA256));
static MARKERS_WRITTEN: AtomicUsize = AtomicUsize::new(0);

/// The installation for an installed test, or None after printing
/// [`SKIP_TEXT`] (the test then returns early). See the module documentation
/// for the marker.
pub fn game_dir() -> Option<PathBuf> {
    let dir = GATE.open(
        || std::env::var_os(GAME_DIR_VARIABLE),
        |line| {
            MARKERS_WRITTEN.fetch_add(1, Ordering::SeqCst);
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(format!("\n{line}\n").as_bytes());
            let _ = out.flush();
        },
        |line| {
            let _ = std::io::stderr()
                .lock()
                .write_all(format!("{line}\n").as_bytes());
        },
    );
    if dir.is_none() {
        eprintln!("{SKIP_TEXT}");
    }
    dir
}

/// The marker this process wrote, if any.
pub fn marker() -> Option<&'static str> {
    GATE.marker()
}

/// How many marker lines this process wrote (at most one).
pub fn markers_written() -> usize {
    MARKERS_WRITTEN.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests;
