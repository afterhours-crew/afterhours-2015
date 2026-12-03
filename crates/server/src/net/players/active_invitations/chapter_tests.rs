// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Mission-chapter senders on committed account state: an objective gate, a
//! REP threshold fork decided on the activation edge, a count gate that sends
//! or completes, and a reconnect that restores instead of sending again.
use super::*;
use crate::net::players::prologue::tests::setup;
use nfs_content::messages::{
    Catalog, Message,
    chapters::{Chapters, CountGate, Gate, Gated, Property, Threshold},
};
use nfs_storage::{
    AccountId, Batch, InventoryRepository, MemoryRepository, Op, Timestamp,
    tables::{Table, Value},
};
use std::sync::Arc;

const GATED: u32 = 81;
const LOW: u32 = 82;
const HIGH: u32 = 83;
const COUNT: u32 = 84;
/// Main objectives the constructed progression activates with intro 20.
const SHOWN: u64 = 40;
const SUPPRESSOR: u64 = 41;
const FORK: u64 = 42;
const COUNTED: u64 = 43;

fn progression(chapters: Chapters) -> Arc<crate::progression::Content> {
    let mut json = crate::progression::tests::combined();
    let main = json["restoration"]["branches"][0]["objectives"]
        .as_array_mut()
        .unwrap();
    for id in [SHOWN, SUPPRESSOR, FORK, COUNTED] {
        main.push(serde_json::json!({"id": id, "active": {"completed": 20}}));
    }
    // Every main objective has an entity role (objective role, rpc flags).
    for id in [SHOWN, SUPPRESSOR, FORK, COUNTED] {
        json["entities"]["branches"][0]["roles"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"kind": "objective", "id": id}));
        json["entities"]["content"]["profiles"][0]["serializers"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("rpc_flags"));
    }
    // The sibling fixture's managers (normal 3, underground 4) and other
    // fields, with this module's catalog and no direct invitations.
    let mut messages = super::tests::messages();
    messages.active.clear();
    messages.catalog = Catalog::new(
        3,
        [GATED, LOW, HIGH, COUNT]
            .into_iter()
            .enumerate()
            .map(|(i, hash)| {
                let name = format!("constructed/{hash}");
                (
                    (name.clone(), 0),
                    Message {
                        name,
                        hash,
                        flat: 10 + i as u16,
                        persisted: true,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let messages = messages.with_chapters(chapters).unwrap();
    Arc::new(
        crate::progression::Content::from_json(&json)
            .unwrap()
            .with_messages(messages),
    )
}

fn gated() -> Chapters {
    Chapters {
        gated: vec![Gated {
            hash: GATED,
            manager: 3,
            gate: Gate::And(
                Box::new(Gate::Active(SHOWN)),
                Box::new(Gate::Not(Box::new(Gate::Completed(SUPPRESSOR)))),
            ),
        }],
        ..Chapters::default()
    }
}
fn fork() -> Chapters {
    Chapters {
        thresholds: vec![Threshold {
            objective: FORK,
            manager: 3,
            input: Property::TotalRep,
            threshold: 10_000,
            below: LOW,
            at_or_above: HIGH,
        }],
        ..Chapters::default()
    }
}
fn counted() -> Chapters {
    Chapters {
        counts: vec![CountGate {
            objective: COUNTED,
            manager: 3,
            input: Property::SpeedlistsCompleted,
            compare: 0,
            hash: COUNT,
        }],
        ..Chapters::default()
    }
}

fn tables() -> Arc<crate::persistent::Catalog> {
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
    fn new(chapters: Chapters) -> Self {
        let (mut listener, participant, _) = setup();
        let repository = Arc::new(MemoryRepository::default());
        let account = AccountId::from_owned_config([43; 16]).unwrap();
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
        let progression = progression(chapters);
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
    /// One store row (RepValuesTable or SpeedListStatsTable) set directly.
    fn store(&mut self, table: &str, column: &str, value: i32) {
        let snapshot = self.repository.snapshot(self.account).unwrap();
        let mut row: BTreeMap<u32, Value> = self
            .tables
            .view(&snapshot)
            .unwrap()
            .tables()
            .get(&crate::persistent::key(table))
            .and_then(|t| t.rows.get(&0))
            .cloned()
            .unwrap();
        row.insert(crate::persistent::key(column), Value::Int(value));
        self.repository
            .apply(
                self.account,
                &Batch {
                    id: 900 + snapshot.generation,
                    expected_generation: snapshot.generation,
                    ops: vec![Op::SetTable(
                        crate::persistent::key(table),
                        Table {
                            rows: BTreeMap::from([(0, row)]),
                        },
                    )],
                },
                Timestamp(5),
            )
            .unwrap();
        self.reload();
    }
    fn reload(&mut self) {
        let snapshot = self.repository.snapshot(self.account).unwrap();
        self.listener.persistent = Some(Arc::new(self.tables.view(&snapshot).unwrap()));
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
    /// Intro 10 and 20 complete: every constructed main objective activates.
    async fn activate(&mut self) {
        for objective in [10, 20] {
            self.commit(Action::Complete { objective }).await;
        }
    }
    fn queued(&mut self) -> Vec<Action> {
        self.listener
            .advance_active_invitations(self.listener.world_ms)
            .unwrap();
        std::iter::from_fn(|| self.listener.take_story())
            .map(|r| r.action)
            .collect()
    }
    fn statics(&self) -> Vec<u32> {
        nfs_services::messages::rows(
            self.listener.persistent.as_ref().unwrap().tables(),
            Manager::Normal.table(),
        )
        .unwrap()
        .into_iter()
        .map(|r| r.hash)
        .collect()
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

#[tokio::test]
async fn an_objective_gate_sends_once_while_open_and_a_reconnect_restores_it() {
    let mut c = Case::new(gated());
    assert!(c.queued().is_empty(), "objectives not yet active");
    c.activate().await;
    let message = Action::Message {
        hash: GATED,
        manager: Manager::Normal,
    };
    assert_eq!(c.queued(), vec![message.clone()]);
    // Queued once: the same generation does not queue it again.
    assert!(c.queued().is_empty());
    c.commit(message).await;
    assert_eq!(c.statics(), [GATED]);
    assert!(c.queued().is_empty());
    let mut restarted = c.reconnect();
    restarted
        .advance_active_invitations(restarted.world_ms)
        .unwrap();
    assert!(restarted.take_story().is_none());
    // A completed suppressor closes the gate before the send.
    let mut c = Case::new(gated());
    c.activate().await;
    c.commit(Action::Complete {
        objective: SUPPRESSOR,
    })
    .await;
    assert!(c.queued().is_empty());
}

#[tokio::test]
async fn a_threshold_fork_is_decided_on_activation_and_never_sends_both_members() {
    // Below the threshold: the low member, latched against later REP.
    let mut c = Case::new(fork());
    c.store("RepValuesTable", "RepScore", 9_999);
    c.activate().await;
    let low = Action::ConditionalMessage {
        objective: FORK,
        hash: LOW,
        manager: Manager::Normal,
    };
    assert_eq!(c.queued(), vec![low.clone()]);
    c.store("RepValuesTable", "RepScore", 50_000);
    assert!(c.queued().is_empty(), "the choice is not re-made");
    c.commit(low).await;
    assert_eq!(c.statics(), [LOW]);
    // The other member is refused by the exclusive group.
    let request = Request {
        participant: c.participant,
        player_index: 0,
        progression: c.progression.clone(),
        action: Action::ConditionalMessage {
            objective: FORK,
            hash: HIGH,
            manager: Manager::Normal,
        },
    };
    let saved = c.repository.snapshot(c.account).unwrap();
    c.profile
        .story_for_test(&request, Timestamp(11))
        .await
        .unwrap();
    assert_eq!(c.repository.snapshot(c.account).unwrap(), saved);
    let mut restarted = c.reconnect();
    restarted
        .advance_active_invitations(restarted.world_ms)
        .unwrap();
    assert!(restarted.take_story().is_none());
    // At the threshold: the other member.
    let mut c = Case::new(fork());
    c.store("RepValuesTable", "RepScore", 10_000);
    c.activate().await;
    assert_eq!(
        c.queued(),
        [Action::ConditionalMessage {
            objective: FORK,
            hash: HIGH,
            manager: Manager::Normal,
        }]
    );
}

#[tokio::test]
async fn a_count_gate_sends_at_zero_and_completes_its_objective_above_it() {
    let mut c = Case::new(counted());
    c.activate().await;
    let message = Action::Message {
        hash: COUNT,
        manager: Manager::Normal,
    };
    assert_eq!(c.queued(), vec![message.clone()]);
    c.commit(message).await;
    assert_eq!(c.statics(), [COUNT]);
    assert!(c.queued().is_empty());
    let mut restarted = c.reconnect();
    restarted
        .advance_active_invitations(restarted.world_ms)
        .unwrap();
    assert!(restarted.take_story().is_none());
    // A completed speed list: the objective completes, nothing is sent.
    let mut c = Case::new(counted());
    c.store("SpeedListStatsTable", "Finished", 2);
    c.activate().await;
    let complete = Action::Complete { objective: COUNTED };
    assert_eq!(c.queued(), vec![complete.clone()]);
    c.commit(complete).await;
    assert!(c.queued().is_empty());
    assert!(c.statics().is_empty());
}

#[test]
fn chapter_selections_share_the_message_and_objective_namespaces() {
    let content = || {
        let progression = progression(Chapters::default());
        (*progression.messages.clone().unwrap()).clone()
    };
    let mut both = gated();
    both.thresholds = fork().thresholds;
    both.counts = counted().counts;
    assert!(content().with_chapters(both.clone()).is_ok());
    let mut duplicate = both.clone();
    duplicate.gated[0].hash = LOW;
    assert!(content().with_chapters(duplicate).is_err());
    let mut unknown = both.clone();
    unknown.counts[0].hash = 999;
    assert!(content().with_chapters(unknown).is_err());
    let mut manager = both.clone();
    manager.thresholds[0].manager = 9;
    assert!(content().with_chapters(manager).is_err());
    let mut shared = both;
    shared.counts[0].objective = FORK;
    assert!(content().with_chapters(shared).is_err());
    let groups = content().with_chapters(fork()).unwrap();
    assert_eq!(
        groups.conditional_hashes(FORK, Manager::Normal),
        Some(vec![LOW, HIGH])
    );
    assert_eq!(groups.conditional_hashes(FORK, Manager::Underground), None);
}

/// crew01 restrictor #52 (`MessageRestrictor`): the gate member wins while
/// its gate is open in the committed generation; otherwise the delayed
/// member fires its span (`delayedobjectiveisactive`, 5 s) after the
/// session first showed the objective active, an objective restored active
/// included. Once chosen, the choice holds.
#[test]
fn a_restrictor_group_sends_its_open_gate_member_or_its_delayed_member_after_its_span() {
    use nfs_content::messages::chapters::{Member, Restricted, Trigger};
    let plan = Restricted {
        objective: 7,
        manager: 1,
        members: vec![
            Member {
                hash: 223,
                trigger: Trigger::Gate(Gate::Completed(5)),
            },
            Member {
                hash: 600,
                trigger: Trigger::DelayedActive(std::time::Duration::from_secs(5)),
            },
        ],
    };
    // Gate open: chosen at once.
    let mut open = Restricting {
        since_ms: 10_000,
        gate: Some(223),
        ..Restricting::default()
    };
    open.select(&plan, 10_000);
    assert_eq!(open.hash, Some(223));
    // Gate closed, active since 10 s: nothing before 15 s, the delayed
    // member from 15 s; a later open gate does not replace it.
    let mut delayed = Restricting {
        since_ms: 10_000,
        ..Restricting::default()
    };
    delayed.select(&plan, 14_999);
    assert_eq!(delayed.hash, None);
    delayed.select(&plan, 15_000);
    assert_eq!(delayed.hash, Some(600));
    delayed.gate = Some(223);
    delayed.select(&plan, 20_000);
    assert_eq!(delayed.hash, Some(600));
}

const DELAYED: u64 = FORK;
fn restrictor() -> Chapters {
    use nfs_content::messages::chapters::{Member, Restricted, Trigger};
    Chapters {
        restricted: vec![Restricted {
            objective: DELAYED,
            manager: 3,
            members: vec![
                Member {
                    hash: LOW,
                    trigger: Trigger::Gate(Gate::And(
                        Box::new(Gate::Completed(SUPPRESSOR)),
                        Box::new(Gate::Active(DELAYED)),
                    )),
                },
                Member {
                    hash: HIGH,
                    trigger: Trigger::DelayedActive(std::time::Duration::from_secs(5)),
                },
            ],
        }],
        ..Chapters::default()
    }
}

/// Regression (fmv-r3): a session that ends after the objective's
/// activation but before the delayed member's 5 s still sends it on a later
/// load, counted from that load (an objective restored active is the
/// CompareBool's change, as `reminderswitchgated`'s in E1026 flow 9). The
/// old rule counted only from an in-session inactive-to-active edge, so the
/// next session never chose a member and crew01 stranded.
#[tokio::test]
async fn a_restrictor_delayed_member_is_sent_on_a_later_load_when_the_session_ended_first() {
    let mut c = Case::new(restrictor());
    c.listener.world_ms = 1_000;
    assert!(c.queued().is_empty(), "objective not yet active");
    c.activate().await;
    c.listener.world_ms = 2_000;
    assert!(c.queued().is_empty(), "the 5 s span has not passed");
    // The session ends here: nothing was chosen or stored.
    assert!(c.statics().is_empty());
    let mut next = c.reconnect();
    next.world_ms = 50_000;
    next.advance_active_invitations(50_000).unwrap();
    assert!(next.take_story().is_none(), "5 s from this load");
    next.world_ms = 54_999;
    next.advance_active_invitations(54_999).unwrap();
    assert!(next.take_story().is_none());
    next.world_ms = 55_000;
    next.advance_active_invitations(55_000).unwrap();
    let sent = Action::ConditionalMessage {
        objective: DELAYED,
        hash: HIGH,
        manager: Manager::Normal,
    };
    assert_eq!(
        std::iter::from_fn(|| next.take_story())
            .map(|r| r.action)
            .collect::<Vec<_>>(),
        std::slice::from_ref(&sent)
    );
    // Committed, the group holds its member and nothing more is queued.
    c.commit(sent).await;
    assert_eq!(c.statics(), [HIGH]);
    let mut after = c.reconnect();
    after.world_ms = 90_000;
    after.advance_active_invitations(90_000).unwrap();
    assert!(after.take_story().is_none());
    // In the same session as the activation, the span counts from there.
    let mut c = Case::new(restrictor());
    c.listener.world_ms = 0;
    c.activate().await;
    assert!(c.queued().is_empty());
    c.listener.world_ms = 4_999;
    assert!(c.queued().is_empty());
    c.listener.world_ms = 5_000;
    assert_eq!(
        c.queued(),
        [Action::ConditionalMessage {
            objective: DELAYED,
            hash: HIGH,
            manager: Manager::Normal,
        }]
    );
    // An open gate at load sends the gate member at once.
    let mut c = Case::new(restrictor());
    c.activate().await;
    c.commit(Action::Complete {
        objective: SUPPRESSOR,
    })
    .await;
    assert_eq!(
        c.queued(),
        [Action::ConditionalMessage {
            objective: DELAYED,
            hash: LOW,
            manager: Manager::Normal,
        }]
    );
}
