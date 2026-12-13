// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Transition tests: each official transition's carriers, in the official
//! row's order, driven by the client inputs of the research fixtures
//! (`tools/conformance/fixtures/pursuit-order-*.json`, times from
//! creation, participant ids of the decode) in 100 ms frames.
use super::*;
use crate::pursuit::tests::rules;
use nfs_content::progression::pursuits::ScoreTag;

fn timings() -> EscapeTimings {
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
        target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
        lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
    }
}

fn range(minimum: i32, maximum: i32) -> HeatRange {
    HeatRange::new(minimum, maximum).unwrap()
}

fn start(
    pursued: u16,
    cop: u16,
    range: HeatRange,
    remembered: &[(Action, i32)],
    active: Option<Activation>,
) -> (Session, Vec<(f64, Carrier)>) {
    Session::start(Start {
        rules: rules(),
        timings: timings(),
        now: 0.0,
        pursued,
        cop,
        chase_flag: false,
        range,
        remembered,
        active,
        plb: false,
    })
    .unwrap()
}

impl Session {
    /// A real held root for testing admission in another gameplay system.
    pub(crate) fn held_for_test(racer: u16) -> Self {
        start(racer, racer + 1, range(1, 5), &[], None).0
    }
}

/// Drive the session in 100 ms frames from creation with the inputs at
/// their arrival times; every input must be taken. Returns the carriers
/// with their times and the frames' results and withdrawals.
fn run(
    session: &mut Session,
    from: f64,
    end: f64,
    inputs: &[(f64, ClientInput)],
) -> (Vec<(f64, Carrier)>, Vec<PursuitResult>, Vec<i64>) {
    let (mut carriers, mut results, mut withdrawals) = (Vec::new(), Vec::new(), Vec::new());
    let mut next = 0;
    let mut ms = (from * 1000.0).round() as i64;
    while ms <= (end * 1000.0).round() as i64 {
        let now = ms as f64 / 1000.0;
        let mut batch = Vec::new();
        while next < inputs.len() && inputs[next].0 <= now + 1e-9 {
            batch.push(inputs[next]);
            next += 1;
        }
        let frame = session.frame(now, &batch).unwrap();
        assert!(frame.inputs.iter().all(Result::is_ok), "{frame:?}");
        carriers.extend(frame.carriers);
        results.extend(frame.result);
        withdrawals.extend(frame.withdrawal);
        ms += 100;
    }
    (carriers, results, withdrawals)
}

fn vis(list: &[(f64, bool, u16)]) -> Vec<(f64, ClientInput)> {
    list.iter()
        .map(|&(t, seen, cop)| {
            (
                t,
                ClientInput::Visibility {
                    method: if seen { 2 } else { 3 },
                    participant: cop,
                },
            )
        })
        .collect()
}

fn logic(ghost: Ghost, entity: u8, events: &[u32]) -> Carrier {
    Carrier::Logic {
        ghost,
        entity,
        events: events.to_vec(),
    }
}

fn list(list: List, add: bool, participant: u16) -> Carrier {
    Carrier::List {
        list,
        add,
        participant,
    }
}
fn root(method: u8, participant: Option<u16>) -> Carrier {
    Carrier::Root {
        method,
        participant,
    }
}
fn listed(add: bool, participant: u16) -> Carrier {
    Carrier::Listed { add, participant }
}
/// A join's list calls (drag ep4 row 75591: `0 m2`, `1 m0`, `46 m0`).
fn joined(cop: u16) -> Vec<Carrier> {
    vec![
        root(ROOT_ADD, Some(cop)),
        list(List::Escape, true, cop),
        listed(true, cop),
    ]
}
/// A walk's pair for one participant.
fn moved(from: List, to: List, participant: u16) -> Vec<Carrier> {
    vec![list(from, false, participant), list(to, true, participant)]
}
/// The list calls among `carriers` (lists, root, the host's
/// TargetVisibility calls, the timer and field 14's count).
fn list_calls(carriers: &[Carrier]) -> Vec<Carrier> {
    carriers
        .iter()
        .filter(|c| {
            matches!(
                c,
                Carrier::List { .. }
                    | Carrier::Root { .. }
                    | Carrier::Listed { .. }
                    | Carrier::Timer(_)
                    | Carrier::ChaseCount(_)
            )
        })
        .cloned()
        .collect()
}

/// The carriers decided at `t` (within half a frame).
fn at(carriers: &[(f64, Carrier)], t: f64) -> Vec<Carrier> {
    carriers
        .iter()
        .filter(|(when, _)| (when - t).abs() < 0.05)
        .map(|(_, c)| c.clone())
        .collect()
}

fn first(carriers: &[(f64, Carrier)], wanted: &Carrier) -> f64 {
    carriers
        .iter()
        .find(|(_, c)| c == wanted)
        .map(|(t, _)| *t)
        .unwrap_or_else(|| panic!("no {wanted:?} in {carriers:?}"))
}

/// The activation row after creation (field 9 stays: no prompt is modelled).
fn activation() -> Vec<Carrier> {
    vec![
        logic(Ghost::Mode, 2, &[36]),
        Carrier::Bool {
            field: 10,
            value: false,
        },
        Carrier::Bool {
            field: 12,
            value: true,
        },
        logic(Ghost::Mode, 1, &[60, 61, 63, 64]),
    ]
}

/// Drag ep2 creation (row 41422): the illegalactivityplb, the mode with
/// Chase {1, 401, false}, the snapshot `[1, 0, 4]` with (10, 1, 195) and
/// the cop map [2257, 401], then the three plbs.
// Spec: PUR-TRG-TRG-004 (partly: the cop is handed in; asserts the creation names cop 2257 and racer 401, not the content of the two lists nor the absence of other seen cops)
// Spec: PUR-TRG-TRG-007 (partly: the fines are handed in and asserted as sent; one entry only)
// Spec: PUR-WIRE-NEW-001 (partly: the four creations are asserted as one list of messages; that they reach the client in one frame is not asserted (the message times are dropped))
// Spec: PUR-WIRE-NEW-002 (partly: the racer, the cop, the chase flag and the heat are asserted; the Chase value 1, the CopMap and the visibility map are not)
// Spec: PUR-WIRE-NEW-003 (partly: only the row heat 1, range 0 to 4)
#[test]
fn creation_sends_the_plb_the_mode_and_its_three_plbs() {
    let (session, carriers) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    assert_eq!(
        carriers.into_iter().map(|(_, c)| c).collect::<Vec<_>>(),
        vec![
            Carrier::Create(Ghost::IllegalActivity),
            Carrier::CreateMode(ModeCreation {
                far_cops: 0,
                pursued: 401,
                cop: 2257,
                chase_flag: false,
                prompt_shown: false,
                surrender_available: true,
                chase_active: false,
                snapshot: crate::pursuit::Snapshot {
                    values: [1, 0, 4],
                    entries: vec![(Action::ExcessiveSpeeding, 195)],
                },
            }),
            Carrier::Create(Ghost::RoadblockCollision),
            Carrier::Create(Ghost::Stats),
            Carrier::Create(Ghost::Vfx),
            // Two entity 1 `[3]` (restated in round 33: 11 of 11 official
            // creations send them before any other event on the mode, e.g.
            // mro-easy mode 6892 2941.179 row 152852, E1026 mode 2386
            // 447.495 rows 23027/23028; proposal
            // escape-state-events-at-a-pursuits-creation.md).
            logic(Ghost::Mode, 1, &[3]),
            logic(Ghost::Mode, 1, &[3]),
        ]
    );
    assert_eq!(session.state(), State::Spotted);
}

/// Drag ep2 activation (row 41887, +8.902 s): `[36]`, fields 9/10 false and
/// 12 true, `[60, 61, 63, 64]`, field 16 = 2, then the IgnoredSurrender
/// top-up (row 41891). The ObjectSmash at +3.081 is fined here (the
/// official host did not: research §11.2, unexplained).
// Spec: PUR-ACT-ROW-002
// Spec: PUR-ACT-ROW-003 (partly: one IgnoredSurrender fine in the go-live frame is asserted exactly, but from a total of 295 (205), not the scenario's 420 -> 80, and the go-live is fed in, not reached from a prompt)
// Spec: PUR-HEAT-LVL-006 (partly: checks the order but starts the top-up at 295 with a fine of 205, not 420 and 80)
#[test]
fn activation_sends_the_official_row_then_the_top_up() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let (carriers, ..) = run(
        &mut s,
        0.1,
        8.9,
        &[
            (
                0.055,
                ClientInput::Visibility {
                    method: 2,
                    participant: 2257,
                },
            ),
            (3.081, ClientInput::IllegalActivity { selector: 1 }),
        ],
    );
    assert_eq!(
        at(&carriers, 3.081),
        vec![Carrier::Fine {
            action: 15,
            amount: 100
        }]
    );
    let frame = s
        .decide(8.902, |p, now| {
            p.activate(now, Activation::IgnoredSurrender)
        })
        .unwrap();
    let mut wanted = activation();
    wanted.extend([
        Carrier::Heat(2),
        Carrier::Fine {
            action: 0,
            amount: 500 - 195 - 100,
        },
    ]);
    assert_eq!(
        frame
            .carriers
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>(),
        wanted
    );
    assert_eq!(s.state(), State::Active);
}

