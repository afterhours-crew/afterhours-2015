// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! hotrods01: the 180 s chapter delay after the intro and the hot rods
//! advice behind its objective gate (E1026: 1,427.7 s).
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_488_982_683_883_503_312],
    gated_messages: &["gameplay/progression/messages/hotrods_01_pho_advice_2"],
    ..Chapter::named("gameplay/progression/missionchapters/hotrods01")
};
