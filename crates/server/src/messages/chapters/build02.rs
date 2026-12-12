// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build02 (Amy, Build 02): the already-powerful-car path from the chapter
//! start to Amy's Obj01b invitation (DRAFT feature
//! `specs/story/build-02-already-powerful-car.feature`, #409).
//!
//! READ, installed `gameplay/progression/missionchapters/build02` (research
//! `gap-grounding/briefs/g2-build02.txt`, stable ids `ids.out`):
//!
//! - `Obj01 Delay` (#132, Delay #91 120 s) is active from the chapter
//!   enable (build01 COMPLETED, the progression's And with Not #146);
//! - its completion activates `Obj01 Msg 1` (#142), which completes at once
//!   when the car's maximum power is at least 350 (CompareInt #86 on
//!   `VehicleStatsProvider` #178, `nfs_content::progression::delays::power`);
//! - that activates `Obj01a Upgrade car HP` (#136), the same comparison
//!   (#88, B = 350); both comparisons set Bool #59;
//! - `Obj01b Delay` (#140, Delay #92 10 s), then `Obj01b Circuit Race`
//!   (#141), whose activation sends
//!   `build_02_obj01b_pho_invite_caralreadypowerful_01` through Bool #59
//!   (`nfs_content::messages::power_latch`).
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds since the
//! first epoch; flow 9 rows): `BuildFMV02` completed at 746 s; three
//! completions at 866 s (746 + 120: `Obj01 Delay`, `Obj01 Msg 1`, `Obj01a
//! Upgrade car HP`); flat 906 delivered at 876.246 s (row 41291, selector
//! 106 method 2) and read by the client at 900.491 s (row 42502, method 3).
//!
//! Not built (HELD): the low-power path (the car below 350: the invitations
//! `build_02_obj01_pho_invite_01` and `..._invite01_01`, the 20 s read
//! delay, the upgrade completion through `gatebyproperty` #17, and the
//! restricted `build_02_obj01b_pho_invite_01`), which no official
//! recording shows; below 350 nothing completes `Obj01 Msg 1`. The story event
//! of `Obj01b Circuit Race` is prepared as a Time Attack ([`OBJ01B_EVENT`];
//! official host object 6413 created at flow 9 row 74661, tracking row
//! 75383, result analysis row 85283; `event_logic::Family::TimeAttack`).
//! Its `messagefork_top2ornot` feedback needs no sender here: the
//! production result readers select it from the installed result rule.
//! First or second place completes `Obj01b Circuit Race` and adds
//! `build_02_obj01b_pho_feedback_01` (flat 624; OBSERVED official row
//! 85856, read 86600, with the ignition offer `0d33c208` 250/162 in the
//! same row). RAN, story case `won-build02-time-attack-014-nar-challenger`
//! (#409 round 37): first place, flat 624 and the 82-byte ignition offer
//! in the same 50 ms step, 9.65 s after the result analysis (official
//! 10.594 s). Third or fourth place selects the retry flat 974 and keeps
//! the objective active (READ, installed categories; not replayed); the
//! ordinary `timeattack_014` sends no story feedback.
use super::Chapter;

const NAME: &str = "gameplay/progression/missionchapters/build02";

/// `Obj01 Delay` (#132): the 120 s chapter timer.
pub const OBJ01_DELAY: u64 = 2_630_848_869_652_559_346;
/// `Obj01 Msg 1` (#142): completed by the power comparison #86.
pub const OBJ01_MSG_1: u64 = 2_496_260_803_692_612_195;
/// `Obj01a Upgrade car HP` (#136): completed by the power comparison #88.
pub const OBJ01A_UPGRADE: u64 = 2_587_509_134_257_251_117;
/// `Obj01b Delay` (#140): the 10 s timer before the race invitation.
pub const OBJ01B_DELAY: u64 = 2_789_926_376_615_505_061;
/// `Obj01b Circuit Race` (#141): the objective the invitation is attached to.
pub const OBJ01B_RACE: u64 = 2_646_352_708_348_953_195;

/// The objectives the car's power completes
/// (`nfs_content::progression::delays::power`).
pub const POWER_GATES: &[u64] = &[OBJ01_MSG_1, OBJ01A_UPGRADE];

/// Restrictor #122: the low-power member, then the already-powerful member
/// the power latch sends (`nfs_content::messages::power_latch`).
pub const POWER_LATCHED: [&str; 2] = [
    "gameplay/progression/messages/build_02_obj01b_pho_invite_01",
    "gameplay/progression/messages/build_02_obj01b_pho_invite_caralreadypowerful_01",
];
/// The index of the member [`POWER_LATCHED`]'s latch sends.
pub const POWER_LATCHED_MEMBER: usize = 1;

/// `Obj01b Circuit Race`'s story event, a Time Attack (installed category
/// `build_02_obj01b`; official flow 9: `Gameplay/GameModes/TimeAttack_014_NAR`,
/// root 6413, record 2089716292).
pub const OBJ01B_EVENT: &str = "gameplay/gamemodes/timeattack_014_nar";

pub const CHAPTER: Chapter = Chapter {
    delays: &[OBJ01_DELAY, OBJ01B_DELAY],
    // The garage FMV invitation, registered only with build02's composite
    // video mission (`messages::OUT_DRIVING_COMPOSITES`; installed sequence
    // `build03statedemogaragecompositestatesequence`, `Enabled` field 169,
    // completion entity 71 event 21758796). OBSERVED official Amy Medium
    // flow 21: flat 804 added at row 53974, read at 61410; the client's
    // native end (entity 1, event 6772889) at Composite Enter + 80.872 s,
    // host stop + 80.996 s, Completed 43 ms later, leave, then the
    // completion EventSync (#409 round 37, `garage-21.json`).
    out_driving: &["gameplay/progression/messages/build_02_pho_invitefmv_01"],
    story_events: &[(OBJ01B_EVENT, OBJ01B_RACE)],
    ..Chapter::named(NAME)
};
