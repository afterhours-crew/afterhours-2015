// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Style 01 after the Diner video (#409, gap 5), resolved from the
//! installation as the server selects it (`chapters::style01`): the two
//! timers it runs and the one it holds, the two invitations, the two gated
//! reminders, the two prepared story events and the drift trial's latched
//! feedback. Gated on `AFTERHOURS_GAME_DIR`; without it each test returns
//! without asserting anything about the installation.
//!
//! READ: the installed chapter graph (`missionchapters/style01`, nodes
//! cited below; scratch `gap-grounding/briefs/slim-style01.txt`).
//! OBSERVED, official Manu Easy: the three phone messages at 482.883 s
//! (flat 830), 681.385 s (flat 702) and 860.487 s (flat 712) on the normal
//! manager, and the objective completions of these stable ids in the
//! client telemetry (`Obj01_Delay` 360 s after `StyleFMV01`,
//! `Obj02_Delay` 16 s after `Obj01_Drift_Contest`, `Rep_lull_Delay` 5 s
//! after `Obj02_Drift_Trial`).
use super::*;
use nfs_content::{Options, assets::AssetIndex, progression::conditions::Fact};
use std::{collections::BTreeSet, path::Path, time::Duration};

const CHAPTER: &str = "gameplay/progression/missionchapters/style01";
const STYLE_FMV01: u64 = 2_805_556_753_615_123_311;
const FMV01_DELAY: u64 = 2_385_863_765_285_810_382;
const OBJ01_DELAY: u64 = 2_879_728_189_746_154_601;
const DRIFT_CONTEST: u64 = 2_518_890_563_418_756_813;
const OBJ02_DELAY: u64 = 2_587_389_349_500_688_163;
const DRIFT_TRIAL: u64 = 2_493_080_601_309_776_656;
const REP_LULL_DELAY: u64 = 2_317_343_010_798_820_556;
const OBJ05_TOUGE: u64 = 2_330_024_199_827_696_748;
const FMV02_DELAY: u64 = 2_812_994_564_495_666_177;
const STYLE_FMV02: u64 = 2_368_503_899_089_681_292;
const CONTEST_EVENT: &str = "gameplay/gamemodes/driftcontest_027_nar";
const TRIAL_EVENT: &str = "gameplay/gamemodes/drifttrial_024_nar";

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

/// `Obj01 Delay` (#57, 360 s) and `Obj02 Delay` (#61, 15 s) run after
/// `FMV01 Delay`; `Rep lull Delay` (#60, 5 s) is held. Each is activated by
/// the completion of the objective before it in the thread. `FMV02 Delay`
/// (#58, 120 s) runs too, activated by `Obj05 Touge`'s completion.
// Proposal mro-account-threads-in-the-narrative-windows (section 1: Two
// minutes after the Style touge Manu invites the driver to the second video).
#[test]
fn installed_style01_runs_its_two_thread_timers_and_holds_the_rep_lull() {
    let Some(mut index) = open() else {
        return;
    };
    assert_eq!(
        chapter_list(&STORY_DELAYS),
        [FMV01_DELAY, OBJ01_DELAY, OBJ02_DELAY, FMV02_DELAY]
    );
    assert_eq!(chapter_list(&HELD_STORY_DELAYS), [REP_LULL_DELAY]);
    let run: Vec<u64> = runtime_story_delays()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert!(!run.contains(&REP_LULL_DELAY));
    let delays = index
        .objective_delays(
            CHAPTER,
            &BTreeSet::from([FMV01_DELAY, OBJ01_DELAY, OBJ02_DELAY, REP_LULL_DELAY]),
        )
        .unwrap();
    let mut seconds: Vec<_> = delays.iter().map(|d| (d.objective, d.duration)).collect();
    seconds.sort_unstable();
    let mut expected = vec![
        (FMV01_DELAY, Duration::from_secs(900)),
        (OBJ01_DELAY, Duration::from_secs(360)),
        (OBJ02_DELAY, Duration::from_secs(15)),
        (REP_LULL_DELAY, Duration::from_secs(5)),
    ];
    expected.sort_unstable();
    assert_eq!(seconds, expected);
    // The chain: StyleFMV01 -> Obj01 Delay -> Obj01 Drift Contest -> Obj02
    // Delay -> Obj02 Drift Trial -> Rep lull Delay, each activated by the
    // completion of the one before (#90, #95, #99, #96, #98 COMPLETED ->
    // Active).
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
        (OBJ01_DELAY, STYLE_FMV01),
        (DRIFT_CONTEST, OBJ01_DELAY),
        (OBJ02_DELAY, DRIFT_CONTEST),
        (DRIFT_TRIAL, OBJ02_DELAY),
        (REP_LULL_DELAY, DRIFT_TRIAL),
    ] {
        assert_eq!(
            activation(objective),
            serde_json::json!({ "completed": after }),
            "{objective}"
        );
    }
    // FMV02 Delay: the installed 120 s (Delay #58; official mro-easy
    // 257.250 s -> 377.443 s, 120.193 s), active once Obj05 Touge completes
    // (#91 COMPLETED -> #94 Active), and it activates StyleFMV02 (#94
    // COMPLETED -> #89 Active).
    let fmv02 = index
        .objective_delays(CHAPTER, &BTreeSet::from([FMV02_DELAY]))
        .unwrap();
    assert_eq!(
        fmv02
            .iter()
            .map(|d| (d.objective, d.duration))
            .collect::<Vec<_>>(),
        [(FMV02_DELAY, Duration::from_secs(120))]
    );
    assert!(run.contains(&FMV02_DELAY));
    assert_eq!(
        activation(FMV02_DELAY),
        serde_json::json!({ "completed": OBJ05_TOUGE })
    );
    assert_eq!(
        activation(STYLE_FMV02),
        serde_json::json!({ "completed": FMV02_DELAY })
    );
}

