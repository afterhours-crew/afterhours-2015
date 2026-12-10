// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Speed 01 after Spike's circuit (#409, gap 3), resolved from the
//! installation as the server selects it (`chapters::speed01`): the won
//! feedback of restrictor #149 and the delay it gates, the timer it runs
//! after the video and the one it holds, the Obj2 invitation and the
//! sprint's direct result rule. Gated on `AFTERHOURS_GAME_DIR`; without it
//! each test returns without asserting anything about the installation.
//!
//! READ: the installed chapter graph (`missionchapters/speed01`, nodes
//! cited below; scratch `gap-grounding/briefs/slim-speed01.txt`).
//! OBSERVED, official spike-easy (world time; the client telemetry runs
//! about 19 s ahead): flat 278 `speed_01_obj01_pho_feedback_won_highrep_01`
//! at 541.929 s in the circuit's result row, `FMV01_Delay` completed at
//! 552.127 s (10.2 s), `SpeedFMV01` at 603.926 s after the skipped video,
//! flat 355 `speed_01_obj02_pho_invite_won_highrep_01` with `Obj02_Delay`'s
//! completion at 625.426 s (21.5 s), `Obj2` completed at 979.138 s after a
//! 3rd place of 7 (one racer unfinished), and `Obj04_Delay` 5 s later
//! (984.132 s, with the next invitation, which fork #9's sender sends:
//! `net::players::active_invitations::result_fork`).
use super::*;
use nfs_content::{Options, assets::AssetIndex, progression::conditions::Fact};
use std::{collections::BTreeSet, path::Path, time::Duration};

const CHAPTER: &str = "gameplay/progression/missionchapters/speed01";
const OBJ01_DELAY: u64 = 2_394_195_610_499_054_896;
const OBJ1: u64 = 2_740_464_867_844_456_122;
const FMV01_DELAY: u64 = 2_484_506_579_056_881_212;
const SPEED_FMV01: u64 = 2_496_210_682_607_372_019;
const OBJ02_DELAY: u64 = 2_710_627_402_555_676_037;
const OBJ2: u64 = 2_710_825_135_862_089_248;
const OBJ04_DELAY: u64 = 2_671_219_301_344_951_271;
const OBJ4: u64 = 2_591_004_273_022_961_589;
const CIRCUIT: &str = "gameplay/gamemodes/circuitrace_005_nar";
const SPRINT: &str = "gameplay/gamemodes/sprint_race_001_nar";
const MESSAGES: &str = "gameplay/progression/messages/";

fn open() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

fn chapter_list(list: &'static [(&'static str, &'static [u64])]) -> Vec<u64> {
    list.iter()
        .filter(|(chapter, _)| *chapter == CHAPTER)
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect()
}

/// speed01's restrictor entry, resolved as the startup resolves it.
fn won_feedback(index: &mut AssetIndex) -> nfs_content::messages::won_feedback::WonFeedback {
    let [(chapter, members, delay)] = WON_FEEDBACK
        .iter()
        .filter(|(chapter, ..)| *chapter == CHAPTER)
        .copied()
        .collect::<Vec<_>>()[..]
    else {
        panic!("speed01 selects one won feedback restrictor: {WON_FEEDBACK:?}")
    };
    let [delay] = index
        .objective_delays(chapter, &BTreeSet::from([delay]))
        .unwrap()[..]
    else {
        panic!("one delay")
    };
    index.won_feedback_messages(members, delay).unwrap()
}

/// `Obj02 Delay` (#97, 20 s) runs after the video; `Obj04 Delay` (#98,
/// 5 s) is held from the generic story timers (fork #9's sender runs it
/// after a recorded sprint result); `FMV01 Delay` (#93, 10 s) is in neither list: the won
/// feedback runs it. The chain: Obj1 -> FMV01 Delay -> SpeedFMV01 -> Obj02
/// Delay -> Obj2 -> Obj04 Delay -> Obj4, each activated by the completion
/// of the one before (slim-speed01 `prop ... COMPLETED -> ... Active`).
#[test]
fn installed_speed01_runs_its_video_timer_and_holds_obj04_delay() {
    let Some(mut index) = open() else {
        return;
    };
    assert_eq!(chapter_list(&STORY_DELAYS), [OBJ01_DELAY, OBJ02_DELAY]);
    assert_eq!(chapter_list(&HELD_STORY_DELAYS), [OBJ04_DELAY]);
    let run: Vec<u64> = runtime_story_delays()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert!(!run.contains(&OBJ04_DELAY) && !run.contains(&FMV01_DELAY));
    let mut seconds: Vec<_> = index
        .objective_delays(
            CHAPTER,
            &BTreeSet::from([FMV01_DELAY, OBJ02_DELAY, OBJ04_DELAY]),
        )
        .unwrap()
        .into_iter()
        .map(|d| (d.objective, d.duration))
        .collect();
    seconds.sort_unstable();
    let mut expected = vec![
        (FMV01_DELAY, Duration::from_secs(10)),
        (OBJ02_DELAY, Duration::from_secs(20)),
        (OBJ04_DELAY, Duration::from_secs(5)),
    ];
    expected.sort_unstable();
    assert_eq!(seconds, expected);
    let catalog: serde_json::Value = serde_json::from_slice(
        &nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap(),
    )
    .unwrap();
    let activation = |id: u64| {
        catalog["restoration"]["branches"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|b| b["objectives"].as_array().unwrap())
            .find(|o| o["id"] == id)
            .map(|o| o["active"].clone())
            .unwrap()
    };
    for (objective, after) in [
        (FMV01_DELAY, OBJ1),
        (SPEED_FMV01, FMV01_DELAY),
        (OBJ02_DELAY, SPEED_FMV01),
        (OBJ2, OBJ02_DELAY),
        (OBJ04_DELAY, OBJ2),
        (OBJ4, OBJ04_DELAY),
    ] {
        assert_eq!(
            activation(objective),
            serde_json::json!({ "completed": after }),
            "{objective}"
        );
    }
}

