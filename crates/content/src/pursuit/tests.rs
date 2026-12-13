// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_frostbite::ebx::Fields;

fn object(class: &str, fields: Vec<(&str, Value)>) -> Object {
    Object {
        class: class.into(),
        guid: None,
        fields: Fields(fields.into_iter().map(|(k, v)| (k.into(), v)).collect()),
    }
}
fn list(values: &[i32]) -> Value {
    Value::Array(values.iter().map(|v| Value::Int32(*v)).collect())
}
fn vector(x: f32, y: f32, z: f32) -> Value {
    Value::Struct(Fields(vec![
        ("x".into(), Value::Float32(x)),
        ("y".into(), Value::Float32(y)),
        ("z".into(), Value::Float32(z)),
    ]))
}
fn enumeration(value: i32, name: &str) -> Value {
    Value::Enum {
        value,
        name: Some(name.into()),
    }
}

/// The installed values (escapegamemode #16 and #22, copslogic #11 and #26,
/// cooldown #5, bustedtestsequence #20), as constructed objects.
fn audio() -> Object {
    object(
        "CopAudioInterfaceEntityData",
        vec![("CopAmbienceInnerRadius", Value::Float32(40.0))],
    )
}
fn fine_tracker() -> Object {
    object(
        "CopFineTrackerEntityData",
        vec![
            ("PeriodicFineTime", Value::Float32(5.0)),
            (
                "HeatLevels",
                list(&[
                    100, 500, 1500, 3000, 5000, 8000, 11000, 14000, 17000, 25000, 1000000,
                ]),
            ),
            (
                "RepPerHeat",
                list(&[
                    0, 100, 1000, 2500, 5000, 10000, 20000, 40000, 57000, 70000, 100000,
                ]),
            ),
            (
                "VisualHeatPerHeat",
                list(&[1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]),
            ),
            ("NearCopRadius", Value::Float32(15.0)),
            ("NearCopFineInfluence", Value::Float32(0.25)),
            ("FarCopRadius", Value::Float32(30.0)),
            ("FarCopFineInfluence", Value::Float32(0.1)),
        ],
    )
}
fn escalation() -> Object {
    let def = |cop: i32, ram: bool| {
        Value::Struct(Fields(vec![
            ("CopLimit".into(), Value::Int32(cop)),
            ("AvailableSlots".into(), Value::Array(vec![])),
            ("AvailableManeuvers".into(), Value::Array(vec![])),
            ("AllowRamManeuvers".into(), Value::Bool(ram)),
        ]))
    };
    object(
        "HeatEscalationEntityData",
        vec![
            ("SurrenderHeatLevelThreshold", Value::Int32(1)),
            (
                "HeatLevelDefs",
                Value::Array(vec![def(1, false), def(1, false), def(2, false)]),
            ),
        ],
    )
}
const AMOUNTS: [i32; 20] = [
    0, 500, 100, 50, 150, 50, 2500, 75, 25, 50, 75, 50, 5, 50, 300, 100, 50, 25, 0, 100,
];
fn illegal_activity() -> Object {
    let rows = Action::ALL
        .iter()
        .map(|&a| {
            let limit = match a {
                Action::IgnoredSurrender => "FL_OncePerChase",
                Action::CopSmash | Action::Racing => "FL_Timer",
                _ => "FL_None",
            };
            Value::Struct(Fields(vec![
                ("Action".into(), enumeration(a as i32, a.name())),
                ("Amount".into(), Value::Int32(AMOUNTS[a as usize])),
                ("Limiter".into(), enumeration(0, limit)),
                ("LimitTime".into(), Value::Float32(0.0)),
                ("IsPursuitTrigger".into(), Value::Bool(false)),
                (
                    "IsNoSurrender".into(),
                    Value::Bool(matches!(a, Action::IgnoredSurrender | Action::Racing)),
                ),
                ("NoSirenBlip".into(), Value::Bool(false)),
            ]))
        })
        .collect();
    object(
        "IllegalActivityTrackerEntityData",
        vec![
            ("FineDescriptors", Value::Array(rows)),
            ("ExcessiveSpeedingExtraFine", Value::Int32(20)),
            ("ClientVisUpdateTime", Value::Float32(0.8)),
            ("ServerVisDecayTime", Value::Float32(1.0)),
            ("FineRememberTime", Value::Float32(3.0)),
            ("CopHitRememberTime", Value::Float32(3.0)),
        ],
    )
}
fn heat_manager() -> Object {
    object(
        "PursuitHeatManagerEntityData",
        vec![
            ("MinHeatLevel", Value::Int32(0)),
            ("MaxHeatLevel", Value::Int32(0)),
            (
                "MaxHeatPerOutlawThreadUnlocked",
                list(&[4, 8, 8, 15, 15, 15]),
            ),
        ],
    )
}
fn cooldown() -> Object {
    let mut rows = vec![vector(1.0, 10.0, 1.0), vector(5.0, 30.0, 5.0)];
    for (x, z) in [
        (0.0, 13.714),
        (0.25, -3.43),
        (0.5, 0.0),
        (0.75, 3.43),
        (1.0, -13.7),
    ] {
        rows.push(vector(x, x, z));
    }
    object(
        "CooldownGameModeStateEntityData",
        vec![
            ("EvadeTime", Value::Array(rows)),
            ("CrashTimePenalty", Value::Float32(15.0)),
        ],
    )
}
fn result() -> Object {
    object(
        "PursuitResultControllerEntityData",
        [
            ("TimeInSummary", 6.0),
            ("TimeInFine", 6.0),
            ("TimeBeforeTickingFine", 2.0),
            ("TimeTickingFine", 3.0),
            ("TimeInDebt", 6.0),
            ("TimeBeforeTickingDebt", 2.0),
            ("TimeTickingDebt", 3.0),
        ]
        .into_iter()
        .map(|(k, v)| (k, Value::Float32(v)))
        .collect(),
    )
}
fn rules() -> Rules {
    compile(
        &fine_tracker(),
        &escalation(),
        &illegal_activity(),
        &heat_manager(),
        &cooldown(),
        &result(),
        &audio(),
    )
    .unwrap()
}

