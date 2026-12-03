// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Touge transitions against the official order (grounding 2026-12-03):
//! the line crossing's holding entry, the holding timer's results frame and
//! the AI-first end. Installed content (`AFTERHOURS_GAME_DIR`); crossings and
//! the client's sequence reports are constructed, scores are installed in
//! the score sessions as in the drift harness. This drives the server alone.
use super::installed::*;
use super::*;
use crate::event_logic::installed_tests::installed;

/// What the transitions sent, in delivery order: game-mode calls as
/// (selector, method, reference) and logic fires as (ghost, entity, event).
#[derive(Clone, Debug, Eq, PartialEq)]
enum Sent {
    Call(u16, u32, Option<u16>),
    Fire(u16, u32, u32),
}

fn sent(h: &Harness, delivered: &Delivered) -> Vec<Sent> {
    let gm = h.race().game_mode;
    delivered
        .entries
        .iter()
        .flat_map(|(_, before)| before)
        .chain(&delivered.rpcs)
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call) if call.target == gm => {
                Some(Sent::Call(call.selector, call.method, call.reference))
            }
            HostRpc::Event(fire) if fire.target.ghost == gm => Some(Sent::Fire(
                fire.target.ghost,
                fire.target.entity,
                fire.events.first(),
            )),
            _ => None,
        })
        .collect()
}

fn vehicle_crossing(h: &Harness, vehicle: u16, checkpoint: usize, seconds: f64) -> Input {
    let (key, serializer) = h.content.event().game_mode.checkpoints[checkpoint];
    let (scene, selector) = h.world().scene_endpoint(key, serializer).unwrap();
    let t = seconds.to_bits();
    rpc(
        &[scene, vehicle],
        selector,
        2,
        &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 7)],
    )
}

/// A touge driven to racing with the given scores installed.
struct Touge {
    h: Harness,
    run: Run,
    now: u64,
    members: Vec<(u16, u16)>,
}

fn race_touge(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
) -> Touge {
    let mut h = harness(world, content);
    h.listener.scoring = Some(scoring.clone());
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Intro);
    step(&mut h, vec![], &mut run, &mut now);
    now += 10_400;
    let intro = h.race().sequence.unwrap().1;
    step(
        &mut h,
        vec![logic(DRIFT_INTRO_READY, intro)],
        &mut run,
        &mut now,
    );
    let input = h.completed(intro);
    step(&mut h, vec![input], &mut run, &mut now);
    step(&mut h, vec![], &mut run, &mut now);
    let countdown = h.race().sequence.unwrap().1;
    let input = h.completed(countdown);
    step(&mut h, vec![input], &mut run, &mut now);
    step(&mut h, vec![], &mut run, &mut now);
    assert_eq!(h.race().phase, Phase::Racing);
    assert!(h.race().standings.is_some(), "touge standings seeded");
    install_scores(&mut h, &scoring, scores);
    let members = h
        .race()
        .ai
        .iter()
        .flat_map(|g| {
            g.racers
                .members
                .iter()
                .map(|m| (m.ids.participant, m.ids.vehicle))
        })
        .collect();
    Touge {
        h,
        run,
        now,
        members,
    }
}

impl Touge {
    /// Cross every checkpoint with `vehicle`; the last crossing's delivery.
    fn cross_all(&mut self, vehicle: u16) -> Delivered {
        let start = self.h.race().start.unwrap();
        let n = self.h.content.event().game_mode.checkpoints.len();
        let mut last = None;
        for i in 0..n {
            let seconds = start + 10. * (i + 1) as f64;
            let input = vehicle_crossing(&self.h, vehicle, i, seconds);
            last = Some(step(&mut self.h, vec![input], &mut self.run, &mut self.now));
        }
        last.unwrap()
    }
    /// Step to the holding timer's end; its delivery.
    fn run_out_timer(&mut self) -> Delivered {
        let due = self.h.race().holding.as_ref().unwrap().due_ms;
        assert!(self.now < due);
        self.now = due - 100;
        step(&mut self.h, vec![], &mut self.run, &mut self.now)
    }
    fn gm(&self, state: Gm) -> u16 {
        event_logic::selector(
            self.h.content.game_mode_layout(),
            self.h.content.state(state),
        )
        .unwrap()
    }
    fn outro(&self) -> u16 {
        event_logic::selector(
            self.h.content.game_mode_layout(),
            self.h.content.spawner(names::OUTRO_SEQUENCE).unwrap(),
        )
        .unwrap()
    }
}