/// Restrictor #149: the won pair below and at or above 100,000 total REP
/// (CompareInt #88), behind filter #193 (position == 1) on Obj1's reporter
/// #176, the lost pair recorded, all four attached to `SpeedFMV01`, and
/// `FMV01 Delay` as the delay it gates. The official member is flat 278.
#[test]
fn installed_speed01_won_feedback_is_restrictor_149() {
    let Some(mut index) = open() else {
        return;
    };
    let plan = won_feedback(&mut index);
    let catalog = index.message_catalog().unwrap();
    let name = |hash: u32| {
        let m = catalog.by_hash(hash).unwrap();
        (m.name.trim_start_matches(MESSAGES).to_owned(), m.flat)
    };
    assert_eq!(
        plan.hashes().map(|h| name(h).0),
        [
            "speed_01_obj01_pho_feedback_won_lowrep_01",
            "speed_01_obj01_pho_feedback_won_highrep_01",
            "speed_01_obj01_pho_feedback_lost_highrep_01",
            "speed_01_obj01_pho_feedback_lost_lowrep_01",
        ]
        .map(str::to_owned)
    );
    assert_eq!(name(plan.won[1].hash).1, 278);
    assert_eq!(plan.threshold, 100_000);
    assert_eq!(plan.choose(99_999), plan.won[0].hash);
    assert_eq!(plan.choose(100_000), plan.won[1].hash);
    assert_eq!(plan.objective, SPEED_FMV01);
    assert_eq!(
        (plan.delay.objective, plan.delay.duration),
        (FMV01_DELAY, Duration::from_secs(10))
    );
    assert_eq!(plan.manager, index.message_managers().unwrap().normal);
    // The won pair is the circuit's result behind one position filter: the
    // reporter that completes Obj1 (same categories and enable), a win only.
    let rule = index
        .objective_results(&BTreeSet::from([OBJ1]))
        .unwrap()
        .remove(0);
    for won in &plan.won {
        assert_eq!(won.categories, rule.categories);
        assert_eq!(won.enabled, rule.enabled);
        let requirement = won.requirement.as_ref().unwrap();
        assert_eq!(requirement.tag, crate::progression::results::POSITION_TAG);
        assert_eq!(
            requirement.any,
            [(nfs_content::progression::results::Compare::Equal, 1)]
        );
        assert!(won.accepts(1) && !won.accepts(2) && !won.accepts(0));
    }
    assert!(rule.requirement.is_none(), "Obj1 completes on any result");
    assert!(plan.won[0].enabled.facts().any(|f| f == Fact::Active(OBJ1)));
    // The server's phone content accepts it.
    let content = crate::messages::Content::prepare(&mut index)
        .unwrap()
        .with_won_feedback(vec![plan])
        .unwrap();
    assert_eq!(content.won_feedback.len(), 1);
}

/// The Obj2 invitation is the NotRecommended member of fork #28 (restrictor
/// #144), sent when Obj2 becomes active: flat 355, official 625.426 s.
#[test]
fn installed_speed01_obj02_invitation_is_the_observed_message() {
    let Some(mut index) = open() else {
        return;
    };
    let wanted = format!("{MESSAGES}speed_01_obj02_pho_invite_won_highrep_01");
    assert!(ACTIVE_INVITATIONS.contains(&wanted.as_str()));
    let invitations = index
        .active_objective_messages(&BTreeSet::from([wanted]))
        .unwrap();
    let [invitation] = invitations.as_slice() else {
        panic!("one invitation: {invitations:?}")
    };
    assert_eq!(invitation.objective, OBJ2);
    let catalog = index.message_catalog().unwrap();
    assert_eq!(catalog.by_hash(invitation.hash).unwrap().flat, 355);
}

/// `sprint_race_001_nar` completes Obj2 on any reported result: reporter
/// #173's result goes straight to Obj2's Complete with no filter (the
/// official 3rd place of 6 completed it, 979.138 s).
#[test]
fn installed_speed01_sprint_completes_obj2_on_any_result() {
    let Some(mut index) = open() else {
        return;
    };
    let speed01 = chapters::speed01::CHAPTER;
    assert!(speed01.story_events.contains(&(SPRINT, OBJ2)));
    assert!(speed01.story_events.contains(&(CIRCUIT, OBJ1)));
    let rule = index
        .objective_results(&BTreeSet::from([OBJ2]))
        .unwrap()
        .remove(0);
    assert!(rule.requirement.is_none() && rule.feedback.is_empty());
    assert!(rule.enabled.facts().any(|f| f == Fact::Active(OBJ2)));
}
