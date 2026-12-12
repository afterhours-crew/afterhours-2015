// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::persistent;
use nfs_storage::{
    AccountId, Batch, GarageSlots, InventoryRepository, MemoryRepository, Op, Snapshot, Timestamp,
    tables::{Row, Table},
};
use serde_json::json;
pub(crate) fn content() -> Json {
    json!({"version":1,"build_sha256":BUILD,"source":{"path":"constructed-progression","sha256":"00".repeat(32)},"branches":[
        {"name":"main","objectives":[{"id":30,"active":{"all":[{"completed":20},{"negate":{"setting":"Gameplay.NFS16ConsumerBeta"}}]}}],"ints":[u64::MAX,42]},
        {"name":"intro","objectives":[{"id":20,"active":{"completed":10}},{"id":10,"active":{"constant":true}}],"ints":[]}
    ]})
}
pub(crate) fn tables() -> persistent::Catalog {
    persistent::Catalog::from_json(&table_definition()).unwrap()
}
pub(crate) fn table_definition() -> Json {
    let mut v = persistent::tests::content();
    v["tables"][0]["columns"] = json!([
        {"name":"Active","key":ACTIVE,"value_type":"int","default":"0"},
        {"name":"Completed","key":COMPLETED,"value_type":"int","default":"0"}
    ]);
    v["tables"][1]["columns"] = json!([
        {"name":"floats","key":persistent::key("floats"),"value_type":"float","default":""},
        {"name":"ints","key":INTS,"value_type":"int","default":"0"},
        {"name":"dynamicKeyFloats","key":persistent::key("dynamicKeyFloats"),"value_type":"float","default":""}
    ]);
    let stats = v["tables"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["name"] == "ProgressionStats")
        .unwrap();
    stats["columns"][0] = json!({"name":"IntroCompleted","key":persistent::key("IntroCompleted"),"value_type":"int","default":"0"});
    v
}
fn empty(repo: &dyn InventoryRepository, who: AccountId) -> Snapshot {
    repo.open(who).unwrap();
    repo.apply(
        who,
        &Batch {
            id: 1,
            expected_generation: 0,
            ops: vec![Op::SetGarage(GarageSlots::default())],
        },
        Timestamp(1),
    )
    .unwrap();
    tables()
        .ensure_loaded(repo, who, repo.snapshot(who).unwrap(), Timestamp(2))
        .unwrap()
        .0
}
pub(crate) fn local() -> (MemoryRepository, AccountId, Snapshot) {
    let repo = MemoryRepository::default();
    let who = AccountId::from_owned_config([41; 16]).unwrap();
    let snapshot = empty(&repo, who);
    (repo, who, snapshot)
}
/// A new, empty directory under the temporary directory that no other
/// caller in any process shares. Spec executors run a test body again in the
/// same process (`executes_sty_b3m_004` and `_007` beside the test itself),
/// and the clock has microsecond resolution on macOS, so a name from the
/// process id and the clock alone was shared by callers that read the clock
/// in the same microsecond: they wrote one account and the first to finish
/// deleted the other's folder. The directory is created here (never reused)
/// and is left in place when the caller panics, for inspection.
pub(crate) fn fresh_directory(prefix: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    // `create_dir`, not `create_dir_all`: an existing directory is an error.
    std::fs::create_dir(&path).unwrap();
    path
}
/// The same empty save in a real SQLite account directory under `root`, so
/// store constraints the memory repository does not model are exercised.
pub(crate) fn local_sqlite(
    root: &std::path::Path,
) -> (nfs_storage::SqliteRepository, AccountId, Snapshot) {
    let repo = nfs_storage::SqliteRepository::open_owned_directory(root).unwrap();
    let who = AccountId::from_owned_config([41; 16]).unwrap();
    let snapshot = empty(&repo, who);
    (repo, who, snapshot)
}
/// A committed view of the constructed save with `completed` objectives
/// (of [`content`]: 10 and 20 intro, 30 main) completed.
pub(crate) fn completed_view(completed: &[u64]) -> persistent::Loaded {
    let (_, _, mut snapshot) = local();
    snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows = completed
        .iter()
        .map(|&id| {
            (
                id,
                Row::from([(ACTIVE, Value::Int(0)), (COMPLETED, Value::Int(1))]),
            )
        })
        .collect();
    tables().view(&snapshot).unwrap()
}
/// A committed view whose intro objective 10 holds a float where the restore
/// reads an int (a float-typed objectives table): every `Catalog::restore`
/// of it fails.
pub(crate) fn unrestorable_view() -> persistent::Loaded {
    let mut definition = table_definition();
    definition["tables"][0]["columns"] = json!([
        {"name":"Active","key":ACTIVE,"value_type":"float","default":""},
        {"name":"Completed","key":COMPLETED,"value_type":"float","default":""}
    ]);
    let (_, _, mut snapshot) = local();
    snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows =
        BTreeMap::from([(10, Row::from([(ACTIVE, Value::Float(1f32.to_bits()))]))]);
    let loaded = persistent::Catalog::from_json(&definition)
        .unwrap()
        .view(&snapshot)
        .unwrap();
    assert!(
        Catalog::from_json(&content())
            .unwrap()
            .restore(
                &loaded,
                Settings {
                    consumer_beta: false
                }
            )
            .is_err()
    );
    loaded
}
fn restore(snapshot: &Snapshot) -> Restored {
    Catalog::from_json(&content())
        .unwrap()
        .restore(
            &tables().view(snapshot).unwrap(),
            Settings {
                consumer_beta: false,
            },
        )
        .unwrap()
}
#[test]
fn empty_save_preserves_wired_initial_flags_and_zero_values() {
    let (_, _, snapshot) = local();
    let restored = restore(&snapshot);
    assert_eq!(restored.generation(), 2);
    assert_eq!(
        restored.branch(Branch::Intro).objectives()[&10],
        Objective {
            active: true,
            completed: false
        }
    );
    for (branch, id) in [(Branch::Main, 30), (Branch::Intro, 20)] {
        assert_eq!(
            restored.branch(branch).objectives()[&id],
            Objective {
                active: false,
                completed: false
            }
        );
    }
    assert_eq!(
        restored.branch(Branch::Main).ints(),
        &BTreeMap::from([(42, 0), (u64::MAX, 0)])
    );
    assert_eq!(
        restored.branch(Branch::Main).pending(),
        &[
            Output::ValuesRestored,
            Output::StartObjective { id: 30 },
            Output::ObjectivesRestored
        ]
    );
    assert_eq!(snapshot.tables[&OBJECTIVES], Table::default());
}
#[test]
fn both_saved_flags_required_and_negative_is_false_not_nonzero() {
    let (_, _, mut snapshot) = local();
    snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows = BTreeMap::from([
        (10, Row::from([(ACTIVE, Value::Int(0))])),
        (
            20,
            Row::from([(ACTIVE, Value::Int(-1)), (COMPLETED, Value::Int(i32::MAX))]),
        ),
        (
            30,
            Row::from([(ACTIVE, Value::Int(7)), (COMPLETED, Value::Int(i32::MIN))]),
        ),
        (u64::MAX, Row::from([(ACTIVE, Value::Int(1))])),
    ]);
    let before = snapshot.clone();
    let restored = restore(&snapshot);
    assert_eq!(
        restored.branch(Branch::Intro).objectives()[&10],
        Objective {
            active: true,
            completed: false
        }
    );
    assert_eq!(
        restored.branch(Branch::Intro).objectives()[&20],
        Objective {
            active: false,
            completed: true
        }
    );
    assert_eq!(
        restored.branch(Branch::Main).objectives()[&30],
        Objective {
            active: true,
            completed: false
        }
    );
    assert_eq!(snapshot, before);
    let view = tables().view(&snapshot).unwrap();
    assert_eq!(
        view.tables()[&OBJECTIVES].rows[&10][&COMPLETED],
        Value::Int(0)
    );
    assert!(!view.has_cell(OBJECTIVES, 10, COMPLETED));
    assert!(view.has_cell(OBJECTIVES, 10, ACTIVE));
}
#[test]
fn saved_values_have_full_width_ids_and_only_present_ints_publish() {
    let (_, _, mut snapshot) = local();
    snapshot.tables.get_mut(&VALUES).unwrap().rows = BTreeMap::from([
        (u64::MAX, Row::from([(INTS, Value::Int(-789))])),
        (
            42,
            Row::from([(persistent::key("floats"), Value::Float(2.0f32.to_bits()))]),
        ),
        (99, Row::from([(INTS, Value::Int(100))])),
    ]);
    let restored = restore(&snapshot);
    assert_eq!(
        restored.branch(Branch::Main).ints(),
        &BTreeMap::from([(42, 0), (u64::MAX, -789)])
    );
    assert_eq!(
        restored.branch(Branch::Main).pending()[0],
        Output::Int {
            id: u64::MAX,
            value: -789
        }
    );
    assert_eq!(restored.branch(Branch::Main).pending().len(), 4);
}
#[test]
fn output_transfer_is_once_and_preserves_native_link_order() {
    let (_, _, snapshot) = local();
    let mut a = restore(&snapshot);
    let b = a.clone();
    let commands = a.branch_mut(Branch::Intro).take_outputs();
    assert_eq!(
        commands,
        &[
            Output::ValuesRestored,
            Output::StartObjective { id: 20 },
            Output::StartObjective { id: 10 },
            Output::ObjectivesRestored
        ]
    );
    assert!(a.branch_mut(Branch::Intro).take_outputs().is_empty());
    assert_eq!(b, restore(&snapshot));
    assert_eq!(
        a.branch(Branch::Intro).objectives(),
        b.branch(Branch::Intro).objectives()
    );
    assert!(!a.branch(Branch::Main).pending().is_empty());
}
#[test]
fn content_rejects_ambiguous_or_unbounded_static_definitions() {
    let valid = content();
    for case in 0..11 {
        let mut v = valid.clone();
        match case {
            0 => v["branches"][1]["name"] = json!("main"),
            1 => v["branches"][1]["objectives"][0]["id"] = json!(30),
            2 => v["branches"][0]["ints"] = json!([42, 42]),
            3 => v["branches"][1]["objectives"][1]["active"] = json!({"completed":999}),
            4 => v["branches"][0]["objectives"][0]["active"] = json!({"setting":"unknown"}),
            5 => v["branches"][0]["objectives"][0]["active"] = json!({"all":[]}),
            6 => v["branches"][0]["ints"] = json!(vec![1; MAX_ENTRIES + 1]),
            7 => v["branches"][0]["objectives"][0]["id"] = json!(0),
            8 => v["build_sha256"] = json!("wrong"),
            9 => v["branches"][0]["captured_values"] = json!([]),
            _ => {
                let mut expr = json!({"constant":true});
                for _ in 0..18 {
                    expr = json!({"negate":expr});
                }
                v["branches"][0]["objectives"][0]["active"] = expr;
            }
        }
        assert!(Catalog::from_json(&v).is_err(), "case{case}");
    }
}
#[test]
fn explicit_settings_affect_initial_properties_without_inventing_progress() {
    let mut v = content();
    v["branches"][0]["objectives"][0]["active"] =
        json!({"negate":{"setting":"Gameplay.NFS16ConsumerBeta"}});
    let catalog = Catalog::from_json(&v).unwrap();
    let (_, _, snapshot) = local();
    let loaded = tables().view(&snapshot).unwrap();
    for consumer_beta in [false, true] {
        let state = catalog
            .restore(&loaded, Settings { consumer_beta })
            .unwrap();
        assert_eq!(
            state.branch(Branch::Main).objectives()[&30].active,
            !consumer_beta
        );
        assert!(!state.branch(Branch::Main).objectives()[&30].completed);
    }
}
#[test]
fn dispatch_consumes_link_order_once_and_readiness_needs_both_branches() {
    let (_, _, snapshot) = local();
    let mut state = restore(&snapshot);
    let dispatched = dispatch(&mut state).unwrap();
    assert_eq!(
        dispatched[&Branch::Intro],
        Dispatched {
            values_restored: true,
            objectives_restored: true,
            ints_published: 0,
            activated: vec![10],
        }
    );
    assert!(dispatched[&Branch::Main].restored());
    assert!(dispatched[&Branch::Main].activated.is_empty());
    assert!(ready(&dispatched, false));
    assert!(ready(&dispatched, true));
    let again = dispatch(&mut state).unwrap();
    assert!(!ready(&again, false));
    assert!(!ready(&again, true));
    let mut partial = BTreeMap::from([(Branch::Main, Dispatched::default())]);
    assert!(!ready(&partial, true));
    partial.insert(
        Branch::Intro,
        Dispatched {
            values_restored: true,
            objectives_restored: true,
            ..Default::default()
        },
    );
    assert!(ready(&partial, true));
    assert!(!ready(&partial, false));
}
pub(crate) fn combined() -> Json {
    json!({"format":FORMAT,"version":VERSION,"build_sha256":BUILD,
        "sources":[{"path":"redacted","sha256":"00".repeat(32)}],
        "restoration":content(),"entities":entities::tests::construction_json(),
        "settings":{"consumer_beta":false,"enable_speed_lists":false}})
}
#[test]
fn combined_content_checks_objective_roles_against_the_restoration_catalog() {
    let valid = combined();
    let loaded = Content::from_json(&valid).unwrap();
    assert!(!loaded.speed_list_bypass);
    assert!(!loaded.settings.consumer_beta);
    for case in 0..5 {
        let mut v = valid.clone();
        match case {
            0 => v["entities"]["branches"][0]["roles"][2] = json!({"kind":"objective","id":31}),
            1 => v["settings"]["enable_speed_lists"] = json!(1),
            2 => v["sources"] = json!([]),
            3 => v["version"] = json!(1),
            _ => v["restoration"]["branches"][1]["objectives"][1]["id"] = json!(11),
        }
        assert!(Content::from_json(&v).is_err(), "case{case}");
    }
}
#[test]
fn independent_account_restore_and_reconnect_use_current_committed_generation() {
    let (repo, who, mut snapshot) = local();
    let other = AccountId::from_owned_config([42; 16]).unwrap();
    let other_snapshot = empty(&repo, other);
    let table = Table {
        rows: BTreeMap::from([(
            10,
            Row::from([(ACTIVE, Value::Int(1)), (COMPLETED, Value::Int(1))]),
        )]),
    };
    repo.apply(
        who,
        &Batch {
            id: 2,
            expected_generation: snapshot.generation,
            ops: vec![Op::SetTable(OBJECTIVES, table)],
        },
        Timestamp(3),
    )
    .unwrap();
    snapshot = repo.snapshot(who).unwrap();
    assert!(restore(&snapshot).branch(Branch::Intro).objectives()[&10].completed);
    assert!(!restore(&other_snapshot).branch(Branch::Intro).objectives()[&10].completed);
    assert_eq!(restore(&snapshot), restore(&repo.snapshot(who).unwrap()));
    assert_eq!(restore(&snapshot).generation(), 3);
}