/// Official totals (creation FineSnapshot plus fine RPCs) on the rows where
/// escapegamemode field 16 changes: drag 195 (row 41422, 1), 1525 (row
/// 47197, 3); MRO ep3 3000/5000/8000 (rows 134321, 137627,
/// 141537: 4, 5, 6); MRO ep3 creation 50 (0); E1026 ep3 creation 500 (2).
// Spec: PUR-HEAT-LVL-001 (partly: asserts the content's counting function at 50, 195 and 500, not the heat a created pursuit carries; 275 is not asserted.)
// Spec: PUR-HEAT-LVL-002 (partly: asserts the content's counting function at 100 and 1510 and at other totals around the thresholds (1525, 2999, 3000, 5000, 8000), not a pursuit's heat at the other listed totals.)
#[test]
fn heat_counts_the_thresholds_the_total_fine_has_reached() {
    let r = rules();
    for (total, heat) in [
        (0, 0),
        (50, 0),
        (99, 0),
        (100, 1),
        (195, 1),
        (499, 1),
        (500, 2),
        (1510, 3),
        (1525, 3),
        (2999, 3),
        (3000, 4),
        (5000, 5),
        (8000, 6),
        (23040, 9),
        (1_000_000, 11),
        (i64::MAX, 11),
    ] {
        assert_eq!(r.heat(total), heat, "{total}");
    }
    assert_eq!(r.activation_total(), 500);
    // Activation raises field 16 to 2 in the [36] row, before the total
    // reaches 500 (drag row 41887 at 195 + 225 = 420; top-up row 41891).
    assert_eq!(r.activation_heat(), 2);
    assert_eq!(r.heat(420), 1);
}

/// Every official activation, as (total before, cause, fines in order).
// Spec: PUR-FIN-TOP-001 (partly: asserts the rules' list of activation fines, not a fine charged by a pursuit)
// Spec: PUR-FIN-TOP-002 (partly: asserts the rules' list of activation fines, not a fine charged by a pursuit)
// Spec: PUR-FIN-TOP-003 (partly: asserts the rules' list of activation fines (totals 500 and 900), not a fine charged by a pursuit)
#[test]
fn activation_tops_the_total_up_to_500_in_the_cause_order() {
    use Action::{IgnoredSurrender as Ignored, Racing};
    let r = rules();
    for (total, cause, fines) in [
        // Drag ep2 (195 + 225), drag ep3 and ep4 (their snapshots are lost:
        // only the top-up is observed), MRO ep3.
        (420, Activation::IgnoredSurrender, vec![(Ignored, 80)]),
        (215, Activation::IgnoredSurrender, vec![(Ignored, 285)]),
        (375, Activation::IgnoredSurrender, vec![(Ignored, 125)]),
        (50, Activation::IgnoredSurrender, vec![(Ignored, 450)]),
        // MRO ep1 (row 26970), Manu ep4 (row 38631), E1026 ep1, E1026 ep3
        // and MRO ep2 snapshots.
        (
            155,
            Activation::NoSurrender,
            vec![(Racing, 345), (Ignored, 0)],
        ),
        (
            50,
            Activation::NoSurrender,
            vec![(Racing, 450), (Ignored, 0)],
        ),
        (
            95,
            Activation::NoSurrender,
            vec![(Racing, 405), (Ignored, 0)],
        ),
        (
            0,
            Activation::NoSurrender,
            vec![(Racing, 500), (Ignored, 0)],
        ),
        // TT020_nar: snapshot (0, 450) + (9, 50), snapshot (0, 385) +
        // (10, 115), and RPC 0 +405 after a creation at 95 (row 154839).
        (50, Activation::Instance, vec![(Ignored, 450), (Racing, 0)]),
        (115, Activation::Instance, vec![(Ignored, 385), (Racing, 0)]),
        (95, Activation::Instance, vec![(Ignored, 405), (Racing, 0)]),
        // Never observed: a total already past 500.
        (900, Activation::IgnoredSurrender, vec![(Ignored, 0)]),
    ] {
        assert_eq!(r.activation_fines(total, cause), fines, "{total} {cause:?}");
    }
}