/// Drag ep2's first cooldown and re-spot (official [47, 48, 50] at 50.700,
/// [54, 56, 57] at 52.202) from the client's visibility reports.
// Spec: PUR-WIRE-LST-001 (partly: only the cooldown and the re-spot rows of the table)
// Spec: PUR-WIRE-LST-002 (partly: one cop and the racer, not two cops)
// Spec: PUR-WIRE-TMR-001
// Spec: PUR-WIRE-TMR-003 (partly: only the re-spot row of the table)
// Spec: PUR-COOL-008
// Spec: PUR-SPOT-012
#[test]
fn cooldown_and_respot_send_the_official_rows() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let mut inputs = vis(&[
        (0.055, true, 2257),
        (46.315, false, 2257),
        (46.348, true, 2257),
        (46.482, false, 2257),
        (51.485, true, 2257),
        (51.818, false, 2257),
        (51.985, true, 2257),
    ]);
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    let (carriers, ..) = run(&mut s, 9.0, 53.0, &inputs[1..]);
    let cooling = logic(Ghost::Mode, 1, &[47, 48, 50]);
    let t = first(&carriers, &cooling);
    assert!((t - 50.7).abs() <= 0.3, "{t}");
    let row = at(&carriers, t);
    // Drag ep2 row 44062: `1 m1 [401]`, `18 m0 [401]`, selector 20 method
    // 0 `(12371.866, 10.0)`, `1 m1 [2257]`, `18 m0 [2257]` (the walk's
    // order is the host's heap order; here ascending IDs, which is the
    // official order in this row).
    let mut expected = vec![
        logic(Ghost::Stats, 1, &[8]),
        cooling,
        Carrier::CopMap(vec![]),
    ];
    expected.extend(moved(List::Escape, List::Cooldown, 401));
    expected.push(Carrier::Timer(Some(10.0f32.to_bits())));
    expected.extend(moved(List::Escape, List::Cooldown, 2257));
    assert_eq!(
        row.iter()
            .filter(|c| !matches!(c, Carrier::Fine { .. }))
            .cloned()
            .collect::<Vec<_>>(),
        expected
    );
    let respot = logic(Ghost::Mode, 1, &[54, 56, 57]);
    let t = first(&carriers, &respot);
    assert!(t < 51.985 + 0.5 && (t - 52.202).abs() <= 0.3, "{t}");
    // Drag ep2 rows 44145 and 44151 (+0.099): the escape state's `[3]`
    // for each of the two members; row 44156 (+0.201): `18 m1 [401]`,
    // selector 20 method 1, `1 m0 [401]`, `18 m1 [2257]`, `1 m0 [2257]`.
    let mut expected = vec![
        Carrier::Gauge(Gauge::Cooldown, 0),
        logic(Ghost::Stats, 1, &[10]),
        respot,
        logic(Ghost::Mode, 4, &[8]),
        Carrier::CopMap(vec![2257, 401]),
        list(List::Cooldown, false, 401),
        Carrier::Timer(None),
        list(List::Escape, true, 401),
    ];
    expected.extend(moved(List::Cooldown, List::Escape, 2257));
    expected.extend([logic(Ghost::Mode, 1, &[3]), logic(Ghost::Mode, 1, &[3])]);
    assert_eq!(at(&carriers, t), expected);
}

/// The re-spot's inputs of drag ep2 with a second cop: 2257 is the
/// creation cop, 3000 the other one, at drag ep2's report times.
fn two_cop_inputs(respotter: u16) -> Vec<(f64, ClientInput)> {
    let mut inputs = vis(&[
        (0.055, true, 2257),
        (46.315, false, 2257),
        (46.348, true, 2257),
        (46.482, false, 2257),
        (51.485, true, respotter),
        (51.818, false, respotter),
        (51.985, true, respotter),
    ]);
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    inputs
}

/// police-r14 fix1: a cop that joins during the cooldown enters the
/// cooldown state's list and the TargetVisibility map (Manu row 40983, cop
/// 671 0.4 s into the cooldown: field 50 `[]` again and the `[3]`, no
/// CopJoin), so its reports re-spot the pursuit and the re-spot shows it
/// (Manu row 41024 `[355, 671]`, two `[3]`s). On the old rule (no join
/// outside spotted and active) the join sends nothing and 3000's reports
/// are ignored.
// Spec: PUR-WIRE-JOIN-002
// Spec: PUR-VIS-008
#[test]
fn a_cop_joining_in_the_cooldown_is_on_the_respots_cop_map() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let inputs = two_cop_inputs(3000);
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    let (carriers, ..) = run(&mut s, 9.0, 51.0, &inputs[1..4]);
    let t = first(&carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]));
    assert!((t - 50.7).abs() <= 0.3, "{t}");
    let frame = s.join_cop(51.1, 3000).unwrap();
    // Manu row 40983: `0 m2`, `1 m0`, `46 m0`, `1 m1`, `18 m0`, field 14's
    // count, field 50 `[]`, `[3]` (medium-long row 22060 the same calls).
    // Six elapsed 0.1-second updates of the ten-second cooldown.
    let mut expected = vec![Carrier::Gauge(Gauge::Cooldown, (0.6_f32 / 10.0).to_bits())];
    expected.extend(joined(3000));
    expected.extend(moved(List::Escape, List::Cooldown, 3000));
    expected.extend([
        Carrier::ChaseCount(2),
        Carrier::CopMap(vec![]),
        logic(Ghost::Mode, 1, &[3]),
    ]);
    assert_eq!(
        frame.carriers,
        expected.into_iter().map(|c| (51.1, c)).collect::<Vec<_>>()
    );
    assert!(!frame.cop_join);
    assert_eq!(s.hidden_map(), &BTreeSet::from([2257, 3000]));
    assert!(s.chasing().is_empty());
    let (carriers, ..) = run(&mut s, 51.2, 53.0, &inputs[4..]);
    let respot = logic(Ghost::Mode, 1, &[54, 56, 57]);
    let t = first(&carriers, &respot);
    assert!(t < 51.985 + 0.5 && (t - 52.202).abs() <= 0.3, "{t}");
    let row = at(&carriers, t);
    assert!(
        row.contains(&Carrier::CopMap(vec![2257, 3000, 401])),
        "{row:?}"
    );
    let threes = row
        .iter()
        .filter(|c| **c == logic(Ghost::Mode, 1, &[3]))
        .count();
    assert_eq!(threes, 3, "{row:?}");
    assert_eq!(s.chasing(), &BTreeSet::from([2257, 3000]));
}

/// The re-spot shows the cooldown state's list, not the cops then seeing
/// the racer (TRACED 0x14465d370): a cop in the TargetVisibility map that
/// never joined (CONSTRUCTED with `list_cop`: in the world loop a listed
/// cop has joined) re-spots the pursuit but is not on its CopMap. Fails on
/// police-r14 integ's rule, which added the seeing cops to the restored
/// map.
// Spec: PUR-SPOT-013
#[test]
fn a_seeing_cop_outside_the_cooldowns_list_is_not_on_the_respots_map() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let inputs = two_cop_inputs(3000);
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    let (carriers, ..) = run(&mut s, 9.0, 51.0, &inputs[1..4]);
    first(&carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]));
    s.list_cop(3000).unwrap();
    let (carriers, ..) = run(&mut s, 51.1, 53.0, &inputs[4..]);
    let t = first(&carriers, &logic(Ghost::Mode, 1, &[54, 56, 57]));
    assert!(
        at(&carriers, t).contains(&Carrier::CopMap(vec![2257, 401])),
        "{:?}",
        at(&carriers, t)
    );
    assert_eq!(s.chasing(), &BTreeSet::from([2257]));
}

/// Drag ep4's third cooldown and re-spot (+823.202, +824.102): 1632 and
/// 1947 chase; 1632 was last reported lost (+818.469) and 1947 re-spots
/// the pursuit, and the re-spot's CopMap is the hidden one, both cops (the
/// official [401, 1947, 1632], which keeps 1632 to +1038.905), not the
/// seeing set. Here 2257 and 3000 at drag ep2's report times.
// Spec: PUR-SPOT-013
#[test]
fn the_respot_shows_the_cop_map_the_cooldown_hid() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let mut inputs = vis(&[
        (0.055, true, 2257),
        (20.0, true, 3000),
        (30.0, false, 3000),
        (46.315, false, 2257),
        (46.348, true, 2257),
        (46.482, false, 2257),
        (51.485, true, 2257),
        (51.818, false, 2257),
        (51.985, true, 2257),
    ]);
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    run(&mut s, 9.0, 9.9, &[]);
    s.join_cop(10.0, 3000).unwrap();
    assert_eq!(s.chasing(), &BTreeSet::from([2257, 3000]));
    let (carriers, ..) = run(&mut s, 10.1, 53.0, &inputs[1..]);
    let cooling = logic(Ghost::Mode, 1, &[47, 48, 50]);
    let t = first(&carriers, &cooling);
    assert!((t - 50.7).abs() <= 0.3, "{t}");
    assert!(at(&carriers, t).contains(&Carrier::CopMap(vec![])));
    let respot = logic(Ghost::Mode, 1, &[54, 56, 57]);
    let t = first(&carriers, &respot);
    assert!(t < 51.985 + 0.5 && (t - 52.202).abs() <= 0.3, "{t}");
    assert!(
        at(&carriers, t).contains(&Carrier::CopMap(vec![2257, 3000, 401])),
        "{:?}",
        at(&carriers, t)
    );
    assert_eq!(s.chasing(), &BTreeSet::from([2257, 3000]));
}

/// The re-spot shows the cooldown state's participants (TRACED 0x14465d370):
/// a hidden cop the traffic retires during the cooldown
/// ([`Session::remove_cop`]) has left that list, so the re-spot's CopMap
/// leaves it out, and no ChaseInterface drop of it follows (police-r14
/// review: the hidden map used to keep it, the next chase frame then
/// dropped it with an extra field 50 row).
// Spec: PUR-SPOT-014
#[test]
fn a_cop_retired_in_the_cooldown_is_not_on_the_respots_cop_map() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let mut inputs = vis(&[
        (0.055, true, 2257),
        (20.0, true, 3000),
        (30.0, false, 3000),
        (46.315, false, 2257),
        (46.348, true, 2257),
        (46.482, false, 2257),
        (51.485, true, 2257),
        (51.818, false, 2257),
        (51.985, true, 2257),
    ]);
    inputs.sort_by(|a, b| a.0.total_cmp(&b.0));
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    run(&mut s, 9.0, 9.9, &[]);
    s.join_cop(10.0, 3000).unwrap();
    let (carriers, ..) = run(&mut s, 10.1, 51.0, &inputs[1..6]);
    let cooling = logic(Ghost::Mode, 1, &[47, 48, 50]);
    let t = first(&carriers, &cooling);
    assert!((t - 50.7).abs() <= 0.3, "{t}");
    assert_eq!(s.hidden_map(), &BTreeSet::from([2257, 3000]));
    let removed = s.remove_cop(51.05, 3000).unwrap();
    // Manu rows 13939/13945 (cop 37 in the cooldown list): `18 m1`, `14
    // m0`, then `0 m3`, `46 m1`, `14 m1` (one frame later there, here in
    // one), and field 14's count.
    let mut expected = moved(List::Cooldown, List::Final, 3000);
    expected.extend([
        root(ROOT_REMOVE, Some(3000)),
        listed(false, 3000),
        list(List::Final, false, 3000),
        Carrier::ChaseCount(1),
    ]);
    assert_eq!(
        removed.carriers,
        expected.into_iter().map(|c| (51.05, c)).collect::<Vec<_>>()
    );
    assert_eq!(s.hidden_map(), &BTreeSet::from([2257]));
    let (carriers, ..) = run(&mut s, 51.1, 53.0, &inputs[6..]);
    let respot = logic(Ghost::Mode, 1, &[54, 56, 57]);
    let t = first(&carriers, &respot);
    assert!(
        at(&carriers, t).contains(&Carrier::CopMap(vec![2257, 401])),
        "{:?}",
        at(&carriers, t)
    );
    let maps: Vec<_> = carriers
        .iter()
        .filter(|(_, c)| matches!(c, Carrier::CopMap(_)))
        .collect();
    assert_eq!(maps.len(), 1, "{maps:?}");
    assert_eq!(s.chasing(), &BTreeSet::from([2257]));
}

