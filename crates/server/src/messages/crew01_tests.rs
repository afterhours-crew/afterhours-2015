// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Crew 01 after the drift trial (#409, gap 6), resolved from the
//! installation as the server selects it (`chapters::crew01`): the three
//! 10 s timers it now runs, the Obj02 counter fork, the touge invitation,
//! the video's message, the two prepared story events with their result
//! rules and the touge's retry message. Gated on `AFTERHOURS_GAME_DIR`;
//! without it each test returns without asserting anything about the
//! installation.
//!
//! READ: the installed chapter graph (`missionchapters/crew01`, nodes cited
//! below; scratch `gap-grounding/briefs/slim-crew01.txt`).
//! OBSERVED, official mro-easy (world time, normal manager, flat): 487.849 s
//! flat 394 (row 24478), 811.549 s flat 473 (row 41755), 1,334.855 s flat 98
//! after a 5th place (row 69113), 1,815.258 s flat 643 (row 93735); and in
//! the client telemetry the completions `Obj02_Delay`, `Obj02_Time_trial`,
//! `Obj03_Delay`, `Obj05_Touge`, `FMV_Delay` and `Crew02FMV` under these
//! stable ids.
use super::*;
use nfs_content::{Options, assets::AssetIndex, progression::results::Compare};
use std::{collections::BTreeSet, path::Path, time::Duration};

const CHAPTER: &str = "gameplay/progression/missionchapters/crew01";
const OBJ01_DELAY: u64 = 2_695_293_771_330_722_334;
const DRIFT_TRIAL: u64 = 2_690_550_489_176_281_482;
const OBJ02_DELAY: u64 = 2_312_280_903_485_256_741;
const TIME_TRIAL: u64 = 2_654_792_359_488_378_079;
const OBJ03_DELAY: u64 = 2_709_211_797_915_522_864;
const TOUGE: u64 = 2_675_938_798_991_808_773;
const FMV_DELAY: u64 = 2_854_810_215_125_104_838;
const CREW02_FMV: u64 = 2_416_926_825_675_765_683;
const TIME_TRIAL_EVENT: &str = "gameplay/gamemodes/time_trial_027_nar";
const TOUGE_EVENT: &str = "gameplay/gamemodes/touge_014_nar";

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

/// crew01 runs its four timers and holds none: `Obj01 Delay` (#66/#35,
/// 840 s), `Obj02 Delay` (#67/#33), `Obj03 Delay` (#61/#34) and `FMV Delay`
/// (#65/#36), 10 s each; each is activated by the completion of the
/// objective before it in the thread, and activates the next.
#[test]
fn installed_crew01_runs_its_four_timers_in_thread_order() {
    let Some(mut index) = open() else {
        return;
    };
    assert_eq!(
        chapter_list(&STORY_DELAYS),
        [OBJ01_DELAY, OBJ02_DELAY, OBJ03_DELAY, FMV_DELAY]
    );
    assert!(chapter_list(&HELD_STORY_DELAYS).is_empty());
    let delays = index
        .objective_delays(
            CHAPTER,
            &BTreeSet::from([OBJ01_DELAY, OBJ02_DELAY, OBJ03_DELAY, FMV_DELAY]),
        )
        .unwrap();
    let mut seconds: Vec<_> = delays.iter().map(|d| (d.objective, d.duration)).collect();
    seconds.sort_unstable();
    let mut expected = vec![
        (OBJ01_DELAY, Duration::from_secs(840)),
        (OBJ02_DELAY, Duration::from_secs(10)),
        (OBJ03_DELAY, Duration::from_secs(10)),
        (FMV_DELAY, Duration::from_secs(10)),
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
        (OBJ02_DELAY, DRIFT_TRIAL),
        (TIME_TRIAL, OBJ02_DELAY),
        (OBJ03_DELAY, TIME_TRIAL),
        (TOUGE, OBJ03_DELAY),
        (FMV_DELAY, TOUGE),
        (CREW02_FMV, FMV_DELAY),
    ] {
        assert_eq!(
            activation(objective),
            serde_json::json!({ "completed": after }),
            "{objective}"
        );
    }
}

