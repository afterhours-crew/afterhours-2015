// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Build 03's combined Sprint 037 / Touge 010 objective after invitation 309
//! (#409 lane dualrace): the installed two-result rule
//! (`missionprefabs/persisterdualevent`) and Build 03's garage movie. Gated
//! on `AFTERHOURS_GAME_DIR`.
//!
//! READ: the installed chapter graph (`missionchapters/build03` instance #4,
//! `r37/build03-lane/build03.json`, `persisterdualevent.json`).
//! OBSERVED, official Amy Medium flow 21 (`r37/build03-lane/dual-drive.json`,
//! `third-capture.json`): narrative Sprint 037 P1 (event 0xc120f490) with
//! feedback 116 in the same frame, narrative Touge 010 P1 (0xeaa7edb1,
//! score 103,910), the combined objective one telemetry second later
//! (4432 s -> 4433 s), FMV Delay 4553 s, invitation 200.
//!
//! Spec: DRAFT specs/story/build-03-dual-race.feature (STY-B3D-001..006).
use super::*;
use chapters::build03::{BUILD_FMV04, FMV_DELAY, FMV_INVITATION, OBJ03};
use nfs_content::{Options, assets::AssetIndex, progression::conditions::Fact};
use std::{collections::BTreeSet, path::Path, time::Duration};

/// The saved race legs (installed StableUniqueId #21 and #20; the same
/// integers the race switches 180 and 179 read, STY-B3M-002).
const SPRINT_LEG: u64 = 2_666_297_009_429_021_494;
const TOUGE_LEG: u64 = 2_746_631_829_308_092_467;
/// Feedback 116's hash (`build_03_obj03_pho_feedback01_01`).
const FEEDBACK_116: u32 = 869_875_406;
/// Invitation 309's hash (flat 309).
const INVITATION_309: u32 = 20_158_078;

fn open() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

/// The prepared story categories of each Sprint 037 / Touge 010 variant.
fn variant_categories(index: &mut AssetIndex) -> Vec<(String, BTreeSet<u32>)> {
    let roster = index.event_availability().unwrap();
    let mut out = Vec::new();
    for event in &roster.entries {
        if ![
            "gameplay/gamemodes/sprint_race_037",
            "gameplay/gamemodes/sprint_race_037_nar",
            "gameplay/gamemodes/touge_010",
            "gameplay/gamemodes/touge_010_nar",
            "gameplay/gamemodes/touge_010_pres",
        ]
        .contains(&event.id.as_str())
        {
            continue;
        }
        let request = crate::event_logic::request::event(event).expect("supported event family");
        let composition = index.event_request(&request).unwrap();
        let prepared = index.event_with_progress(&composition, |_, _| {}).unwrap();
        out.push((event.id.clone(), prepared.categories));
    }
    out.sort();
    out
}