/// police-r15: on the world loop's walks the host frames are the walks
/// alone. Each input goes before the walks after it, the hidden time falls
/// by f32(1/30) s a walk, and the join, chase and bust frames of a tick run
/// the machine's clock only: no second host frame between the walks. Here
/// cop 2257 stops seeing at +6.5 (the 5 s allowed time spent) and the walks of 50 ms ticks run with a
/// chase and a bust frame each tick; the cooldown comes 120 walks after the
/// walk that read the report, as with the walks alone. The run-walk1 story run had the
/// chase and bust frames each run a host frame: busted's four cooldowns
/// came 0.55-0.65 s early.
#[test]
fn walk_driven_frames_run_one_host_frame_per_walk() {
    let walks_of = |from_ms: u64, to_ms: u64| -> Vec<f64> {
        (from_ms * 30 / 1000 + 1..=to_ms * 30 / 1000)
            .map(|k| k as f64 / 30.0)
            .collect()
    };
    let cooled = |side_frames: bool| -> f64 {
        let (mut s, _) = start(
            401,
            2257,
            range(0, 4),
            &[(Action::ExcessiveSpeeding, 195)],
            Some(Activation::Instance),
        );
        s.drive_on_walks();
        let inputs = vis(&[(0.2, true, 2257), (6.5, false, 2257)]);
        let mut carriers = Vec::new();
        for tick in 1..=300_u64 {
            let (from, to) = ((tick - 1) * 50, tick * 50);
            let now = to as f64 / 1000.0;
            let batch: Vec<_> = inputs
                .iter()
                .copied()
                .filter(|(t, _)| *t > from as f64 / 1000.0 && *t <= now)
                .collect();
            let frame = s.frame_walks(now, &walks_of(from, to), &batch).unwrap();
            assert!(frame.inputs.iter().all(Result::is_ok), "{frame:?}");
            carriers.extend(frame.carriers);
            if side_frames && !s.finished() {
                carriers.extend(
                    s.chase_frame(now, &BTreeMap::from([(2257, 10.0)]))
                        .unwrap()
                        .carriers,
                );
                carriers.extend(s.bust_frame(now, 0.0, &[], 0).unwrap().carriers);
            }
        }
        first(&carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]))
    };
    let alone = cooled(false);
    assert_eq!(cooled(true), alone);
    // Read on walk 195 (+6.5: an input at a walk's time goes before it);
    // the hidden time is 0 on the 120th walk
    // from it, or the 121st if f32 leaves a remainder.
    let mut hidden = 4.0_f32;
    let mut n = 0;
    while hidden > 0.0 {
        let left = hidden - crate::pursuit::tracker::WALK_SECONDS;
        hidden = if left > 0.0 { left } else { 0.0 };
        n += 1;
    }
    assert_eq!(alone, f64::from(194 + n) / 30.0, "{n} walks");
}

/// lane-wire: the ChaseInterface drop-off runs in the cooldown on the
/// cops the cooldown hid (its caller 0x14460e500 reads no game-mode
/// state): a hidden cop past the keep radius while another remains leaves
/// the cooldown list, the mode and the TargetVisibility map (E1026 ep3
/// row 24220, 1214 2.9 s into the cooldown: `18 m1`, `14 m0`, `0 m3`, `46
/// m1`, field 14 `1`), and the re-spot leaves it off the CopMap. The old
/// code chased nothing in a cooldown.
// Spec: PUR-COP-DROP-015
// Spec: PUR-COP-OUT-002 (partly: the count of 1 is asserted for a drop during a cooldown, not during the live chase.)
// Spec: PUR-WIRE-DROP-001 (partly: only the cooldown list row of the table)
// Spec: PUR-SPOT-014
#[test]
fn the_chase_interface_drops_a_hidden_cop_in_the_cooldown() {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        None,
    );
    let inputs = two_cop_inputs(2257);
    run(&mut s, 0.1, 8.9, &inputs[..1]);
    s.decide(8.902, |p, now| {
        p.activate(now, Activation::IgnoredSurrender)
    })
    .unwrap();
    run(&mut s, 9.0, 9.9, &[]);
    s.join_cop(10.0, 3000).unwrap();
    let (carriers, ..) = run(&mut s, 10.1, 51.0, &inputs[1..4]);
    first(&carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]));
    assert_eq!(s.hidden_map(), &BTreeSet::from([2257, 3000]));
    let frame = s
        .chase_frame(51.05, &BTreeMap::from([(2257, 50.0), (3000, 900.0)]))
        .unwrap();
    assert_eq!(frame.left, [3000]);
    let mut expected = moved(List::Cooldown, List::Final, 3000);
    expected.extend([
        root(ROOT_REMOVE, Some(3000)),
        listed(false, 3000),
        Carrier::ChaseCount(1),
    ]);
    let calls: Vec<Carrier> = frame.carriers.into_iter().map(|(_, c)| c).collect();
    assert_eq!(list_calls(&calls), expected);
    assert!(!calls.iter().any(|c| matches!(c, Carrier::CopMap(_))));
    assert_eq!(s.hidden_map(), &BTreeSet::from([2257]));
    let (carriers, ..) = run(&mut s, 51.1, 53.0, &inputs[4..]);
    let t = first(&carriers, &logic(Ghost::Mode, 1, &[54, 56, 57]));
    assert!(at(&carriers, t).contains(&Carrier::CopMap(vec![2257, 401])));
}

/// The official evidence of the rule above: in every pursuit-sight
/// fixture (`AFTERHOURS_POLICE_FIXTURES`), each re-spot's CopMap equals
/// the one before its cooldown's empty map (10 re-spots). A data check, not
/// a regression test: it passes on any server code.
#[test]
fn every_official_respot_shows_the_cop_map_its_cooldown_hid() {
    let Some(dir) = std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from)
    else {
        eprintln!("skipped: AFTERHOURS_POLICE_FIXTURES");
        return;
    };
    let mut respots = 0;
    for name in ["drag-ep2", "drag-ep3", "drag-ep4", "mro-ep2", "mro-ep3"] {
        let text = std::fs::read_to_string(dir.join(format!("pursuit-sight-{name}.json"))).unwrap();
        let sight: serde_json::Value = serde_json::from_str(&text).unwrap();
        let maps: Vec<(f64, BTreeSet<u64>)> = sight["copmap"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m[0].as_f64().unwrap(),
                    m[1].as_array()
                        .unwrap()
                        .iter()
                        .map(|c| c.as_u64().unwrap())
                        .collect(),
                )
            })
            .collect();
        for w in maps.windows(3) {
            if w[1].1.is_empty() {
                assert_eq!(
                    w[0].1, w[2].1,
                    "{name} cooldown {} re-spot {}",
                    w[1].0, w[2].0
                );
                respots += 1;
            }
        }
    }
    assert_eq!(respots, 10);
}

/// TT020 ep4 (mode 6892, created active at heat 5): the cooldown on the
/// creation bound (9.002), code 3 20 s later (29.004) with the
/// roadblockcollisionplb deleted in its row, the end row 3.6 s after, and
/// the mode, vfx and stats deleted on the client's GameModeRoot s0 m0
/// (official 32.841, deleted 33.002). The result goes out once, in the
/// outcome's frame.
// Spec: PUR-RES-SCO-001 (partly: only the escaped row (score 3) is asserted here.)
// Spec: PUR-WIRE-END-001
// Spec: PUR-WIRE-END-002 (partly: that no second 'pursuit ended' message is sent in another frame of the pursuit is not asserted)
// Spec: PUR-WIRE-END-005 (partly: asserts shutdown, end and deletion in the same TT020 update; it does not separate the end announcement from the driver's leave request)
// Spec: PUR-WIRE-END-006
// Spec: PUR-WIRE-LST-001 (partly: only the escape row of the table)
// Spec: PUR-WIRE-TMR-003 (partly: only the escape row of the table)
// Spec: PUR-END-001 (partly: no test asserts the escape exactly one timer length after the cooldown's start; both allow 0.1 to 0.3 s around a capture row time, which is not the host's time.)
// Spec: PUR-END-002 (partly: 3.6 s exactly is not asserted (0.11 s allowed).)
// Spec: PUR-END-004
#[test]
fn escape_sends_code_3_the_end_row_and_deletes_on_the_client_call() {
    let (mut s, created) = start(
        377,
        6866,
        range(5, 7),
        &[(Action::Speeding, 50)],
        Some(Activation::Instance),
    );
    let created: Vec<_> = created.into_iter().map(|(_, c)| c).collect();
    // Created active: the LOGIC events only, no field change (row 152852,
    // 2941.179: entity 1 `[3]` twice, entity 2 `[36]`, entity 1 `[60, 61,
    // 63, 64]`; restated in round 33, the two `[3]` were not sent before).
    assert_eq!(
        &created[5..9],
        &[
            logic(Ghost::Mode, 1, &[3]),
            logic(Ghost::Mode, 1, &[3]),
            logic(Ghost::Mode, 2, &[36]),
            logic(Ghost::Mode, 1, &[60, 61, 63, 64])
        ]
    );
    assert_eq!(
        created[9],
        Carrier::Fine {
            action: 16,
            amount: 0
        }
    );
    let mut inputs = vis(&[
        (0.012, false, 6866),
        (0.11, true, 6866),
        (4.075, false, 6866),
    ]);
    inputs.push((32.841, ClientInput::ModeRoot { method: 0 }));
    let (carriers, results, _) = run(&mut s, 0.1, 33.0, &inputs);
    let t = first(&carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]));
    assert!((t - 9.002).abs() <= 0.3, "{t}");
    let code = logic(Ghost::Mode, 5, &[3]);
    let t = first(&carriers, &code);
    assert!((t - 29.004).abs() <= 0.3, "{t}");
    // Row 154408: code 3 and the walk into the evaded list, the timer
    // stopped at the pursued's exit (`18 m1 [6866]`, `21 m0 [6866]`, `18 m1
    // [377]`, selector 20 method 1, `21 m0 [377]`; here ascending IDs).
    let mut expected = vec![Carrier::Gauge(Gauge::Cooldown, 0), code];
    expected.extend([
        list(List::Cooldown, false, 377),
        Carrier::Timer(None),
        list(List::Evaded, true, 377),
    ]);
    expected.extend(moved(List::Cooldown, List::Evaded, 6866));
    expected.push(Carrier::Delete(Ghost::RoadblockCollision));
    assert_eq!(at(&carriers, t), expected);
    let end = first(&carriers, &Carrier::Delete(Ghost::IllegalActivity));
    assert!((end - t - 3.6).abs() <= 0.11, "{end}");
    // The end row's list calls (row 154615): the cop leaves the evaded
    // list, the mode and the TargetVisibility map (`21 m1`, `14 m0`, `0
    // m3`, `46 m1`; its `14 m1` one frame later there), the pursued the
    // evaded list and the mode (`21 m1`, `14 m0`, `0 m3`), then `0 m1`.
    let mut calls = moved(List::Evaded, List::Final, 6866);
    calls.extend([
        root(ROOT_REMOVE, Some(6866)),
        listed(false, 6866),
        list(List::Final, false, 6866),
    ]);
    calls.extend(moved(List::Evaded, List::Final, 377));
    calls.extend([
        root(ROOT_REMOVE, Some(377)),
        root(ROOT_END, None),
        root(ROOT_RELEASE, None),
    ]);
    assert_eq!(list_calls(&at(&carriers, end)), calls);
    // The cooldown at 9.2 (0.1 s frames, `host` docs) puts the end row due
    // at 32.8, so it goes with the client's call at 32.841, before its
    // deletions.
    assert_eq!(
        at(&carriers, end)[..3],
        vec![
            Carrier::Chase {
                value: 0,
                participant: 0,
                flag: false
            },
            Carrier::TargetVisibility {
                participant: 0,
                references: None
            },
            Carrier::Delete(Ghost::IllegalActivity),
        ]
    );
    let last = at(&carriers, 32.841);
    assert_eq!(
        last[last.len() - 4..],
        [
            root(ROOT_RELEASE, None),
            Carrier::Delete(Ghost::Mode),
            Carrier::Delete(Ghost::Vfx),
            Carrier::Delete(Ghost::Stats)
        ]
    );
    assert!(s.finished());
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].outcome, Outcome::Evaded);
    assert_eq!(results[0].score(ScoreTag::PursuitResult), Some(3));
}