/// `StyleFMV02`'s `IsActive` sends `style_01_pho_invitefmv02_01` (#116) on
/// the normal manager, persisted, as `StyleFMV01`'s sends its invitation
/// (official mro-easy 377.443 s, s106 m2 in the row of StyleFMV02's
/// activation).
// Proposal mro-account-threads-in-the-narrative-windows (section 1: Two
// minutes after the Style touge Manu invites the driver to the second video).
#[test]
fn installed_style01_second_video_invitation_follows_style_fmv02() {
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
    let sent: Vec<_> = invitations
        .iter()
        .filter(|i| i.objective == STYLE_FMV02)
        .collect();
    let [invitation] = sent.as_slice() else {
        panic!("one invitation for StyleFMV02: {sent:?}")
    };
    assert_eq!(invitation.manager, normal);
    let message = content.catalog.by_hash(invitation.hash).unwrap();
    assert!(message.persisted);
    assert!(
        message
            .name
            .to_lowercase()
            .ends_with("style_01_pho_invitefmv02_01"),
        "{}",
        message.name
    );
}

/// The session sends each event's invitation when its objective becomes
/// active: the NotRecommended members of forks #21 and #8, flats 830 and
/// 702 on the normal manager (official Manu Easy 482.883 s and 681.385 s).
#[test]
fn installed_style01_invitations_are_the_observed_messages() {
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
        (
            DRIFT_CONTEST,
            830,
            "style_01_obj01_pho_invite_shortinto_speed_01",
        ),
        (DRIFT_TRIAL, 702, "style_01_obj02_pho_invite02_01"),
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

/// The two gated reminders (#9 and #17, `reminderswitchgated`): each opens
/// with its event's objective active and one of its fork's two invitations
/// read, after RandomFloat(1200, 1800) s, and carries its objective's
/// result category. No official send of either is recorded.
#[test]
fn installed_style01_reminders_resolve_behind_their_invitations() {
    let Some(mut index) = open() else {
        return;
    };
    let reminders = index
        .reminder_messages(&REMINDERS.iter().map(|name| (*name).to_owned()).collect())
        .unwrap();
    let rules = index
        .objective_results(&BTreeSet::from([DRIFT_CONTEST, DRIFT_TRIAL]))
        .unwrap();
    let content = Content::prepare(&mut index).unwrap();
    for (objective, name) in [
        (DRIFT_CONTEST, "style_01_obj01_pho_reminder_01"),
        (DRIFT_TRIAL, "style_01_obj02_pho_reminder_01"),
    ] {
        let found: Vec<_> = reminders
            .iter()
            .filter(|r| r.objective == objective)
            .collect();
        let [reminder] = found.as_slice() else {
            panic!("one reminder for {objective}: {found:?}")
        };
        let message = content.catalog.by_hash(reminder.hash).unwrap();
        assert!(message.name.to_lowercase().ends_with(name), "{name}");
        assert_eq!((reminder.min, reminder.max), (1200., 1800.), "{name}");
        let facts: Vec<_> = reminder.gate.facts().collect();
        let active: Vec<_> = facts
            .iter()
            .filter_map(|f| match f {
                Fact::Active(id) => Some(*id),
                _ => None,
            })
            .collect();
        let read = facts
            .iter()
            .filter(|f| matches!(f, Fact::MessageRead { .. }))
            .count();
        assert_eq!((active, read), (vec![objective], 2), "{name}");
        let rule = rules.iter().find(|r| r.objective == objective).unwrap();
        assert_eq!(reminder.categories, rule.categories, "{name}");
    }
}

/// The two prepared events complete their objectives on any reported result
/// (reporters #87 and #88, no filter, no feedback rule), and the drift
/// trial's report sets the latch of `style_01_obj02_pho_feedback_01` (Bool
/// #50, flat 712; official Manu Easy 860.487 s) with no filter, on the
/// trial reporter's categories.
#[test]
fn installed_style01_events_complete_on_any_result_and_the_trial_sends_its_feedback() {
    let Some(mut index) = open() else {
        return;
    };
    let events = crate::event_logic::request::OPENING_STORY_EVENTS;
    assert!(events.contains(&(CONTEST_EVENT, DRIFT_CONTEST)));
    assert!(events.contains(&(TRIAL_EVENT, DRIFT_TRIAL)));
    let rules = index
        .objective_results(&BTreeSet::from([DRIFT_CONTEST, DRIFT_TRIAL]))
        .unwrap();
    assert_eq!(rules.len(), 2);
    for rule in &rules {
        assert!(
            rule.requirement.is_none() && rule.feedback.is_empty(),
            "{}",
            rule.objective
        );
    }
    let latched: BTreeSet<String> = RESULT_MESSAGES
        .iter()
        .filter(|name| name.contains("/style_01_"))
        .map(|name| (*name).to_owned())
        .collect();
    let latches = index.result_latch_messages(&latched).unwrap();
    let [latch] = latches.as_slice() else {
        panic!("one style01 latched message: {latches:?}")
    };
    let trial = rules.iter().find(|r| r.objective == DRIFT_TRIAL).unwrap();
    assert!(latch.requirement.is_none());
    assert_eq!(latch.categories, trial.categories);
    assert_eq!(latch.enabled, trial.enabled);
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_result_latches(latches.clone())
        .unwrap();
    let message = content.catalog.by_hash(latch.hash).unwrap();
    assert_eq!((message.flat, message.persisted), (712, true));
    assert_eq!(content.manager(latch.manager), Some(Manager::Normal));
}