// Spec: STY-B3D-001
// Spec: STY-B3D-003
#[test]
pub(crate) fn installed_combined_objective_reads_two_narrative_legs() {
    let Some(mut index) = open() else {
        return;
    };
    // The startup's own selection (`cli`: a reader failure refuses the
    // start, so the installed content must always parse).
    assert_eq!(DUAL_RESULTS, [OBJ03]);
    let rules = index
        .dual_results(&DUAL_RESULTS.iter().copied().collect())
        .unwrap();
    let [rule] = rules.as_slice() else {
        panic!("{rules:?}");
    };
    assert_eq!(rule.objective, OBJ03);
    assert_eq!(rule.delay, Duration::from_secs(1));
    assert_eq!(
        rule.legs.each_ref().map(|leg| leg.integer),
        [SPRINT_LEG, TOUGE_LEG]
    );
    // Open while the objective is active and invitation 309 has been read.
    let facts: Vec<Fact> = rule.enabled.facts().collect();
    assert!(facts.contains(&Fact::Active(OBJ03)), "{facts:?}");
    assert!(
        facts.iter().any(|f| matches!(
            f,
            Fact::MessageRead {
                hash: INVITATION_309,
                ..
            }
        )),
        "{facts:?}"
    );
    // The "either leg saved" sender is chapter #66's flat 116, on the
    // manager of invitation 309 (Amy's phone).
    let manager_309 = facts.iter().find_map(|f| match f {
        Fact::MessageRead {
            hash: INVITATION_309,
            manager,
        } => Some(*manager),
        _ => None,
    });
    assert_eq!(
        Some(rule.saved_message),
        manager_309.map(|m| (FEEDBACK_116, m))
    );
    // Only the narrative variants hold a leg's categories, each its own:
    // the ordinary events and Prestige Touge hold neither.
    let holds = |categories: &BTreeSet<u32>| {
        rule.legs
            .each_ref()
            .map(|leg| leg.categories.is_subset(categories))
    };
    let found: Vec<_> = variant_categories(&mut index)
        .into_iter()
        .map(|(id, categories)| (id, holds(&categories)))
        .collect();
    assert_eq!(
        found,
        [
            (
                "gameplay/gamemodes/sprint_race_037".to_owned(),
                [false, false]
            ),
            (
                "gameplay/gamemodes/sprint_race_037_nar".to_owned(),
                [true, false]
            ),
            ("gameplay/gamemodes/touge_010".to_owned(), [false, false]),
            ("gameplay/gamemodes/touge_010_nar".to_owned(), [false, true]),
            (
                "gameplay/gamemodes/touge_010_pres".to_owned(),
                [false, false]
            ),
        ]
    );
    // The saved legs are the integers the main restoration owns.
    let catalog: serde_json::Value = serde_json::from_slice(
        &nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap(),
    )
    .unwrap();
    let ints: BTreeSet<u64> = catalog["restoration"]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["ints"].as_array().unwrap())
        .filter_map(serde_json::Value::as_u64)
        .collect();
    assert!(ints.contains(&SPRINT_LEG) && ints.contains(&TOUGE_LEG));
    // The rule attaches to the installed progression content.
    let content = crate::progression::Content::from_json(&catalog)
        .unwrap()
        .with_dual_results(rules.clone())
        .unwrap();
    assert_eq!(content.dual_results, rules);
}

// Spec: STY-B3D-005
#[test]
pub(crate) fn installed_build03_garage_movie_follows_the_combined_objective() {
    // FMV Delay runs, and the out-driving invitation 200 is registered with
    // Build 03's composite (the third garage movie).
    assert!(
        runtime_story_delays()
            .flat_map(|(_, ids)| ids.iter())
            .any(|id| *id == FMV_DELAY)
    );
    assert!(OUT_DRIVING.contains(&FMV_INVITATION));
    assert_eq!(
        OUT_DRIVING_COMPOSITES.last(),
        Some(&chapters::build03::CHAPTER.name)
    );
    let Some(mut index) = open() else {
        return;
    };
    let delays = index
        .objective_delays(
            chapters::build03::CHAPTER.name,
            &BTreeSet::from([FMV_DELAY]),
        )
        .unwrap();
    assert_eq!(
        delays
            .iter()
            .map(|d| (d.objective, d.duration))
            .collect::<Vec<_>>(),
        [(FMV_DELAY, Duration::from_secs(120))]
    );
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
    // Combined objective -> FMV Delay (120 s) -> BuildFMV04.
    assert_eq!(
        activation(FMV_DELAY),
        serde_json::json!({ "completed": OBJ03 })
    );
    assert_eq!(
        activation(BUILD_FMV04),
        serde_json::json!({ "completed": FMV_DELAY })
    );
    // Invitation 200 (hash 663126669) is BuildFMV04's out-driving sender
    // after 30 s of driving, on the normal manager.
    let senders = index
        .out_driving_messages(&BTreeSet::from([FMV_INVITATION.to_owned()]))
        .unwrap();
    let [sender] = senders.as_slice() else {
        panic!("{senders:?}");
    };
    assert_eq!(
        (
            sender.objective,
            sender.hash,
            sender.manager,
            sender.seconds
        ),
        (BUILD_FMV04, 663_126_669, 113, 30.0)
    );
}

fn build03_dual_race() -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/story/build-03-dual-race.feature"
    ))
}

