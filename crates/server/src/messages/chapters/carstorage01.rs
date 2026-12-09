// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! carstorage01: the 60 s chapter delay after the intro and Travis's
//! storage invitation behind its objective gate (E1026: 1,307.8 s).
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_709_483_386_695_924_130],
    gated_messages: &["gameplay/progression/messages/storage_01_pho_invite_1"],
    ..Chapter::named("gameplay/progression/missionchapters/carstorage01")
};
