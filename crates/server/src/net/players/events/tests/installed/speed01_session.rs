// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Speed 01 (#409, gap 3) through the session on the INSTALLED story
//! (`story_session`): speed01's own story events (`chapters::speed01`
//! `story_events`), the installed catalog's objectives, the installed
//! result rules and the installed won feedback restrictor #149 with its
//! `FMV01 Delay`. No rule is re-homed.
//!
//! READ, installed (`missionchapters/speed01`): reporter #176 completes
//! Obj1 on any reported result of `circuitrace_005_nar`; filter #193
//! (`position == 1`) and CompareInt #88 (total REP against 100,000) choose
//! `..._won_lowrep_01` below and `..._won_highrep_01` at or above;
//! `FMV01 Delay` (10 s) follows Obj1. `sprint_race_001_nar` completes Obj2
//! on any reported result (#173, no filter).
//! OBSERVED, official spike-easy: the high-REP member (flat 278) in the
//! circuit's result row at 541.929 s with Obj1's completion calls, at REP
//! level 7; `FMV01_Delay` completed 10.2 s later (552.127 s).
//! CONSTRUCTED: the save (`story_session::Save`), its REP total and the
//! synthetic crossings (every drive here is a win: the harness's opponents
//! never cross).
use super::story_session::{
    Save, completions, enabling, installed_story, minimal, objective_states,
};
use super::*;
use crate::messages::Manager;
use crate::net::items::story::Action;

const OBJ1: u64 = 2_740_464_867_844_456_122;
const OBJ2: u64 = 2_710_825_135_862_089_248;
const FMV01_DELAY: u64 = 2_484_506_579_056_881_212;
/// `speed_01_obj01_pho_feedback_won_lowrep_01` (flat 628).
const LOW: u32 = 2_087_940_036;

/// speed01's own prepared story event ending in `suffix`, with its objective.
fn event(suffix: &str) -> (&'static str, u64) {
    let speed01 = crate::messages::chapters::speed01::CHAPTER;
    let Some(&pair) = speed01
        .story_events
        .iter()
        .find(|(event, _)| event.ends_with(suffix))
    else {
        panic!("speed01 prepares no {suffix}")
    };
    pair
}

/// The installed high-REP member: its hash, checked by name and flat.
fn high(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let [plan] = &messages.won_feedback[..] else {
        panic!("one won feedback restrictor")
    };
    assert_eq!(plan.delay.objective, FMV01_DELAY);
    let hash = plan.choose(plan.threshold);
    let message = messages.catalog.by_hash(hash).unwrap();
    assert!(
        message
            .name
            .ends_with("speed_01_obj01_pho_feedback_won_highrep_01"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 278);
    let low = messages
        .catalog
        .by_hash(plan.choose(plan.threshold - 1))
        .unwrap();
    assert_eq!((low.hash, low.flat), (LOW, 628));
    hash
}

/// A save in which the installed Obj1 rule and the won members' reporter
/// are enabled, at total REP `rep`.
fn circuit_save(story: &crate::progression::Content, rep: i32) -> Save {
    let mut facts = enabling(story, OBJ1);
    for plan in &story.messages.as_ref().unwrap().won_feedback {
        facts.extend(minimal(&plan.won[0].enabled));
    }
    Save::new(story, &facts, &[], rep)
}

/// Drive speed01's `circuitrace_005_nar` to a win at total REP `rep` on a
/// save with Obj1 active: the harness at the report and the run.
fn won_circuit(
    installed: &mut Installed,
    story: &Arc<crate::progression::Content>,
    save: &Save,
) -> (Harness, Run) {
    let (id, objective) = event("/circuitrace_005_nar");
    assert_eq!(objective, OBJ1);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    let (h, run, _) = drive_to_report(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, SPEED);
    assert_eq!(run.position, Some(1), "{id}");
    (h, run)
}

/// A won `circuitrace_005_nar` reported through the session completes the
/// installed Obj1 with the won member the total REP selects: the low-REP
/// member at 99,999, the high-REP member (flat 278) at 100,000.
/// Proposal scenario SPD-THR-001 (draft, `specs/proposals/speed-01-after-the-circuit.md`).
#[test]
fn a_won_speed01_circuit_completes_the_installed_obj1_with_the_member_its_rep_selects() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let high = high(&story);
    for (rep, hash) in [(99_999, LOW), (100_000, high)] {
        let save = circuit_save(&story, rep);
        let (_, run) = won_circuit(&mut installed, &story, &save);
        let story_actions: Vec<_> = run
            .story
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::Complete { .. }
                        | Action::CompleteWithFeedback { .. }
                        | Action::Message { .. }
                )
            })
            .collect();
        assert_eq!(
            story_actions,
            [&Action::CompleteWithFeedback {
                objective: OBJ1,
                hash,
                manager: Manager::Normal,
            }],
            "REP {rep}: {:?}",
            run.story
        );
    }
}

