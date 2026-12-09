// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Session tests on the INSTALLED story (#409, binding lesson (e)): the
//! installed progression catalog and its objective ids, the installed
//! result rules of every listed story event, the installed story delays and
//! the installed phone content, built as the server's start builds them
//! (`cli.rs` `prepare`). A session test makes an installed objective active
//! in a save, drives the chapter's own prepared story event to its reported
//! result (`drive_to_report`, `drive_drift_to_report`), commits the queued
//! story request through the account worker's story path and observes what
//! the session queues next. No rule is re-homed onto a test objective.
//!
//! CONSTRUCTED: the save. Its tables are the test tables
//! (`counter_fork::tests::tables`: objectives, chapter ints, the two phone
//! managers, REP), not the installed persistent catalog, and it holds only
//! the objectives, messages and REP a test names; every other installed
//! objective restores from its authored initial state.
use super::*;
use crate::messages::Manager;
use crate::net::items::story::{Action, Request};
use nfs_content::progression::conditions::{Condition, Fact};
use nfs_storage::{
    AccountId, Batch, InventoryRepository, MemoryRepository, Op, Timestamp,
    tables::{Table, Value},
};

/// The installed story content as the server's start builds it: the
/// installed catalog with the runtime story delays, the gated delays and
/// the result rules of every listed story event
/// (`OPENING_STORY_EVENTS`), and the phone content with the direct
/// invitations, the chapter selections, the latched result messages and
/// the won feedback restrictors. Power, result-plan, unlock and reminder
/// plans are left out: no test here reaches them.
pub(super) fn installed_story(installed: &mut Installed) -> Arc<crate::progression::Content> {
    let names = |list: &[&str]| -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    };
    let index = &mut installed.index;
    let invitations = index
        .active_objective_messages(&names(&crate::messages::ACTIVE_INVITATIONS))
        .unwrap();
    let chapters = index
        .chapter_messages(&crate::messages::CHAPTER_SELECTION)
        .unwrap();
    let latched = names(&crate::messages::RESULT_MESSAGES);
    let latches = if latched.is_empty() {
        Vec::new()
    } else {
        index.result_latch_messages(&latched).unwrap()
    };
    let mut won_feedback = Vec::new();
    for (chapter, members, delay) in crate::messages::WON_FEEDBACK.iter() {
        let [delay] = index
            .objective_delays(chapter, &BTreeSet::from([*delay]))
            .unwrap()[..]
        else {
            panic!("one won feedback delay in {chapter}")
        };
        won_feedback.push(index.won_feedback_messages(*members, delay).unwrap());
    }
    let messages = crate::messages::Content::prepare(index)
        .unwrap()
        .with_active(invitations)
        .unwrap()
        .with_chapters(chapters)
        .unwrap()
        .with_result_latches(latches)
        .unwrap()
        .with_won_feedback(won_feedback)
        .unwrap();
    let mut delays = Vec::new();
    for (chapter, ids) in crate::messages::runtime_story_delays() {
        delays.extend(
            index
                .objective_delays(chapter, &ids.iter().copied().collect())
                .unwrap(),
        );
    }
    let gated = index
        .objective_gated_delays(&crate::messages::GATED_DELAYS.into_iter().collect())
        .unwrap();
    let results = index
        .objective_results(
            &crate::event_logic::request::OPENING_STORY_EVENTS
                .into_iter()
                .map(|(_, objective)| objective)
                .collect(),
        )
        .unwrap();
    let progression = crate::progression::Content::load(&installed.generated.progression_content)
        .unwrap()
        .with_objective_delays(delays)
        .unwrap()
        .with_gated_delays(gated)
        .unwrap()
        .with_level_gated_delays(
            index
                .objective_level_gated_delays(
                    &crate::messages::chapters::dragrace01::LEVEL_GATED_DELAYS
                        .iter()
                        .copied()
                        .collect(),
                )
                .unwrap(),
        )
        .unwrap()
        .with_guarded_invitations(
            index
                .context_guarded_messages(&names(
                    crate::messages::chapters::dragrace01::GUARDED_INVITATIONS,
                ))
                .unwrap(),
        )
        .unwrap()
        .with_objective_results(results)
        .unwrap();
    progression
        .check_result_latches(&messages.result_latches)
        .unwrap();
    Arc::new(progression.with_messages(messages))
}