/// E1026 ep4 (mode 3059): the client's surrender event (+2.118) ends the
/// pursuit with code 2 (official +2.297), the end row 1.0 s later, the
/// mode deleted on the client call (+3.318).
// Spec: PUR-RES-SCO-001 (partly: only the surrendered row (score 2) is asserted here.)
// Spec: PUR-SUR-END-003
// Spec: PUR-SUR-REQ-001 (partly: only a heat 1 pursuit (fine 115); the heat 0 row is not run.)
// Spec: PUR-SUR-REQ-005 (partly: the code 2 is allowed anywhere within 0.3 s of the capture's row time, not pinned to the frame that takes the request.)
// Spec: PUR-SUR-ROW-001 (partly: the prompt's closing is not asserted: the prompt was never open in this test.)
// Spec: PUR-WIRE-LST-001 (partly: only the surrender row of the table)
#[test]
fn surrender_request_sends_code_2_and_deletes_on_the_client_call() {
    let (mut s, _) = start(
        2240,
        1650,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 115)],
        None,
    );
    let inputs = [
        (
            0.5,
            ClientInput::Visibility {
                method: 2,
                participant: 1650,
            },
        ),
        (
            2.118,
            ClientInput::Logic {
                entity: SURRENDER_ENTITY,
                event: SURRENDER_EVENT,
            },
        ),
        (3.318, ClientInput::ModeRoot { method: 0 }),
    ];
    let (carriers, results, _) = run(&mut s, 0.1, 3.5, &inputs);
    let code = logic(Ghost::Mode, 5, &[2]);
    let t = first(&carriers, &code);
    assert!((t - 2.297).abs() <= 0.3, "{t}");
    // E1026 row 15443: code 2 and the walk into the surrendered list (`1
    // m1`, `29 m0` per participant).
    let mut expected = vec![code];
    expected.extend(moved(List::Escape, List::Surrendered, 1650));
    expected.extend(moved(List::Escape, List::Surrendered, 2240));
    expected.extend([
        Carrier::Bool {
            field: 10,
            value: false,
        },
        Carrier::CopMap(vec![]),
        Carrier::Delete(Ghost::RoadblockCollision),
    ]);
    assert_eq!(at(&carriers, t), expected);
    let end = first(&carriers, &Carrier::Delete(Ghost::IllegalActivity));
    assert!((end - t - 1.0).abs() <= 0.11, "{end}");
    assert_eq!(first(&carriers, &Carrier::Delete(Ghost::Mode)), 3.318);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].score(ScoreTag::PursuitResult), Some(2));
}

/// MRO ep2 (mode 2926) bust at +29.498: code 1, `[22]`, `CopMap []`, the
/// roadblockcollisionplb deleted, the busted sequence created with tag 1,
/// tag 2 at +6 s and tag 4 with the host's Stop at +12 s (official 41.497),
/// the end row on the client's completion of the sequence (official 41.539;
/// the plb deleted at 41.696, police-r10 decision 6), the withdrawal
/// `min(total, balance)`, the mode deleted on the client call (+41.744).
// Spec: PUR-BST-END-001 (partly: asserts the deletions (offence tracker, lock, result) and the racer's list moves on the completion; the removal of the racer's handbrake order is not asserted.)
// Spec: PUR-BST-END-002 (partly: checks removal on client request, without asserting a 0.153 s interval between recorded rows)
// Spec: PUR-BST-OUT-003
// Spec: PUR-BST-SEQ-001 (partly: the bust is put to the session directly with balance 104732 and the pursuit's own total; neither example row's pair is asserted as such.)
// Spec: PUR-BST-SEQ-002 (partly: allows 0.11 s around the official row times (35.502, 41.497) instead of 6.0 s and 12.0 s after the bust.)
// Spec: PUR-BST-SEQ-003 (partly: checks the stop, list moves and count on the session carriers, without inspecting the delivered state on the client)
// Spec: PUR-WIRE-CNT-001 (partly: only the number 0 at the cop's release; that the update carries neither a participant nor a flag is not asserted here)
// Spec: PUR-WIRE-END-004
// Spec: PUR-WIRE-LST-001 (partly: only the bust row of the table)
#[test]
fn bust_sends_the_result_sequence_and_the_withdrawal() {
    let (mut s, _) = start(
        377,
        1694,
        range(0, 8),
        &[(Action::ObeyingSpeedLimit, 50)],
        Some(Activation::NoSurrender),
    );
    // Cop 1694 sees the racer throughout (no cooldown before the bust).
    run(&mut s, 0.1, 29.4, &vis(&[(0.1, true, 1694)]));
    let frame = s.decide(29.498, |p, now| p.busted(now, 104_732)).unwrap();
    let total = s.pursuit().total_fine();
    let words = [104_732, u32::try_from(total).unwrap()];
    assert_eq!(
        frame
            .carriers
            .into_iter()
            .map(|(_, c)| c)
            .collect::<Vec<_>>(),
        vec![
            logic(Ghost::Mode, 5, &[1]),
            // Row 30927: `1 m1`, `15 m0` per participant.
            list(List::Escape, false, 377),
            list(List::Busted, true, 377),
            list(List::Escape, false, 1694),
            list(List::Busted, true, 1694),
            logic(Ghost::Mode, 2, &[22]),
            Carrier::CopMap(vec![]),
            // The busted state's input lock (police-r11; MRO ghost 3091).
            Carrier::Create(Ghost::Lock),
            Carrier::Delete(Ghost::RoadblockCollision),
            Carrier::CreateSequence { words, tag: 1 },
        ]
    );
    assert_eq!(frame.withdrawal, Some(total));
    assert_eq!(frame.result.map(|r| r.outcome), Some(Outcome::Busted));
    let (carriers, results, _) = run(
        &mut s,
        29.5,
        41.8,
        &[
            (41.539, ClientInput::SequenceCompleted),
            (41.744, ClientInput::ModeRoot { method: 0 }),
        ],
    );
    assert!(results.is_empty(), "the result goes out once");
    let exactly = |t: f64| -> Vec<Carrier> {
        carriers
            .iter()
            .filter(|(when, _)| *when == t)
            .map(|(_, c)| c.clone())
            .collect()
    };
    let t2 = first(&carriers, &Carrier::ResultTag { words, tag: 2 });
    let t4 = first(&carriers, &Carrier::ResultTag { words, tag: 4 });
    assert!((t2 - 35.502).abs() <= 0.11 && (t4 - 41.497).abs() <= 0.11);
    // Row 31558: tag 4, the Stop, and the busted cop leaving (field 14
    // `0`, `15 m1`, `14 m0`, `0 m3`, `46 m1`).
    let mut expected = vec![Carrier::ResultTag { words, tag: 4 }, Carrier::StopSequence];
    expected.extend(moved(List::Busted, List::Final, 1694));
    expected.extend([
        root(ROOT_REMOVE, Some(1694)),
        listed(false, 1694),
        Carrier::ChaseCount(0),
    ]);
    assert_eq!(exactly(t4), expected);
    let end = first(&carriers, &Carrier::Delete(Ghost::IllegalActivity));
    assert_eq!(end, 41.539);
    assert_eq!(
        exactly(end),
        [
            Carrier::Chase {
                value: 0,
                participant: 0,
                flag: false
            },
            Carrier::TargetVisibility {
                participant: 0,
                references: None
            },
            Carrier::Delete(Ghost::IllegalActivity),
            // MRO row 31569: `[2921 plb, 3090 goal, 3091 lock, 3092 seq]`.
            Carrier::Delete(Ghost::Lock),
            Carrier::Delete(Ghost::BustedSequence),
            // The final driver leaves. Both shutdown and end go in this row.
            list(List::Busted, false, 377),
            list(List::Final, true, 377),
            root(ROOT_REMOVE, Some(377)),
            root(ROOT_END, None),
            root(ROOT_RELEASE, None),
        ]
    );
    assert_eq!(first(&carriers, &Carrier::Delete(Ghost::Mode)), 41.744);
}

/// Offence calls map to their fines (illegalactivityplb selectors 4, 8, 1
/// and the near-miss call); method 4 sets the spotter; an unknown call,
/// an input after the frame or out of order is refused singly; a mode call
/// before the end does nothing.
#[test]
fn inputs_map_to_reports_or_are_refused_singly() {
    let (mut s, _) = start(401, 7, range(0, 4), &[], Some(Activation::NoSurrender));
    let frame = s
        .frame(
            1.0,
            &[
                (0.2, ClientInput::IllegalActivity { selector: 4 }),
                (0.3, ClientInput::IllegalActivity { selector: 8 }),
                (
                    0.4,
                    ClientInput::Visibility {
                        method: 4,
                        participant: 33,
                    },
                ),
                (0.5, ClientInput::IllegalActivity { selector: 9 }),
                (0.45, ClientInput::NearMiss),
                (0.6, ClientInput::ModeRoot { method: 0 }),
                (0.7, ClientInput::IllegalActivity { selector: 1 }),
                (1.5, ClientInput::NearMiss),
                (0.8, ClientInput::NearMiss),
            ],
        )
        .unwrap();
    assert_eq!(
        frame.inputs,
        vec![
            Ok(Taken::Report(Effect::Applied)),
            Ok(Taken::Report(Effect::Applied)),
            Ok(Taken::Report(Effect::Applied)),
            Err(Refused::Range),
            Ok(Taken::Report(Effect::Applied)),
            Ok(Taken::Ignored),
            Ok(Taken::Report(Effect::Applied)),
            Err(Refused::Time),
            Ok(Taken::Report(Effect::Applied)),
        ]
    );
    let fines: Vec<_> = frame
        .carriers
        .iter()
        .filter_map(|(_, c)| match c {
            Carrier::Fine { action, amount } => Some((*action, *amount)),
            _ => None,
        })
        .collect();
    // The session applies no FineLimit (the racer's tracker does, before
    // the input reaches it): the NearMiss at 0.8 s, 0.35 s after the first,
    // is charged.
    assert_eq!(fines, vec![(4, 150), (7, 75), (8, 25), (15, 100), (8, 25)]);
    assert_eq!(s.frame(0.9, &[]).unwrap_err(), Refused::Time);
}