/// TT020_nar creation `values [5, 5, 7]` with 500 total fine (MRO rows
/// 152846, 157051); a thread cap of 4 before outlaw01 completes and 8 after
/// (Manu `values [.., .., 4]` to 316.4 s, `8` from 772.4 s).
// Spec: PUR-COOL-009 (partly: checks the 15 s duration lookup for heat 4 without starting a cooldown)
// Spec: PUR-EVT-RNG-004 (partly: asserts the clamp to 5 on a total of 500 only, from the rules function with the range handed in)
// Spec: PUR-HEAT-CAP-001 (partly: asserts the installed list read at 0 and 1 (4, 8), not a created pursuit's range for a player's completed chapters.)
// Spec: PUR-HEAT-MAX-001 (partly: asserts the content's clamp of a 23040 total to heat 4, not a running pursuit's heat after each fine, and not that the fines are still charged.)
// Spec: PUR-HEAT-VIS-001 (partly: asserts only heat 4 -> visual heat 2.)
#[test]
fn ranges_and_caps_bound_the_heat() {
    let r = rules();
    let tt020 = HeatRange::new(5, 7).unwrap();
    assert_eq!(r.clamped_heat(500, tt020), Some(5));
    assert_eq!(r.clamped_heat(100_000, tt020), Some(7));
    let free = HeatRange::new(0, r.thread_cap(0)).unwrap();
    // An instance minimum above the cap, or a negative bound, is refused
    // instead of panicking or wrapping.
    for (minimum, maximum) in [(5, 4), (-1, 4), (0, -1)] {
        assert_eq!(HeatRange::new(minimum, maximum), None);
        let range = HeatRange { minimum, maximum };
        assert_eq!(r.clamped_heat(500, range), None);
    }
    assert_eq!(r.thread_cap(0), 4);
    assert_eq!(r.thread_cap(1), 8);
    assert_eq!(r.thread_cap(99), 15);
    // Drag ep4: 22,765 RPC fines under the cap of 4 stays at heat 4, visual
    // heat 2 (owner note: "ceiling heat level 2"; cooldown 15.0 s).
    let heat = r.clamped_heat(23_040, free).unwrap();
    assert_eq!((heat, r.visual_heat(heat)), (4, 2));
    assert_eq!(r.evade_seconds(heat), Some(15.0));
}

/// Official cooldowns from the last [47,48,50] to code 3: 10.0 s at heat 2,
/// 15.0 s at 3, 20.0-20.1 s at 5 and 6.
// Spec: PUR-HEAT-VIS-001 (partly: asserts the cooldown length the visual heat gives at heat 2, 3, 5 and 6, not the visual heat; heat 4 is not asserted.)
// Spec: PUR-HEAT-VIS-002 (partly: asserts the cooldown length at heat 0 and 9 only, not the visual heat; heat 1, 7, 8 and 10 are not asserted.)
// Spec: PUR-COOL-009 (partly: checks duration lookups at heats 2, 3, 5 and 6; heat 4 and starting the cooldown are not exercised)
#[test]
fn evade_time_follows_visual_heat() {
    let r = rules();
    for (heat, seconds) in [
        (0, 10.0),
        (2, 10.0),
        (3, 15.0),
        (5, 20.0),
        (6, 20.0),
        (9, 30.0),
    ] {
        assert_eq!(r.evade_seconds(heat), Some(seconds), "heat {heat}");
    }
    let empty = Curve { points: Vec::new() };
    assert_eq!(empty.evaluate(1.0), None);
    assert_eq!(r.rep(3), 2500);
    assert_eq!(r.rep(42), 100000);
}

