// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::messages::{Catalog, Managers, Message};
use serde_json::json;

/// The constructed invitations of the gates below, on the normal manager.
pub(crate) const INVITE: u32 = 71;
pub(crate) const OTHER: u32 = 72;
/// The constructed main objective the gates watch (active once intro
/// objective 20 completed).
pub(crate) const OBJECTIVE: u64 = 30;
/// Field 3: And(read INVITE, OBJECTIVE active), the `gameplay/syncedand`
/// shape with one sender; field 5: And(Or(read INVITE, read OTHER),
/// OBJECTIVE active), the shape with several senders; field 6: a Bool role
/// whose input is not committed state (no condition).
pub(crate) const GATE: usize = 3;
pub(crate) const EITHER: usize = 5;
pub(crate) const UNMODELLED: usize = 6;

pub(crate) fn node(field: usize) -> nfs_content::progression::entities::Identity {
    nfs_content::progression::entities::Identity {
        asset: "constructed/gate".into(),
        index: 1,
        instances: vec![("constructed/main".into(), field)],
    }
}

/// The combined progression content with three Bool roles on the main
/// ghost: two modelled gates and one unmodelled role.
pub(crate) fn gated() -> serde_json::Value {
    let read = |hash: u32| json!({"Fact":{"MessageRead":{"hash":hash,"manager":3}}});
    let active = json!({"Fact":{"Active":OBJECTIVE}});
    let mut v = crate::progression::tests::combined();
    let serializers = v["entities"]["content"]["profiles"][0]["serializers"]
        .as_array_mut()
        .unwrap();
    serializers.extend([json!("bool_property"), json!("bool_property")]);
    let roles = v["entities"]["branches"][0]["roles"]
        .as_array_mut()
        .unwrap();
    // The channel on the constructed session's startup scene (909).
    roles[1]["scene_content_key"] = json!(909);
    roles[GATE] = json!({"kind":"bool","node":node(GATE),
        "condition":{"ops":[read(INVITE), active.clone(), {"All":[0,1]}]}});
    roles.push(json!({"kind":"bool","node":node(EITHER),
        "condition":{"ops":[read(INVITE), read(OTHER), {"Any":[0,1]}, active, {"All":[2,3]}]}}));
    roles.push(json!({"kind":"bool","node":node(UNMODELLED)}));
    v
}

