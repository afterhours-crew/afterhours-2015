// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_frostbite::ebx::Fields;
use nfs_services::speedwall::Layout;

fn enumerator(name: &str) -> Value {
    Value::Enum {
        value: 0,
        name: Some(name.into()),
    }
}
/// One constructed `SpeedWallDataProperty` value.
fn property(
    name: &str,
    kind: &str,
    default: &str,
    update: &str,
    ranked: bool,
    secondary: bool,
) -> Value {
    Value::Struct(Fields(vec![
        ("StatName".into(), Value::String(name.into())),
        (
            "DataType".into(),
            enumerator(&format!("SpeedWallDataType_{kind}")),
        ),
        ("DefaultValue".into(), Value::String(default.into())),
        (
            "UpdateMethod".into(),
            enumerator(&format!("SpeedWallDataUpdateMethod_{update}")),
        ),
        ("IsRankedStat".into(), Value::Bool(ranked)),
        ("IsSecondaryRankedStat".into(), Value::Bool(secondary)),
    ]))
}
/// A circuit-like list (Time, Vehicle, Attempts, Position, REP,
/// SecondaryVehicle) or a drift-trial-like one (Score instead of Time, no
/// Position), in the installed member order.
fn wall(score: bool) -> Vec<Value> {
    let mut stats = vec![if score {
        property("Score", "Float", "0", "High", false, true)
    } else {
        property("Time", "Float", "99999999", "Low", false, true)
    }];
    stats.push(property("Vehicle", "String", "", "Set", false, false));
    stats.push(property(
        "Attempts",
        "Integer",
        "0",
        "Increment",
        false,
        false,
    ));
    if !score {
        stats.push(property(
            "Position", "Integer", "99999999", "Low", false, false,
        ));
    }
    stats.push(property("REP", "Float", "", "High", true, false));
    stats.push(property(
        "SecondaryVehicle",
        "String",
        "",
        "Set",
        false,
        false,
    ));
    stats
}

#[test]
fn speed_wall_stats_parse_methods_types_and_flags() {
    let circuit = stats(Some(&Value::Array(wall(false)))).unwrap();
    assert_eq!(circuit.len(), 6);
    assert_eq!(
        circuit[0],
        StatSpec {
            name: "Time".into(),
            kind: StatKind::Float,
            update: UpdateMethod::Low,
            default: "99999999".into(),
            ranked: false,
            secondary: true,
        }
    );
    assert_eq!(
        (circuit[2].kind, circuit[2].update),
        (StatKind::Integer, UpdateMethod::Increment)
    );
    assert_eq!(
        (
            circuit[4].name.as_str(),
            circuit[4].ranked,
            circuit[4].default.as_str()
        ),
        ("REP", true, "")
    );
    assert_eq!(Layout::from_stats(&circuit), Some(Layout::TimeRepPosition));
    let trial = stats(Some(&Value::Array(wall(true)))).unwrap();
    assert_eq!(Layout::from_stats(&trial), Some(Layout::ScoreRep));
    // Update methods no installed wall uses, and unknown names, are refused.
    for method in ["AlwaysHigh", "AlwaysLow", "Decrement", "Sometimes"] {
        let mut odd = wall(true);
        odd[0] = property("Score", "Float", "0", method, false, true);
        assert!(stats(Some(&Value::Array(odd))).is_err(), "{method}");
    }
    let mut unnamed = wall(true);
    unnamed[0] = Value::Struct(Fields(vec![("StatName".into(), Value::String("".into()))]));
    assert!(stats(Some(&Value::Array(unnamed))).is_err());
    let mut typed = wall(true);
    typed[1] = property("Vehicle", "Bytes", "", "Set", false, false);
    assert!(stats(Some(&Value::Array(typed))).is_err());
    let mut long = wall(true);
    long[1] = property(&"V".repeat(33), "String", "", "Set", false, false);
    assert!(stats(Some(&Value::Array(long))).is_err());
    // At most 16 stats; a missing list is refused.
    let many: Vec<_> = (0..17)
        .map(|i| property(&format!("S{i}"), "Integer", "0", "Set", false, false))
        .collect();
    assert!(stats(Some(&Value::Array(many))).is_err());
    let sixteen: Vec<_> = (0..16)
        .map(|i| property(&format!("S{i}"), "Integer", "0", "Set", false, false))
        .collect();
    assert_eq!(stats(Some(&Value::Array(sixteen))).unwrap().len(), 16);
    assert!(stats(None).is_err());
    // A category listed twice must list the same stats.
    let mut walls = BTreeMap::new();
    add_category(&mut walls, "SpeedWall_CircuitRace", circuit.clone()).unwrap();
    add_category(&mut walls, "SpeedWall_DriftTrial", trial.clone()).unwrap();
    add_category(&mut walls, "SpeedWall_CircuitRace", circuit.clone()).unwrap();
    assert!(add_category(&mut walls, "SpeedWall_CircuitRace", trial).is_err());
    assert_eq!(walls.len(), 2);
    assert_eq!(walls["SpeedWall_CircuitRace"], circuit);
}

/// E1288 §3.1 (`swassets.txt`): the twelve installed event and activity
/// SpeedWallAssets and the layout each stat set gives. The container also
/// lists a SpeedList wall whose stat set is none of the four; no event or
/// activity records on it.
#[test]
fn installed_speed_walls_fall_into_the_four_authored_layouts() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let walls = index.speed_wall_stats().unwrap();
    let layouts: BTreeMap<&str, Option<Layout>> = walls
        .iter()
        .map(|(category, stats)| (category.as_str(), Layout::from_stats(stats)))
        .collect();
    eprintln!("{layouts:?}");
    eprintln!("SpeedList stats: {:?}", walls.get("SpeedWall_SpeedList"));
    let expected = [
        ("SpeedWall_CircuitRace", Layout::TimeRepPosition),
        ("SpeedWall_DragRace", Layout::TimeRep),
        ("SpeedWall_DriftContest", Layout::ScoreRepPosition),
        ("SpeedWall_DriftCorner", Layout::ScoreRep),
        ("SpeedWall_DriftTrain", Layout::ScoreRep),
        ("SpeedWall_DriftTrial", Layout::ScoreRep),
        ("SpeedWall_Gymkhana", Layout::ScoreRepPosition),
        ("SpeedWall_SpeedRun", Layout::TimeRep),
        ("SpeedWall_SprintRace", Layout::TimeRep),
        ("SpeedWall_TimeAttack", Layout::TimeRepPosition),
        ("SpeedWall_TimeTrial", Layout::TimeRep),
        ("SpeedWall_Touge", Layout::ScoreRep),
    ];
    let mut wanted: BTreeMap<&str, Option<Layout>> = expected
        .iter()
        .map(|&(category, layout)| (category, Some(layout)))
        .collect();
    wanted.insert("SpeedWall_SpeedList", None);
    assert_eq!(layouts, wanted);
    // The circuit's authored defaults (Time and Position 99999999).
    let circuit = &walls["SpeedWall_CircuitRace"];
    assert!(
        circuit
            .iter()
            .any(|s| s.name == "Position" && s.default == "99999999")
    );
    // Each event wall and free-roam activity resolves its category.
    assert_eq!(
        index
            .speed_wall_category("gameplay/gamemodes/circuitrace_005")
            .unwrap(),
        "SpeedWall_CircuitRace"
    );
}