/// The wire fine type is the FineableAction value: snapshot entries (9, 1,
/// 50) Speeding, (11, 1, 50) ObeyingSpeedLimit, (10, 1, 95) ExcessiveSpeeding
/// 75 + 20; type 18 is the 5 s periodic fine of amount 0.
#[test]
fn fine_types_are_the_fineable_actions() {
    let r = rules();
    assert_eq!(Action::from_wire(9), Some(Action::Speeding));
    assert_eq!(r.fine(Action::Speeding).amount, 50);
    assert_eq!(r.fine(Action::ObeyingSpeedLimit).amount, 50);
    assert_eq!(
        r.fine(Action::ExcessiveSpeeding).amount + r.tracker.excessive_speeding_extra_fine,
        95
    );
    assert_eq!(r.fine(Action::RoadblockSmash).amount, 300);
    assert_eq!(Action::from_wire(18), Some(Action::Periodic));
    assert_eq!(r.fine(Action::Periodic).amount, 0);
    assert_eq!(r.periodic_fine_time, 5.0);
    assert_eq!(r.fine(Action::IgnoredSurrender).limit, Limit::OncePerChase);
    assert_eq!(Action::from_wire(20), None);
}

#[test]
fn malformed_tables_refuse() {
    let check = |f: &dyn Fn(&mut [Object; 6])| {
        let mut o = [
            fine_tracker(),
            escalation(),
            illegal_activity(),
            heat_manager(),
            cooldown(),
            result(),
        ];
        f(&mut o);
        compile(&o[0], &o[1], &o[2], &o[3], &o[4], &o[5], &audio()).is_err()
    };
    let set = |o: &mut Object, name: &str, value: Value| {
        o.fields.0.iter_mut().find(|(k, _)| k == name).unwrap().1 = value;
    };
    // Thresholds out of order, tables of different lengths.
    assert!(check(&|o| set(
        &mut o[0],
        "HeatLevels",
        list(&[
            100, 50, 1500, 3000, 5000, 8000, 11000, 14000, 17000, 25000, 1000000
        ])
    )));
    assert!(check(&|o| set(&mut o[0], "RepPerHeat", list(&[0, 100]))));
    assert!(check(&|o| set(
        &mut o[0],
        "PeriodicFineTime",
        Value::Float32(f32::NAN)
    )));
    // A fine table out of enum order or short.
    assert!(check(&|o| {
        let Value::Array(rows) = &mut o[2].fields.0[0].1 else {
            panic!()
        };
        rows.swap(0, 1);
    }));
    assert!(check(&|o| {
        let Value::Array(rows) = &mut o[2].fields.0[0].1 else {
            panic!()
        };
        rows.pop();
    }));
    // Caps that fall, a non-identity easing table, a wrong class.
    assert!(check(&|o| set(
        &mut o[3],
        "MaxHeatPerOutlawThreadUnlocked",
        list(&[8, 4])
    )));
    assert!(check(&|o| {
        let Value::Array(rows) = &mut o[4].fields.0[0].1 else {
            panic!()
        };
        rows[3] = vector(0.25, 0.5, 0.0);
    }));
    assert!(check(&|o| o[5].class = "CopFineTrackerEntityData".into()));
    assert!(!check(&|_| ()));
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it).
// Spec: PUR-FIN-AMT-001 (partly: compares the installed fine table with the expected amounts (needs the installed game); no fine is charged)
// Spec: PUR-FIN-LIM-001 (partly: asserts the installed limit times only (needs the installed game); no offence is raised)
// Spec: PUR-HEAT-COP-001 (partly: asserts the installed list of ten cop limits, not the limit at a heat; returns without asserting when the game is not installed.)
// Spec: PUR-HEAT-COP-002 (partly: asserts the installed list of ten cop limits, not the limit at a heat; returns without asserting when the game is not installed.)
#[test]
fn installed_pursuit_rules_match_the_official_wire() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let r = index.pursuit_rules().unwrap();
    assert_eq!(r.cop_ambience_inner_radius, 40.0);
    assert_eq!(r, rules_with_installed_extras(&r));
    // TT020 (Stanley Shakedown NAR) forces heat 5..7; a sprint has no range.
    assert_eq!(
        index
            .pursuit_heat_instance(
                "levels/genesis01/district05_timetrials/layer1_time_trial_020_schematic"
            )
            .unwrap(),
        Some(HeatRange {
            minimum: 5,
            maximum: 7
        })
    );
    assert_eq!(
        index
            .pursuit_heat_instance("gameplay/cops/gamemodes/escapegamemode")
            .unwrap(),
        None
    );
}