// Executes: STY-B3D-001
// Spec: STY-B3D-001 (partly: the leg the server selects; the session's queueing and the worker's write are STY-B3D-007)
#[test]
fn executes_sty_b3d_001() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-001",
        &[
            "Given the driver has read Amy's invitation to Sprint 037 and Touge 010 and the combined objective is active",
            "When the driver finishes the narrative Sprint 037 or the narrative Touge 010 and the server attributes the result",
            "Then the server selects only that race's own saved leg for the combined objective",
        ],
        || {
            crate::progression::dual::tests::each_narrative_leg_saves_its_own_integer_while_the_objective_is_open();
            installed_combined_objective_reads_two_narrative_legs();
        },
    );
}

// Executes: STY-B3D-002
// Spec: STY-B3D-002 (partly: due from the saved state; the session's 1 s timer is STY-B3D-008)
#[test]
fn executes_sty_b3d_002() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-002",
        &[
            "Given the combined objective is active and not completed",
            "When the saved state holds no leg, only one leg, or the same leg saved twice",
            "Then the combined objective is not due",
            "When the saved state holds both legs, saved in either order",
            "Then the combined objective is due one second later",
            "Then an objective that is already completed or not active is never due",
        ],
        crate::progression::dual::tests::completion_is_due_only_once_both_legs_are_saved_in_either_order,
    );
}

// Executes: STY-B3D-003
// Spec: STY-B3D-003
#[test]
fn executes_sty_b3d_003() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-003",
        &[
            "Given the driver has read Amy's invitation to Sprint 037 and Touge 010 and the combined objective is active",
            "When the driver finishes the ordinary Sprint 037, the ordinary Touge 010 or Prestige Touge 010",
            "Then the server selects no saved leg",
            "Then a narrative race finished while the combined objective is closed is refused, and an ordinary one stays an ordinary attempt",
        ],
        || {
            crate::progression::dual::tests::ordinary_and_prestige_variants_save_no_leg();
            installed_combined_objective_reads_two_narrative_legs();
        },
    );
}

// Executes: STY-B3D-004
// Spec: STY-B3D-004
#[test]
fn executes_sty_b3d_004() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-004",
        &[
            "Given prepared story content whose two-race rule names an unrestored saved value, one saved value for both legs, overlapping legs, a non-main objective or a gate that does not read the objective's activation",
            "When the server loads that content",
            "Then the server refuses the content",
        ],
        crate::progression::dual::tests::dual_rules_outside_the_catalog_or_with_shared_legs_are_refused,
    );
}

// Executes: STY-B3D-005
// Spec: STY-B3D-005 (partly: the installed chain, registration and movie ends; not a connected replay)
#[test]
fn executes_sty_b3d_005() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-005",
        &[
            "Given the server has prepared the installed story content",
            "When the combined objective is completed",
            "Then the 120 second FMV Delay runs, its completion activates Build 03's garage-movie objective, and Amy's garage invitation 200 is sent after 30 seconds of driving",
            "Then reading it enables Build 03's garage movie, which ends on the game's native end and completes on entity 79's completion signal",
        ],
        || {
            installed_build03_garage_movie_follows_the_combined_objective();
            crate::prologue::composite::tests::installed_build01_and_build02_garage_composites_attach_together();
        },
    );
}

// Spec: STY-B3D-006
#[test]
pub(crate) fn installed_build04_invitation_681_follows_the_build03_movie() {
    use chapters::build04::{OBJ01, OBJ01_DELAY, OBJ01_INVITATION};
    // The session runs build04's 10 s delay and sends 681 with its objective.
    assert!(
        runtime_story_delays()
            .flat_map(|(_, ids)| ids.iter())
            .any(|id| *id == OBJ01_DELAY)
    );
    assert!(ACTIVE_INVITATIONS.contains(&OBJ01_INVITATION));
    let Some(mut index) = open() else {
        return;
    };
    let delays = index
        .objective_delays(
            chapters::build04::CHAPTER.name,
            &BTreeSet::from([OBJ01_DELAY]),
        )
        .unwrap();
    assert_eq!(
        delays
            .iter()
            .map(|d| (d.objective, d.duration))
            .collect::<Vec<_>>(),
        [(OBJ01_DELAY, Duration::from_secs(10))]
    );
    let invitations = index
        .active_objective_messages(&BTreeSet::from([OBJ01_INVITATION.to_owned()]))
        .unwrap();
    let [invite] = invitations.as_slice() else {
        panic!("{invitations:?}");
    };
    // Official flat 681, hash 284735212, on the normal manager.
    assert_eq!(
        (invite.objective, invite.manager, invite.hash),
        (OBJ01, 113, 284_735_212)
    );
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
    // BuildFMV04 (Build 03's movie) -> the 10 s delay -> 681's objective.
    assert_eq!(
        activation(OBJ01_DELAY),
        serde_json::json!({ "completed": BUILD_FMV04 })
    );
    assert_eq!(
        activation(OBJ01),
        serde_json::json!({ "completed": OBJ01_DELAY })
    );
}