// Spec: PRO-SAVE-001 (partly: completed prologue objectives restore without a client or a saved Civic)
#[test]
fn post_intro_rows_restore_as_intro_complete_with_the_activated_main_objective() {
    let catalog = Catalog::from_json(&content()).unwrap();
    let settings = Settings {
        consumer_beta: false,
    };
    let rows = catalog.post_intro(settings);
    assert_eq!(
        rows,
        [(10, false, true), (20, false, true), (30, true, false)].map(|(id, active, completed)| {
            ObjectiveRow {
                id,
                active,
                completed,
            }
        })
    );
    // The main objective gated on the consumer-beta setting stays unwritten
    // when that setting blocks it.
    assert_eq!(
        catalog
            .post_intro(Settings {
                consumer_beta: true
            })
            .len(),
        2
    );
    let (_, _, mut snapshot) = local();
    snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows = rows
        .iter()
        .map(|row| {
            (
                row.id,
                Row::from([
                    (ACTIVE, Value::Int(row.active.into())),
                    (COMPLETED, Value::Int(row.completed.into())),
                ]),
            )
        })
        .collect();
    let mut restored = restore(&snapshot);
    for id in [10, 20] {
        assert_eq!(
            restored.branch(Branch::Intro).objectives()[&id],
            Objective {
                active: false,
                completed: true
            }
        );
    }
    assert_eq!(
        restored.branch(Branch::Main).objectives()[&30],
        Objective {
            active: true,
            completed: false
        }
    );
    let dispatched = dispatch(&mut restored).unwrap();
    assert!(dispatched[&Branch::Intro].activated.is_empty());
    assert_eq!(dispatched[&Branch::Main].activated, [30]);
    assert!(ready(&dispatched, false));
}
#[test]
fn debug_hides_are_bounded_and_kept_in_installed_order() {
    let content = Content::from_json(&combined()).unwrap();
    assert!(content.debug_hides.is_empty());
    let hides = vec![(2, 9), (1, 4), (2, 3)];
    assert_eq!(
        content
            .clone()
            .with_debug_hides(hides.clone())
            .unwrap()
            .debug_hides,
        hides
    );
    assert!(
        content
            .with_debug_hides(vec![(1, 0); super::MAX_DEBUG_HIDES + 1])
            .is_err()
    );
}