/// The constructed rules with the installed fields this fixture leaves out
/// (heat level definitions, the non-zero limit times and trigger flags)
/// copied from the installed read, after checking those fields' own values.
fn rules_with_installed_extras(installed: &Rules) -> Rules {
    let mut r = rules();
    assert_eq!(installed.heat_level_defs.len(), 10);
    // Ram manoeuvres from the eighth level (index 7) on (escapegamemode
    // #22 HeatLevelDefs).
    assert_eq!(
        installed
            .heat_level_defs
            .iter()
            .map(|d| d.allow_ram)
            .collect::<Vec<_>>(),
        [
            false, false, false, false, false, false, false, true, true, true
        ]
    );
    // The limiter of every fine (copslogic #11 FineDescriptors): 5 s timers
    // on CopSmash, CopGrind, VehicleCollision and VehicleNearMiss, 3 s on
    // WrongWayDriving, 10 s on Racing, once per chase on IgnoredSurrender.
    let limits: Vec<_> = installed
        .tracker
        .fines
        .iter()
        .filter(|f| f.limit != Limit::None)
        .map(|f| (f.action, f.limit, f.limit_time))
        .collect();
    assert_eq!(
        limits,
        [
            (Action::IgnoredSurrender, Limit::OncePerChase, 0.0),
            (Action::CopSmash, Limit::Timer, 5.0),
            (Action::CopGrind, Limit::Timer, 5.0),
            (Action::VehicleCollision, Limit::Timer, 5.0),
            (Action::VehicleNearMiss, Limit::Timer, 5.0),
            (Action::WrongWayDriving, Limit::Timer, 3.0),
            (Action::Racing, Limit::Timer, 10.0),
        ]
    );
    let siren: Vec<_> = installed
        .tracker
        .fines
        .iter()
        .filter(|f| f.no_siren_blip)
        .map(|f| f.action)
        .collect();
    assert_eq!(siren, [Action::ObeyingSpeedLimit]);
    assert_eq!(
        installed
            .heat_level_defs
            .iter()
            .map(|d| d.cop_limit)
            .collect::<Vec<_>>(),
        [1, 1, 2, 2, 2, 3, 3, 4, 4, 4]
    );
    r.heat_level_defs = installed.heat_level_defs.clone();
    let triggers: Vec<_> = installed
        .tracker
        .fines
        .iter()
        .filter(|f| f.pursuit_trigger)
        .map(|f| f.action)
        .collect();
    assert_eq!(
        triggers,
        [
            Action::CopSmash,
            Action::Speeding,
            Action::ExcessiveSpeeding,
            Action::Racing,
            Action::Hooning
        ]
    );
    for (mine, theirs) in r.tracker.fines.iter_mut().zip(&installed.tracker.fines) {
        assert_eq!((mine.action, mine.amount), (theirs.action, theirs.amount));
        mine.limit = theirs.limit;
        mine.limit_time = theirs.limit_time;
        mine.pursuit_trigger = theirs.pursuit_trigger;
        mine.no_siren_blip = theirs.no_siren_blip;
    }
    assert_eq!(installed.fine(Action::Racing).limit_time, 10.0);
    assert!(installed.fine(Action::ObeyingSpeedLimit).no_siren_blip);
    r
}

