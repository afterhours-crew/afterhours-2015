// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The mission-chapter rows an objective's completion fires on the main
//! progression root (#409, round 33; proposal
//! `specs/proposals/progression-fires-at-an-objective-completion.md`, no
//! approved scenario states this).
//!
//! OBSERVED, official world time (bus and event numbers of the fires on the
//! main progression root; the completion call beside them): mro-easy
//! 477.747 s bus 107 [0], [24] (`Obj01 Drift trial`, s140 m2 at 477.848);
//! 3,041.381 s bus 141 [6], [39] (`EVENT: Obj02 Time trial`, s184 m2 at
//! 3,041.280); 803.649 s bus 107 [2], [25]; 1,805.360 s bus 107 [4], [26];
//! 1,887.963 s bus 107 [20], [9] (`Crew02FMV`); 681.749 s bus 2 [29], [11]
//! (`StyleFMV02`); 258.243 s bus 2 [4], [34]; E1026 270.792 s bus 63 [0],
//! [51] and 476.995 s bus 137 [0] alone; no fire at a completion without
//! installed rows (29 of 29 in four captures: Delays, and the gates
//! `FMVGate`, `TravisIntro`, `ThreadStartDelay` and one unnamed objective;
//! searched within 0.3 s of the call, 2.5 s for completions with rows).
//! The telemetry row carries the participant's player index (5 of 5:
//! mro-easy 681.749 s `[29]` and 1,887.963 s `[20]` with player 3, the
//! recording account's runtime index in that capture).
//! READ, installed: `nfs_content::logic_events` (`completion`).
//! CONSTRUCTED: the save (`story_session::Save`) and the session listener
//! (`dragrace01_announce::session`).
use super::dragrace01_announce::session;
use super::story_session::{Save, installed_story};
use super::*;
use crate::net::items::story::{Action, Committed, Request};
use nfs_content::progression::conditions::Fact;
use nfs_world::logic::{EntityRef, Events, Fire};

/// crew01 `Obj01 Drift trial`.
const DRIFT_TRIAL: u64 = 2_690_550_489_176_281_482;
/// outlaw02 `EVENT: Obj02 Time trial`.
const TIME_TRIAL_020: u64 = 2_357_013_514_779_745_870;
/// crew01 `Obj02 Delay`, which the drift trial's completion activates.
const OBJ02_DELAY: u64 = 2_312_280_903_485_256_741;
/// crew01 `Crew02FMV`, a video mission: telemetry row, then Hide.
const CREW02_FMV: u64 = 2_416_926_825_675_765_683;
/// style01 `StyleFMV02`, a video mission: telemetry row, then Hide.
const STYLE_FMV02: u64 = 2_368_503_899_089_681_292;

