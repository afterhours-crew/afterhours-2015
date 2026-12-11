// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::Options;
use std::path::Path;

/// build02 `Obj01 Delay` (#132), `Obj01 Msg 1` (#142), `Obj01a Upgrade car
/// HP` (#136) and `Obj01b Circuit Race` (#141).
const OBJ01_DELAY: u64 = 2_630_848_869_652_559_346;
const OBJ01_MSG_1: u64 = 2_496_260_803_692_612_195;
const OBJ01A_UPGRADE: u64 = 2_587_509_134_257_251_117;
const OBJ01B_RACE: u64 = 2_646_352_708_348_953_195;

/// Installed build02: `Obj01 Msg 1` and `Obj01a Upgrade car HP` each
/// complete on a CompareInt (B = 350) of the car's maximum power (#86,
/// #88); the 120 s timer and the race objective have no power comparison.
// Spec: STY-B02-001
#[test]
fn installed_build02_power_objectives_compare_max_hp_with_350() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    assert_eq!(
        index
            .objective_power_gates(&BTreeSet::from([OBJ01_MSG_1, OBJ01A_UPGRADE]))
            .unwrap(),
        [
            PowerGate {
                objective: OBJ01_MSG_1,
                power: 350,
            },
            PowerGate {
                objective: OBJ01A_UPGRADE,
                power: 350,
            },
        ]
    );
    for other in [OBJ01_DELAY, OBJ01B_RACE] {
        assert!(
            index
                .objective_power_gates(&BTreeSet::from([other]))
                .is_err(),
            "{other}"
        );
    }
}

mod constructed {
    use super::*;
    use crate::graph::tests::{Memory, edge, local};
    use nfs_frostbite::ebx::Fields;

    const STABLE: u32 = 77;
    fn en(name: &str) -> Value {
        Value::Enum {
            value: 0,
            name: Some(name.into()),
        }
    }
    fn event_row(from: usize, output: u32, to: usize, input: u32) -> Value {
        Value::Struct(Fields(vec![
            ("Source".into(), local(from)),
            ("Target".into(), local(to)),
            (
                "SourceEvent".into(),
                Value::Struct(Fields(vec![("Id".into(), Value::UInt32(output))])),
            ),
            (
                "TargetEvent".into(),
                Value::Struct(Fields(vec![("Id".into(), Value::UInt32(input))])),
            ),
            ("TargetType".into(), en("EventConnectionTargetType_Server")),
        ]))
    }
    fn put(m: &mut Memory, i: usize, name: &str, fields: &[(&str, Value)]) {
        let mut f = fields.to_vec();
        f.push(("Realm", en("Realm_Server")));
        m.put("a", i, name, &f);
    }

    /// The installed shape of `Obj01 Msg 1` (objective 1, stable id 101):
    /// CompareInt 3 (B = 350) completes it on A>=B; its A is PropertyGate
    /// 4's Int output; the gate's Int input is VehicleStatsProvider 6's
    /// current maximum power; CompareBool 5 opens the gate on the IsActive
    /// of objective `opener_of` (1: its own activation; 7: another
    /// objective's, stable id 202).
    fn graph(opener_of: usize) -> Memory {
        let mut m = Memory::default();
        let props = vec![
            edge(local(4), INT_OUT, local(3), A),
            edge(local(6), CURRENT, local(4), INT_IN),
            edge(local(opener_of), c::ACTIVE, local(5), c::BOOL),
        ];
        let events = vec![
            event_row(3, AT_LEAST, 1, COMPLETE),
            event_row(5, c::TRUE, 4, c::OPEN),
        ];
        let links = vec![
            edge(local(1), STABLE, local(2), 0),
            edge(local(7), STABLE, local(8), 0),
        ];
        m.put(
            "a",
            0,
            "LogicPrefabBlueprint",
            &[
                ("Objects", Value::Array((1..=8).map(local).collect())),
                ("PropertyConnections", Value::Array(props)),
                ("LinkConnections", Value::Array(links)),
                ("EventConnections", Value::Array(events)),
            ],
        );
        for (objective, stable, id) in [(1, 2, 101u64), (7, 8, 202)] {
            put(&mut m, objective, OBJECTIVE, &[]);
            put(
                &mut m,
                stable,
                "StableUniqueIdEntityData",
                &[("StableUniqueId64", Value::UInt64(id))],
            );
        }
        put(
            &mut m,
            3,
            "CompareIntEntityData",
            &[
                ("A", Value::Int32(0)),
                ("B", Value::Int32(350)),
                ("TriggerOnPropertyChange", Value::Bool(true)),
                ("TriggerOnStart", Value::Bool(false)),
            ],
        );
        put(
            &mut m,
            4,
            "PropertyGateEntityData",
            &[
                ("Default", Value::Bool(false)),
                ("WritePropertyOnOpenGate", Value::Bool(true)),
            ],
        );
        put(
            &mut m,
            5,
            "CompareBoolEntityData",
            &[
                ("Bool", Value::Bool(false)),
                ("TriggerOnPropertyChange", Value::Bool(true)),
                ("TriggerOnStart", Value::Bool(false)),
                ("AlwaysSend", Value::Bool(false)),
            ],
        );
        put(&mut m, 6, "VehicleStatsProviderEntityData", &[]);
        m
    }
    fn read(m: &mut Memory) -> Result<Vec<PowerGate>, Error> {
        let mut g = Graph::new(m);
        let nodes = g.read(Site::root("a"))?;
        power_gated(&mut g, &nodes, STABLE, &BTreeSet::from([101])).map(|(gates, _)| gates)
    }

    /// The constructed installed shape reads as a gate at 350; a gate opened
    /// by ANOTHER objective's activation is refused: the comparison would
    /// then complete the objective whenever that other objective turns
    /// active, which is not the build02 rule (READ g2-build02: CompareBool
    /// #82 reads #142's own IsActive).
    // Spec: STY-B02-001
    #[test]
    fn a_build02_power_gate_opened_by_another_objective_s_activation_is_refused() {
        assert_eq!(
            read(&mut graph(1)).unwrap(),
            [PowerGate {
                objective: 101,
                power: 350
            }]
        );
        let refused = read(&mut graph(7)).unwrap_err();
        assert!(
            format!("{refused:?}").contains("power gate activation objective"),
            "{refused:?}"
        );
    }
}