/// The installed escape-state and cooldown-state timings (escapegamemodestateprefab
/// #20, cooldowngamemodestateprefab #5; research note section 11).
fn escape_state() -> Object {
    let mut fields: Vec<(&str, Value)> = [
        ("TimeHiddenUntilCooldown", 4.0),
        ("TimeBeforeCooldownAllowed", 5.0),
        ("SurrenderRequestMinTime", 5.0),
        ("SurrenderRequestMaxTime", 7.0),
        ("MinSurrenderPromptTime", 4.0),
        ("BustTime", 4.0),
        ("LoudhailerBustingThreshold", 0.6),
        ("BustEscapeTime", 2.0),
        ("CooldownDistThreshold", 250.0),
        ("CooldownVisibleRadiusToRoadblocks", 40.0),
    ]
    .into_iter()
    .map(|(k, v)| (k, Value::Float32(v)))
    .collect();
    fields.push(("BustingEnabled", Value::Bool(false)));
    object("EscapeGameModeStateEntityData", fields)
}
fn spotting_cooldown() -> Object {
    let mut o = cooldown();
    put_field(&mut o, "MinSpottedTime", Value::Float32(0.5));
    put_field(&mut o, "MaxSpottedTime", Value::Float32(3.0));
    for (name, v) in [
        ("TargetSpotLowSpeed", 10.0),
        ("TargetSpotMinDistanceAtLowSpeed", 30.0),
        ("TargetSpotMaxDistanceAtLowSpeed", 120.0),
        ("TargetSpotHighSpeed", 50.0),
        ("TargetSpotMinDistanceAtHighSpeed", 40.0),
        ("TargetSpotMaxDistanceAtHighSpeed", 200.0),
        ("TargetSpotMinDistanceEngineOff", 15.0),
        ("TargetSpotMaxDistanceEngineOff", 90.0),
        ("MinSpottedTimeEngineOff", 2.0),
        ("MaxSpottedTimeEngineOff", 6.0),
        ("VisibleRadiusToRoadblocks", 40.0),
    ] {
        put_field(&mut o, name, Value::Float32(v));
    }
    o
}
fn installed_escape_timings() -> EscapeTimings {
    EscapeTimings {
        time_hidden_until_cooldown: 4.0,
        time_before_cooldown_allowed: 5.0,
        min_spotted_time: 0.5,
        max_spotted_time: 3.0,
        surrender_request_min_time: 5.0,
        surrender_request_max_time: 7.0,
        min_surrender_prompt_time: 4.0,
        bust_time: 4.0,
        bust_escape_time: 2.0,
        loudhailer_busting_threshold: 0.6,
        busting_enabled: false,
        target_spot: TargetSpot::INSTALLED,
        lost_sight: LostSight::INSTALLED,
    }
}
/// copslogic #8.
fn crash_detector() -> Object {
    object(
        "CopCrashDetectorEntityData",
        vec![("CrashDetectTime", Value::Float32(0.75))],
    )
}

#[test]
fn an_arrest_warning_threshold_above_the_full_meter_is_valid_content() {
    let mut escape = escape_state();
    put_field(
        &mut escape,
        "LoudhailerBustingThreshold",
        Value::Float32(1.25),
    );
    let timings = escape_timings(&escape, &spotting_cooldown(), &crash_detector()).unwrap();
    assert_eq!(timings.loudhailer_busting_threshold, 1.25);
}

#[test]
fn escape_timings_read_the_escape_and_cooldown_states() {
    assert_eq!(
        escape_timings(&escape_state(), &spotting_cooldown(), &crash_detector()).unwrap(),
        installed_escape_timings()
    );
    // Wrong classes, a missing or negative time and inverted ranges refuse.
    assert!(escape_timings(&spotting_cooldown(), &escape_state(), &crash_detector()).is_err());
    assert!(escape_timings(&escape_state(), &cooldown(), &crash_detector()).is_err());
    let mut negative = escape_state();
    put_field(
        &mut negative,
        "TimeHiddenUntilCooldown",
        Value::Float32(-1.0),
    );
    assert!(escape_timings(&negative, &spotting_cooldown(), &crash_detector()).is_err());
    let mut inverted = spotting_cooldown();
    put_field(&mut inverted, "MinSpottedTime", Value::Float32(4.0));
    assert!(escape_timings(&escape_state(), &inverted, &crash_detector()).is_err());
    // The re-spot divides by the speed and distance spans: an empty span
    // refuses.
    let mut flat = spotting_cooldown();
    put_field(&mut flat, "TargetSpotHighSpeed", Value::Float32(10.0));
    assert!(escape_timings(&escape_state(), &flat, &crash_detector()).is_err());
    let mut flag = escape_state();
    put_field(&mut flag, "BustingEnabled", Value::Float32(0.0));
    assert!(escape_timings(&flag, &spotting_cooldown(), &crash_detector()).is_err());
    // The crash detector must be one, and the lost-sight values present.
    assert!(escape_timings(&escape_state(), &spotting_cooldown(), &escape_state()).is_err());
    let mut far = escape_state();
    put_field(&mut far, "CooldownDistThreshold", Value::Float32(-250.0));
    assert!(escape_timings(&far, &spotting_cooldown(), &crash_detector()).is_err());
}

/// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without it).
// Spec: PUR-ESC-001 (partly: asserts installed timing constants without creating a pursuit)
#[test]
fn installed_escape_timings_match_the_content_dump() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    assert_eq!(
        index.pursuit_escape_timings().unwrap(),
        installed_escape_timings()
    );
}
fn put_field(o: &mut Object, name: &str, value: Value) {
    match o.fields.0.iter_mut().find(|(n, _)| n == name) {
        Some((_, v)) => *v = value,
        None => o.fields.0.push((name.into(), value)),
    }
}