/// The installed rows of the completions the official captures show, in the
/// official order: a result objective's Hide row then its reporter's (or
/// filter's, gate's, prefab's) row to the chapter interface; a video
/// mission's telemetry row then its Hide row; one Hide alone where the
/// completing source has no networked row; nothing for a Delay.
#[test]
fn the_installed_completions_fire_the_official_rows_in_the_official_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let fires = installed.index.progression_completion_fires().unwrap();
    // READ, installed: 127 objectives of the main progression carry rows; an
    // objective with more than one completing source carries none.
    assert_eq!(fires.len(), 127);
    let rows = |objective: u64| {
        fires
            .get(&objective)
            .map(|rows| rows.iter().map(|r| (r.bus, r.ordinal)).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    for (objective, official) in [
        (DRIFT_TRIAL, vec![(107, 0), (107, 24)]),
        (TIME_TRIAL_020, vec![(141, 6), (141, 39)]),
        // crew01 `Obj02 Time trial` and `Obj05 Touge` (a score filter).
        (2_654_792_359_488_378_079, vec![(107, 2), (107, 25)]),
        (2_675_938_798_991_808_773, vec![(107, 4), (107, 26)]),
        // crew01 `Crew02FMV`, style01 `StyleFMV02`: telemetry, then Hide.
        (CREW02_FMV, vec![(107, 20), (107, 9)]),
        (STYLE_FMV02, vec![(2, 29), (2, 11)]),
        // style01 `Obj05 Touge` (a result prefab's output).
        (2_330_024_199_827_696_748, vec![(2, 4), (2, 34)]),
        // outlaw02 `Obj01 2 Roadblocks escape` (an event gate's output).
        (2_566_646_229_725_851_176, vec![(141, 4), (141, 38)]),
        // build01 `Obj01 Sprint race`; outlaw01 `1000 fines` (Hide alone).
        (2_320_741_721_389_474_841, vec![(63, 0), (63, 51)]),
        (2_374_737_825_278_157_855, vec![(137, 0)]),
        // Delays: crew01 `Obj02 Delay`, outlaw02 `Obj05 Delay`.
        (OBJ02_DELAY, vec![]),
        (2_698_846_870_108_984_457, vec![]),
    ] {
        assert_eq!(rows(objective), official, "objective {objective}");
    }
}

/// Spec: none (proposal `progression-fires-at-an-objective-completion.md`,
/// "The telemetry row"). A video mission's telemetry row is marked; its
/// Hide row and every other completion's rows are not; and each marked row
/// is a row the narrative fires, with the player, at the mission's
/// VideoSkipped (`skip_rows` of the mission completing that objective), so
/// the completion leaving it out loses no fire.
///
/// OBSERVED (5 of 5 telemetry-row fires, three captures, one each): mro-easy
/// 681.749 s `Fire [29] player Some(3)` then `[11] player None` on bus 2;
/// 1,887.963 s `[20] Some(3)` then `[9] None` on bus 107; manu-easy
/// 122.981 s `[38] Some(7)` and 458.784 s `[31] Some(7)`; spike-circuit
/// 603.728 s `[96] Some(5)`.
#[test]
fn only_a_video_missions_telemetry_row_carries_the_player() {
    let Some(mut installed) = installed() else {
        return;
    };
    let fires = installed.index.progression_completion_fires().unwrap();
    let narrative = installed.index.narrative_catalog().unwrap();
    for (objective, rows) in &fires {
        for row in rows.iter().filter(|r| r.telemetry) {
            let mission = narrative
                .mission(*objective)
                .unwrap_or_else(|| panic!("{objective}: telemetry row without a video mission"));
            assert!(
                mission.skip_rows.contains(&(row.bus, row.ordinal)),
                "{objective}: {row:?} not in {:?}",
                mission.skip_rows
            );
        }
    }
    let marked =
        |objective: u64| -> Vec<bool> { fires[&objective].iter().map(|r| r.telemetry).collect() };
    assert_eq!(marked(CREW02_FMV), [true, false]);
    assert_eq!(marked(STYLE_FMV02), [true, false]);
    assert_eq!(marked(DRIFT_TRIAL), [false, false]);
    assert_eq!(marked(TIME_TRIAL_020), [false, false]);
    // READ, installed: one telemetry row per video mission, always first.
    let telemetry: Vec<u64> = fires
        .iter()
        .filter(|(_, rows)| rows.iter().any(|r| r.telemetry))
        .map(|(objective, _)| *objective)
        .collect();
    assert!(telemetry.contains(&CREW02_FMV) && telemetry.contains(&STYLE_FMV02));
    for objective in &telemetry {
        let rows = &fires[objective];
        assert!(rows[0].telemetry, "{objective}: {rows:?}");
        assert_eq!(
            rows.iter().filter(|r| r.telemetry).count(),
            1,
            "{objective}: {rows:?}"
        );
    }
}

/// A committed completion's announcement carries the objective's rows as
/// single-event fires on the main progression root, after the completion
/// call, in the installed order; a completion without rows carries none.
#[test]
fn a_committed_completion_is_announced_with_its_fires_on_the_main_root() {
    let Some(mut installed) = installed() else {
        return;
    };
    let fires = installed.index.progression_completion_fires().unwrap();
    let story = Arc::new(
        (*installed_story(&mut installed))
            .clone()
            .with_completion_fires(fires)
            .unwrap(),
    );
    for (objective, rows) in [
        (DRIFT_TRIAL, vec![(107, 0), (107, 24)]),
        (TIME_TRIAL_020, vec![(141, 6), (141, 39)]),
        (OBJ02_DELAY, vec![]),
        // A video mission's completion sends its Hide alone: its telemetry
        // row [20] goes once, from the narrative at the VideoSkipped, as the
        // player variant (mro-easy 1,887.963 s `[20] player Some(3)` beside
        // `[9] player None`, one [20] in the capture).
        (CREW02_FMV, vec![(107, 9)]),
    ] {
        let save = Save::new(&story, &[Fact::Active(objective)], &[], 0);
        let (mut listener, participant, items) = session(&installed, &story, save.loaded());
        let request = Request {
            participant,
            player_index: 0,
            progression: story.clone(),
            action: Action::Complete { objective },
        };
        let committed = Committed {
            loaded: save.commit(&request),
            items,
            notifications: vec![],
            reward: None,
        };
        let sent = listener.outbound.rpcs.len();
        assert_eq!(listener.story_committed(&request, committed), Ok(()));
        let calls: Vec<HostRpc> = listener.outbound.rpcs.iter().skip(sent).cloned().collect();
        // The completion call (method 2) names the main progression root.
        let completion = calls
            .iter()
            .position(|c| matches!(c, HostRpc::Query(q) if q.method == 2))
            .unwrap_or_else(|| panic!("{objective}: no completion call in {calls:?}"));
        let HostRpc::Query(done) = &calls[completion] else {
            unreachable!()
        };
        let root = done.entity;
        let sent_fires: Vec<&HostRpc> = calls
            .iter()
            .filter(|c| matches!(c, HostRpc::Event(_)))
            .collect();
        let expected: Vec<HostRpc> = rows
            .iter()
            .map(|&(bus, ordinal)| {
                HostRpc::Event(Fire {
                    events: Events::one(ordinal),
                    player: None,
                    target: EntityRef {
                        ghost: root,
                        entity: bus,
                    },
                })
            })
            .collect();
        assert_eq!(
            sent_fires,
            expected.iter().collect::<Vec<_>>(),
            "{objective}: {calls:?}"
        );
        // The fires close the announcement, after the completion call.
        assert_eq!(
            &calls[calls.len() - rows.len()..],
            &expected[..],
            "{objective}: {calls:?}"
        );
        assert!(completion < calls.len() - rows.len(), "{objective}");
    }
}

/// Spec: none (proposal `progression-fires-at-an-objective-completion.md`).
/// A completion committed with a credit (the scoring path, for example a
/// pursuit outcome or a REP grant that completes an objective) announces
/// the same fires as a story commit: after its completion call, on the
/// main progression root. CONSTRUCTED: the drift trial's completion driven
/// through `committed_progression_calls`; the official rows are the ones
/// the story-commit test cites (mro-easy 477.747 s bus 107 [0], [24]).
#[test]
fn a_credit_commit_announces_the_completion_fires_too() {
    let Some(mut installed) = installed() else {
        return;
    };
    let fires = installed.index.progression_completion_fires().unwrap();
    let story = Arc::new(
        (*installed_story(&mut installed))
            .clone()
            .with_completion_fires(fires)
            .unwrap(),
    );
    let save = Save::new(&story, &[Fact::Active(DRIFT_TRIAL)], &[], 0);
    let (listener, participant, _) = session(&installed, &story, save.loaded());
    let request = Request {
        participant,
        player_index: 0,
        progression: story.clone(),
        action: Action::Complete {
            objective: DRIFT_TRIAL,
        },
    };
    let after = save.commit(&request);
    let calls = listener
        .committed_progression_calls(&story, &after, participant)
        .unwrap();
    let completion = calls
        .iter()
        .position(|c| matches!(c, HostRpc::Query(q) if q.method == 2))
        .unwrap_or_else(|| panic!("no completion call in {calls:?}"));
    let HostRpc::Query(done) = &calls[completion] else {
        unreachable!()
    };
    let expected: Vec<HostRpc> = [(107, 0), (107, 24)]
        .iter()
        .map(|&(bus, ordinal)| {
            HostRpc::Event(Fire {
                events: Events::one(ordinal),
                player: None,
                target: EntityRef {
                    ghost: done.entity,
                    entity: bus,
                },
            })
        })
        .collect();
    assert_eq!(&calls[calls.len() - 2..], &expected[..], "{calls:?}");
    assert!(completion < calls.len() - 2, "{calls:?}");
}

/// The attached rows are bounded: an objective without rows or with more
/// than the installed bound is refused, as is an oversized table.
#[test]
fn attached_completion_fires_are_bounded() {
    let content =
        crate::progression::Content::from_json(&crate::progression::tests::combined()).unwrap();
    let max = nfs_content::logic_events::MAX_COMPLETION_FIRES;
    let row = nfs_content::logic_events::CompletionFire {
        bus: 1,
        ordinal: 2,
        telemetry: false,
    };
    let table = |rows: Vec<nfs_content::logic_events::CompletionFire>| {
        std::collections::BTreeMap::from([(7u64, rows)])
    };
    assert_eq!(
        content
            .clone()
            .with_completion_fires(table(vec![row; max]))
            .unwrap()
            .completion_fires[&7]
            .len(),
        max
    );
    assert!(
        content
            .clone()
            .with_completion_fires(table(vec![row; max + 1]))
            .is_err()
    );
    assert!(
        content
            .clone()
            .with_completion_fires(table(vec![]))
            .is_err()
    );
    assert!(
        content
            .with_completion_fires((0..1025u64).map(|id| (id, vec![row])).collect())
            .is_err()
    );
}
