// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! style01 (Manu): the 900 s `FMV01 Delay`, which activates `StyleFMV01`,
//! and its invitation (E1026 flow 9 935.394 s).
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_385_863_765_285_810_382],
    invitations: &["gameplay/progression/messages/style_01_pho_invitefmv01_01"],
    ..Chapter::named("gameplay/progression/missionchapters/style01")
};