/// The traced Rep (0x144569600) against the official episodes' totals
/// (police-r5-trace `fines/out/episodes.tsv`, `rep_traced`, all from the
/// installed RepPerHeat and HeatLevels).
// Spec: PUR-RES-REP-001 (partly: checks the REP formula with heat and fine supplied; no pursuit escapes or grants REP)
// Spec: PUR-RES-REP-002 (partly: checks some official triples with final heat and total supplied, including drag ep2 and Manu ep1/ep2; no pursuit escapes)
// Spec: PUR-RES-REP-003 (partly: checks the REP formula with heat and fine supplied; no pursuit escapes or grants REP)
// Spec: PUR-RES-REP-005 (partly: checks the REP formula with heat and fine supplied; no pursuit escapes or grants REP)
// Spec: PUR-RES-REP-006 (partly: checks the REP formula with heat and fine supplied; no pursuit escapes or grants REP)
// Spec: PUR-RES-REP-007 (partly: checks the REP formula with heat and fine supplied; no pursuit escapes or grants REP)
#[test]
fn escape_rep_follows_the_traced_formula() {
    let mut r = rules();
    r.heat_levels = vec![
        100, 500, 1500, 3000, 5000, 8000, 11000, 14000, 17000, 25000, 1_000_000,
    ];
    r.rep_per_heat = vec![
        0, 100, 1000, 2500, 5000, 10000, 20000, 40000, 57000, 70000, 100_000,
    ];
    for (heat, total, rep) in [
        (0, 50, 0),       // drag ep1
        (3, 2340, 1840),  // drag ep2
        (3, 2640, 2140),  // drag ep3
        (4, 23040, 5000), // drag ep4
        (2, 500, 100),    // e1026 ep1
        (1, 115, 3),      // e1026 ep2
        (2, 810, 379),    // e1026 ep3
        (2, 740, 316),    // manu ep1
        (2, 1055, 599),   // manu ep2
        (2, 1200, 730),   // mro ep2
        (6, 8470, 11566), // mro ep3
        (5, 505, 5000),   // mro ep4 (TT020 heat floor)
    ] {
        assert_eq!(r.escape_rep(heat, total), rep, "heat {heat} total {total}");
    }
}

/// The traced Rep converts the integer difference `total - L[e - 1]`
/// (0x144569640-0x144569652), not each side: above 2^24 the two differ.
/// Constructed levels: 20,000,001 is not a float32, the difference 1 is.
#[test]
fn escape_rep_converts_the_integer_difference() {
    let mut r = rules();
    r.heat_levels = vec![20_000_001, 20_000_003];
    r.rep_per_heat = vec![0, 1000];
    assert_eq!(r.escape_rep(1, 20_000_002), 500);
    assert_eq!(r.escape_rep(1, 20_000_001), 0);
    assert_eq!(r.escape_rep(1, 20_000_003), 1000);
}

/// Installed prompt thresholds and the plb's road query (gated on
/// `AFTERHOURS_GAME_DIR`): EscapeGameModeState #20 and illegalactivityplb
/// #34 with Float #20 = 70.0 on its speed override.
// Spec: PUR-OFF-SPD-002 (partly: asserts only the installed speeding time of 0.25 s; runs only with the game installed.)
// Spec: PUR-OFF-SPD-010 (partly: asserts only the installed override of 70 mph; runs only with the game installed.)
#[test]
fn installed_prompt_and_plb_road_match_the_content_dump() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    assert_eq!(
        index.pursuit_prompt().unwrap(),
        Prompt {
            start_speed_mph: 20.0,
            end_speed_mph: 30.0,
            delay_time: 0.0,
            min_prompt_time: 4.0,
            allowed_without_stopping: 25.0,
            allowed_total: 30.0,
        }
    );
    // The Racing input's two context reporters: authoredevent and
    // spontaneousevent, one category each (police-r8 trace).
    assert_eq!(
        index.pursuit_mode_categories().unwrap(),
        [3018926455, 318947280].into()
    );
    assert_eq!(index.pursuit_plb_racing().unwrap().len(), 2);
    let road = index.pursuit_plb_road().unwrap();
    assert_eq!(road.speed_limit_override, 70.0);
    let c = road.configuration;
    assert_eq!(
        (
            c.max_distance_to_segment,
            c.speeding_min_time,
            c.speeding_over_limit,
            c.excessive_speeding_over_limit,
            c.speeding_debounce_time,
        ),
        (10.0, 0.25, 0.0, 30.0, 10.0)
    );
}

