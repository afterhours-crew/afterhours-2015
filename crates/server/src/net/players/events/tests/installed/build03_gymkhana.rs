// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 03's narrative Gymkhana 022 through the session's result report
//! (#409 round 37): the drift intro, the countdown with the gymkhana score
//! logic, the 43 checkpoints of its one lap, the finish at the last one,
//! first place with the driver's score, and the story result that completes
//! `Obj01_Gymkhana`; the ordinary Gymkhana 022 completes nothing.
//!
//! OBSERVED, official Amy Medium flow 21 (`r37/build03-lane/gymkhana-crossings.json`):
//! both gymkhanas create the drift intro then the countdown; owner 253 passes
//! 43 checkpoints, the finish crossing at 142.070 s (ordinary) and 120.858 s
//! (narrative); the scores 30,947 and 38,802 are already in the score logic's
//! field 5 before the finish; the narrative's first place coincides with the
//! objective's completion (telemetry 4057/4058 s), the ordinary's does not.
//! The story gymkhana's authored opponent is not driven here (it stays on
//! the route, as the official one did after the driver's finish).
//! READ: `Obj01_Gymkhana`'s installed rule (categories {4048558491},
//! `positionscoretag == 1`, no feedback).
//! CONSTRUCTED: the test catalog holds objective 30, so the installed rule is
//! re-homed on it (active objective 30; its read-invitation condition is the
//! chapter's, not exercised here), as the style01 test does. Crossings and the
//! client's sequence reports are constructed.
use super::*;
use crate::net::items::story::Action;
use nfs_content::progression::{
    conditions::{Condition, Fact},
    results::Completion,
};

const STORY: &str = "gameplay/gamemodes/gymkhana_022_nar";
const ORDINARY: &str = "gameplay/gamemodes/gymkhana_022";

// Spec: EVT-GYM-002
// Spec: STY-B03-002
#[test]
fn the_build03_gymkhana_finishes_first_at_its_last_checkpoint_and_only_the_story_one_completes() {
    let Some(mut installed) = installed() else {
        return;
    };
    let objective = crate::messages::chapters::build03::OBJ01_GYMKHANA;
    let rule = installed
        .index
        .objective_results(&BTreeSet::from([objective]))
        .unwrap()
        .remove(0);
    assert!(rule.feedback.is_empty(), "{rule:?}");
    let requirement = rule.requirement.clone().unwrap();
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = scoring_for(&installed, &prepared);
    let messages = crate::messages::Content::prepare(&mut installed.index).unwrap();
    let rehomed = Completion {
        objective: 30,
        enabled: Condition::all(&[Fact::Active(30)]).unwrap(),
        ..rule.clone()
    };
    let (progression, loaded) = super::style01::story(rehomed, messages);
    for (id, human) in [(STORY, 38_802), (ORDINARY, 30_947)] {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .clone();
        assert_eq!(content.family(), event_logic::Family::Gymkhana, "{id}");
        let rewards = content.event().rewards;
        let run = drive_drift(
            &world,
            Arc::new(content),
            scoring.clone(),
            &DriftScores {
                human,
                opponents: Vec::new(),
            },
            Some(progression.clone()),
            Some(loaded.clone()),
        );
        // The story gymkhana authors one opponent (official: a second
        // participant, id 8005, still on the route after the driver's
        // finish), the ordinary none. The driver who reaches the last
        // checkpoint places first, with the banked score (the chain is 0
        // here) and the first place's payout.
        assert_eq!(run.opponents, usize::from(id == STORY), "{id}");
        assert_eq!(run.position, Some(1), "{id}");
        assert!(requirement.accepts(run.position.unwrap()), "{id}");
        assert_eq!(run.score, Some(human), "{id}");
        assert_eq!(
            (run.cash, run.rep),
            (Some(rewards.cash as u32), Some(rewards.rep)),
            "{id}"
        );
        let completions: Vec<_> = run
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
        if id == STORY {
            assert_eq!(
                completions,
                [&Action::Complete { objective: 30 }],
                "{id}: {:?}",
                run.story
            );
        } else {
            // The ordinary gymkhana carries no story category: its first
            // place leaves the objective active (official 3884 s).
            assert!(completions.is_empty(), "{id}: {:?}", run.story);
        }
    }
}