/// The two invitations the session sends on their objective's activation:
/// the touge's (`crew_01_obj05_pho_invite_01`, the NotRecommended member of
/// fork #16, flat 473; official 811.549 s, 9.898 s after the time trial's
/// result row) and the video's (`crew_01_obj06_pho_feedback_goodresult_01`,
/// sender #83 on `Crew02FMV`'s IsActive, flat 643; official 1,815.258 s,
/// 9.699 s after the touge's result row).
#[test]
fn installed_crew01_invitations_are_the_observed_messages() {
    let Some(mut index) = open() else {
        return;
    };
    let invitations = index
        .active_objective_messages(
            &ACTIVE_INVITATIONS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
        .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    let normal = index.message_managers().unwrap().normal;
    for (objective, flat, name) in [
        (TOUGE, 473, "crew_01_obj05_pho_invite_01"),
        (CREW02_FMV, 643, "crew_01_obj06_pho_feedback_goodresult_01"),
    ] {
        let sent: Vec<_> = invitations
            .iter()
            .filter(|i| i.objective == objective)
            .collect();
        let [invitation] = sent.as_slice() else {
            panic!("one invitation for {objective}: {sent:?}")
        };
        assert_eq!(invitation.manager, normal, "{name}");
        let message = content.catalog.by_hash(invitation.hash).unwrap();
        assert_eq!((message.flat, message.persisted), (flat, true), "{name}");
        assert!(
            message.name.to_lowercase().ends_with(name),
            "{name}: {}",
            message.name
        );
    }
}

/// The two prepared events: `time_trial_027_nar` completes `Obj02 Time
/// trial` on any reported result (reporter #60, no filter); `touge_014_nar`
/// completes `Obj05 Touge` only through filter #69 (`position <= 3`, wired
/// straight to Complete), and its filter #71 (`position >= 4`) sets Bool #32,
/// the latch of `crew_01_obj05_pho_invite_retry_01` (flat 98; official
/// 1,334.855 s after a 5th place of 5, with no completion).
#[test]
fn installed_crew01_events_complete_by_their_rules_and_the_touge_sends_its_retry() {
    let Some(mut index) = open() else {
        return;
    };
    let events = crate::event_logic::request::OPENING_STORY_EVENTS;
    assert!(events.contains(&(TIME_TRIAL_EVENT, TIME_TRIAL)));
    assert!(events.contains(&(TOUGE_EVENT, TOUGE)));
    let rules = index
        .objective_results(&BTreeSet::from([TIME_TRIAL, TOUGE]))
        .unwrap();
    assert_eq!(rules.len(), 2);
    let rule = |objective: u64| rules.iter().find(|r| r.objective == objective).unwrap();
    let trial = rule(TIME_TRIAL);
    assert!(trial.requirement.is_none() && trial.feedback.is_empty());
    let touge = rule(TOUGE);
    let requirement = touge.requirement.as_ref().unwrap();
    assert_eq!(requirement.tag, crate::progression::results::POSITION_TAG);
    assert_eq!(requirement.any, [(Compare::LessOrEqual, 3)]);
    assert!(touge.feedback.is_empty());
    let latched: BTreeSet<String> = RESULT_MESSAGES
        .iter()
        .filter(|name| name.contains("/crew_01_"))
        .map(|name| (*name).to_owned())
        .collect();
    let latches = index.result_latch_messages(&latched).unwrap();
    let [latch] = latches.as_slice() else {
        panic!("one crew01 latched message: {latches:?}")
    };
    assert_eq!(
        latch.requirement.as_ref().unwrap().any,
        [(Compare::GreaterOrEqual, 4)]
    );
    assert_eq!(latch.categories, touge.categories);
    assert_eq!(latch.enabled, touge.enabled);
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_result_latches(latches.clone())
        .unwrap();
    let message = content.catalog.by_hash(latch.hash).unwrap();
    assert_eq!((message.flat, message.persisted), (98, true));
    assert!(
        message
            .name
            .to_lowercase()
            .ends_with("crew_01_obj05_pho_invite_retry_01")
    );
    assert_eq!(content.manager(latch.manager), Some(Manager::Normal));
}