/// The plb's donut and burnout Hooning chains (gated on
/// `AFTERHOURS_GAME_DIR`; police-r13 hooning trace §1, EBX
/// `gameplay/cops/illegalactivityplb`): donut query #30 (5-45 mph, scale
/// 0.5, time 0.0, not in reverse) into CompareFloat #7 (B 6.0) with Delay
/// #9 (2.0 s) and four splitters (#14, #16, #17, #19); burnout query #29
/// (20 mph, 1.0 rad/s, throttle 0.7, 0.5 s, slips 1.0) into #8 (B 2.5) with
/// Delay #10 and two splitters (#15, #18).
// Spec: PUR-OFF-HOON-001 (partly: asserts only the installed values (6.0 s and four, 2.5 s and two); runs only with the game installed.)
// Spec: PUR-OFF-HOON-004 (partly: asserts only the installed delay of 2.0 s and the counts; runs only with the game installed.)
#[test]
fn installed_plb_hooning_chains_match_the_content_dump() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let h = index.pursuit_plb_hooning().unwrap();
    assert_eq!(
        (h.donut.threshold, h.donut.delay, h.donut.impulses),
        (6.0, 2.0, 4)
    );
    assert_eq!(
        h.donut.configuration,
        nfs_world::scoring::donut::Configuration {
            min_linear_velocity: 5.0,
            max_linear_velocity: 45.0,
            donut_scale_threshold: 0.5,
            time_in_donut_threshold: 0.0,
            allow_donuts_in_reverse: false,
        }
    );
    assert_eq!(
        (h.burnout.threshold, h.burnout.delay, h.burnout.impulses),
        (2.5, 2.0, 2)
    );
    assert_eq!(
        h.burnout.configuration,
        nfs_world::scoring::burnout::Configuration {
            max_linear_mph: 20.0,
            max_angular: 1.0,
            min_throttle: 0.7,
            min_time: 0.5,
            min_slip_front: 1.0,
            min_slip_rear: 1.0,
        }
    );
}

/// TT020_nar's pursuit instance (lane-tt020b, installed; skipped without
/// `AFTERHOURS_GAME_DIR`): both start areas of `district05_timetrials`
/// (`layer2_time_trial_020_content` #6 and #10) carry a heat instance of
/// 5..7 (layer1 #16 and #1); each has an instance launcher (#26, #3) whose
/// three CopSpawnPatrols are #13, #34 and #53, registered in that order
/// (local indexes 0, 1, 2; the official cops 7287, 7067 and 6866 took
/// route goals 0, 1 and 2), with random positions off (layer1 #49 false).
// Spec: PUR-EVT-COP-001 (partly: asserts that the three patrols are AutoSpawn false in the content, not that none is placed; the test returns early without the installed game)
// Spec: PUR-EVT-RNG-001 (partly: asserts the installed range 5..7 on both start areas; no pursuit is created; the test returns early without the installed game)
#[test]
fn installed_tt020_start_areas_force_5_to_7_and_own_three_patrols() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let scene = "levels/genesis01/district05_timetrials";
    let layer = "levels/genesis01/district05_timetrials/layer1_time_trial_020_schematic";
    let content = "levels/genesis01/district05_timetrials/layer2_time_trial_020_content";
    for area in [6, 10] {
        let instance = index
            .pursuit_event_instance(scene, &(content.to_owned(), area))
            .unwrap()
            .unwrap();
        assert_eq!(instance.range, HeatRange::new(5, 7));
        assert!(!instance.random_positions);
        assert_eq!(instance.patrol_count, 3);
        let mut patrols: Vec<_> = instance
            .patrols
            .iter()
            .map(|p| {
                assert_eq!(p.asset, layer);
                let super::slots::CopVehicle::Assigned(driver) = &p.patrol.persona else {
                    panic!("TT020 patrol driver")
                };
                assert_eq!(driver.name, "FastCopCrownVic");
                assert_eq!((driver.provider_index, driver.personality_index), (2, 1));
                assert!(!p.patrol.auto_spawn);
                assert_eq!(p.patrol.required_heat, 0);
                assert_eq!(p.patrol.samples.len(), super::slots::PATROL_SAMPLES);
                (p.object, p.patrol.local_index, p.serializer)
            })
            .collect();
        patrols.sort();
        // The client calls a sub-level serializer at selector serializer - 1:
        // the official patrol requests s7, s12 and s6 (MRO 3016.121,
        // 2972.652, 2937.422) name #13, #34 and #53, whose cops took route
        // goals 0, 1 and 2.
        assert_eq!(patrols, vec![(13, 0, 8), (34, 1, 13), (53, 2, 7)]);
    }
    // Another start area of the scene's content layer has none.
    assert_eq!(
        index
            .pursuit_event_instance(scene, &(content.to_owned(), 24))
            .unwrap(),
        None
    );
}
