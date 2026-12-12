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
//!
//! After the race, the REP lull (READ installed build02, `g2-build02`):
//! `Obj01b Circuit Race` COMPLETED activates `Rep lull Delay` (#138, Delay
//! #90 10 s); its completion activates `Rep lull` (#143), completed by the
//! `missionprefabs/repmintimelull` instance #1 (margin Int #114 = 25,000;
//! `nfs_content::progression::delays::rep_lull`: REP strictly above the
//! REP at activation plus 25,000 once 180 s have passed, or 1,200 s); its
//! completion activates `Obj02 Delay` (#134, Delay #97 10 s), whose
//! completion activates `Obj02 Time Trial + target speed` (#137), whose
//! `IsActive` sends `build_02_obj02_pho_invite_01` (UniqueMessageSender
//! #168, no restrictor). OBSERVED, official Amy Medium (telemetry seconds):
//! the Time Attack objective at 1717 s, `Rep lull Delay` at 1727 s, `Rep
//! lull` at 2664 s, `Obj02 Delay` at 2674 s; flow 21 row 17269 adds flat
//! 396 (2674.249 s) and row 17523 reads it.
//!
//! The trial (DRAFT `STY-B02-008`, `STY-B02-009`): EventAndGate #103
//! completes `Obj02 Time Trial + target speed` on a reported result of
//! the narrative `time_trial_041_nar` ([`OBJ02_EVENT`]) once the car's
//! speed reached 67.05599975585938 m/s inside that event's context
//! (`nfs_content::progression::results::SpeedGate`; the server samples the
//! decoded chassis velocity of each tick while racing). OBSERVED, official
//! flow 21: tracking from row 20606, the first chassis sample above the
//! threshold at row 21073 (67.1411 m/s), the finish at 129.076 s.
//! Its completion activates `Obj03 Delay` (#144, Delay #96 10 s,
//! [`OBJ03_DELAY`]), whose completion activates `Obj03 Time Trial` (#133).
//! #133's activation sends `build_02_obj03_pho_invite_01` ([`OBJ03_INVITATION`],
//! flat 907; OBSERVED official flow 21 row 28505, about 10 s after the
//! trial's completion, read at row 29599), the normal member of picker
//! prefab #19 (READ: the production active-objective reader resolves it to
//! objective #133 on the normal manager). Not built: the
//! `..._invite_autolog_recommended_01` member (the reader refuses it).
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

/// `Rep lull Delay` (#138): the 10 s timer after the race.
pub const REP_LULL_DELAY: u64 = 2_749_273_244_013_949_143;
/// `Rep lull` (#143): completed by `missionprefabs/repmintimelull`.
pub const REP_LULL: u64 = 2_732_402_989_230_609_061;
/// `Obj02 Delay` (#134): the 10 s timer before the trial's invitation.
pub const OBJ02_DELAY: u64 = 2_391_498_941_278_400_520;
/// `Obj02 Time Trial + target speed` (#137): its activation sends the
/// invitation [`OBJ02_INVITATION`].
pub const OBJ02_TIME_TRIAL: u64 = 2_790_938_272_479_611_464;
/// `FMV Delay` (0x27f0076c919a7394): the installed 30 s timer that the TT042
/// objective's completion activates; its completion activates BuildFMV03, the
/// garage-movie objective of the out-driving invitation (flat 804).
/// OBSERVED official Amy Medium: TT042 objective at 3293 s, FMV Delay at 3323 s
/// (telemetry); world row 52468 creates owner 253's Alive state at
/// 1,018,586 ms and row 53974 sends 804 at 1,048,587 ms (+30,001 ms). Without
/// it in the delays the active objective is never dispatched (reviewer probe
/// r37/build02-next/check_movie_delay.rs: +29,999 ms empty, +30,000 ms due,
/// +30,001 ms no duplicate).
pub const FMV_DELAY: u64 = 2_877_808_324_770_427_796;
/// UniqueMessageSender #168 (official flat 396, flow 21 row 17269).
pub const OBJ02_INVITATION: &str = "gameplay/progression/messages/build_02_obj02_pho_invite_01";

/// `Obj02 Time Trial + target speed`'s story event (installed category of
/// details #100; official flow 21: `time_trial_041_nar`, root 1815, record
/// 3880430225; 32 checkpoints, 193 s target).
pub const OBJ02_EVENT: &str = "gameplay/gamemodes/time_trial_041_nar";
/// `Obj03 Time Trial` (#133)'s normal invitation (official flat 907).
pub const OBJ03_INVITATION: &str = "gameplay/progression/messages/build_02_obj03_pho_invite_01";
/// `Obj03 Time Trial` (#133, the TT042 objective): completed by first
/// place in its story event (installed reporter with the position == 1
/// filter, read by `nfs_content::progression::results`).
pub const OBJ03_TIME_TRIAL: u64 = 2_872_098_137_033_055_154;
/// `Obj03 Time Trial`'s story event (official flow 21:
/// `time_trial_042_nar`, root 4197, record 3877085906; 34 checkpoints,
/// 223 s target, official finish 160.738 s).
pub const OBJ03_EVENT: &str = "gameplay/gamemodes/time_trial_042_nar";
/// `Obj03 Delay` (#144): the 10 s timer after the time trial.
pub const OBJ03_DELAY: u64 = 2_555_981_524_632_919_904;

/// The objectives a REP lull completes
/// (`nfs_content::progression::delays::rep_lull`).
pub const REP_LULLS: &[u64] = &[REP_LULL];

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
    delays: &[
        OBJ01_DELAY,
        OBJ01B_DELAY,
        REP_LULL_DELAY,
        OBJ02_DELAY,
        OBJ03_DELAY,
        FMV_DELAY,
    ],
    invitations: &[OBJ02_INVITATION, OBJ03_INVITATION],
    // The garage FMV invitation, registered only with build02's composite
    // video mission (`messages::OUT_DRIVING_COMPOSITES`; installed sequence
    // `build03statedemogaragecompositestatesequence`, `Enabled` field 169,
    // completion entity 71 event 21758796). OBSERVED official Amy Medium
    // flow 21: flat 804 added at row 53974, read at 61410; the client's
    // native end (entity 1, event 6772889) at Composite Enter + 80.872 s,
    // host stop + 80.996 s, Completed 43 ms later, leave, then the
    // completion EventSync (#409 round 37, `garage-21.json`).
    out_driving: &["gameplay/progression/messages/build_02_pho_invitefmv_01"],
    story_events: &[
        (OBJ01B_EVENT, OBJ01B_RACE),
        (OBJ02_EVENT, OBJ02_TIME_TRIAL),
        (OBJ03_EVENT, OBJ03_TIME_TRIAL),
    ],
    ..Chapter::named(NAME)
};