/// The two invitations, persisted, on managers 3 (normal) and 4.
pub(crate) fn messages() -> crate::messages::Content {
    crate::messages::Content {
        catalog: Catalog::new(
            3,
            [(INVITE, 10), (OTHER, 11)]
                .into_iter()
                .map(|(hash, flat)| {
                    (
                        (format!("constructed/{hash}"), 0),
                        Message {
                            name: format!("constructed/{hash}"),
                            hash,
                            flat,
                            persisted: true,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
        managers: Managers {
            scene_key: 909,
            normal: 3,
            underground: 4,
        },
        licensed: vec![],
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: vec![],
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
    }
}

/// The persistent tables with readable message rows.
pub(crate) fn tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        if table["name"] == "StaticMessage" || table["name"] == "UgStaticMessages" {
            let column = if table["name"] == "StaticMessage" {
                "Asset"
            } else {
                "MessageHash"
            };
            table["columns"] = json!([
                {"name":column,"key":crate::persistent::key(column),"value_type":"int","default":"0"},
                {"name":"Read","key":crate::persistent::key("Read"),"value_type":"int","default":"0"}
            ]);
        }
    }
    crate::persistent::Catalog::from_json(&definition).unwrap()
}

#[test]
fn modelled_fields_need_their_message_state_and_unmodelled_ones_have_no_value() {
    let (_, _, snapshot) = crate::progression::tests::local();
    let loaded = tables().view(&snapshot).unwrap();
    let content = Content::from_json(&gated()).unwrap();
    // No message content: a read flag cannot be answered, so both gates are
    // unavailable (false), never silently unread.
    let without = content.synced_bools(&loaded).unwrap();
    assert_eq!(
        without.values,
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
    assert_eq!(without.unavailable, [GATE, EITHER]);
    // With the managers: nothing read, the objective inactive: false.
    let with = content.with_messages(messages());
    let values = with.synced_bools(&loaded).unwrap();
    assert_eq!(
        values.values,
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
    assert!(values.unavailable.is_empty());
    // A message the catalog does not know is unavailable, not unread.
    let mut unknown = messages();
    unknown.catalog = Catalog::new(3, vec![]).unwrap();
    let values = Content::from_json(&gated())
        .unwrap()
        .with_messages(unknown)
        .synced_bools(&loaded)
        .unwrap();
    assert_eq!(values.unavailable, [GATE, EITHER]);
    // A construction without modelled Bools evaluates nothing.
    let plain = Content::from_json(&crate::progression::tests::combined()).unwrap();
    assert_eq!(plain.synced_bools(&loaded).unwrap(), SyncedBools::default());
}

#[test]
fn a_condition_reading_an_unknown_objective_is_refused_with_the_content() {
    let mut v = gated();
    v["entities"]["branches"][0]["roles"][GATE]["condition"]["ops"][1] =
        json!({"Fact":{"Active":999}});
    assert!(Content::from_json(&v).is_err());
}

/// Build 03 after invitation 309 in the constructed save (r37
/// build03-map-official.json and build03-map-graph.json): [`GATE`] stands
/// for field 177 (the invitation read AND the combined objective active),
/// [`TOUGE`] for 179 and [`SPRINT`] for 180, each the same gate AND NOT that
/// leg's saved positive integer, in the installed operand order. Both
/// integers belong to the main branch's restoration ([`TOUGE_LEG`] 42 and
/// [`SPRINT_LEG`] `u64::MAX` of `progression::tests::content`).
pub(crate) const TOUGE: usize = 7;
pub(crate) const SPRINT: usize = 8;
pub(crate) const TOUGE_LEG: u64 = 42;
pub(crate) const SPRINT_LEG: u64 = u64::MAX;

pub(crate) fn race_legs() -> serde_json::Value {
    let leg = |int: u64| {
        json!({"ops":[{"Fact":{"Active":OBJECTIVE}},
            {"Fact":{"MessageRead":{"hash":INVITE,"manager":3}}}, {"All":[0,1]},
            {"Fact":{"PositiveInt":int}}, {"Not":3}, {"All":[2,4]}]})
    };
    let mut v = gated();
    v["entities"]["content"]["profiles"][0]["serializers"]
        .as_array_mut()
        .unwrap()
        .extend([json!("bool_property"), json!("bool_property")]);
    let roles = v["entities"]["branches"][0]["roles"]
        .as_array_mut()
        .unwrap();
    // Only the three Build 03 fields read the 309 analogue: the other gate
    // reads the second invitation alone.
    roles[EITHER]["condition"] = json!({"ops":[
        {"Fact":{"MessageRead":{"hash":OTHER,"manager":3}}}, {"Fact":{"Active":OBJECTIVE}}, {"All":[0,1]}]});
    roles.push(json!({"kind":"bool","node":node(TOUGE),"condition":leg(TOUGE_LEG)}));
    roles.push(json!({"kind":"bool","node":node(SPRINT),"condition":leg(SPRINT_LEG)}));
    v
}

/// One committed account state: the combined objective (`None`: no row,
/// `Some(true)` active, `Some(false)` completed), the invitation's read and
/// each leg's saved integer (`None`: no row).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LegState {
    pub objective: Option<bool>,
    pub read: bool,
    pub touge: Option<i32>,
    pub sprint: Option<i32>,
}

impl LegState {
    pub(crate) fn apply(self, snapshot: &mut nfs_storage::Snapshot) {
        use nfs_storage::tables::{Row, Value};
        let objectives = snapshot.tables.get_mut(&OBJECTIVES).unwrap();
        objectives.rows.remove(&OBJECTIVE);
        if let Some(active) = self.objective {
            objectives.rows.insert(
                OBJECTIVE,
                Row::from([
                    (ACTIVE, Value::Int(i32::from(active))),
                    (COMPLETED, Value::Int(i32::from(!active))),
                ]),
            );
        }
        save_legs(snapshot, self.touge, self.sprint);
        let messages = snapshot
            .tables
            .entry(crate::persistent::key("StaticMessage"))
            .or_default();
        messages.rows.insert(
            1,
            Row::from([
                (crate::persistent::key("Asset"), Value::Int(INVITE as i32)),
                (
                    crate::persistent::key("Read"),
                    Value::Int(i32::from(self.read)),
                ),
            ]),
        );
    }
}

/// Each leg's saved integer in `snapshot` (`None`: no row); the batch op
/// that commits them.
pub(crate) fn save_legs(
    snapshot: &mut nfs_storage::Snapshot,
    touge: Option<i32>,
    sprint: Option<i32>,
) -> nfs_storage::Op {
    use nfs_storage::tables::{Row, Value};
    let values = snapshot.tables.get_mut(&VALUES).unwrap();
    for (id, value) in [(TOUGE_LEG, touge), (SPRINT_LEG, sprint)] {
        values.rows.remove(&id);
        if let Some(value) = value {
            values
                .rows
                .insert(id, Row::from([(INTS, Value::Int(value))]));
        }
    }
    nfs_storage::Op::SetTable(VALUES, values.clone())
}

/// [`GATE`], [`TOUGE`] and [`SPRINT`] in `state`, from the memory store.
fn flags(content: &Content, state: LegState) -> [bool; 3] {
    let (_, _, mut snapshot) = crate::progression::tests::local();
    state.apply(&mut snapshot);
    let values = content
        .synced_bools(&tables().view(&snapshot).unwrap())
        .unwrap();
    assert!(values.unavailable.is_empty(), "{state:?}: {values:?}");
    [GATE, TOUGE, SPRINT].map(|field| values.values[&field])
}

const fn after_309(touge: Option<i32>, sprint: Option<i32>) -> LegState {
    LegState {
        objective: Some(true),
        read: true,
        touge,
        sprint,
    }
}

/// The official sequence (r37 build03-map-official.json, entity 274): before
/// the 309 read nothing; 164 ms after it 177, 179 and 180 turn on; Sprint
/// 037's win turns off only 180; Touge 010's win only 179; the combined
/// objective's completion 904 ms later turns off 177.
// Spec: STY-B3M-001
// Spec: STY-B3M-002
// Spec: STY-B3M-003
#[test]
fn race_leg_flags_follow_the_four_official_map_changes() {
    let content = Content::from_json(&race_legs())
        .unwrap()
        .with_messages(messages());
    let steps = [
        LegState {
            read: false,
            ..after_309(None, None)
        },
        after_309(None, None),
        after_309(None, Some(1)),
        after_309(Some(1), Some(1)),
        LegState {
            objective: Some(false),
            ..after_309(Some(1), Some(1))
        },
    ];
    let seen: Vec<[bool; 3]> = steps.iter().map(|&s| flags(&content, s)).collect();
    assert_eq!(seen[0], [false; 3]);
    // The fields each official update changes, in order.
    let changes: Vec<Vec<(usize, bool)>> = seen
        .windows(2)
        .map(|w| {
            [GATE, TOUGE, SPRINT]
                .into_iter()
                .zip(w[0].into_iter().zip(w[1]))
                .filter(|(_, (a, b))| a != b)
                .map(|(field, (_, b))| (field, b))
                .collect()
        })
        .collect();
    assert_eq!(
        changes,
        [
            vec![(GATE, true), (TOUGE, true), (SPRINT, true)],
            vec![(SPRINT, false)],
            vec![(TOUGE, false)],
            vec![(GATE, false)],
        ]
    );
    // The reverse order: Touge 010 first turns off only 179.
    assert_eq!(
        flags(&content, after_309(Some(1), None)),
        [true, false, true]
    );
    assert_eq!(
        flags(&content, after_309(Some(1), Some(1))),
        [true, false, false]
    );
}

/// A leg's flag reads only a positive saved integer as won: no row, zero
/// and negative values leave it on; an unread invitation or an inactive,
/// completed or absent objective closes all three.
// Spec: STY-B3M-004 (partly: the evaluated values; the game's view is in the constructed session tests)
#[test]
fn race_leg_flag_closes_only_on_a_positive_saved_value() {
    let content = Content::from_json(&race_legs())
        .unwrap()
        .with_messages(messages());
    for value in [None, Some(0), Some(-1), Some(i32::MIN)] {
        assert_eq!(
            flags(&content, after_309(value, value)),
            [true; 3],
            "{value:?}"
        );
    }
    for value in [1, 2, i32::MAX] {
        assert_eq!(
            flags(&content, after_309(Some(value), Some(0))),
            [true, false, true]
        );
        assert_eq!(
            flags(&content, after_309(Some(-1), Some(value))),
            [true, true, false]
        );
    }
    for objective in [None, Some(false)] {
        let state = LegState {
            objective,
            ..after_309(None, None)
        };
        assert_eq!(flags(&content, state), [false; 3], "{objective:?}");
    }
    let unread = LegState {
        read: false,
        ..after_309(Some(0), None)
    };
    assert_eq!(flags(&content, unread), [false; 3]);
}

/// Every state above, committed to a SQLite account and read back from a
/// reopened store, gives the same flags as the memory store, in either
/// completion order.
// Spec: STY-B3M-005
#[test]
fn race_leg_flags_are_restored_from_a_reopened_save() {
    let root = std::env::temp_dir().join(format!(
        "afterhours-race-legs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let content = Content::from_json(&race_legs())
        .unwrap()
        .with_messages(messages());
    let (repo, who, _) = crate::progression::tests::local_sqlite(&root);
    let mut states = vec![];
    for objective in [None, Some(true), Some(false)] {
        for read in [false, true] {
            for touge in [None, Some(0), Some(-1), Some(1)] {
                for sprint in [None, Some(0), Some(-1), Some(1)] {
                    states.push(LegState {
                        objective,
                        read,
                        touge,
                        sprint,
                    });
                }
            }
        }
    }
    for (n, state) in states.into_iter().enumerate() {
        let mut next = nfs_storage::InventoryRepository::snapshot(&repo, who).unwrap();
        state.apply(&mut next);
        let ops = [OBJECTIVES, VALUES, crate::persistent::key("StaticMessage")]
            .map(|table| nfs_storage::Op::SetTable(table, next.tables[&table].clone()))
            .to_vec();
        nfs_storage::InventoryRepository::apply(
            &repo,
            who,
            &nfs_storage::Batch {
                id: 10_000 + n as u64,
                expected_generation: next.generation,
                ops,
            },
            nfs_storage::Timestamp(10_000 + n as u64),
        )
        .unwrap();
        let reopened = nfs_storage::SqliteRepository::open_existing_directory(&root).unwrap();
        let saved = nfs_storage::InventoryRepository::snapshot(&reopened, who).unwrap();
        let values = content
            .synced_bools(&tables().view(&saved).unwrap())
            .unwrap();
        assert!(values.unavailable.is_empty());
        let got = [GATE, TOUGE, SPRINT].map(|field| values.values[&field]);
        assert_eq!(got, flags(&content, state), "{state:?}");
        let open = state.objective == Some(true) && state.read;
        let won = |v: Option<i32>| v.unwrap_or(0) > 0;
        assert_eq!(
            got,
            [open, open && !won(state.touge), open && !won(state.sprint)]
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// An integer without a restoration owner (an unknown ID, or an objective's
/// ID) is refused with the content; the reader without the restoration
/// refuses every integer; a table without integer conditions still loads.
// Spec: STY-B3M-006
#[test]
fn race_leg_integer_without_its_restoration_owner_is_refused() {
    let path = format!("/entities/branches/0/roles/{TOUGE}/condition/ops/3/Fact/PositiveInt");
    for id in [99, OBJECTIVE, 20] {
        let mut v = race_legs();
        *v.pointer_mut(&path).unwrap() = json!(id);
        assert!(Content::from_json(&v).is_err(), "{id}");
    }
    assert!(Content::from_json(&race_legs()).is_ok());
    assert!(
        nfs_content::progression::entities::Construction::from_json(&race_legs()["entities"])
            .is_err()
    );
    nfs_content::progression::entities::Construction::from_json(&gated()["entities"]).unwrap();
    let old = Content::from_json(&gated())
        .unwrap()
        .with_messages(messages());
    let (_, _, mut snapshot) = crate::progression::tests::local();
    after_309(None, None).apply(&mut snapshot);
    let values = old
        .synced_bools(&tables().view(&snapshot).unwrap())
        .unwrap();
    assert_eq!(values.values.get(&GATE), Some(&true));
    assert!(!values.values.contains_key(&TOUGE) && !values.values.contains_key(&SPRINT));
}

fn build03_race_markers() -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/story/build-03-race-markers.feature"
    ))
}

// Executes: STY-B3M-004
// Spec: STY-B3M-004
#[test]
fn executes_sty_b3m_004() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-004",
        &[
            "Given the driver has read Amy's invitation to the two races and the combined objective is active",
            "When a race's saved result is missing, zero or negative",
            "Then that race's switch stays true",
            "When that race's saved result is positive",
            "Then that race's switch is false",
        ],
        || {
            race_leg_flag_closes_only_on_a_positive_saved_value();
            race_leg_flags_are_restored_from_a_reopened_save();
            super::installed_tests::installed_race_leg_bools_follow_their_saved_integers_after_a_reopen();
        },
    );
}

// Executes: STY-B3M-006
// Spec: STY-B3M-006
#[test]
fn executes_sty_b3m_006() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-006",
        &[
            "Given prepared story content in which a race switch reads a saved value that no story branch restores",
            "When the server loads that content",
            "Then the server refuses the content",
        ],
        race_leg_integer_without_its_restoration_owner_is_refused,
    );
}

// Executes: STY-B3M-007
// Spec: STY-B3M-007
#[test]
fn executes_sty_b3m_007() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-007",
        &[
            "Given the supported game installation",
            "When the server prepares its story content",
            "Then the story has 18 race switches in nine pairs, each true only while its pair's invitation is read, its pair's objective is active and its own race's saved result is not positive",
        ],
        super::installed_tests::installed_race_leg_bools_follow_their_saved_integers_after_a_reopen,
    );
}