fn touge_content(
    prepared: &event_logic::catalog::prepare::Prepared,
    id: &str,
) -> Arc<event_logic::Content> {
    Arc::new(
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .clone(),
    )
}

/// The human crosses first. Its crossing frame creates the holding logic,
/// deletes the restart, leave, driving-style and score logics and sends
/// Waypoints m1, Holding m0 and the game mode's event 2 on entity 8 (MRO
/// run 1 at 241.845 s). 5.0 s later the results frame creates the
/// participant set, restart, leave, awards and results logics and the outro
/// in that order, deletes the holding logic, and sends each AI's Waypoints
/// m1 and outro m0 in spawn order, then the human's Holding m1 and outro m0
/// (MRO run 1 at 246.944 s). The highest score places first and pays the
/// first tier; the lowest score places last and pays the "other" tier
/// (MRO run 3: 5th of 5, cash 500, REP 1,500 on touge_014_nar).
#[test]
fn a_touge_line_crossing_holds_then_places_by_score_in_the_official_order() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::TOUGE_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    assert_eq!(prepared.contents().count(), 14);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    for (human, place, (cash, rep)) in [(186_130, 1, (4_000, 13_500)), (10_374, 5, (500, 1_500))] {
        let content = touge_content(&prepared, "gameplay/gamemodes/touge_014_nar");
        let opponents = vec![46_543, 45_469, 39_887, 39_042];
        let mut t = race_touge(
            &world,
            content,
            scoring.clone(),
            &DriftScores { human, opponents },
        );
        let human_id = t.h.participant;
        let race = t.h.race().clone();
        let (restart, leave, style, score) = (
            race.logics[&Logic::Restart],
            race.logics[&Logic::Leave],
            race.logics[&Logic::DrivingStyle],
            race.logics[&Logic::Score],
        );
        let car = t.h.car;
        let delivered = t.cross_all(car);
        let holding = t.h.race().logics[&Logic::Holding];
        assert!(delivered.created().contains(&holding));
        let deleted = delivered.deleted();
        for ghost in [restart, leave, style, score] {
            assert!(deleted.contains(&ghost), "{ghost} deleted at the crossing");
        }
        let gm = t.h.race().game_mode;
        let entry = sent(&t.h, &delivered);
        let tail = &entry[entry.len() - 3..];
        assert_eq!(
            tail,
            [
                Sent::Call(t.gm(Gm::Waypoints), 1, Some(human_id)),
                Sent::Call(t.gm(Gm::Holding), 0, Some(human_id)),
                Sent::Fire(gm, 8, 2),
            ]
        );
        assert_eq!(t.h.race().deadline, None, "no DNF deadline in holding");
        // The timer, not the line, ends the touge.
        assert_eq!(t.h.race().phase, Phase::Racing);
        let delivered = t.run_out_timer();
        let race = t.h.race().clone();
        assert_eq!(race.phase, Phase::Outro);
        assert!(delivered.deleted().contains(&holding));
        let created = delivered.created();
        let order: Vec<u16> = [
            Logic::AddSet(1),
            Logic::Restart,
            Logic::Leave,
            Logic::Awards,
            Logic::Outro,
        ]
        .iter()
        .map(|l| race.logics[l])
        .chain(std::iter::once(race.sequence.unwrap().1))
        .collect();
        let seen: Vec<u16> = created
            .iter()
            .copied()
            .filter(|id| order.contains(id))
            .collect();
        assert_eq!(seen, order, "results frame creation order");
        let mut expected = Vec::new();
        for &(member, _) in &t.members {
            expected.push(Sent::Call(t.gm(Gm::Waypoints), 1, Some(member)));
            expected.push(Sent::Call(t.outro(), 0, Some(member)));
        }
        expected.push(Sent::Call(t.gm(Gm::Holding), 1, Some(human_id)));
        expected.push(Sent::Call(t.outro(), 0, Some(human_id)));
        assert_eq!(sent(&t.h, &delivered), expected, "results frame calls");
        let finish = race.finish.unwrap();
        assert_eq!((finish.position, finish.score), (place, Some(human)));
        let award = t.h.listener.scoring_state.pending_awards.back().unwrap();
        assert_eq!(award.event.as_ref().unwrap().cash, cash);
        assert_eq!(t.h.content.rewards_for_finish(finish).unwrap().rep, rep);
        // The Finished step sends nothing more.
        t.now += 100;
        let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
        assert!(sent(&t.h, &delivered).is_empty());
    }
}

