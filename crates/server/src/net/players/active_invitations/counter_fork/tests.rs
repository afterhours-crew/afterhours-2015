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
        manager: 3,
        counter: ResultCounter {
            objective: RESULT,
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
