// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use std::sync::Mutex;

/// A constructed installation directory holding only an executable.
struct Directory(PathBuf);

impl Directory {
    fn new(name: &str, executable: Option<&[u8]>) -> Self {
        let path = std::env::temp_dir().join(format!(
            "afterhours-installed-fixture-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        if let Some(bytes) = executable {
            std::fs::write(path.join(EXECUTABLE), bytes).unwrap();
        }
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every marker and warning one gate wrote, and how often it read the
/// directory variable.
#[derive(Default)]
struct Written {
    reads: AtomicUsize,
    markers: Mutex<Vec<String>>,
    warnings: Mutex<Vec<String>>,
}

impl Written {
    fn open(&self, gate: &Gate, dir: Option<&Path>) -> Option<PathBuf> {
        gate.open(
            || {
                self.reads.fetch_add(1, Ordering::SeqCst);
                dir.map(|d| d.as_os_str().to_owned())
            },
            |line| self.markers.lock().unwrap().push(line.to_owned()),
            |line| self.warnings.lock().unwrap().push(line.to_owned()),
        )
    }
}

const EXECUTABLE_BYTES: &[u8] = b"constructed executable, not a game build";

#[test]
fn the_marker_line_has_the_gate_format() {
    let sha = "0123456789abcdef".repeat(4);
    let line = marker_line(Path::new("F:/Games/Need for Speed"), &sha, 48);
    assert_eq!(
        line,
        "installed content: dir=F:/Games/Need for Speed \
         nfs16_sha256=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef \
         builder_revision=48"
    );
    assert_eq!(
        parse_marker(&line),
        Some(Marker {
            dir: "F:/Games/Need for Speed",
            nfs16_sha256: &sha,
            builder_revision: 48,
        })
    );
    // The gate's regex refuses anything else.
    for refused in [
        format!("{line} "),
        format!(" {line}"),
        line.replace("nfs16_sha256=0123", "nfs16_sha256=0123A"),
        line.replace("0123456789abcdef0123", "0123456789ABCDEF0123"),
        line.replace("abcdef builder", "abcde builder"),
        line.replace("builder_revision=48", "builder_revision="),
        line.replace("builder_revision=48", "builder_revision=4x"),
        line.replace("dir=F:/Games/Need for Speed", "dir="),
        line.replace("installed content: ", "installed content:"),
        format!("{line}\n"),
        SKIP_TEXT.to_owned(),
    ] {
        assert_eq!(parse_marker(&refused), None, "{refused}");
    }
}

#[test]
fn the_supported_executable_writes_one_marker_across_repeated_and_concurrent_opens() {
    let directory = Directory::new("supported", Some(EXECUTABLE_BYTES));
    let sha = crate::sha256_hex(EXECUTABLE_BYTES);
    let gate = Gate::new(Cow::Owned(sha.clone()));
    let written = Written::default();
    assert_eq!(
        gate.marker(),
        None,
        "nothing is opened before the first call"
    );
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..3 {
                    assert_eq!(
                        written.open(&gate, Some(directory.0.as_path())).as_deref(),
                        Some(directory.0.as_path())
                    );
                }
            });
        }
    });
    assert_eq!(
        written.open(&gate, Some(directory.0.as_path())).as_deref(),
        Some(directory.0.as_path())
    );
    let expected = marker_line(&directory.0, &sha, BUILDER_REVISION);
    assert_eq!(*written.markers.lock().unwrap(), vec![expected.clone()]);
    assert_eq!(written.reads.load(Ordering::SeqCst), 1, "read once");
    assert!(written.warnings.lock().unwrap().is_empty());
    assert_eq!(gate.marker(), Some(expected.as_str()));
    let marker = parse_marker(&expected).unwrap();
    assert_eq!(marker.nfs16_sha256, sha);
    assert_eq!(marker.builder_revision, BUILDER_REVISION);
    assert_eq!(marker.dir, directory.0.display().to_string());
}

#[test]
fn an_unset_directory_writes_nothing_and_keeps_the_early_return() {
    let gate = Gate::new(Cow::Owned(crate::sha256_hex(EXECUTABLE_BYTES)));
    let written = Written::default();
    for _ in 0..3 {
        assert_eq!(written.open(&gate, None), None);
    }
    assert!(written.markers.lock().unwrap().is_empty());
    assert!(written.warnings.lock().unwrap().is_empty());
    assert_eq!(gate.marker(), None);
    assert_eq!(written.reads.load(Ordering::SeqCst), 1, "read once");
}

#[test]
fn another_build_or_a_missing_executable_writes_no_marker_but_keeps_the_directory() {
    let other = Directory::new("other-build", Some(b"another executable"));
    let missing = Directory::new("missing", None);
    for (directory, reason) in [
        (&other, "is not the supported build"),
        (&missing, "is missing"),
    ] {
        let gate = Gate::new(Cow::Owned(crate::sha256_hex(EXECUTABLE_BYTES)));
        let written = Written::default();
        for _ in 0..2 {
            // The directory is still returned: the test runs on and its
            // loaders refuse another build, as before.
            assert_eq!(
                written.open(&gate, Some(directory.0.as_path())).as_deref(),
                Some(directory.0.as_path())
            );
        }
        assert!(written.markers.lock().unwrap().is_empty(), "{reason}");
        assert_eq!(gate.marker(), None);
        let warnings = written.warnings.lock().unwrap();
        assert_eq!(warnings.len(), 1, "{reason}: {warnings:?}");
        assert!(warnings[0].starts_with("WARN installed_fixture: "));
        assert!(warnings[0].contains(reason), "{}", warnings[0]);
        assert_eq!(parse_marker(&warnings[0]), None);
    }
}

#[test]
fn a_path_that_would_break_the_line_writes_no_marker() {
    let gate = Gate::new(Cow::Owned(crate::sha256_hex(EXECUTABLE_BYTES)));
    let written = Written::default();
    let dir = PathBuf::from("constructed\ninstalled content: dir=x");
    assert_eq!(written.open(&gate, Some(dir.as_path())), Some(dir.clone()));
    assert!(written.markers.lock().unwrap().is_empty());
    let warnings = written.warnings.lock().unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("would break the marker line"));
    assert!(
        !warnings[0].contains('\n'),
        "the path is quoted, not written"
    );
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it):
/// the shared gate wrote the marker for the supported build exactly once in
/// this test process, however many installed tests opened the directory.
#[test]
fn installed_marker_is_written_exactly_once_per_process() {
    let Some(dir) = game_dir() else {
        return;
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| assert_eq!(game_dir().as_deref(), Some(dir.as_path())));
        }
    });
    assert_eq!(markers_written(), 1);
    let line = marker().expect("the supported build writes the marker");
    let marker = parse_marker(line).unwrap();
    assert_eq!(marker.dir, dir.display().to_string());
    assert_eq!(marker.nfs16_sha256, nfs_services::SUPPORTED_BUILD_SHA256);
    assert_eq!(marker.builder_revision, BUILDER_REVISION);
}