/// A constructed account on the test tables, written through the account
/// worker's story path (`Profile::story_for_test`) like a session's commits.
pub(super) struct Save {
    repository: Arc<MemoryRepository>,
    account: AccountId,
    tables: Arc<crate::persistent::Catalog>,
    profile: crate::net::items::Profile,
}

impl Save {
    /// A save in which every fact of `facts` holds (an `Active` objective
    /// active, a `Completed` one completed, a `MessageRead` message stored
    /// and read in its manager, a `PositiveInt` at 1), in which the normal
    /// phone manager also stores `stored` (unread), and whose total REP is
    /// `rep`. `story` names the phone managers.
    pub(super) fn new(
        story: &crate::progression::Content,
        facts: &[Fact],
        stored: &[u32],
        rep: i32,
    ) -> Self {
        let repository = Arc::new(MemoryRepository::default());
        let account = AccountId::from_owned_config([53; 16]).unwrap();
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
        let tables = crate::net::players::active_invitations::counter_fork::tests::tables();
        let snapshot = tables
            .ensure_loaded(
                repository.as_ref(),
                account,
                repository.snapshot(account).unwrap(),
                Timestamp(2),
            )
            .unwrap()
            .0;
        let definition = crate::progression::tests::table_definition();
        let key = |v: &serde_json::Value| u32::try_from(v.as_u64().unwrap()).unwrap();
        let objectives = &definition["tables"][0];
        let values = &definition["tables"][1];
        let (active_key, completed_key, ints_key) = (
            key(&objectives["columns"][0]["key"]),
            key(&objectives["columns"][1]["key"]),
            key(&values["columns"][1]["key"]),
        );
        let column = crate::persistent::key;
        let messages = story.messages.as_ref().unwrap();
        let mut objective_rows = BTreeMap::new();
        let mut int_rows = BTreeMap::new();
        let mut message_rows: BTreeMap<Manager, Vec<(u32, i32)>> = BTreeMap::new();
        message_rows
            .entry(Manager::Normal)
            .or_default()
            .extend(stored.iter().map(|&hash| (hash, 0)));
        for fact in facts.iter().collect::<BTreeSet<_>>() {
            match *fact {
                Fact::Active(id) | Fact::Completed(id) => {
                    let (a, c) = if matches!(fact, Fact::Active(_)) {
                        (1, 0)
                    } else {
                        (0, 1)
                    };
                    let row: BTreeMap<u32, Value> =
                        [(active_key, Value::Int(a)), (completed_key, Value::Int(c))].into();
                    assert!(
                        objective_rows.insert(id, row).is_none(),
                        "{id} both active and completed"
                    );
                }
                Fact::PositiveInt(id) => {
                    int_rows.insert(id, BTreeMap::from([(ints_key, Value::Int(1))]));
                }
                Fact::MessageRead { hash, manager } => {
                    let manager = messages.manager(manager).unwrap();
                    message_rows.entry(manager).or_default().push((hash, 1));
                }
            }
        }
        let rep_row = [
            "RepScore",
            "RepLevel",
            "BuildScore",
            "CrewScore",
            "OutlawScore",
            "SpeedScore",
            "StyleScore",
        ]
        .into_iter()
        .map(|name| {
            let value = if name == "RepScore" { rep } else { 0 };
            (column(name), Value::Int(value))
        })
        .collect();
        // The speed lists' store row (read by the chapter thresholds).
        let speed_lists = [
            "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "Finished", "Started",
        ]
        .into_iter()
        .map(|name| (column(name), Value::Int(0)))
        .collect();
        let mut ops = vec![
            Op::SetTable(
                column("SpeedListStatsTable"),
                Table {
                    rows: [(0, speed_lists)].into(),
                },
            ),
            Op::SetTable(
                key(&objectives["key"]),
                Table {
                    rows: objective_rows,
                },
            ),
            Op::SetTable(key(&values["key"]), Table { rows: int_rows }),
            Op::SetTable(
                column("RepValuesTable"),
                Table {
                    rows: [(0, rep_row)].into(),
                },
            ),
        ];
        for (manager, rows) in message_rows {
            let hash_column = match manager {
                Manager::Normal => "Asset",
                Manager::Underground => "MessageHash",
            };
            ops.push(Op::SetTable(
                column(manager.table()),
                Table {
                    rows: rows
                        .into_iter()
                        .enumerate()
                        .map(|(i, (hash, read))| {
                            (
                                i as u64,
                                [
                                    (column(hash_column), Value::Int(hash as i32)),
                                    (column("Read"), Value::Int(read)),
                                ]
                                .into(),
                            )
                        })
                        .collect(),
                },
            ));
        }
        repository
            .apply(
                account,
                &Batch {
                    id: 900 + snapshot.generation,
                    expected_generation: snapshot.generation,
                    ops,
                },
                Timestamp(5),
            )
            .unwrap();
        let profile = crate::net::items::Service::new(
            repository.clone(),
            Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
        )
        .with_persistent(tables.clone())
        .bind(account);
        Self {
            repository,
            account,
            tables,
            profile,
        }
    }

