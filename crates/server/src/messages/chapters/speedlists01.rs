// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! speedlists01: the 240 s chapter delay after the intro and the speed
//! lists advice behind its count gate (E1026: 1,487.7 s).
use super::Chapter;

pub const CHAPTER: Chapter = Chapter {
    delays: &[2_711_353_648_853_654_481],
    counts: &["gameplay/progression/messages/speedlist_01_pho_advice_1"],
    ..Chapter::named("gameplay/progression/missionchapters/speedlists01")
};
