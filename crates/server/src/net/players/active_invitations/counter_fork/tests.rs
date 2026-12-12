// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The counter-fork send on committed account state, with constructed
//! objectives: a result objective whose reported result increments the
//! counter, a delay after it and the fork's objective after that (the shape
//! of crew01 Obj01 Drift trial, Obj02 Delay, Obj02 Time trial).
use super::*;
use crate::net::players::prologue::tests::setup;
use nfs_content::{
    messages::{
        Catalog, Message,
        chapters::{Chapters, CounterFork, ResultCounter},
    },
    progression::results::{Compare, Requirement},
};
use nfs_storage::{AccountId, Batch, InventoryRepository, MemoryRepository, Op, Timestamp};
use std::sync::Arc;

const LOW: u32 = 91;
const HIGH: u32 = 92;
/// Main objectives: the counted result (active with intro 20), the delay
/// after it and the fork's objective after the delay.
const RESULT: u64 = 50;
const DELAY: u64 = 51;
const FORK: u64 = 52;

fn fork() -> CounterFork {
    CounterFork {
        objective: FORK,
        edge: nfs_content::messages::chapters::Edge::Activated,
        manager: 3,
        counter: ResultCounter {
            objective: RESULT,
            counted: nfs_content::messages::chapters::Counted::Completing,
            requirement: Requirement {
                tag: crate::progression::results::POSITION_TAG.into(),
                any: vec![(Compare::Equal, 1)],
            },
            initial: 0,
            step: 1,
        },
        threshold: 1,
        below: LOW,
        at_or_above: HIGH,
    }
}