/// An AI crosses first: it enters the holding state (Waypoints m1, Holding
/// m0, event 2 on entity 8) and starts the timer; the human need not cross.
/// At the timer the human leaves Waypoints in the results' frame, and two
/// frames later its outro m0 is followed by each AI's calls in spawn order,
/// the held AI leaving Holding (drift-prestige run 1, 1798.438-1803.736 s).
/// Placement is by score at the timer.
#[test]
fn an_ai_first_across_the_line_starts_the_timer_without_the_human() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = ["gameplay/gamemodes/touge_014_pres"];
    let prepared = installed.prepare(&ids);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let content = touge_content(&prepared, ids[0]);
    let opponents = vec![35_599, 277_533, 280_142, 41_916, 300_837, 278_638, 276_095];
    let human = 733_617;
    let mut t = race_touge(
        &world,
        content,
        scoring,
        &DriftScores {
            human,
            opponents: opponents.clone(),
        },
    );
    let human_id = t.h.participant;
    let (first, vehicle) = t.members[6];
    let delivered = t.cross_all(vehicle);
    let gm = t.h.race().game_mode;
    let entry = sent(&t.h, &delivered);
    assert_eq!(
        &entry[entry.len() - 3..],
        [
            Sent::Call(t.gm(Gm::Waypoints), 1, Some(first)),
            Sent::Call(t.gm(Gm::Holding), 0, Some(first)),
            Sent::Fire(gm, 8, 2),
        ]
    );
    // The human races on: its logics stay.
    assert!(t.h.race().logics.contains_key(&Logic::Score));
    assert!(!t.h.race().logics.contains_key(&Logic::Holding));
    let delivered = t.run_out_timer();
    assert_eq!(
        sent(&t.h, &delivered),
        [Sent::Call(t.gm(Gm::Waypoints), 1, Some(human_id))],
        "the results frame"
    );
    let between = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    assert!(
        sent(&t.h, &between).is_empty(),
        "{:?}",
        sent(&t.h, &between)
    );
    let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    let mut expected = vec![Sent::Call(t.outro(), 0, Some(human_id))];
    for &(member, _) in &t.members {
        let state = if member == first {
            Gm::Holding
        } else {
            Gm::Waypoints
        };
        expected.push(Sent::Call(t.gm(state), 1, Some(member)));
        expected.push(Sent::Call(t.outro(), 0, Some(member)));
    }
    assert_eq!(sent(&t.h, &delivered), expected, "the deferred outro calls");
    let finish = t.h.race().finish.unwrap();
    assert_eq!((finish.position, finish.score), (1, Some(human)));
}