/// lane-wire: a surrender after the prompt closes it (field 9 false) and
/// hides the CopMap with field 10 false (E1026 ep4 row 30173, +2.297,
/// with code 2; drag 2091 row 39829, one update before code 2),
/// and the walk moves both participants into the surrendered list (`1
/// m1`, `29 m0`). The old code sent field 10 alone.
// Spec: PUR-ACT-PRM-001 (partly: the prompt message (flag true) at 10 mph is asserted; the frame it is shown in and the earliest go-live time are not)
// Spec: PUR-SUR-REQ-001 (partly: only a heat 0 pursuit, with a fine total of 0 rather than 50; the heat 1 row is not run.)
// Spec: PUR-SUR-REQ-005 (partly: the frame taking the request emits code 2; it does not separate handling from the first subsequent update)
// Spec: PUR-SUR-ROW-001
// Spec: PUR-SUR-ROW-005
#[test]
fn a_surrender_after_the_prompt_closes_it_and_hides_the_cop_map() {
    let prompt = crate::pursuit::tests::prompt_rules();
    let (mut s, _) = start(2240, 1650, range(0, 4), &[], None);
    let mut shown = None;
    for tick in 1..=100 {
        let now = f64::from(tick) / 10.0;
        s.frame(now, &[]).unwrap();
        let frame = s.prompt(now, Some(10.0), &prompt).unwrap();
        if frame.carriers.iter().any(|(_, c)| {
            *c == Carrier::Bool {
                field: 9,
                value: true,
            }
        }) {
            shown = Some(now);
            break;
        }
    }
    let shown = shown.expect("the prompt shows");
    let at_t = shown + 0.5;
    let frame = s
        .frame(
            at_t,
            &[(
                at_t,
                ClientInput::Logic {
                    entity: SURRENDER_ENTITY,
                    event: SURRENDER_EVENT,
                },
            )],
        )
        .unwrap();
    let carriers: Vec<Carrier> = frame.carriers.into_iter().map(|(_, c)| c).collect();
    let code = carriers
        .iter()
        .position(|c| *c == logic(Ghost::Mode, 5, &[2]))
        .expect("code 2");
    let mut expected = vec![logic(Ghost::Mode, 5, &[2])];
    expected.extend(moved(List::Escape, List::Surrendered, 1650));
    expected.extend(moved(List::Escape, List::Surrendered, 2240));
    expected.extend([
        Carrier::Bool {
            field: 9,
            value: false,
        },
        Carrier::Bool {
            field: 10,
            value: false,
        },
        Carrier::CopMap(vec![]),
        Carrier::Delete(Ghost::RoadblockCollision),
    ]);
    assert_eq!(carriers[code..code + expected.len()], expected[..]);
}

/// A post-simulation speeding offence can create a high-heat pursuit
/// after heat escalation has already run for this walk (TT020 episode 5).
#[test]
fn a_new_pursuit_can_publish_its_trigger_before_heat_escalation() {
    use crate::pursuit::wire::tests::{assert_opening_chase_state, world};
    let (_, pursued, cop) = world();
    let (mut session, creation) = start(
        pursued,
        cop,
        range(5, 7),
        &[(Action::ExcessiveSpeeding, 95)],
        None,
    );
    assert_opening_chase_state(&creation, [false, true, false]);
    assert_eq!(session.state(), State::Spotted);
    assert_eq!(session.pursuit().total_fine(), 95);
    let initial = creation
        .iter()
        .find_map(|(_, c)| match c {
            Carrier::CreateMode(m) => Some(&m.snapshot),
            _ => None,
        })
        .unwrap();
    assert_eq!(initial.entries, [(Action::ExcessiveSpeeding, 95)]);
    assert!(
        session
            .frame_walks(0.01, &[], &[])
            .unwrap()
            .carriers
            .is_empty()
    );

    let next = 1.0 / 30.0;
    let update = session.frame_walks(next, &[next], &[]).unwrap();
    assert_eq!(session.state(), State::Active);
    assert_eq!(session.pursuit().total_fine(), 500);
    let ignored = Carrier::Fine {
        action: Action::IgnoredSurrender as u8,
        amount: 405,
    };
    assert_eq!(
        update
            .carriers
            .iter()
            .filter(|(at, c)| *at == next && *c == ignored)
            .count(),
        1
    );
    assert!(
        update
            .carriers
            .contains(&(next, logic(Ghost::Mode, 2, &[36])))
    );
    let later = 2.0 / 30.0;
    let following = session.frame_walks(later, &[later], &[]).unwrap();
    assert!(!following.carriers.iter().any(|(_, c)| *c == ignored));
    assert!(update.carriers.contains(&(
        next,
        Carrier::Bool {
            field: 10,
            value: false
        }
    )));
    assert!(update.carriers.contains(&(
        next,
        Carrier::Bool {
            field: 12,
            value: true
        }
    )));

    // If the host first publishes after the heat update, its initial fine
    // snapshot already contains the top-up (TT020 episodes 4 and 6).
    let mut same_send = creation;
    same_send.extend(update.carriers);
    fold_into_creation(&mut same_send);
    assert_opening_chase_state(&same_send, [false, false, true]);
    assert!(
        same_send
            .iter()
            .any(|(_, c)| matches!(c, Carrier::CreateMode(m)
        if m.snapshot.entries == [(Action::IgnoredSurrender,405), (Action::ExcessiveSpeeding,95)]))
    );
    assert!(!same_send.iter().any(|(_, c)| matches!(
        c,
        Carrier::Fine { .. } | Carrier::Bool { field: 10 | 12, .. }
    )));
    assert!(
        same_send
            .iter()
            .any(|(_, c)| *c == logic(Ghost::Mode, 2, &[36]))
    );
}

// Executes: PUR-ACT-NEW-005
// Spec: PUR-ACT-NEW-005
#[test]
fn executes_pur_act_new_005() {
    crate::feature_steps::example(
        include_str!("../../../../../specs/police/fines-between-pursuits.feature"),
        "PUR-ACT-NEW-005",
        &[
            "Given a driver at heat 5 starts a pursuit with a $95 excessive-speeding fine",
            "When police start the chase because of the driver's heat",
            "Then the driver owes $500 including a single $405 ignored-surrender fine",
            "Then if the driver already received the $95 fine, the $405 arrives with the chase notification",
            "Then if the chase is already active at the first update, the driver immediately sees the chase and cannot surrender",
        ],
        a_new_pursuit_can_publish_its_trigger_before_heat_escalation,
    );
}

mod delegated_cop;
mod losing_sight;
mod pull_over_clock;
mod resisting_arrest;
mod siren;

/// A pursuit created inactive activates through the traced surrender
/// prompt: a racer that never slows below 20 mph at the 25 s cap (drag ep3:
/// exactly 25.000 s), with `[36]`, the heat and the IgnoredSurrender top-up;
/// an active, surrendered or deleted pursuit takes nothing from it.
// Spec: PUR-ACT-CAP-001
// Spec: PUR-ACT-CLK-002 (partly: asserts no prompt message after slowing to 0 mph; the pursuit state is read before slowing only)
#[test]
fn the_traced_prompt_activates_a_racer_that_never_stops() {
    let prompt = crate::pursuit::tests::prompt_rules();
    let (mut s, _) = start(401, 2257, range(0, 4), &[], None);
    run(&mut s, 0.1, 24.9, &[]);
    assert!(
        s.prompt(24.9, Some(60.0), &prompt)
            .unwrap()
            .carriers
            .is_empty()
    );
    let frame = s.prompt(25.0, Some(60.0), &prompt).unwrap();
    assert!(
        frame
            .carriers
            .contains(&(25.0, logic(Ghost::Mode, 2, &[36])))
    );
    assert!(
        frame
            .carriers
            .iter()
            .any(|(_, c)| matches!(c, Carrier::Fine { action: 0, .. }))
    );
    assert_eq!(s.state(), State::Active);
    assert!(
        s.prompt(26.0, Some(0.0), &prompt)
            .unwrap()
            .carriers
            .is_empty()
    );
    let (mut created_active, _) = start(401, 2257, range(0, 4), &[], Some(Activation::NoSurrender));
    assert!(
        created_active
            .prompt(30.0, None, &prompt)
            .unwrap()
            .carriers
            .is_empty()
    );
    // A surrendered pursuit (code 2 at 2.0) never activates from the
    // prompt, at its caps or with the racer driving off.
    let (mut surrendered, _) = start(401, 2257, range(0, 4), &[], None);
    run(
        &mut surrendered,
        0.1,
        3.0,
        &[(
            2.0,
            ClientInput::Logic {
                entity: SURRENDER_ENTITY,
                event: SURRENDER_EVENT,
            },
        )],
    );
    for (t, mph) in [(25.0, Some(60.0)), (30.0, None)] {
        let frame = surrendered.prompt(t, mph, &prompt).unwrap();
        assert!(
            !frame
                .carriers
                .iter()
                .any(|(_, c)| *c == logic(Ghost::Mode, 2, &[36])),
            "{frame:?}"
        );
    }
    assert_ne!(surrendered.state(), State::Active);
}