fn progression() -> Arc<crate::progression::Content> {
    let mut json = crate::progression::tests::combined();
    let main = json["restoration"]["branches"][0]["objectives"]
        .as_array_mut()
        .unwrap();
    for (id, after) in [(RESULT, 20), (DELAY, RESULT), (FORK, DELAY)] {
        main.push(serde_json::json!({"id": id, "active": {"completed": after}}));
    }
    for id in [RESULT, DELAY, FORK] {
        json["entities"]["branches"][0]["roles"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"kind": "objective", "id": id}));
        json["entities"]["content"]["profiles"][0]["serializers"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("rpc_flags"));
    }
    let mut messages = super::super::tests::messages();
    messages.active.clear();
    messages.catalog = Catalog::new(
        3,
        [LOW, HIGH]
            .into_iter()
            .enumerate()
            .map(|(i, hash)| {
                let name = format!("constructed/{hash}");
                (
                    (name.clone(), 0),
                    Message {
                        name,
                        hash,
                        flat: 20 + i as u16,
                        persisted: true,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let messages = messages
        .with_chapters(Chapters {
            counters: vec![fork()],
            ..Chapters::default()
        })
        .unwrap();
    Arc::new(
        crate::progression::Content::from_json(&json)
            .unwrap()
            .with_messages(messages),
    )
}

/// The persistent tables the phone and REP readers need (as
/// `chapter_tests` builds them).
pub(in crate::net::players) fn tables() -> Arc<crate::persistent::Catalog> {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        let columns: Vec<&str> = match table["name"].as_str().unwrap() {
            "StaticMessage" => vec!["Asset", "Read"],
            "UgStaticMessages" => vec!["MessageHash", "Read"],
            "RepValuesTable" => vec![
                "RepScore",
                "RepLevel",
                "BuildScore",
                "CrewScore",
                "OutlawScore",
                "SpeedScore",
                "StyleScore",
            ],
            "SpeedListStatsTable" => vec![
                "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "Finished", "Started",
            ],
            _ => continue,
        };
        table["columns"] = serde_json::json!(columns.into_iter().map(|name| serde_json::json!({
            "name": name, "key": crate::persistent::key(name), "value_type": "int", "default": "0"
        })).collect::<Vec<_>>());
    }
    Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap())
}

struct Case {
    listener: PlayerListener,
    progression: Arc<crate::progression::Content>,
    repository: Arc<MemoryRepository>,
    account: AccountId,
    tables: Arc<crate::persistent::Catalog>,
    profile: crate::net::items::Profile,
    participant: u16,
}
impl Case {
    fn new() -> Self {
        let (mut listener, participant, _) = setup();
        let repository = Arc::new(MemoryRepository::default());
        let account = AccountId::from_owned_config([47; 16]).unwrap();
        repository.open(account).unwrap();
        repository
            .apply(
                account,
                &Batch {
                    id: 1,
                    expected_generation: 0,
                    ops: vec![Op::SetGarage(nfs_storage::GarageSlots::default())],
                },
                Timestamp(1),
            )
            .unwrap();
        let tables = tables();
        let snapshot = tables
            .ensure_loaded(
                repository.as_ref(),
                account,
                repository.snapshot(account).unwrap(),
                Timestamp(2),
            )
            .unwrap()
            .0;
        let profile = crate::net::items::Service::new(
            repository.clone(),
            Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(tables.clone())
        .bind(account);
        let progression = progression();
        listener.progression = Some(progression.clone());
        listener.persistent = Some(Arc::new(tables.view(&snapshot).unwrap()));
        Self {
            listener,
            progression,
            repository,
            account,
            tables,
            profile,
            participant,
        }
    }
    async fn commit(&mut self, action: Action) {
        let request = Request {
            participant: self.participant,
            player_index: 0,
            progression: self.progression.clone(),
            action,
        };
        self.listener.persistent = Some(
            self.profile
                .story_for_test(&request, Timestamp(10))
                .await
                .unwrap()
                .loaded,
        );
    }
    fn queued(&mut self) -> Vec<Action> {
        self.listener
            .advance_active_invitations(self.listener.world_ms)
            .unwrap();
        std::iter::from_fn(|| self.listener.take_story())
            .map(|r| r.action)
            .collect()
    }
    /// A reported result of the counted objective at `position`, committed
    /// as the event pass commits it.
    fn report(&mut self, position: i32) {
        let steps = steps(&[fork()], Some(RESULT), Some(position));
        self.listener.active_invitations.count_results(steps);
    }
    /// A new connection to the saved account.
    fn reconnect(&self) -> PlayerListener {
        let (mut listener, _, _) = setup();
        listener.progression = Some(self.progression.clone());
        listener.persistent = Some(Arc::new(
            self.tables
                .view(&self.repository.snapshot(self.account).unwrap())
                .unwrap(),
        ));
        listener
    }
}

fn choice(hash: u32) -> Action {
    Action::ConditionalMessage {
        objective: FORK,
        hash,
        manager: Manager::Normal,
    }
}

/// Only a result of the counted objective whose position passes the filter
/// increments the counter, by its step from its default.
#[test]
fn a_counter_is_incremented_only_by_a_passing_result_of_its_objective() {
    assert_eq!(steps(&[fork()], Some(RESULT), Some(0)), []);
    assert_eq!(steps(&[fork()], Some(RESULT), Some(2)), []);
    assert_eq!(steps(&[fork()], Some(FORK), Some(1)), []);
    assert_eq!(steps(&[fork()], None, Some(1)), []);
    assert_eq!(steps(&[fork()], Some(RESULT), None), []);
    let mut state = State::default();
    assert_eq!(state.value(&fork()), 0);
    state.count(steps(&[fork()], Some(RESULT), Some(1)));
    assert_eq!(state.value(&fork()), 1);
    // Two forks on one counter increment it once.
    let twice = steps(&[fork(), fork()], Some(RESULT), Some(1));
    assert_eq!(twice.len(), 1);
}

/// The fork is decided on its objective's activation edge from the counter:
/// a counted win sends the at-or-above member, no win the below member; the
/// choice is not re-made and a reconnect (the counter back at its default)
/// sends nothing once a member is held.
#[tokio::test]
async fn a_counter_fork_sends_the_member_its_counter_chooses_on_activation() {
    for (positions, member) in [(vec![1], HIGH), (vec![0], LOW), (vec![], LOW)] {
        let mut c = Case::new();
        for objective in [10, 20] {
            c.commit(Action::Complete { objective }).await;
        }
        assert!(c.queued().is_empty(), "the fork's objective is not active");
        for position in positions {
            c.report(position);
        }
        c.commit(Action::Complete { objective: RESULT }).await;
        assert!(c.queued().is_empty(), "the delay runs");
        c.commit(Action::Complete { objective: DELAY }).await;
        assert_eq!(c.queued(), [choice(member)], "member {member}");
        // A later win does not change a decided fork.
        c.report(1);
        assert!(c.queued().is_empty());
        c.commit(choice(member)).await;
        assert!(c.queued().is_empty());
        let mut restarted = c.reconnect();
        restarted
            .advance_active_invitations(restarted.world_ms)
            .unwrap();
        assert!(restarted.take_story().is_none());
    }
}

/// The delay's expiry carries the member the counter chooses (official
/// mro-easy row 24478: the fork's objective activated, its invitation and
/// the delay's completion in one host frame).
#[tokio::test]
async fn a_delay_expiry_carries_the_counter_fork_member() {
    for (win, member) in [(true, HIGH), (false, LOW)] {
        let mut c = Case::new();
        for objective in [10, 20] {
            c.commit(Action::Complete { objective }).await;
        }
        if win {
            c.report(1);
        }
        c.commit(Action::Complete { objective: RESULT }).await;
        let invitations = c
            .listener
            .delay_invitations(c.participant, c.listener.world_ms, DELAY)
            .unwrap();
        assert_eq!(
            invitations,
            [crate::net::items::story::Invitation {
                objective: FORK,
                hash: member,
                manager: Manager::Normal,
            }]
        );
    }
}

/// A session that starts with the fork's objective active and no member
/// held reads the counter at its default (the Int is not persisted): the
/// below member.
#[tokio::test]
async fn a_fork_decided_after_a_reconnect_reads_the_counter_at_its_default() {
    let mut c = Case::new();
    for objective in [10, 20] {
        c.commit(Action::Complete { objective }).await;
    }
    c.report(1);
    c.commit(Action::Complete { objective: RESULT }).await;
    c.commit(Action::Complete { objective: DELAY }).await;
    let mut restarted = c.reconnect();
    restarted
        .advance_active_invitations(restarted.world_ms)
        .unwrap();
    assert_eq!(restarted.take_story().map(|r| r.action), Some(choice(LOW)));
}

/// Build 03 fork #9's shape, constructed on the test objectives: decided on
/// `FORK`'s `Completed` edge; its Int counts both race legs' first places
/// and is reset after the first leg is saved (installed: CompareBool #26 ->
/// Delay #29 1 s -> Reset).
fn completion_fork(reset: bool) -> CounterFork {
    let mut fork = fork();
    fork.edge = nfs_content::messages::chapters::Edge::Completed;
    fork.counter.objective = FORK;
    fork.counter.counted = nfs_content::messages::chapters::Counted::DualLegs {
        reset_after_first_leg: reset.then_some(std::time::Duration::from_secs(1)),
    };
    fork
}

fn completion_messages(fork: CounterFork) -> crate::messages::Content {
    let progression = progression();
    let mut messages = (**progression.messages.as_ref().unwrap()).clone();
    messages.chapters = Chapters::default();
    messages
        .with_chapters(Chapters {
            counters: vec![fork],
            ..Chapters::default()
        })
        .unwrap()
}

/// The member chosen at the completion after the two legs' reported
/// positions, in report order (the first saves the first leg).
fn at_completion_after(fork: &CounterFork, positions: [i32; 2]) -> Option<u32> {
    let content = completion_messages(fork.clone());
    let mut state = State::default();
    for (i, position) in positions.into_iter().enumerate() {
        state.count(leg_steps(
            &content.chapters.counters,
            FORK,
            position,
            i == 0,
        ));
    }
    at_completion(&state, &content, FORK, |_, _| Ok(false))
        .unwrap()
        .map(|(hash, manager)| {
            assert_eq!(manager, Manager::Normal);
            hash
        })
}

/// At the combined objective's completion the fork reads the completing
/// leg's first place: official flow 21, Sprint 037 P1 then Touge 010 P1 ->
/// the at-or-above member (flat 936). Either leg may be first (the counter
/// has no leg identity: Touge first then Sprint is the same report pair);
/// a first leg's place is wiped by the reset, so only the second counts.
// Spec: STY-B3D-009
#[test]
fn a_completion_edge_fork_reads_the_completing_legs_first_place() {
    let fork = completion_fork(true);
    for (positions, member) in [([1, 1], HIGH), ([2, 1], HIGH), ([1, 2], LOW), ([3, 2], LOW)] {
        assert_eq!(
            at_completion_after(&fork, positions),
            Some(member),
            "{positions:?}"
        );
    }
    // Without the authored reset a first leg's win would count.
    assert_eq!(
        at_completion_after(&completion_fork(false), [1, 2]),
        Some(HIGH)
    );
}

/// A leg counter counts only leg results of its own objective, and a
/// completing-result counter never counts a leg; the reset follows only
/// the first leg, whatever its place.
// Spec: STY-B3D-009
#[test]
fn leg_steps_count_only_their_own_objectives_legs() {
    let legs = [completion_fork(true)];
    assert_eq!(leg_steps(&legs, RESULT, 1, true), []);
    assert_eq!(leg_steps(&[fork()], RESULT, 1, true), []);
    assert_eq!(steps(&legs, Some(FORK), Some(1)), []);
    assert_eq!(leg_steps(&legs, FORK, 2, false), []);
    let mut state = State::default();
    state.count(leg_steps(&legs, FORK, 1, false));
    assert_eq!(state.value(&legs[0]), 1);
    // A lost first leg still resets.
    state.count(leg_steps(&legs, FORK, 2, true));
    assert_eq!(state.value(&legs[0]), 0);
    // Two forks on one leg counter change it once.
    assert_eq!(
        leg_steps(&[legs[0].clone(), legs[0].clone()], FORK, 1, false).len(),
        1
    );
}

/// The completion-edge fork is decided only with its own objective's
/// completion: never for another objective, never once a member is held,
/// never on an activation edge or a delay expiry before it.
// Spec: STY-B3D-009
#[test]
fn a_completion_edge_fork_is_decided_only_with_its_objectives_completion() {
    let content = completion_messages(completion_fork(true));
    let state = State::default();
    for other in [RESULT, DELAY, 0] {
        assert_eq!(
            at_completion(&state, &content, other, |_, _| Ok(false)).unwrap(),
            None
        );
    }
    let mut asked = Vec::new();
    assert_eq!(
        at_completion(&state, &content, FORK, |manager, hashes| {
            asked.push((manager, hashes.to_vec()));
            Ok(true)
        })
        .unwrap(),
        None
    );
    assert_eq!(asked, [(Manager::Normal, vec![LOW, HIGH])]);
    // FORK is directly activated by DELAY's completion: an activation-edge
    // fork rides that expiry (`a_delay_expiry_carries_the_counter_fork_member`),
    // the completion-edge fork does not.
    let catalog = &progression().catalog;
    assert!(catalog.directly_activated_by(FORK, DELAY));
    let carried = at_expiry(&state, &content, catalog, DELAY, |_, _, _| Ok(true)).unwrap();
    assert!(carried.is_empty(), "{carried:?}");
    // An activation-edge fork is not decided at a completion.
    let activation = completion_messages(fork());
    assert_eq!(
        at_completion(&state, &activation, FORK, |_, _| Ok(false)).unwrap(),
        None
    );
}

/// The session's 1 s timer completes the combined objective (constructed:
/// objective 30, `progression::dual::tests::rule`) with the member its
/// completion-edge fork chooses, in one story job
/// (`Action::CompleteWithFeedback`): official flow 21 flat 936 1,301 ms
/// after the Touge 010 result frame, before the completion's 830 offer.
/// In either leg order the completing leg's place decides; with no leg
/// counted the below member rides it.
// Spec: STY-B3D-009
#[tokio::test]
async fn the_combined_objectives_timer_completion_carries_its_fork_member() {
    use crate::progression::dual::tests::{SPRINT_LEG, TOUGE_LEG, loaded, rule};
    let mut fork = completion_fork(true);
    fork.objective = 30;
    fork.counter.objective = 30;
    for (positions, member) in [
        (vec![(SPRINT_LEG, 1), (TOUGE_LEG, 1)], HIGH),
        (vec![(TOUGE_LEG, 1), (SPRINT_LEG, 1)], HIGH),
        (vec![(SPRINT_LEG, 1), (TOUGE_LEG, 4)], LOW),
        (vec![(TOUGE_LEG, 3), (SPRINT_LEG, 1)], HIGH),
        (vec![], LOW),
    ] {
        let (mut listener, participant, _) = crate::net::players::prologue::tests::setup();
        let progression = Arc::new(
            crate::progression::Content::from_json(&crate::progression::tests::combined())
                .unwrap()
                .with_dual_results(vec![rule()])
                .unwrap()
                .with_messages(completion_messages(fork.clone())),
        );
        let both = Arc::new(loaded(true, false, &[(SPRINT_LEG, 1), (TOUGE_LEG, 1)]));
        listener.progression = Some(progression.clone());
        listener.persistent = Some(both.clone());
        assert!(listener.entered(participant));
        for (i, (_, position)) in positions.iter().enumerate() {
            listener.active_invitations.count_results(leg_steps(
                &progression.messages.as_ref().unwrap().chapters.counters,
                30,
                *position,
                i == 0,
            ));
        }
        listener.advance_objective_timers(61_000).unwrap();
        listener.advance_objective_timers(61_999).unwrap();
        assert!(listener.story_pending.is_empty(), "{positions:?}");
        listener.advance_objective_timers(62_000).unwrap();
        let request = listener.take_story().unwrap();
        assert_eq!(
            request.action,
            Action::CompleteWithFeedback {
                objective: 30,
                hash: member,
                manager: Manager::Normal,
            },
            "{positions:?}"
        );
        assert!(request.timer_completion());
        assert!(listener.take_story().is_none());
    }
}

/// The activation of a completion-edge fork's objective sends nothing: the
/// same objectives that make an activation-edge fork send its member
/// (`a_counter_fork_sends_the_member_its_counter_chooses_on_activation`)
/// leave the completion-edge fork undecided until the completion.
// Spec: STY-B3D-009
#[tokio::test]
async fn a_completion_edge_fork_sends_nothing_on_its_objectives_activation() {
    let mut c = Case::new();
    let Ok(mut progression) = Arc::try_unwrap(progression()) else {
        panic!("one owner")
    };
    progression.messages = Some(Arc::new(completion_messages(completion_fork(true))));
    c.progression = Arc::new(progression);
    c.listener.progression = Some(c.progression.clone());
    c.listener.active_invitations.count_results(leg_steps(
        &[completion_fork(true)],
        FORK,
        1,
        false,
    ));
    for objective in [10, 20, RESULT, DELAY] {
        c.commit(Action::Complete { objective }).await;
    }
    assert!(c.queued().is_empty());
}

// Executes: STY-B3D-009
// Spec: STY-B3D-009 (partly: the installed fork, the counter rules and the session's timer completion; not a connected replay)
#[test]
fn executes_sty_b3d_009() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/build-03-dual-race.feature"
        )),
        "STY-B3D-009",
        &[
            "Given the driver's session has the combined objective active with one leg saved",
            "When the second narrative race is reported and the combined objective completes one second after its save",
            "Then the server stores Amy's feedback 936 with that completion when the second race was a first place",
            "Then it stores the badresult feedback instead when the second race was not a first place",
            "Then the first saved race's place does not count, in either order",
            "Then neither feedback is sent before the completion, after only one leg, or for an ordinary or Prestige race",
        ],
        || {
            crate::messages::build03_dual_race_tests::installed_build03_completion_fork_reads_936_and_its_badresult();
            crate::messages::build03_dual_race_tests::installed_badresult_446_is_sent_only_by_the_build03_completion_fork();
            a_completion_edge_fork_reads_the_completing_legs_first_place();
            leg_steps_count_only_their_own_objectives_legs();
            a_completion_edge_fork_is_decided_only_with_its_objectives_completion();
            the_combined_objectives_timer_completion_carries_its_fork_member();
            a_completion_edge_fork_sends_nothing_on_its_objectives_activation();
            // Ordinary and Prestige races save no leg, so they never reach
            // `leg_steps` (`events/reporting.rs`).
            crate::progression::dual::tests::ordinary_and_prestige_variants_save_no_leg();
        },
    );
}