/// The touge score logic ranks the imported banks and road positions as
/// the official host's does: with the human at 0 and one opponent at 3 the
/// human is 2nd of 7 and the window is 1-3 (official touge 002 at 93.498 s:
/// field 8 = 2; the creation's 13..15 = 1, 2, 3); last on the road its
/// multiplier is 1 + 0.2 x 1 = 1.2 (the creation's field 18), leading the
/// road of 7 it is 2.4 (158.5 s). The road position is the remaining route
/// distance (inferred, not traced).
#[test]
fn the_touge_score_logic_ranks_the_imported_banks_and_road_order() {
    use nfs_world::scoring::{program::Behavior, value::Value};
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&["gameplay/gamemodes/touge_002"]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let content = touge_content(&prepared, "gameplay/gamemodes/touge_002");
    let scoring = prepared
        .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
        .unwrap();
    let which = scoring.event_logic_kind(content.record_id()).unwrap();
    let bank = scoring.drift_result(which).unwrap().clone();
    let program = scoring.program(which).unwrap().clone();
    let road = crate::net::players::events::touge::road_property(&program, &bank).unwrap();
    assert_eq!(
        (road.channel.as_str(), road.port),
        ("gameplay/scoring/tougescorechannel", 635_200_989)
    );
    let node = |asset: &str, index: u32| {
        program
            .nodes
            .iter()
            .position(|n| {
                n.identity.asset == asset
                    && n.identity.index == index
                    && matches!(n.behavior, Behavior::Synced(_))
            })
            .unwrap() as u16
    };
    let logic = "gameplay/scoring/tougescorelogic";
    let list = "gameplay/scoring/participantscorelistlogic";
    let watched = [
        ("rank", node(logic, 5)),
        ("count", node(logic, 11)),
        ("13", node(list, 2)),
        ("14", node(list, 1)),
        ("15", node(list, 3)),
        ("multiplier", node(logic, 10)),
    ];
    let human = 438u16;
    let inputs = nfs_world::scoring::interpreter::Inputs {
        participant: u64::from(human),
        vehicle: None,
        others: vec![],
        participants: vec![],
        road: None,
        stats: None,
        now: 0.,
        time_scale: 1.,
    };
    let delays = nfs_world::scoring::delay::Sequence::new();
    let (mut session, _) = scoring.start_logic(which, &inputs, &delays, true).unwrap();
    session
        .set_participant_properties(&[(bank.clone(), 0)], &inputs)
        .unwrap();
    let apply = |session: &mut nfs_world::scoring::interpreter::Session,
                 banks: &BTreeMap<u16, i32>,
                 remaining: &BTreeMap<u16, i32>| {
        let imports = crate::net::players::events::touge::touge_imports(
            session,
            human,
            &bank,
            Some(&road),
            banks,
            remaining,
        );
        for (racer, list) in imports {
            session
                .import_participant_values(u64::from(racer), &list, &inputs)
                .unwrap();
        }
        watched
            .iter()
            .map(|(name, node)| {
                let port = nfs_world::scoring::properties::Port {
                    node: *node,
                    field: nfs_world::scoring::nodes::OUT,
                };
                (*name, session.read(port).unwrap())
            })
            .collect::<Vec<_>>()
    };
    let opponents = [716u16, 715, 719, 718, 717, 714];
    let mut banks: BTreeMap<u16, i32> = opponents.iter().map(|&p| (p, 0)).collect();
    banks.insert(717, 3);
    // The human trails the whole road.
    let mut remaining: BTreeMap<u16, i32> = opponents.iter().map(|&p| (p, 1_000_000)).collect();
    remaining.insert(human, 2_000_000);
    let seen = apply(&mut session, &banks, &remaining);
    assert_eq!(
        seen,
        [
            ("rank", Some(Value::Integer(2))),
            ("count", Some(Value::Integer(7))),
            ("13", Some(Value::Integer(1))),
            ("14", Some(Value::Integer(2))),
            ("15", Some(Value::Integer(3))),
            ("multiplier", Some(Value::Float(1.2))),
        ]
    );
    // The human leads the road: rank 7 of 7 by remaining distance.
    remaining.insert(human, 10);
    let seen = apply(&mut session, &banks, &remaining);
    assert_eq!(seen[5], ("multiplier", Some(Value::Float(2.4))));
    // Nothing changed, nothing is imported again.
    assert!(
        crate::net::players::events::touge::touge_imports(
            &session,
            human,
            &bank,
            Some(&road),
            &banks,
            &remaining
        )
        .is_empty()
    );
}

/// 80 s without progress ends the touge as a DNF: the cooldown replaces the
/// event logics and the human leaves through the DNF state, then the final
/// state and the root's end (official MRO run 4 at 1476.355 s: s22 m1, s21
/// m1, s90 m0, s90 m1, s5 m0, s0 m1, 79.998 s after the last progress). The
/// official host sends the calls in the deletion frame; this host sends them
/// one frame later, as for every family's DNF (not observed elsewhere).
#[test]
fn a_touge_without_progress_for_80_s_ends_as_a_dnf() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = ["gameplay/gamemodes/touge_014_nar"];
    let prepared = installed.prepare(&ids);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let content = touge_content(&prepared, ids[0]);
    let mut t = race_touge(
        &world,
        content,
        scoring,
        &DriftScores {
            human: 0,
            opponents: vec![29_091, 23_965, 21_293, 4_148],
        },
    );
    let human = t.h.participant;
    let start = t.h.race().start.unwrap();
    let input = vehicle_crossing(&t.h, t.h.car, 0, start + 5.);
    step(&mut t.h, vec![input], &mut t.run, &mut t.now);
    let deadline = t.h.race().deadline.unwrap();
    assert_eq!(deadline, t.now as f64 / 1000. + 80.);
    t.now = (deadline * 1000.) as u64 - 100;
    step(&mut t.h, vec![], &mut t.run, &mut t.now);
    assert!(t.h.race().holding.is_none());
    let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    let calls: Vec<(u16, u32)> = sent(&t.h, &delivered)
        .into_iter()
        .filter_map(|s| match s {
            Sent::Call(selector, method, Some(p)) if p == human => Some((selector, method)),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls[..5],
        [
            (t.gm(Gm::Dnf), 1),
            (t.gm(Gm::Waypoints), 1),
            (t.gm(Gm::DnfState), 0),
            (t.gm(Gm::DnfState), 1),
            (t.gm(Gm::Final), 0),
        ]
    );
    assert_eq!(
        (t.gm(Gm::Dnf), t.gm(Gm::DnfState), t.gm(Gm::Final)),
        (22, 90, 5)
    );
}