/// Drag ep4 (mode 6328): 4355's first sighting report at +18.776 is
/// followed at +18.892 by field 50 with it added and mode entity 1 `[3]`
/// in the same row (row 75580), with no CopJoin fine at heat 2 (CopLimit
/// 1, one cop chasing); a second report changes nothing. At heat 1 (the
/// spotted pursuit) the join path refuses (TRACED 0x144635e6a).
// Spec: PUR-COP-FINE-001 (partly: only the heat 2 row, and only that the fine is not marked due (a flag); no charge is read.)
// Spec: PUR-COP-JOIN-001 (partly: asserts the chase membership and emitted CopMap after a direct session join; the client sighting is not processed)
// Spec: PUR-COP-JOIN-002 (partly: asserts heat 1 rejects a direct session join and sends no CopMap; the client sighting is not processed)
// Spec: PUR-COP-JOIN-004 (partly: asserts that the second report sends nothing; the chasing cops are not read again after it.)
// Spec: PUR-COP-JOIN-005
// Spec: PUR-COP-JOIN-006
// Spec: PUR-WIRE-CNT-001 (partly: only the number 2 at the join; that the update carries neither a participant nor a flag is not asserted here)
// Spec: PUR-WIRE-JOIN-001
// Spec: PUR-VIS-001 (partly: the map's state after the add (state 0) is not asserted by any test.)
#[test]
fn a_sighting_in_the_pursuit_joins_its_cop_to_the_cop_map() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    assert_eq!(s.pursuit().heat(), 1);
    let refused = s.join_cop(8.25, 4355).unwrap();
    assert!(refused.carriers.is_empty() && !refused.cop_join);
    assert_eq!(s.chasing(), &BTreeSet::from([4046]));
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    assert_eq!(s.pursuit().heat(), 2);
    run(&mut s, 8.4, 18.8, &[]);
    let frame = s.join_cop(18.9, 4355).unwrap();
    // Row 75591 +19.091: `0 m2`, `1 m0`, `46 m0` naming 4355; field 14's
    // count 2 (Manu 235.095, E1026 462.793 with their second cop).
    let mut expected = joined(4355);
    expected.extend([
        Carrier::ChaseCount(2),
        Carrier::CopMap(vec![4046, 4355, 401]),
        logic(Ghost::Mode, 1, &[3]),
    ]);
    assert_eq!(
        frame.carriers,
        expected.into_iter().map(|c| (18.9, c)).collect::<Vec<_>>()
    );
    assert!(!frame.cop_join);
    assert_eq!(s.chasing(), &BTreeSet::from([4046, 4355]));
    assert!(s.join_cop(19.0, 4355).unwrap().carriers.is_empty());
    assert!(s.join_cop(19.0, 401).unwrap().carriers.is_empty());
}

/// Drag ep4: the CopJoin fine is due when the pursuit's cops before the
/// add are fewer than the heat's CopLimit (TRACED 0x144635e5b): at heat 4
/// (CopLimit 2) a join with one cop chasing owes it (5698 at +171.193 row
/// 83387, `CopJoin+50` in the join's row), a join with two does not (6586
/// at +210.697 row 85406).
// Spec: PUR-COP-FINE-001 (partly: only the two heat 4 rows, and only that the fine is marked due or not (a flag); the charge of 50 is not read.)
// Spec: PUR-COP-JOIN-005 (partly: asserts the join messages and chase event at heat 4; the heat 2 setup is covered by a different test)
// Spec: PUR-COP-JOIN-006 (partly: asserts the count of two at heat 4; the heat 2 setup is covered by a different test)
#[test]
fn a_join_below_the_cop_limit_owes_the_cop_join_fine() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    s.decide(8.4, |p, now| p.fine(now, Action::CopTakedown, 0))
        .unwrap();
    assert_eq!(s.pursuit().heat(), 4);
    let frame = s.join_cop(8.5, 5698).unwrap();
    assert!(frame.cop_join);
    let mut expected = joined(5698);
    expected.extend([
        Carrier::ChaseCount(2),
        Carrier::CopMap(vec![4046, 5698, 401]),
        logic(Ghost::Mode, 1, &[3]),
    ]);
    assert_eq!(
        frame.carriers,
        expected.into_iter().map(|c| (8.5, c)).collect::<Vec<_>>()
    );
    let frame = s.join_cop(8.6, 6586).unwrap();
    assert!(!frame.cop_join);
    assert_eq!(s.chasing().len(), 3);
}

/// Drag ep4: at heat 2 (CopLimit 1) the excess list computed 2.0 s after
/// 4355 joined names 4046 (309.5 m against 83.9 m): it leaves the chase,
/// field 50 goes out without it, and as the host counted it seeing, its
/// removal starts the hidden time (4355 reported seeing at its join and
/// lost the racer before the drop; a near cop that never reported would
/// keep the hidden time full, `host` docs): the cooldown follows
/// `TimeHiddenUntilCooldown` later (41 frames of 0.1 s in f32).
// Spec: PUR-COP-DROP-003
// Spec: PUR-COP-EXC-002 (partly: the working-out is seen only through the drop 2.0 s after the join on a 0.1 s grid; the excess list is not read before or at it.)
// Spec: PUR-COP-EXC-006 (partly: asserts the first changed CopMap at two seconds; the excess list is not read)
// Spec: PUR-COP-OUT-001
// Spec: PUR-COP-OUT-002
// Spec: PUR-COP-OUT-003 (partly: asserts the dropped cop cannot rejoin through a direct session join and sends nothing; no client sighting is dispatched)
// Spec: PUR-WIRE-CNT-001 (partly: only the number 1 at the drop; that the update carries neither a participant nor a flag is not asserted here)
// Spec: PUR-WIRE-DROP-001 (partly: only the chase list row of the table)
// Spec: PUR-WIRE-DROP-002 (partly: asserts the final-list removal at the car removal and checks the drop frame; it does not search for an earlier removal in the intervening frames)
// Spec: PUR-VIS-005
#[test]
fn the_chase_interface_drops_the_excess_cop_and_the_hidden_time_starts() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    assert_eq!(s.pursuit().heat(), 2);
    let mut carriers = Vec::new();
    let mut ms = 8_400;
    while ms <= 30_000 {
        let now = f64::from(ms) / 1000.0;
        if ms == 18_900 {
            s.join_cop(now, 4355).unwrap();
            let seen = ClientInput::Visibility {
                method: 2,
                participant: 4355,
            };
            s.frame(now, &[(now, seen)]).unwrap();
        }
        if ms == 19_500 {
            let lost = ClientInput::Visibility {
                method: 3,
                participant: 4355,
            };
            s.frame(now, &[(now, lost)]).unwrap();
        }
        if ms == 21_000 {
            // Dropped: its method 2 report counts for nothing (drag ep4
            // 4046 at +37.044) and its sighting does not rejoin it.
            let seen = ClientInput::Visibility {
                method: 2,
                participant: 4046,
            };
            let frame = s.frame(now, &[(now, seen)]).unwrap();
            assert_eq!(frame.inputs, vec![Ok(Taken::Report(Effect::NotListed))]);
            carriers.extend(frame.carriers);
            assert!(s.join_cop(now, 4046).unwrap().carriers.is_empty());
        }
        // 4046 near the racer until the join, then past the excess
        // threshold; 4355 within Inner keeps the keep radius at 800 m.
        let far = if ms < 19_000 { 60.0 } else { 309.5 };
        let distances = BTreeMap::from([(4046, far), (4355, 83.9)]);
        carriers.extend(s.chase_frame(now, &distances).unwrap().carriers);
        ms += 100;
    }
    let map = Carrier::CopMap(vec![4355, 401]);
    let t = first(&carriers, &map);
    assert!((t - 20.9).abs() < 1e-6, "{t}");
    // The drop's list calls (drag ep4 row 76509 for 4046: `1 m1`, `14 m0`,
    // `0 m3`, `46 m1`) and field 14's count (Manu 239.389 `1`).
    let mut expected = moved(List::Escape, List::Final, 4046);
    expected.extend([
        root(ROOT_REMOVE, Some(4046)),
        listed(false, 4046),
        Carrier::ChaseCount(1),
    ]);
    assert_eq!(list_calls(&at(&carriers, t)), expected);
    assert!(!s.host().seeing().contains(&4046));
    let cooling = logic(Ghost::Mode, 1, &[47, 48, 50]);
    let t = first(&carriers, &cooling);
    assert!((t - 25.0).abs() < 1e-6, "{t}");
    assert!(s.chasing().is_empty());
    // The dropped cop's vehicle goes later: it leaves the final list
    // only (drag ep4 row 77792, `14 m1` for 4046 24.4 s after its drop),
    // and field 14's count is unchanged.
    let gone = s.remove_cop(30.1, 4046).unwrap();
    assert_eq!(
        list_calls(
            &gone
                .carriers
                .into_iter()
                .map(|(_, c)| c)
                .collect::<Vec<_>>()
        ),
        [list(List::Final, false, 4046)]
    );
    assert!(!s.listed_cops().contains(&4046));
}