/// Store objective `id`'s committed state in `snapshot` (tests outside
/// this module that need a story position without its whole chain).
pub(crate) fn store_objective(snapshot: &mut Snapshot, id: u64, active: bool, completed: bool) {
    snapshot.tables.get_mut(&OBJECTIVES).unwrap().rows.insert(
        id,
        Row::from([
            (ACTIVE, nfs_storage::tables::Value::Int(i32::from(active))),
            (
                COMPLETED,
                nfs_storage::tables::Value::Int(i32::from(completed)),
            ),
        ]),
    );
}

/// A gated delay (installed outlaw01 `FMVGate`) times its objective only
/// while the gate is open: the objective active and the opener completed.
/// Until the opener completes the timer never arms; once it does, the
/// delay runs its full duration from that generation.
#[test]
fn a_gated_delay_runs_only_once_its_opener_is_completed() {
    use nfs_content::progression::delays::{Delay, GatedDelay};
    // The fixture's one main objective (30) is the gated one; validation
    // refuses a plain-delayed objective, an unknown or non-main opener and
    // the objective as its own opener.
    let (objective, opener) = (30, 20);
    let gated = GatedDelay {
        objective,
        opener,
        duration: std::time::Duration::from_secs(180),
    };
    let content = Content::from_json(&combined()).unwrap();
    let delayed = content
        .clone()
        .with_objective_delays(vec![Delay {
            objective,
            duration: std::time::Duration::from_secs(5),
        }])
        .unwrap();
    assert!(delayed.with_gated_delays(vec![gated]).is_err());
    for opener in [u64::MAX, 20, 30] {
        let bad = GatedDelay { opener, ..gated };
        assert!(content.clone().with_gated_delays(vec![bad]).is_err());
    }
    let mut content = content;
    content.gated_delays = vec![gated];
    assert_eq!(
        content
            .timer_definitions()
            .iter()
            .map(|d| (d.objective, d.duration.as_secs()))
            .collect::<Vec<_>>(),
        [(objective, 180)]
    );
    let state = |opener_completed: bool| {
        move |id: u64| {
            Some(Objective {
                active: id == objective,
                completed: id == opener && opener_completed,
            })
        }
    };
    let definitions = content.timer_definitions();
    let mut timers = timers::State::default();
    let mut due = |generation, now, done| {
        timers
            .advance(
                &definitions,
                generation,
                now,
                |id| content.timer_objective(id, state(done)),
                4,
            )
            .unwrap()
    };
    // The gate stays shut: 1,000 s after activation the timer has not run.
    assert!(due(1, 0, false).is_empty());
    assert!(due(1, 1_000_000, false).is_empty());
    // The opener completes (a new generation): due 180 s from then.
    assert!(due(2, 1_100_000, true).is_empty());
    assert!(due(2, 1_279_999, true).is_empty());
    assert_eq!(due(2, 1_280_000, true), [objective]);
}

// Spec: STY-OBJ-002
#[test]
fn executes_sty_obj_002() {
    crate::feature_steps::example(
        include_str!("../../../../specs/story/objectives-and-timed-steps.feature"),
        "STY-OBJ-002",
        &[
            "Given a timed objective is active while its prerequisite is incomplete",
            "When that prerequisite completes",
            "Then the objective runs its full delay starting when the gate opens",
        ],
        a_gated_delay_runs_only_once_its_opener_is_completed,
    );
}
