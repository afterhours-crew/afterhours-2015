// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Identities {
    pub persona: i64,
    pub account: i64,
    pub name: Vec<u8>,
}

/// Optional local presentation supplied by the owning launcher. Read it for
/// each new connection so a profile edit reaches an already-hosting server.
pub(crate) fn launcher_name() -> Option<String> {
    use std::{fs, io::Read, path::PathBuf};
    let path = PathBuf::from(std::env::var_os("AFTERHOURS_DRIVER_NAME_FILE")?);
    if !path.is_absolute() || !fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let mut name = String::new();
    fs::File::open(path)
        .ok()?
        .take(33)
        .read_to_string(&mut name)
        .ok()?;
    (!name.trim().is_empty()
        && name.len() <= 32
        && name.encode_utf16().count() <= 16
        && !name.chars().any(char::is_control))
    .then_some(name)
}