// Executes: STY-B3D-006
// Spec: STY-B3D-006 (partly: the installed chain and the session's lists; not a connected replay)
#[test]
fn executes_sty_b3d_006() {
    crate::feature_steps::example(
        build03_dual_race(),
        "STY-B3D-006",
        &[
            "Given the server has prepared the installed story content",
            "When Build 03's garage movie is completed",
            "Then ten seconds later Amy's Build 04 invitation 681 is sent",
        ],
        installed_build04_invitation_681_follows_the_build03_movie,
    );
}

/// Flat 936's hash (`build_03_obj03_pho_feedback02_01`, chapter sender #67).
const FEEDBACK_936: u32 = 869_824_799;

/// The startup's chapter selection reads build03 fork #9 as a counter fork
/// on the combined objective's `Completed` edge: Int #41 (0, +1) on
/// ScoreResultFilter #54 (position == 1) of both race-leg reporters,
/// reset 1 s after the first leg is saved, against the interface default
/// 1; below the Build 01 badresult asset #61, at or above flat 936 (#67);
/// same manager as 116 (normal). The session's message content accepts it,
/// and the two members form one restrictor group.
// Spec: STY-B3D-009
#[test]
pub(crate) fn installed_build03_completion_fork_reads_936_and_its_badresult() {
    use nfs_content::{
        messages::chapters::{Counted, Edge},
        progression::results::Compare,
    };
    let Some(mut index) = open() else {
        return;
    };
    let chapters = index.chapter_messages(&CHAPTER_SELECTION).unwrap();
    let forks: Vec<_> = chapters
        .counters
        .iter()
        .filter(|f| f.objective == OBJ03)
        .collect();
    let [fork] = forks.as_slice() else {
        panic!("{:?}", chapters.counters)
    };
    let normal = index.message_managers().unwrap().normal;
    assert_eq!(
        (fork.edge, fork.manager, fork.threshold),
        (Edge::Completed, normal, 1)
    );
    assert_eq!(fork.counter.objective, OBJ03);
    assert_eq!(
        fork.counter.counted,
        Counted::DualLegs {
            reset_after_first_leg: Some(Duration::from_secs(1))
        }
    );
    assert_eq!((fork.counter.initial, fork.counter.step), (0, 1), "Int #41");
    assert_eq!(
        fork.counter.requirement.tag,
        "gameplay/scoring/scoretags/positionscoretag"
    );
    assert_eq!(fork.counter.requirement.any, [(Compare::Equal, 1)]);
    assert_eq!(fork.at_or_above, FEEDBACK_936);
    assert_ne!(fork.below, FEEDBACK_116);
    assert_eq!(
        (fork.choose(0), fork.choose(1), fork.choose(2)),
        (fork.below, FEEDBACK_936, FEEDBACK_936)
    );
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_chapters(chapters.clone())
        .unwrap();
    let flat = |hash: u32| {
        let m = content.catalog.by_hash(hash).unwrap();
        assert!(m.persisted);
        m.flat
    };
    assert_eq!(flat(FEEDBACK_936), 936);
    assert_eq!(
        content.conditional_hashes(OBJ03, Manager::Normal),
        Some(vec![fork.below, FEEDBACK_936])
    );
    // The fork counts the same two legs the dual rule saves (instance #4).
    let rules = index
        .dual_results(&DUAL_RESULTS.iter().copied().collect())
        .unwrap();
    assert_eq!(rules[0].objective, fork.counter.objective);
}