    /// Store total REP `rep` at REP level `level` (`Save::new` stores level
    /// 0): the stored level a level-gated timer reads.
    pub(super) fn set_rep_level(&self, rep: i32, level: i32) {
        let column = crate::persistent::key;
        let row = [
            "RepScore",
            "RepLevel",
            "BuildScore",
            "CrewScore",
            "OutlawScore",
            "SpeedScore",
            "StyleScore",
        ]
        .into_iter()
        .map(|name| {
            let value = match name {
                "RepScore" => rep,
                "RepLevel" => level,
                _ => 0,
            };
            (column(name), Value::Int(value))
        })
        .collect();
        let snapshot = self.repository.snapshot(self.account).unwrap();
        self.repository
            .apply(
                self.account,
                &Batch {
                    id: 950 + snapshot.generation,
                    expected_generation: snapshot.generation,
                    ops: vec![Op::SetTable(
                        column("RepValuesTable"),
                        Table {
                            rows: [(0, row)].into(),
                        },
                    )],
                },
                Timestamp(6),
            )
            .unwrap();
    }

    /// The committed view of the save now.
    pub(super) fn loaded(&self) -> Arc<crate::persistent::Loaded> {
        Arc::new(
            self.tables
                .view(&self.repository.snapshot(self.account).unwrap())
                .unwrap(),
        )
    }

    /// Commit one queued story request as the account worker does and
    /// return the new committed view.
    pub(super) fn commit(&self, request: &Request) -> Arc<crate::persistent::Loaded> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime
            .block_on(self.profile.story_for_test(request, Timestamp(10)))
            .unwrap_or_else(|error| panic!("{:?}: {error}", request.action))
            .loaded
    }
}

/// The (objective, active, completed) state of `ids` in `loaded`.
pub(super) fn objective_states(
    progression: &crate::progression::Content,
    loaded: &crate::persistent::Loaded,
    ids: &[u64],
) -> Vec<(u64, bool, bool)> {
    let restored = progression
        .catalog
        .restore(loaded, progression.settings)
        .unwrap();
    let main = restored
        .branch(crate::progression::Branch::Main)
        .objectives();
    ids.iter()
        .map(|id| {
            let o = main[id];
            (*id, o.active, o.completed)
        })
        .collect()
}

/// The completions among `actions`.
pub(super) fn completions(actions: &[Action]) -> Vec<u64> {
    actions
        .iter()
        .filter_map(|a| a.completed_objective())
        .collect()
}

/// The facts that enable the installed result rule of `objective` (its
/// reporter's condition): a save holding all of them lets the rule's
/// story event complete it (`Save::new`). The condition must hold when
/// every one of its facts does.
pub(super) fn enabling(story: &crate::progression::Content, objective: u64) -> Vec<Fact> {
    let rule = story
        .objective_results
        .iter()
        .find(|r| r.objective == objective)
        .unwrap_or_else(|| panic!("no installed result rule for {objective}"));
    minimal(&rule.enabled)
}

/// A smallest set of `enabled`'s facts whose holding (every other fact
/// false) makes it hold: of an `Any` of two invitations read, one, so a
/// save does not store two members of one fork.
pub(super) fn minimal(enabled: &Condition) -> Vec<Fact> {
    let holds = |facts: &[Fact]| enabled.evaluate(|f| Some(facts.contains(&f))).unwrap();
    let mut facts: Vec<Fact> = enabled
        .facts()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(holds(&facts), "{facts:?}");
    let mut i = 0;
    while i < facts.len() {
        let fact = facts.remove(i);
        if !holds(&facts) {
            facts.insert(i, fact);
            i += 1;
        }
    }
    facts
}