/// The chasing cops' distances set the uplift of the next fines (TRACED
/// 0x144605cf0): with 4046 at 3 m and 4355 at 12 m, a CopSmash of 150 is
/// charged 190 (m = 1.25); out of reach again, 150.
// Spec: PUR-FIN-UPL-002 (partly: only the CopSmash row with a cop at 12 m (190))
// Spec: PUR-FIN-UPL-007 (partly: the far cop is at 120 m, not 40 m)
#[test]
fn the_chasing_cops_distances_uplift_the_fines() {
    let (mut s, _) = start(
        401,
        4046,
        range(0, 4),
        &[(Action::Speeding, 50), (Action::Racing, 450)],
        Some(Activation::NoSurrender),
    );
    run(&mut s, 0.1, 1.0, &vis(&[(0.043, true, 4046)]));
    // The join's three list calls, field 14's count, field 50 and `[3]`.
    assert_eq!(s.join_cop(1.1, 4355).unwrap().carriers.len(), 6);
    s.chase_frame(1.2, &BTreeMap::from([(4046, 3.0), (4355, 12.0)]))
        .unwrap();
    let smash = |s: &mut Session, t: f64| {
        let frame = s
            .frame(t, &[(t, ClientInput::IllegalActivity { selector: 4 })])
            .unwrap();
        frame
            .carriers
            .iter()
            .find_map(|(_, c)| match c {
                Carrier::Fine { action: 4, amount } => Some(*amount),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(smash(&mut s, 1.3), 190);
    s.chase_frame(1.4, &BTreeMap::from([(4046, 3.0), (4355, 120.0)]))
        .unwrap();
    assert_eq!(smash(&mut s, 1.5), 150);
}

#[test]
fn the_arrest_warning_requires_the_meter_to_exceed_the_authored_threshold() {
    let start_arrest = |threshold| {
        Session::start(Start {
            rules: rules(),
            timings: EscapeTimings {
                loudhailer_busting_threshold: threshold,
                ..timings()
            },
            now: 0.,
            pursued: 1,
            cop: 2,
            chase_flag: false,
            range: range(0, 8),
            remembered: &[(Action::Racing, 450)],
            active: Some(Activation::NoSurrender),
            plb: false,
        })
        .unwrap()
    };
    let (mut session, _) = start_arrest(0.625);
    let cop = [bust::Cop {
        id: 2,
        distance_squared: 9.,
        speed: 0.,
    }];
    session.bust_frame(0., 0., &cop, 1000).unwrap();
    let exact = session.bust_frame(2.5, 0., &cop, 1000).unwrap();
    assert_eq!(session.meter.value(), 0.625);
    assert!(
        !exact
            .carriers
            .iter()
            .any(|(_, carrier)| matches!(carrier, Carrier::ArrestAnnouncement { .. }))
    );
    let above = session.bust_frame(2.6, 0., &cop, 1000).unwrap();
    assert!(above.carriers.contains(&(
        2.6,
        Carrier::ArrestAnnouncement {
            line: ArrestLine::Warning,
            officer: 2
        }
    )));
    let (mut silent, _) = start_arrest(1.25);
    silent.bust_frame(0., 0., &cop, 1000).unwrap();
    let full = silent.bust_frame(4., 0., &cop, 1000).unwrap();
    let lines: Vec<_> = full
        .carriers
        .iter()
        .filter_map(|(_, carrier)| match carrier {
            Carrier::ArrestAnnouncement { line, .. } => Some(*line),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [ArrestLine::Busted]);
}

/// MRO ep2 (mode 2926, created active): the racer stops next to chasing
/// cop 2811; the meter's `[16]` goes out, then about 4 s later the bust
/// (code 1, `[22]`, the result sequence) with the withdrawal of the total
/// from the balance. A cop that is not chasing never busts, and a spotted
/// pursuit has no meter.
// Spec: PUR-BST-MBR-005 (partly: asserts that no busting-started and no outcome event goes out in 6 s; the meter's value is not read.)
// Spec: PUR-BST-MTR-004
// Spec: PUR-BST-OUT-001 (partly: asserts the outcome within 0.06 s of 3.95 s after the start, not in the frame that fills the meter.)
// Spec: PUR-BST-OUT-002 (partly: 0.1 s frames and a window of 0.06 s around 3.95 s, not 4.0 s.)
#[test]
fn the_busting_meter_starts_with_16_and_busts_a_stopped_racer() {
    let (mut s, _) = start(
        377,
        2811,
        range(0, 8),
        &[(Action::Speeding, 50), (Action::Racing, 450)],
        Some(Activation::NoSurrender),
    );
    run(&mut s, 0.1, 25.3, &vis(&[(0.1, true, 2811)]));
    let stranger = [bust::Cop {
        id: 9,
        distance_squared: 2.0 * 2.0,
        speed: 0.0,
    }];
    for k in 0..60 {
        let frame = s.bust_frame(25.4 + 0.1 * f64::from(k), 0.0, &stranger, 104_732);
        assert!(
            frame
                .unwrap()
                .carriers
                .iter()
                .all(|(_, c)| !matches!(c, Carrier::Logic { entity: 1 | 5, .. }))
        );
    }
    let cop = [bust::Cop {
        id: 2811,
        distance_squared: 2.5 * 2.5,
        speed: 0.0,
    }];
    let (mut carriers, mut withdrawal) = (Vec::new(), None);
    for k in 0..60 {
        let frame = s
            .bust_frame(31.5 + 0.1 * f64::from(k), 0.0, &cop, 104_732)
            .unwrap();
        carriers.extend(frame.carriers);
        withdrawal = withdrawal.or(frame.withdrawal);
    }
    let started = first(&carriers, &logic(Ghost::Mode, 1, &[16]));
    let busted = first(&carriers, &logic(Ghost::Mode, 5, &[1]));
    assert!((started - 31.5).abs() < 1e-6, "{started}");
    assert!((busted - started - 3.95).abs() <= 0.06, "{busted}");
    assert_eq!(withdrawal, Some(s.pursuit().total_fine()));
    assert_eq!(s.state(), State::Ended);
}

/// Stanley Shakedown's second pursuit was published before its first heat
/// update. The next update charges IgnoredSurrender and Racing follows
/// from the driving tracker independently.
#[test]
fn tt020_7108_official_creation_order() {
    let (mut session, opening) = start(
        377,
        9,
        range(5, 7),
        &[(Action::ExcessiveSpeeding, 95)],
        None,
    );
    let modes: Vec<_> = opening
        .iter()
        .filter_map(|(_, c)| match c {
            Carrier::CreateMode(mode) => Some(mode),
            _ => None,
        })
        .collect();
    let [mode] = modes.as_slice() else {
        panic!("expected one pursuit")
    };
    assert!(mode.surrender_available);
    assert!(!mode.chase_active);
    assert_eq!(mode.snapshot.values, [5, 5, 7]);
    assert_eq!(mode.snapshot.entries, [(Action::ExcessiveSpeeding, 95)]);
    assert!(
        !opening
            .iter()
            .any(|(_, c)| matches!(c, Carrier::Fine { .. }))
    );

    let mut allow = |_: f64, _: Action| true;
    for (walk, fines, expected) in [
        (1.0 / 30.0, vec![], (Action::IgnoredSurrender, 405)),
        (
            2.0 / 30.0,
            vec![(2.0 / 30.0, Action::Racing, 0)],
            (Action::Racing, 0),
        ),
    ] {
        let frame = session
            .tick_walks(walk, &[walk], &[], &fines, &mut allow)
            .unwrap();
        let charges: Vec<_> = frame
            .carriers
            .into_iter()
            .filter_map(|(_, c)| match c {
                Carrier::Fine { action, amount } => Some((action, amount)),
                _ => None,
            })
            .collect();
        assert_eq!(charges, [(expected.0 as u8, expected.1)]);
    }
    assert_eq!(session.state(), State::Active);
    assert_eq!(session.pursuit().total_fine(), 500);
}

/// The host's 1/30 s walks in `(from_ms, to_ms]`.
fn walks_of(from_ms: u64, to_ms: u64) -> Vec<f64> {
    (from_ms * 30 / 1000 + 1..=to_ms * 30 / 1000)
        .map(|k| k as f64 / 30.0)
        .collect()
}

/// police-r15 fix0 (review defect 1): the busting meter 0x14466bb10 is
/// called from the mode's update 0x14466af70 (0x14466b151) with the
/// UpdateInfo's dt (`movss xmm1, [r12]` at 0x14466b148), as the escape
/// update is, so on a walk-driven session it runs on the walks with the
/// walk's dt: `[16]` on the first walk after the tick that gave the
/// busting cop, the bust on the walk the f32 sum of `0.25 * (1/30)` per
/// walk reaches 1. The old code ran it per 50 ms tick at the tick's time
/// (`[16]` at 3.0, a tick time, not a walk's).
// Spec: PUR-BST-MTR-003 (partly: checks the update of the final bust on uniform walks; does not inspect the intermediate meter or vary the supplied duration)
// Spec: PUR-BST-MTR-004
// Spec: PUR-BST-OUT-001 (partly: checks the time of the code-1 event against a calculated meter; the actual meter is not read)
// Spec: PUR-BST-OUT-002 (partly: the expected walk is worked out in the test with the code's own sum; 4.0 s is not asserted.)
#[test]
fn the_busting_meter_runs_on_the_walks_with_the_walks_dt() {
    let (mut s, _) = start(
        377,
        2811,
        range(0, 8),
        &[(Action::Speeding, 50), (Action::Racing, 450)],
        Some(Activation::NoSurrender),
    );
    s.drive_on_walks();
    let inputs = vis(&[(0.1, true, 2811)]);
    let cop = [bust::Cop {
        id: 2811,
        distance_squared: 2.5 * 2.5,
        speed: 0.0,
    }];
    let mut carriers = Vec::new();
    for tick in 1..=200_u64 {
        let (from, to) = ((tick - 1) * 50, tick * 50);
        let now = to as f64 / 1000.0;
        let batch: Vec<_> = inputs
            .iter()
            .copied()
            .filter(|(t, _)| *t > from as f64 / 1000.0 && *t <= now)
            .collect();
        if s.finished() {
            break;
        }
        carriers.extend(
            s.frame_walks(now, &walks_of(from, to), &batch)
                .unwrap()
                .carriers,
        );
        if now >= 3.0 && !s.finished() {
            carriers.extend(s.bust_frame(now, 0.0, &cop, 104_732).unwrap().carriers);
        }
    }
    let started = first(&carriers, &logic(Ghost::Mode, 1, &[16]));
    let busted = first(&carriers, &logic(Ghost::Mode, 5, &[1]));
    assert_eq!(started, 91.0 / 30.0, "the first walk after the 3.0 tick");
    let (mut value, mut n) = (0.0_f32, 0);
    while value < 1.0 {
        value = (value + bust::RATE * crate::pursuit::tracker::WALK_SECONDS).clamp(0.0, 1.0);
        n += 1;
    }
    assert_eq!(busted, f64::from(91 + n - 1) / 30.0, "{n} walks");
}

/// The walk on which the escape update of [`walk_driven_frames_run_one_host_frame_per_walk`]'s
/// pursuit cools down, and the session driven by 50 ms ticks to just before `until`.
fn cooled_on_walks(until: f64) -> (Session, Vec<(f64, ClientInput)>, u64) {
    let (mut s, _) = start(
        401,
        2257,
        range(0, 4),
        &[(Action::ExcessiveSpeeding, 195)],
        Some(Activation::Instance),
    );
    s.drive_on_walks();
    let inputs = vis(&[(0.2, true, 2257), (6.5, false, 2257)]);
    let mut never = |_: f64, _: Action| false;
    let mut tick = 0_u64;
    while (tick + 1) as f64 * 0.05 < until {
        tick += 1;
        let (from, to) = ((tick - 1) * 50, tick * 50);
        let now = to as f64 / 1000.0;
        let batch: Vec<_> = inputs
            .iter()
            .copied()
            .filter(|(t, _)| *t > from as f64 / 1000.0 && *t <= now)
            .collect();
        s.tick_walks(now, &walks_of(from, to), &batch, &[], &mut never)
            .unwrap();
    }
    (s, inputs, tick * 50)
}

/// police-r15 fix0 (review defect 2): the plb's fines raised on a tick's
/// walks are decided on those walks, between the mode's updates, not at
/// the tick's end after all of them. In one tick over the walks around
/// the cooldown's: a fine raised on the walk before the cooldown starts is
/// charged (the old order, every walk first and the fines at the tick's
/// time, lost it to the cooldown's disabled fines), one raised on the walk
/// after is not.
// Executes: PUR-COOL-FIN-001
// Spec: PUR-FIN-GATE-005
// Spec: PUR-COOL-010 (partly: checks the fine messages at the changeover, without reading the total)
// Spec: PUR-COOL-FIN-001
#[test]
fn executes_pur_cool_fin_001() {
    crate::feature_steps::example(
        losing_sight::FEATURE,
        "PUR-COOL-FIN-001",
        &[
            "Given a driver is being chased",
            "When police lose the driver long enough for cooldown to begin",
            "Then a road-speed fine from just before cooldown counts",
            "Then a road-speed check as cooldown begins or just afterwards adds no fine",
        ],
        a_fine_raised_on_a_walk_before_the_cooldown_in_the_same_tick_is_charged,
    );
}

fn a_fine_raised_on_a_walk_before_the_cooldown_in_the_same_tick_is_charged() {
    let mut hidden = 4.0_f32;
    let mut n = 0;
    while hidden > 0.0 {
        let left = hidden - crate::pursuit::tracker::WALK_SECONDS;
        hidden = if left > 0.0 { left } else { 0.0 };
        n += 1;
    }
    let cooldown_walk = 194_u32 + n;
    let (mut s, _, from_ms) = cooled_on_walks(f64::from(cooldown_walk - 2) / 30.0);
    let to_ms = u64::from(cooldown_walk + 3) * 1000 / 30;
    let walks = walks_of(from_ms, to_ms);
    assert!(walks.contains(&(f64::from(cooldown_walk - 1) / 30.0)));
    let (before, after) = (
        f64::from(cooldown_walk - 1) / 30.0,
        f64::from(cooldown_walk + 1) / 30.0,
    );
    let fines = [
        (before, Action::ExcessiveSpeeding, 0),
        (
            f64::from(cooldown_walk) / 30.0,
            Action::ObeyingSpeedLimit,
            0,
        ),
        (after, Action::Speeding, 0),
    ];
    let mut never = |_: f64, _: Action| false;
    let frame = s
        .tick_walks(to_ms as f64 / 1000.0, &walks, &[], &fines, &mut never)
        .unwrap();
    let cooled = first(&frame.carriers, &logic(Ghost::Mode, 1, &[47, 48, 50]));
    assert_eq!(cooled, f64::from(cooldown_walk) / 30.0);
    let charged: Vec<(f64, u8)> = frame
        .carriers
        .iter()
        .filter_map(|(t, c)| match c {
            Carrier::Fine { action, .. } => Some((*t, *action)),
            _ => None,
        })
        .collect();
    assert_eq!(
        charged,
        vec![(before, Action::ExcessiveSpeeding as u8)],
        "{frame:?}"
    );
    assert_eq!(frame.fines, vec![Ok(()), Ok(()), Ok(())]);
}

/// police-r15 fix0 (review defect 2, the reverse): in the cooldown, a
/// fine raised on a walk before the re-spot's is not charged and one
/// raised after it is, in the same tick; the re-spot's own Spotted fine
/// goes through the limiter on its walk (0x14466d4b6).
// Executes: PUR-COOL-FIN-002
// Spec: PUR-SPOT-011 (partly: checks the fine kind and the re-spot frame without asserting the amount charged)
// Spec: PUR-COOL-FIN-002
#[test]
fn executes_pur_cool_fin_002() {
    crate::feature_steps::example(
        losing_sight::FEATURE,
        "PUR-COOL-FIN-002",
        &[
            "Given a driver is in cooldown",
            "When police spot the driver again",
            "Then a road-speed check just before the sighting adds no fine",
            "Then road-speed fines count from the moment police regain sight",
        ],
        a_fine_raised_in_the_cooldown_before_the_respot_in_the_same_tick_is_not_charged,
    );
}

fn a_fine_raised_in_the_cooldown_before_the_respot_in_the_same_tick_is_not_charged() {
    let run = |fines: &dyn Fn(f64) -> Vec<(f64, Action, i32)>, respot_walk: Option<u64>| {
        let (mut s, _) = start(
            401,
            2257,
            range(0, 4),
            &[(Action::ExcessiveSpeeding, 195)],
            Some(Activation::Instance),
        );
        s.drive_on_walks();
        let inputs = two_cop_inputs(2257);
        let mut always = |_: f64, _: Action| true;
        let mut carriers = Vec::new();
        for tick in 1..=1400_u64 {
            let (from, mut to) = ((tick - 1) * 50, tick * 50);
            let mut batch_fines = Vec::new();
            if let Some(r) = respot_walk
                && to * 30 / 1000 >= r - 1
            {
                // One tick over the walks around the re-spot's.
                to = (r + 2) * 1000 / 30 + 1;
                batch_fines = fines(r as f64 / 30.0);
            }
            let now = to as f64 / 1000.0;
            let batch: Vec<_> = inputs
                .iter()
                .copied()
                .filter(|(t, _)| *t > from as f64 / 1000.0 && *t <= now)
                .collect();
            let frame = s
                .tick_walks(now, &walks_of(from, to), &batch, &batch_fines, &mut always)
                .unwrap();
            carriers.extend(frame.carriers);
            if !batch_fines.is_empty() {
                break;
            }
        }
        carriers
    };
    let reference = run(&|_| Vec::new(), None);
    let respot = first(&reference, &logic(Ghost::Mode, 1, &[54, 56, 57]));
    let r = (respot * 30.0).round() as u64;
    assert_eq!(respot, r as f64 / 30.0, "the re-spot is on a walk");
    let carriers = run(
        &|t| {
            vec![
                (t - 1.0 / 30.0, Action::ExcessiveSpeeding, 0),
                (t, Action::ObeyingSpeedLimit, 0),
                (t + 1.0 / 30.0, Action::Speeding, 0),
            ]
        },
        Some(r),
    );
    assert_eq!(
        first(&carriers, &logic(Ghost::Mode, 1, &[54, 56, 57])),
        respot
    );
    let charged: Vec<(f64, u8)> = carriers
        .iter()
        .filter(|(t, _)| *t >= respot - 0.1)
        .filter_map(|(t, c)| match c {
            Carrier::Fine { action, .. } => Some((*t, *action)),
            _ => None,
        })
        .collect();
    assert_eq!(
        charged,
        vec![
            (respot, Action::Spotted as u8),
            (respot, Action::ObeyingSpeedLimit as u8),
            (respot + 1.0 / 30.0, Action::Speeding as u8)
        ]
    );
}

/// The INPUT-LIMITED walk order's fixture test (police-r15 fix1, review
/// police-r15-1 defect 3, condition (b)): the mode's state walk
/// ([`Session::walk`]), given the key order an official episode's walks fit
/// (RECORDED INPUT: research `fixtures/pursuit-walks.json`, `pursuit_wire.py
/// walks`, fitted from the ten official wire fixtures' milestone walks),
/// moves the participants of every official milestone walk in the
/// official order, the pursued at its official place. Without the order
/// (ascending ID, CONSTRUCTED) only drag ep2's and MRO ep2's walks come
/// out in the official order.
// Spec: PUR-WIRE-LST-003 (partly: asserts nothing when AFTERHOURS_POLICE_FIXTURES is not set; each official walk is run on a fresh session, not three walks of one pursuit)
// Spec: PUR-WIRE-LST-004 (partly: asserts nothing when AFTERHOURS_POLICE_FIXTURES is not set)
#[test]
fn the_walk_reproduces_every_official_milestone_walk_on_its_fitted_order() {
    let Some(dir) = std::env::var_os("AFTERHOURS_POLICE_FIXTURES").map(std::path::PathBuf::from)
    else {
        return;
    };
    let text = std::fs::read_to_string(dir.join("pursuit-walks.json")).unwrap();
    let fixture: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture["format"], "pursuit-walks-v1");
    let list = |name: &serde_json::Value| match name.as_str().unwrap() {
        "escape" => List::Escape,
        "cooldown" => List::Cooldown,
        "evaded" => List::Evaded,
        "busted" => List::Busted,
        "surrendered" => List::Surrendered,
        other => panic!("list {other}"),
    };
    let ids = |v: &serde_json::Value| -> Vec<u16> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| u16::try_from(x.as_u64().unwrap()).unwrap())
            .collect()
    };
    let (mut walks, mut ascending) = (0, Vec::new());
    for episode in fixture["episodes"].as_array().unwrap() {
        let name = episode["fixture"].as_str().unwrap();
        let pursued = u16::try_from(episode["pursued"].as_u64().unwrap()).unwrap();
        let order = ids(&episode["order"]);
        for walk in episode["walks"].as_array().unwrap() {
            let official = ids(&walk["order"]);
            let (from, to) = (list(&walk["from"]), list(&walk["to"]));
            let cop = *official.iter().find(|&&p| p != pursued).unwrap();
            let moved = |given: Option<&[u16]>| {
                let (mut session, _) = start(pursued, cop, range(1, 5), &[], None);
                session.lists = official.iter().map(|&p| (p, from)).collect();
                if let Some(order) = given {
                    session.set_walk_order(order);
                }
                let mut out = Vec::new();
                session.walk(from, to, 10.0, &mut out);
                out.iter()
                    .filter_map(|c| match c {
                        Carrier::List {
                            list,
                            add: false,
                            participant,
                        } if *list == from => Some(*participant),
                        _ => None,
                    })
                    .collect::<Vec<u16>>()
            };
            assert_eq!(moved(Some(&order)), official, "{name} {walk}");
            if moved(None) == official {
                ascending.push(name);
            }
            walks += 1;
        }
    }
    assert_eq!(walks, 37);
    ascending.dedup();
    assert_eq!(
        ascending,
        [
            "pursuit-wire-drag-ep2-escape.json",
            "pursuit-wire-mro-ep2-busted.json"
        ]
    );
}

/// Another racer's pursuit takes a chasing cop (TRACED: startPursuit moves
/// a held cop to the new pursuit of a racer that has none,
/// 0x144635bbb-0x144635c4a). OBSERVED, drag ep4 row 96415 (+424.697 s):
/// the row that starts racer 103's pursuit with officer 33 holds, on racer
/// 401's mode 6328, `1 m1`, `14 m0`, GameModeRoot method 3 and `46 m1`
/// naming officer 33: the list calls of a dropped cop. The cop leaves the
/// CopMap and the chasing set, field 14 counts one less, and a cop the
/// pursuit does not chase changes nothing.
// No approved or draft scenario yet: proposal `specs/proposals/other-racers-pursuits.md`, scenario PUR-COP-OUT-OTH-001.
#[test]
fn a_cop_another_racers_pursuit_takes_leaves_the_mode_like_a_dropped_one() {
    let (mut s, _) = start(401, 4046, range(0, 4), &[(Action::CopSmash, 150)], None);
    run(&mut s, 0.1, 8.2, &vis(&[(0.043, true, 4046)]));
    s.decide(8.3, |p, now| p.activate(now, Activation::IgnoredSurrender))
        .unwrap();
    s.join_cop(9.0, 33).unwrap();
    assert_eq!(s.chasing(), &BTreeSet::from([33, 4046]));
    assert!(s.release_cop(9.5, 7564).unwrap().carriers.is_empty());
    assert_eq!(s.chasing(), &BTreeSet::from([33, 4046]));
    let frame = s.release_cop(10.0, 33).unwrap();
    assert_eq!(frame.left, [33]);
    let carriers: Vec<Carrier> = frame.carriers.into_iter().map(|(_, c)| c).collect();
    assert!(carriers.contains(&Carrier::CopMap(vec![4046, 401])));
    let mut expected = moved(List::Escape, List::Final, 33);
    expected.extend([
        root(ROOT_REMOVE, Some(33)),
        listed(false, 33),
        Carrier::ChaseCount(1),
    ]);
    assert_eq!(list_calls(&carriers), expected);
    assert_eq!(s.chasing(), &BTreeSet::from([4046]));
    assert!(s.left().contains(&33));
    assert!(!s.host().seeing().contains(&33));
    assert!(s.release_cop(10.1, 33).unwrap().carriers.is_empty());
}