/// Does a player who already holds the below member still get 936 for a
/// first place? The completion fork sends nothing once a member of its
/// restrictor group (#46: #61 below, #67 936) is stored
/// (`counter_fork::at_completion`, `held`). The below member is the
/// Build 01 asset `build_01_obj03_pho_feedback02_badresult_01` (flat 446),
/// so a Build 01 delivery of it would suppress 936. READ (lane post309b,
/// every installed EBX partition's import table, 87,884 assets,
/// `r37/post309b-lane/senders-446-936.json`): only
/// `missionchapters/build03` imports 446 or 936 besides the message
/// catalogs (`gameplay/messages/genesismessages`,
/// `gameplay_networkregistry_win32`); no Build 01 graph sends 446. The
/// start's assembled content (`installed`; the out-driving senders are
/// added later and are not scanned) agrees: 446 is a member of this fork's
/// group and of no other sender, threshold, restrictor, counter, reminder,
/// latch, won-feedback or result fork. So 446 can only be held because
/// this fork already chose it (restrictor: one member, never two), and a
/// first place always gets 936. Decision: keep the held check.
// Spec: STY-B3D-009
#[test]
pub(crate) fn installed_badresult_446_is_sent_only_by_the_build03_completion_fork() {
    let Some(mut index) = open() else {
        return;
    };
    let chapters = index.chapter_messages(&CHAPTER_SELECTION).unwrap();
    let [fork] = chapters
        .counters
        .iter()
        .filter(|f| f.objective == OBJ03)
        .collect::<Vec<_>>()[..]
    else {
        panic!("{:?}", chapters.counters)
    };
    let below = fork.below;
    // The content the server's start assembles (`assembly::installed`), so
    // every sender plan the scan below reads is filled in (review post309b:
    // `Content::prepare` alone leaves all of them empty and the scan vacuous).
    // The out-driving senders are added later by the start and stay empty here.
    let content = installed(&mut index).unwrap();
    assert_eq!(content.chapters, chapters);
    assert!(
        !content.active.is_empty()
            && !content.power.is_empty()
            && !content.result.is_empty()
            && content.unlocks.is_some()
            && !content.reminders.is_empty()
            && !content.result_latches.is_empty()
            && !content.won_feedback.is_empty()
            && !content.result_forks.is_empty()
    );
    assert_eq!(content.catalog.by_hash(below).unwrap().flat, 446);
    // Every decimal number in a Debug rendering, as whole tokens.
    let names = |text: String| -> Vec<u32> {
        text.split(|c: char| !c.is_ascii_digit())
            .filter_map(|t| t.parse().ok())
            .collect()
    };
    let others = format!(
        "{:?}",
        (
            &content.licensed,
            &content.active,
            &content.power,
            &content.result,
            &content.unlocks,
            &content.reminders,
            &content.out_driving,
            &content.result_latches,
            &content.won_feedback,
            &content.result_forks,
        )
    );
    let others = names(others);
    // Control: the scan reads the hashes of the other plans (an active
    // invitation and a won-feedback member are found by the same scan).
    assert!(others.contains(&content.active[0].hash));
    assert!(
        format!("{:?}", content.won_feedback[0])
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|t| t.parse::<u32>().ok())
            .any(|n| content.catalog.by_hash(n).is_some() && others.contains(&n))
    );
    assert!(!others.contains(&below), "446 has another sender");
    let mut chapter_lists = content.chapters.clone();
    let own = chapter_lists
        .counters
        .iter()
        .position(|f| f.objective == OBJ03)
        .unwrap();
    chapter_lists.counters.remove(own);
    assert!(
        !names(format!("{chapter_lists:?}")).contains(&below),
        "446 is in another chapter group"
    );
    // Its only group is the fork's own pair with 936.
    assert_eq!(
        content.conditional_hashes(OBJ03, Manager::Normal),
        Some(vec![below, FEEDBACK_936])
    );
    // Control: the same scan finds 446 in the chapter lists that still hold
    // the fork.
    assert!(names(format!("{:?}", content.chapters)).contains(&below));
}