/// The installed `FMV01 Delay`: after a won circuit's commit, which stores
/// the won member and activates the delay, the session queues the delay's
/// completion 10 s after the first tick that sees that commit, once; after
/// a commit of Obj1 with no member stored (CONSTRUCTED: the commit a result
/// that sends no member makes) it queues none.
/// Proposal scenario SPD-THR-002 (draft).
#[test]
fn the_installed_fmv01_delay_completes_ten_seconds_after_a_won_circuit_with_a_member_stored() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let save = circuit_save(&story, 100_000);
    let (h, _) = won_circuit(&mut installed, &story, &save);
    let won = save.commit(&h.listener.story_pending[0]);
    let lost_save = circuit_save(&story, 100_000);
    let mut lost_request = h.listener.story_pending[0].clone();
    lost_request.action = Action::Complete { objective: OBJ1 };
    let lost = lost_save.commit(&lost_request);
    for loaded in [&won, &lost] {
        assert_eq!(
            objective_states(&story, loaded, &[OBJ1, FMV01_DELAY]),
            [(OBJ1, false, true), (FMV01_DELAY, true, false)]
        );
    }
    let due = |listener: &PlayerListener| {
        listener
            .story_pending
            .iter()
            .filter(|r| {
                r.action
                    == Action::Complete {
                        objective: FMV01_DELAY,
                    }
            })
            .count()
    };
    for (loaded, expected) in [(won, 1), (lost, 0)] {
        let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
        listener.progression = Some(story.clone());
        listener.persistent = Some(loaded);
        let start = listener.world_ms;
        for tick in [start, start + 5_000, start + 9_950] {
            listener.advance_active_invitations(tick).unwrap();
            assert_eq!(due(&listener), 0, "due early at {tick}");
        }
        for tick in [start + 10_000, start + 10_050, start + 60_000] {
            listener.advance_active_invitations(tick).unwrap();
            assert_eq!(due(&listener), expected, "at {tick}");
        }
    }
}

/// `sprint_race_001_nar`, speed01's own entry, completes the installed Obj2
/// on a reported win. The loss is not driven: the harness's opponents never
/// cross (the installed rule has no filter, `messages::speed01_tests`).
/// Proposal scenario SPD-THR-004 (draft; partly: the win only).
#[test]
fn the_speed01_sprint_completes_the_installed_obj2_in_the_session() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (id, objective) = event("/sprint_race_001_nar");
    assert_eq!(objective, OBJ2);
    let story = installed_story(&mut installed);
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let world = world(&mut installed, &prepared);
    let content = prepared.contents().next().unwrap().clone();
    let save = Save::new(&story, &enabling(&story, OBJ2), &[], 0);
    let (mut h, run, now, frame, _) = drive_to_intro_end(&world, Arc::new(content));
    h.listener.progression = Some(story.clone());
    h.listener.persistent = Some(save.loaded());
    let (h, run, _) = drive_to_report(h, run, now, frame, &mut |_: &mut Harness, _: u64| {}, SPEED);
    assert_eq!(run.position, Some(1), "{id}");
    assert_eq!(completions(&run.story), [OBJ2], "{id}: {:?}", run.story);
    let loaded = save.commit(&h.listener.story_pending[0]);
    assert_eq!(
        objective_states(&story, &loaded, &[OBJ2]),
        [(OBJ2, false, true)],
        "{id}"
    );
}

/// The ordinary `circuitrace_005` and `sprint_race_001` (the standard
/// versions of speed01's two story events) do not carry the story category
/// of speed01's installed Obj1 rule, its won feedback reporter or its Obj2
/// rule (737385832, 737385835); only the `_nar` versions do. So an
/// ordinary finish never completes Obj1 or Obj2 and never sends a won
/// member (`progression::results::active_result_rule`, `won_feedback::chosen`:
/// both select by category subset). RAN, probe of round 23's review.
#[test]
fn the_ordinary_speed01_events_carry_no_category_of_its_story_rules() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let rule = |objective: u64| {
        story
            .objective_results
            .iter()
            .find(|r| r.objective == objective)
            .unwrap()
            .categories
            .clone()
    };
    let won = story.messages.as_ref().unwrap().won_feedback[0].won[0]
        .categories
        .clone();
    assert_eq!(rule(OBJ1), BTreeSet::from([737_385_832]));
    assert_eq!(won, BTreeSet::from([737_385_832]));
    assert_eq!(rule(OBJ2), BTreeSet::from([737_385_835]));
    for (ordinary, story_id, sets) in [
        (
            "gameplay/gamemodes/circuitrace_005",
            "gameplay/gamemodes/circuitrace_005_nar",
            vec![rule(OBJ1), won.clone()],
        ),
        (
            "gameplay/gamemodes/sprint_race_001",
            "gameplay/gamemodes/sprint_race_001_nar",
            vec![rule(OBJ2)],
        ),
    ] {
        let prepared = installed.prepare(&[ordinary, story_id]);
        let mut seen = 0;
        for content in prepared.contents() {
            let id = &content.event().game_mode_id;
            let categories = &content.event().categories;
            let story_version = id == story_id;
            assert_eq!(id == ordinary, !story_version, "{id}");
            seen += 1;
            assert_eq!(
                content.played() == crate::progression::results::Played::Story,
                story_version,
                "{id}"
            );
            for set in &sets {
                assert_eq!(set.is_subset(categories), story_version, "{id}: {set:?}");
            }
        }
        assert_eq!(seen, 2, "{ordinary}");
    }
}
