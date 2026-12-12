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
pub(super) struct Touge {
    pub(super) h: Harness,
    pub(super) run: Run,
    pub(super) now: u64,
    pub(super) members: Vec<(u16, u16)>,
    /// The game-mode calls and fires of every `cross_all` crossing.
    crossings: Vec<Sent>,
    /// The intro: the logics the mode's start frame created (in order), the
    /// race logics at the start, and what went from the intro's end to the
    /// countdown.
    started: Vec<u16>,
    intro_logics: BTreeMap<Logic, u16>,
    intro_ended: Vec<u16>,
}

pub(super) fn race_touge(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
) -> Touge {
    race_touge_with(world, content, scoring, scores, |_| {})
}

/// `race_touge`, with `before_countdown` called just before the intro's
/// completion, whose pass creates the race logics (the countdown frame).
fn race_touge_with(
    world: &World,
    content: Arc<event_logic::Content>,
    scoring: Arc<crate::scoring::Content>,
    scores: &DriftScores,
    before_countdown: impl FnOnce(&mut Harness),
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
    let started = step(&mut h, vec![logic(START, area[1])], &mut run, &mut now).created();
    assert_eq!(h.race().phase, Phase::Intro);
    let intro_logics = h.race().logics.clone();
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
    before_countdown(&mut h);
    let mut intro_ended = step(&mut h, vec![input], &mut run, &mut now).deleted();
    intro_ended.extend(step(&mut h, vec![], &mut run, &mut now).deleted());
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
        crossings: Vec::new(),
        started,
        intro_logics,
        intro_ended,
    }
}

impl Touge {
    /// Cross every checkpoint with `vehicle`; the last crossing's delivery.
    pub(super) fn cross_all(&mut self, vehicle: u16) -> Delivered {
        let start = self.h.race().start.unwrap();
        let n = self.h.content.event().game_mode.checkpoints.len();
        let mut last = None;
        for i in 0..n {
            let seconds = start + 10. * (i + 1) as f64;
            let input = vehicle_crossing(&self.h, vehicle, i, seconds);
            let delivered = step(&mut self.h, vec![input], &mut self.run, &mut self.now);
            self.crossings.extend(sent(&self.h, &delivered));
            last = Some(delivered);
        }
        last.unwrap()
    }
    /// Step to the holding timer's end; its delivery.
    pub(super) fn run_out_timer(&mut self) -> Delivered {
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

/// E1285 row 74752 (`scoring::hosted_tests::SLIDE`): speed (m/s) and slip
/// angle (rad) of a drifting car.
const SLIDE: (f32, f32) = (10.973_022, 0.462_644_43);

/// Run the event's driving-style session beside the installed score logic,
/// as a race does, and slide in it until the crossing: its drift chain is
/// still open when the session retires (lane run 2 won-touge-014: nothing
/// in the results categories at the holding entry, 4,044 style banked by
/// the retire 5 ms later).
fn driving_style_session(t: &mut Touge, scoring: &crate::scoring::Content) {
    use crate::net::players::scoring::Entity;
    use nfs_world::scoring::interpreter::{Inputs, Vehicle};
    let which = scoring.event_kind(t.h.content.record_id()).unwrap();
    let ghost = t.h.race().logics[&Logic::DrivingStyle];
    let car = t.h.car;
    let inputs = |speed: Option<f32>, now: f64| Inputs {
        participant: u64::from(t.h.participant),
        vehicle: speed.map(|speed| {
            let mut vehicle = Vehicle::from_motion(
                u32::from(car),
                &nfs_world::replication::vehicle::chassis::Motion {
                    identity: 0,
                    revision: 0,
                    position: [0., 0., 0.],
                    quaternion: [0., 0., 0., 1.],
                    velocity: [speed * SLIDE.1.sin(), 0., speed * SLIDE.1.cos()],
                    angular_velocity: [0., 0., 0.],
                },
            )
            .unwrap();
            vehicle.airborne = Some(false);
            vehicle.state_3c230e35 = Some(false);
            vehicle
        }),
        others: vec![],
        participants: vec![],
        road: None,
        stats: None,
        now,
        time_scale: crate::scoring::TIME_SCALE,
    };
    let (mut session, _) = scoring
        .start(
            which,
            &inputs(None, 5.0),
            &t.h.listener.scoring_state.delays,
        )
        .unwrap();
    // 9 m/s, then the slide through 10 m/s for 4 s (30 Hz walks).
    for walk in 0..130u32 {
        let speed = if walk < 10 { 9. } else { SLIDE.0 };
        session
            .tick(1. / 30., &inputs(Some(speed), 5.0 + f64::from(walk) / 30.))
            .unwrap();
    }
    let live =
        t.h.listener
            .scoring_state
            .live
            .get_mut(&t.h.participant)
            .unwrap();
    live.entities.push(Entity {
        which,
        ghost,
        session,
        reports: vec![],
        started_ms: 4_000,
    });
}

type Properties = BTreeMap<nfs_content::scoring::participant_properties::Property, i32>;

/// The results' category properties (`presented_properties`).
fn presented(t: &Touge) -> Vec<nfs_content::scoring::participant_properties::Property> {
    t.h.content
        .presented_properties()
        .into_iter()
        .cloned()
        .collect()
}

/// The totals the live driving-style session `style` banks when its root
/// disable retires it now, computed on a copy without the server.
fn banked_properties(t: &Touge, scoring: &crate::scoring::Content, style: u16) -> Properties {
    let human = t.h.participant;
    let entity = t.h.listener.scoring_state.live[&human]
        .entities
        .iter()
        .find(|e| e.ghost == style)
        .unwrap();
    let program = scoring.program(entity.which).unwrap();
    let root = program
        .nodes
        .iter()
        .position(|n| n.class == "ParticipantLogicEntityData")
        .unwrap() as u16;
    let mut session = entity.session.clone();
    let inputs = nfs_world::scoring::interpreter::Inputs {
        participant: u64::from(human),
        vehicle: None,
        others: vec![],
        participants: vec![],
        road: None,
        stats: None,
        now: t.now as f64 / 1000.,
        time_scale: crate::scoring::TIME_SCALE,
    };
    session
        .event(root, crate::net::players::scoring::ROOT_DISABLED, &inputs)
        .unwrap();
    scoring
        .event_properties_for(entity.which, &session)
        .unwrap()
}

/// The open chain the retire banks goes into results [12] by the style
/// logic's field 11 (mirrored at 83), as officially observed for a single
/// chain: in 7 of the drift-prestige decode's 8 results the results' [12]
/// less the last replicated field 120 matches field 11 within 1, field 11 at
/// the chain's end where it ended before the results (pres-run1 results
/// 1298: 19,108 - 18,854.359 against 254.281) and at the results where it
/// was still open (field 14 true; contest results 4613: 25,721 - 20,660.865
/// against 5,060.198).
/// The eighth, contest results 1428, banks 634.2 more than field 11 for a
/// reason not known (contest 7679 had the same drift building at its finish
/// and matched); that exception is not modelled and this helper does not
/// cover it (module `touge`). The server's live session
/// `style`, one constructed chain, must bank its own field 11 into [12]'s
/// property; the increase is returned.
fn assert_chain_banks_field_11(
    t: &Touge,
    scoring: &crate::scoring::Content,
    style: u16,
    banked: &Properties,
) -> i32 {
    use nfs_world::scoring::value::Value;
    let entity = t.h.listener.scoring_state.live[&t.h.participant]
        .entities
        .iter()
        .find(|e| e.ghost == style)
        .unwrap();
    let Some(Value::Float(chain)) = scoring.synced_value(entity.which, &entity.session, 11) else {
        panic!("style logic field 11 unset");
    };
    assert_eq!(
        scoring.synced_value(entity.which, &entity.session, 83),
        Some(Value::Float(chain)),
        "field 83 mirrors field 11"
    );
    assert!(chain > 0., "the chain is open: {chain}");
    let layout =
        t.h.content
            .logic(
                event_logic::Owner::GameMode,
                t.h.content.family().results_logic(),
                0,
            )
            .unwrap();
    let property = layout.fields[12].mirrors.clone().expect("results [12]");
    let live = scoring
        .event_properties_for(entity.which, &entity.session)
        .unwrap();
    let increase =
        banked.get(&property).copied().unwrap_or(0) - live.get(&property).copied().unwrap_or(0);
    assert!(
        (f64::from(increase) - f64::from(chain)).abs() <= 1.,
        "[12] {property:?} banked +{increase} against field 11 {chain}"
    );
    increase
}

/// The results logic's creation in the results frame: each presented
/// category field must carry `banked`'s value; their sum, which the total
/// REP field adds to `credited` (tier and award), is returned after the
/// total is checked.
fn assert_results_present(
    t: &Touge,
    delivered: &Delivered,
    presented: &[nfs_content::scoring::participant_properties::Property],
    banked: &Properties,
    credited: i32,
) -> i32 {
    let results = t.h.race().logics[&Logic::Outro];
    let record = delivered
        .sections
        .iter()
        .chain(delivered.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .find(|r| r.id == results)
        .unwrap();
    let Some(nfs_world::replication::Initial::Entity { fields, .. }) = &record.initial else {
        panic!("results creation {record:?}");
    };
    let layout =
        t.h.content
            .logic(
                event_logic::Owner::GameMode,
                t.h.content.family().results_logic(),
                0,
            )
            .unwrap();
    use nfs_world::replication::entity::Initial as Field;
    let mut shown = 0;
    for (i, field) in layout.fields.iter().enumerate() {
        if let Some(p) = &field.mirrors
            && presented.contains(p)
        {
            let value = banked.get(p).copied().unwrap_or(0);
            assert_eq!(fields[i], Field::I32Property(Some(value)), "results [{i}]");
            shown += value;
        }
    }
    let total = shown + credited;
    assert!(
        fields.contains(&Field::I32Property(Some(total))),
        "results total {total}: {fields:?}"
    );
    shown
}

pub(super) fn touge_content(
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

/// The human crosses first. Its holding entry creates the holding logic,
/// deletes the restart, leave, driving-style and score logics and sends
/// Waypoints m1, Holding m0 and the game mode's event 2 on entity 8 (the
/// entry frame of MRO run 1 at 241.845 s; this host enters in the final
/// crossing's frame, officially 0.5 s later from an untraced trigger). The
/// human's driving-style
/// session retires after the entry, its root disable banking the open drift
/// chain, and the results present those categories and add them to the
/// total REP, whether the retire ran before the timer or not. 5.0 s later
/// the results frame creates the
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
    // The first touge's session retires in a scoring pass before the timer
    // (the server's order); the second is still live at the timer.
    for (human, place, (cash, rep), retired) in [
        (186_130, 1, (4_000, 13_500), true),
        (10_374, 5, (500, 1_500), false),
    ] {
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
        driving_style_session(&mut t, &scoring);
        // The drift chain is open: the results categories are still empty,
        // and only the root disable that retires the session banks it.
        let presented = presented(&t);
        let live = t.h.listener.event_scoring_properties(human_id);
        assert!(!live.is_empty(), "the session's totals");
        assert!(
            presented
                .iter()
                .all(|p| live.get(p).copied().unwrap_or(0) == 0),
            "{live:?}"
        );
        let banked = banked_properties(&t, &scoring, style);
        let categories: i32 = presented
            .iter()
            .map(|p| banked.get(p).copied().unwrap_or(0))
            .sum();
        assert!(
            categories > 0,
            "the retire banks the open chain: {banked:?}"
        );
        let car = t.h.car;
        let delivered = t.cross_all(car);
        let holding = t.h.race().logics[&Logic::Holding];
        if retired {
            // Its sessions retire on the next scoring pass, whose root
            // disable banks the chain as its own credit.
            t.h.listener.advance_scoring(t.now).unwrap();
            assert!(
                t.h.listener.event_scoring_properties(human_id).is_empty(),
                "the human's sessions retired after the entry"
            );
            let bank =
                t.h.listener
                    .scoring_state
                    .pending_awards
                    .iter()
                    .find(|a| a.event.is_none())
                    .unwrap();
            assert_eq!(bank.credit.total, categories);
        }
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
        assert_eq!(finish.participants, 5);
        let award = t.h.listener.scoring_state.pending_awards.back().unwrap();
        assert_eq!(award.event.as_ref().unwrap().cash, cash);
        assert_eq!(t.h.content.rewards_for_finish(finish).unwrap().rep, rep);
        // The results present the categories the retire banked, and their
        // total REP adds them to the tier and the award (official MRO run 1:
        // [9]..[13] 11,775 in all, [15] 26,275 = 11,775 + 13,500 + 1,000).
        let shown = assert_results_present(&t, &delivered, &presented, &banked, award.credit.total);
        assert_eq!(shown, categories);
        // The Finished step sends nothing more.
        t.now += 100;
        let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
        assert!(sent(&t.h, &delivered).is_empty());
    }
}

/// A touge's crossings refresh the DNF deadline alone: no Waypoints m2
/// (Progress) announces them (official: none in MRO runs 1-6 against 404
/// s22 m0, none in the outlaw touge 002, Amy touge 010 or drift-prestige
/// runs 1-3).
#[test]
fn a_touge_crossing_refreshes_its_dnf_without_announcing_progress() {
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
            human: 10,
            opponents: vec![40, 30, 20, 5],
        },
    );
    let human_id = t.h.participant;
    let (ai, ai_car) = t.members[0];
    let car = t.h.car;
    t.cross_all(car);
    t.cross_all(ai_car);
    let n = t.h.content.event().game_mode.checkpoints.len();
    for racer in [human_id, ai] {
        let dnf = Sent::Call(t.gm(Gm::Dnf), 0, Some(racer));
        assert_eq!(
            t.crossings.iter().filter(|s| **s == dnf).count(),
            n,
            "{racer}"
        );
    }
    let waypoints = t.gm(Gm::Waypoints);
    assert!(
        !t.crossings
            .iter()
            .any(|s| matches!(s, Sent::Call(sel, 2, _) if *sel == waypoints)),
        "{:?}",
        t.crossings
    );
}

/// A touge's intro participant set is created in the mode's start frame
/// beside the intro's participant logic, and goes with that logic and the
/// intro sequence at the intro's end; no participant set lives through the
/// race (official MRO runs 1-6: addsetparticipantnoevent 650 at 88.639 s,
/// deleted at 99.339 s with genericintroparticipantlogic 653 and
/// driftintrosequence 654; outlaw touge 002 726 at 80.498 -> 91.399 s; Amy
/// touge 010 1953 at 1932.399 -> 1943.100 s). The other families create
/// theirs in the countdown frame (E1288 R5). Their order inside the start
/// frame is not grounded and not checked: MRO and outlaw send the set
/// first, Amy touge 010 sends the intro's participant logic (1956) before
/// the set (1953; grounding/touge/tl/amy-medium-all.tsv rows 10198-10201).
#[test]
fn a_touge_participant_set_lives_with_its_intro() {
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
    let t = race_touge(
        &world,
        content,
        scoring,
        &DriftScores {
            human: 10,
            opponents: vec![40, 30, 20, 5],
        },
    );
    let set = t.intro_logics.get(&Logic::AddSet(0)).copied();
    let intro = t.intro_logics[&Logic::Intro];
    let set = set.expect("the participant set at the mode's start");
    for ghost in [set, intro] {
        assert!(
            t.started.contains(&ghost),
            "{ghost} created in the mode's start frame: {:?}",
            t.started
        );
        assert!(
            t.intro_ended.contains(&ghost),
            "{ghost} deleted at the intro's end"
        );
    }
    assert!(!t.h.race().logics.contains_key(&Logic::AddSet(0)));
}

/// An AI crosses first: it enters the holding state (Waypoints m1, Holding
/// m0, event 2 on entity 8) and starts the timer; the human need not cross.
/// At the timer every racer moves to the outro in the results' frame: the
/// unheld human, the unheld AI in spawn order, then the held AI leaving
/// Holding (the drift-prestige runs: every unheld AI before every held
/// racer). Placement is by score at the timer.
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
    let mut expected = vec![
        Sent::Call(t.gm(Gm::Waypoints), 1, Some(human_id)),
        Sent::Call(t.outro(), 0, Some(human_id)),
    ];
    for &(member, _) in &t.members {
        if member != first {
            expected.push(Sent::Call(t.gm(Gm::Waypoints), 1, Some(member)));
            expected.push(Sent::Call(t.outro(), 0, Some(member)));
        }
    }
    expected.push(Sent::Call(t.gm(Gm::Holding), 1, Some(first)));
    expected.push(Sent::Call(t.outro(), 0, Some(first)));
    assert_eq!(sent(&t.h, &delivered), expected, "the results frame");
    let finish = t.h.race().finish.unwrap();
    assert_eq!((finish.position, finish.score), (1, Some(human)));
    assert_eq!(finish.participants, 8);
    // Nothing waits for a later frame.
    t.now += 100;
    let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    assert!(sent(&t.h, &delivered).is_empty());
}

/// An AI crosses first and the timer runs out with the human on the course
/// and its drift chain open (the drift-prestige shape: the human never held
/// in pres-run1/2/3). The human's driving-style session retires after the
/// results, its root disable banking the open chain and crediting it; the
/// results present those banked categories, and their total REP adds them to
/// the tier and the award, so the presented total is what the human is
/// credited. Official (drift-prestige, fixed-decoder decode with rows,
/// lane-touge-r3): in pres-run1 the human's style logic 459 last replicates
/// its categories at 1,802.437 s (field 120 18,854.359), its chain ends at
/// 1,803.238 s without a category update with field 11 (mirrored at 83) at
/// 254.281, and the results at 1,803.444 s, which delete 459, present [12]
/// 19,108 = 18,854.359 + 254.281: the chain still open at the timer,
/// banked.
#[test]
fn an_unheld_human_s_results_present_what_its_retire_banks() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = ["gameplay/gamemodes/touge_014_nar"];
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
    let human = 186_130;
    let mut t = race_touge(
        &world,
        content,
        scoring.clone(),
        &DriftScores {
            human,
            opponents: vec![46_543, 45_469, 39_887, 39_042],
        },
    );
    let human_id = t.h.participant;
    let style = t.h.race().logics[&Logic::DrivingStyle];
    driving_style_session(&mut t, &scoring);
    let presented = presented(&t);
    let banked = banked_properties(&t, &scoring, style);
    let categories: i32 = presented
        .iter()
        .map(|p| banked.get(p).copied().unwrap_or(0))
        .sum();
    assert!(
        categories > 0,
        "the retire banks the open chain: {banked:?}"
    );
    assert_chain_banks_field_11(&t, &scoring, style, &banked);
    let (first, vehicle) = t.members[0];
    t.cross_all(vehicle);
    let holding = t.h.race().holding.clone().unwrap();
    let entered: Vec<u16> = holding.entered.iter().map(|(p, _)| *p).collect();
    assert_eq!(entered, [first]);
    assert_eq!(holding.style, None, "the human is on the course");
    // The chain is still open at the timer: the live categories are empty.
    let live = t.h.listener.event_scoring_properties(human_id);
    assert!(
        presented
            .iter()
            .all(|p| live.get(p).copied().unwrap_or(0) == 0),
        "{live:?}"
    );
    let delivered = t.run_out_timer();
    let race = t.h.race().clone();
    assert_eq!(race.phase, Phase::Outro);
    let finish = race.finish.unwrap();
    assert_eq!((finish.position, finish.score), (1, Some(human)));
    let awards = &t.h.listener.scoring_state.pending_awards;
    let award = awards.iter().find(|a| a.event.is_some()).unwrap();
    assert_eq!(award.event.as_ref().unwrap().cash, 4_000);
    assert_eq!(t.h.content.rewards_for_finish(finish).unwrap().rep, 13_500);
    let shown = assert_results_present(&t, &delivered, &presented, &banked, award.credit.total);
    assert_eq!(shown, categories);
    // The retire after the results credits exactly what they present.
    let bank = awards.iter().find(|a| a.event.is_none()).unwrap();
    assert_eq!(bank.credit.total, categories);
    assert!(
        t.h.listener.event_scoring_properties(human_id).is_empty(),
        "the human's session retired with the results"
    );
}

/// A drift contest's timer ends it with the human's drift chain open: the
/// finish banks the session in the same step (`bank_event_scoring`), and the
/// results present those banked categories, not the live session's.
/// Official (drift-prestige, fixed-decoder decode with rows, lane-touge-r3):
/// in all five drift contests the results present at least the human's last
/// replicated categories, and more wherever a chain was open; results 4613
/// at 751.534 s present [9] 26,561 and [12] 25,721 while the human's style
/// logic 3377 last replicated 23,128.885 and 20,660.865 and was still
/// drifting (field 14 true) with field 11 at 5,060.198, the [12] increase
/// (25,721 - 20,660.865 = 5,060.1).
#[test]
fn a_drift_contest_s_results_present_what_its_finish_banks() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/driftcontest_029_nar";
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let content = touge_content(&prepared, id);
    let human = 186_130;
    let mut t = race_touge(
        &world,
        content,
        scoring.clone(),
        &DriftScores {
            human,
            opponents: vec![46_543, 45_469, 39_887],
        },
    );
    let human_id = t.h.participant;
    let style = t.h.race().logics[&Logic::DrivingStyle];
    driving_style_session(&mut t, &scoring);
    let presented = presented(&t);
    let banked = banked_properties(&t, &scoring, style);
    let categories: i32 = presented
        .iter()
        .map(|p| banked.get(p).copied().unwrap_or(0))
        .sum();
    assert!(
        categories > 0,
        "the retire banks the open chain: {banked:?}"
    );
    assert_chain_banks_field_11(&t, &scoring, style, &banked);
    // The chain is still open at the timer: the live categories are empty.
    let live = t.h.listener.event_scoring_properties(human_id);
    assert!(
        presented
            .iter()
            .all(|p| live.get(p).copied().unwrap_or(0) == 0),
        "{live:?}"
    );
    let start = t.h.race().start.unwrap();
    let time = t.h.content.event().game_mode.event_time.unwrap();
    t.now = ((start + f64::from(time)) * 1000.) as u64 + 50;
    let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    let race = t.h.race().clone();
    assert_eq!(race.phase, Phase::Outro);
    assert!(race.holding.is_none(), "a contest never holds");
    let awards = &t.h.listener.scoring_state.pending_awards;
    let award = awards.iter().find(|a| a.event.is_some()).unwrap();
    let shown = assert_results_present(&t, &delivered, &presented, &banked, award.credit.total);
    assert_eq!(shown, categories);
    // The finish's bank credits exactly what the results present.
    let bank = awards.iter().find(|a| a.event.is_none()).unwrap();
    assert_eq!(bank.credit.total, categories);
    assert!(
        t.h.listener.event_scoring_properties(human_id).is_empty(),
        "the human's session retired with the finish"
    );
}

/// A previous event's retired driving-style totals never stand in for a new
/// race's. The race's driving-style logic here reuses the ghost of the
/// retired one (ghost numbers are reused), and its session has not started
/// by the finish: the countdown frame that creates the race logics dropped
/// the retired totals, so the results present the live (empty) categories,
/// not the previous event's.
#[test]
fn a_previous_event_s_retired_totals_are_never_presented_for_a_new_race() {
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/driftcontest_029_nar";
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let content = touge_content(&prepared, id);
    let scores = DriftScores {
        human: 186_130,
        opponents: vec![46_543, 45_469, 39_887],
    };
    // The ghost this race's driving-style logic gets (allocation is
    // deterministic).
    let style = race_touge(&world, content.clone(), scoring.clone(), &scores)
        .h
        .race()
        .logics[&Logic::DrivingStyle];
    let presented: Vec<_> = content
        .presented_properties()
        .into_iter()
        .cloned()
        .collect();
    assert!(!presented.is_empty());
    let stale: Properties = presented.iter().map(|p| (p.clone(), 7_777)).collect();
    let mut t = race_touge_with(&world, content, scoring.clone(), &scores, |h| {
        h.listener
            .scoring_state
            .retired_event
            .insert(h.participant, (style, stale.clone()));
    });
    assert_eq!(
        t.h.race().logics[&Logic::DrivingStyle],
        style,
        "the race's driving-style logic reuses the retired ghost"
    );
    let start = t.h.race().start.unwrap();
    let time = t.h.content.event().game_mode.event_time.unwrap();
    t.now = ((start + f64::from(time)) * 1000.) as u64 + 50;
    let delivered = step(&mut t.h, vec![], &mut t.run, &mut t.now);
    assert_eq!(t.h.race().phase, Phase::Outro);
    let awards = &t.h.listener.scoring_state.pending_awards;
    let award = awards.iter().find(|a| a.event.is_some()).unwrap();
    let shown = assert_results_present(
        &t,
        &delivered,
        &presented,
        &Properties::new(),
        award.credit.total,
    );
    assert_eq!(shown, 0);
}

/// Every unheld AI leaves before every held racer (drift-prestige runs 1-3;
/// MRO runs 1, 3 and 6 with the human held), and an AI that timed out still
/// counts among the participants (the server's `rewards_for_finish` rule:
/// departures must not reduce them; not a touge observation): the human is
/// 4th of 5, not last of 4. The held racers' order among themselves is not
/// grounded (pres-run2 fits reverse entry order, pres-run1 does not; no run
/// holds the human beside an AI), so only their set is checked.
#[test]
fn unheld_racers_leave_before_held_ones_and_a_timed_out_ai_still_counts() {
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
            human: 10,
            opponents: vec![100, 90, 80, 5],
        },
    );
    let human_id = t.h.participant;
    let start = t.h.race().start.unwrap();
    // The last-spawned AI crosses the first checkpoint first and then
    // stalls; every other racer crosses it after, so only the stalled AI's
    // deadline (armed at each crossing, 80 s) runs out first.
    let (stalled, stalled_car) = t.members[3];
    let input = vehicle_crossing(&t.h, stalled_car, 0, start + 5.);
    step(&mut t.h, vec![input], &mut t.run, &mut t.now);
    let due = t.h.race().ai.as_ref().unwrap().deadlines[&stalled];
    let (a, a_car) = t.members[0];
    let (b, b_car) = t.members[1];
    let (c, c_car) = t.members[2];
    let racers = [t.h.car, a_car, b_car, c_car];
    for _ in 0..5 {
        step(&mut t.h, vec![], &mut t.run, &mut t.now);
    }
    for car in racers {
        let input = vehicle_crossing(&t.h, car, 0, start + 6.);
        step(&mut t.h, vec![input], &mut t.run, &mut t.now);
    }
    t.now = (due * 1000.) as u64 - 100;
    step(&mut t.h, vec![], &mut t.run, &mut t.now);
    let progress = t.h.race().progress.clone().unwrap();
    assert!(progress.participant(stalled).unwrap().withdrawn);
    for (racer, _) in &t.members[..3] {
        assert!(!progress.participant(*racer).unwrap().withdrawn, "{racer}");
    }
    assert!(t.h.race().phase == Phase::Racing, "the human races on");
    // Every racer's course checkpoints before the line, inside each
    // racer's 80 s, then a's, b's and the human's line crossings in
    // successive frames, inside the holding timer; c stays on the course.
    let n = t.h.content.event().game_mode.checkpoints.len();
    for i in 1..n - 1 {
        for car in racers {
            let input = vehicle_crossing(&t.h, car, i, start + 100. + i as f64);
            step(&mut t.h, vec![input], &mut t.run, &mut t.now);
        }
    }
    for car in [a_car, b_car, t.h.car] {
        let input = vehicle_crossing(&t.h, car, n - 1, start + 200.);
        step(&mut t.h, vec![input], &mut t.run, &mut t.now);
    }
    let holding = t.h.race().holding.clone().unwrap();
    let entered: Vec<u16> = holding.entered.iter().map(|(p, _)| *p).collect();
    assert_eq!(entered, [a, b, human_id]);
    let delivered = t.run_out_timer();

    let calls = sent(&t.h, &delivered);
    assert_eq!(
        calls[..2],
        [
            Sent::Call(t.gm(Gm::Waypoints), 1, Some(c)),
            Sent::Call(t.outro(), 0, Some(c)),
        ],
        "the unheld AI first"
    );
    let mut held: Vec<u16> = calls[2..]
        .chunks(2)
        .map(|pair| match pair {
            [
                Sent::Call(state, 1, Some(racer)),
                Sent::Call(outro, 0, Some(again)),
            ] if *state == t.gm(Gm::Holding) && *outro == t.outro() && racer == again => *racer,
            _ => panic!("a held racer's Holding m1 and outro m0: {pair:?}"),
        })
        .collect();
    held.sort_unstable();
    let mut entered = vec![a, b, human_id];
    entered.sort_unstable();
    assert_eq!(held, entered, "every held racer, after the unheld");
    let finish = t.h.race().finish.unwrap();
    assert_eq!((finish.position, finish.participants), (4, 5));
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
            u64::from(human),
            &bank,
            Some(&road),
            banks,
            remaining,
        );
        for (key, list) in imports {
            session
                .import_participant_values(key, &list, &inputs)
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
            u64::from(human),
            &bank,
            Some(&road),
            &banks,
            &remaining
        )
        .is_empty()
    );
}

/// Touge 014 (narrative), four opponents: the driver banks a slide in its
/// own score session (persona key, as the server starts it) while moving
/// along the road, whose remaining distance the server's own per-walk import
/// (`touge_imports`) puts in the session; the first opponent's host session
/// (its participant key) holds a bank of 100,000. Nothing is put in the
/// driver's store by hand. The touge's drift core scores only while its
/// own racer's road position moves (`driftscorerouteenforcinglogicprefab`),
/// so the driver's position must arrive under its session's key. The
/// driver's line entry holds the driver's own bank, and the timer places the
/// opponent first and the driver second with it (#409 r37: the driver's
/// position arrived under the event participant, its chain never moved, and
/// its bank was read there too, as 0).
// Spec: EVT-TOU-001
#[test]
fn a_touge_holds_and_places_the_drivers_and_an_opponents_own_banks() {
    let Some(mut installed) = installed() else {
        return;
    };
    // The first opponent's bank, in its own session under its own key.
    const OPPONENT: i32 = 100_000;
    let id = "gameplay/gamemodes/touge_014_nar";
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let mut t = race_touge(
        &world,
        touge_content(&prepared, id),
        scoring.clone(),
        &DriftScores {
            human: 0,
            opponents: vec![OPPONENT, 0, 0, 0],
        },
    );
    let (persona, human_id, car) = (t.h.listener.persona, t.h.participant, t.h.car);
    let start = t.h.race().start.unwrap();
    let first = t.members[0].0;
    let racers: Vec<u16> = std::iter::once(human_id)
        .chain(t.members.iter().map(|m| m.0))
        .collect();
    unseeded_human(&mut t.h, &scoring);
    let entity =
        t.h.listener
            .scoring_state
            .live
            .get_mut(&human_id)
            .unwrap()
            .entities
            .iter_mut()
            .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))
            .unwrap();
    let which = entity.which;
    let bank_property = scoring.drift_result(which).unwrap().clone();
    let road_property = crate::net::players::events::touge::road_property(
        scoring.program(which).unwrap().as_ref(),
        &bank_property,
    )
    .unwrap();
    // Every racer 2 km from the line; the racer whose session walks closes
    // 0.4 m a walk (12 m/s). The server's import of each walk, on the
    // session owner's key.
    let imports = |own: u16, own_key: u64| {
        let (bank_property, road_property, racers) = (&bank_property, &road_property, &racers);
        move |session: &mut nfs_world::scoring::interpreter::Session,
              inputs: &nfs_world::scoring::interpreter::Inputs,
              walk: u32| {
            let road: BTreeMap<u16, i32> = racers
                .iter()
                .map(|&r| (r, 2_000_000 - if r == own { 400 * walk as i32 } else { 0 }))
                .collect();
            for (key, values) in crate::net::players::events::touge::touge_imports(
                session,
                own,
                own_key,
                bank_property,
                Some(road_property),
                &BTreeMap::new(),
                &road,
            ) {
                session
                    .import_participant_values(key, &values, inputs)
                    .unwrap();
            }
        }
    };
    let (human, _) = bank_a_slide_with(
        &scoring,
        which,
        &mut entity.session,
        persona,
        car,
        start,
        40,
        imports(human_id, persona),
    );
    assert_eq!(
        entity
            .session
            .participant_property(u64::from(human_id), &bank_property),
        None
    );
    assert!(human > 0 && OPPONENT > human, "{OPPONENT} > {human} > 0");
    let ai = &t.h.listener.scoring_state.drift_ai[&first];
    assert_eq!(
        ai.session.participant_property(persona, &bank_property),
        None,
        "the opponent's session holds nothing under the driver's key"
    );
    let content = t.h.content.clone();
    assert_eq!(
        t.h.listener.event_drift_score(&content, human_id),
        Some(human)
    );
    assert_eq!(
        t.h.listener
            .event_drift_opponent_scores(&content, human_id)
            .get(&first),
        Some(&OPPONENT)
    );
    t.cross_all(car);
    assert_eq!(
        t.h.race().holding.as_ref().unwrap().entered,
        [(human_id, human)],
        "the line entry holds the driver's bank"
    );
    t.run_out_timer();
    let finish = t.h.race().finish.unwrap();
    assert_eq!((finish.position, finish.score), (2, Some(human)));
}

/// Touge 014 (narrative) through the server's own scoring pass
/// (`advance_scoring`, its `scoring_tick` touge imports): the pass starts
/// the driver's score session (`scoring_inputs`) and the opponents' host
/// sessions (`advance_drift_ai`) itself, on the world's delay order; the
/// driver's car reports a slide at 30 Hz while the race grid's remaining
/// distances fall (the driver's 0.4 m and every opponent's 0.3 m a walk).
/// The first opponent's host session holds a bank of 100,000 under its own
/// key (an opponent's own slide is not constructed here). The driver's
/// persona, the driver's event participant and the opponents' participant
/// ids are all different numbers, so a key can only be right on purpose.
/// Each session's own racer goes in under the key its session writes under:
/// the driver's road position under the persona (so its chain moves and
/// banks), the opponent's own road row under its participant id in its host
/// session; the opponent's bank is read under its participant id and
/// reaches the driver's session there (#409 r37: review mutations of the
/// three touge keys in `scoring_tick` went uncaught).
// Spec: EVT-TOU-001
#[test]
fn the_scoring_pass_imports_and_banks_each_touge_racer_under_its_own_key() {
    use nfs_world::replication::vehicle::chassis::Controls;
    let Some(mut installed) = installed() else {
        return;
    };
    const OPPONENT: i32 = 100_000;
    let id = "gameplay/gamemodes/touge_014_nar";
    let prepared = installed.prepare(&[id]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let mut t = race_touge(
        &world,
        touge_content(&prepared, id),
        scoring.clone(),
        &DriftScores {
            human: 0,
            opponents: vec![0; 4],
        },
    );
    let (persona, human, car) = (t.h.listener.persona, t.h.participant, t.h.car);
    // The pass starts every session itself: none installed by hand.
    t.h.listener.scoring_state.live.remove(&human);
    t.h.listener.scoring_state.drift_ai.clear();
    // The scoring pass keeps the sessions of a participant presented in
    // free roam (`desired_scoring`).
    let mut lifecycle = PlayerListener::new(persona);
    enter_free_roam(&mut lifecycle, human);
    t.h.listener.participants = lifecycle.participants;
    t.h.listener.free_roam_presented.insert(human);
    let opponents: Vec<u16> = t.members.iter().map(|m| m.0).collect();
    let first = opponents[0];
    // No two keys coincide: persona, driver participant, every opponent.
    let mut keys: Vec<u64> = [persona, u64::from(human)]
        .into_iter()
        .chain(opponents.iter().map(|&o| u64::from(o)))
        .collect();
    let count = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), count, "distinct keys: {keys:?}");
    let which = scoring
        .event_logic_kind(t.h.content.record_id())
        .expect("touge score logic attached");
    let bank = scoring.drift_result(which).unwrap().clone();
    let road = crate::net::players::events::touge::road_property(
        scoring.program(which).unwrap().as_ref(),
        &bank,
    )
    .unwrap();
    let host = HOST_SELECTOR as u8;
    let remaining =
        |racer: u16, walk: i32| 2_000_000 - walk * if racer == human { 400 } else { 300 };
    let start = t.now;
    let mut walk = 0i32;
    let mut banked = 0;
    // 9 m/s for 10 walks, the slide for 40, then straight on at the slide's
    // speed until the score logic banks (60 s at most).
    while walk < 10 + 40 + 1_800 {
        let (speed, angle) = match walk {
            0..10 => (9., BANKED_SLIDE.1),
            10..50 => BANKED_SLIDE,
            _ => (BANKED_SLIDE.0, 0.),
        };
        let now = start + (u64::try_from(walk).unwrap() * 1000).div_ceil(30);
        let grid =
            t.h.listener
                .event_state
                .entries
                .get_mut(&human)
                .unwrap()
                .race
                .as_mut()
                .unwrap()
                .ai
                .as_mut()
                .unwrap();
        grid.remaining = std::iter::once(human)
            .chain(opponents.iter().copied())
            .map(|r| (r, remaining(r, walk)))
            .collect();
        let players = &mut t.h.listener.players;
        let previous = players.vehicle_physics(host, persona, car).unwrap();
        let mut motion = previous.decode([0.; 3]).unwrap();
        motion.velocity = [speed * angle.sin(), 0., speed * angle.cos()];
        motion.quaternion = [0., 0., 0., 1.];
        motion.angular_velocity = [0.; 3];
        let physics = motion.encode([0.; 3], &Controls::new(0).unwrap()).unwrap();
        players
            .set_vehicle_physics(host, persona, car, physics)
            .unwrap();
        players.record_pose(car, now).unwrap();
        t.h.listener.scoring_state.reported.insert(car);
        t.h.listener.advance_scoring(now).unwrap();
        t.h.listener.outbound.entries.clear();
        t.h.listener.outbound.sections.clear();
        t.h.listener.outbound.rpcs.clear();
        if walk == 30 {
            // The opponent's bank, in the host session the pass started,
            // under the key that session starts on; after that session's
            // own startup has zeroed it (0.5 s after its start, walk 15).
            let ai =
                t.h.listener
                    .scoring_state
                    .drift_ai
                    .get_mut(&first)
                    .expect("the pass started the opponent's session");
            let inputs = crate::net::players::scoring::idle_inputs(u64::from(first), now);
            ai.session
                .set_participant_properties(&[(bank.clone(), OPPONENT)], &inputs)
                .unwrap();
        }
        walk += 1;
        if walk > 50 {
            banked = t.h.listener.event_drift_score(&t.h.content, human).unwrap();
            if banked > 0 {
                break;
            }
        }
    }
    let last = walk - 1;
    let session = &t.h.listener.scoring_state.live[&human]
        .entities
        .iter()
        .find(|e| e.which == which)
        .expect("the pass started the driver's score session")
        .session;
    assert_eq!(
        (
            session.participant_property(persona, &road),
            session.participant_property(u64::from(human), &road),
        ),
        (Some(remaining(human, last)), None),
        "the driver's road position is imported under its persona"
    );
    assert!(banked > 0, "the driver banks its slide: {banked}");
    let ai = &t.h.listener.scoring_state.drift_ai[&first].session;
    assert_eq!(
        ai.participant_property(u64::from(first), &bank),
        Some(OPPONENT)
    );
    assert_eq!(
        session.participant_property(u64::from(first), &bank),
        Some(OPPONENT),
        "the opponent's bank reaches the driver's session under its key"
    );
    assert_eq!(
        (
            ai.participant_property(u64::from(first), &road),
            ai.participant_property(persona, &road),
        ),
        (Some(remaining(first, last)), None),
        "the opponent's own road row is under its key in its host session"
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
fn spec_touge(id: &str, human: i32, opponents: Vec<i32>) -> Touge {
    let mut installed = installed().expect("requires the installed Touge event");
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    race_touge(
        &world,
        touge_content(&prepared, id),
        scoring,
        &DriftScores { human, opponents },
    )
}

// Executes: EVT-TOU-002
// Spec: EVT-TOU-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_tou_002() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/touge.feature"
        )),
        "EVT-TOU-002",
        || {
            spec_touge(
                "gameplay/gamemodes/touge_014_pres",
                733_617,
                vec![35_599, 277_533, 280_142, 41_916, 300_837, 278_638, 276_095],
            )
        },
        |t, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the driver has the highest banked score but is still racing their Touge route",
                ) => {
                    assert!(t.h.race().finish.is_none());
                    assert_eq!(t.members.len(), 7);
                }
                ("When", "one opponent reaches the line before the driver") => {
                    let (opponent, car) = t.members[6];
                    let delivered = t.cross_all(car);
                    let calls = sent(&t.h, &delivered);
                    assert!(calls.contains(&Sent::Call(t.gm(Gm::Holding), 0, Some(opponent))));
                    assert!(t.h.race().logics.contains_key(&Logic::Score));
                }
                (
                    "Then",
                    "at the end of the holding timer the driver finishes first on score without crossing the line",
                ) => {
                    t.run_out_timer();
                    let finish = t.h.race().finish.unwrap();
                    assert_eq!(
                        (finish.position, finish.score, finish.participants),
                        (1, Some(733_617), 8)
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: EVT-QUIT-003
// Spec: EVT-QUIT-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_quit_003() {
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/events/leaving-timeout-crash.feature"
        )),
        "EVT-QUIT-003",
        || {
            (
                spec_touge(
                    "gameplay/gamemodes/touge_014_nar",
                    0,
                    vec![29_091, 23_965, 21_293, 4_148],
                ),
                0,
            )
        },
        |(t, last_progress), keyword, instruction| {
            match (keyword, instruction) {
                ("Given", "the driver crosses a checkpoint during an active touge") => {
                    let start = t.h.race().start.unwrap();
                    let crossing = vehicle_crossing(&t.h, t.h.car, 0, start + 5.);
                    step(&mut t.h, vec![crossing], &mut t.run, &mut t.now);
                    *last_progress = t.now;
                }
                ("When", "the driver goes eighty seconds without another checkpoint") => {
                    t.now = *last_progress + 79_800;
                    step(&mut t.h, vec![], &mut t.run, &mut t.now);
                    assert_eq!(t.h.race().exit, None);
                    assert!(t.h.race().holding.is_none());
                }
                (
                    "Then",
                    "the server ends the attempt through the DNF state without a finish award",
                ) => {
                    step(&mut t.h, vec![], &mut t.run, &mut t.now);
                    assert_eq!(t.h.race().exit, Some(Exit::TimedOut));
                    let final_tick = step(&mut t.h, vec![], &mut t.run, &mut t.now);
                    let calls = sent(&t.h, &final_tick);
                    assert!(calls.contains(&Sent::Call(
                        t.gm(Gm::DnfState),
                        0,
                        Some(t.h.participant)
                    )));
                    assert!(calls.contains(&Sent::Call(t.gm(Gm::Final), 0, Some(t.h.participant))));
                    assert!(
                        t.h.listener
                            .scoring_state
                            .pending_awards
                            .iter()
                            .all(|award| award.event.is_none())
                    );
                }
                _ => return false,
            }
            true
        },
    );
}

/// A touge's race time is the same whole milliseconds at any clock reading:
/// a race started at 4,000 readings 50 ms apart (the start is the reading
/// plus the countdown lead, as `start_race` sets it) and ended 61,350 ms
/// after the reading gives 61,085 ms at each, ten minutes and ten hours into
/// a session. The same difference cut to a whole number instead of rounded
/// reads 1 ms short at some of these readings, which is what moved the
/// speed run's time (`activities::lifetime_ms`).
#[test]
fn a_touge_race_time_is_the_same_at_any_clock_reading() {
    let mut cut_short = 0;
    for base in [600_000u64, 36_000_000] {
        for reading in 0..4_000u64 {
            let started_ms = base + 50 * reading;
            let start = started_ms as f64 / 1000. + COUNTDOWN_LEAD_S;
            let now_ms = started_ms + 61_350;
            assert_eq!(
                crate::net::players::events::touge::race_ms_at(start, now_ms),
                61_085,
                "clock reading {started_ms}"
            );
            let cut = ((now_ms as f64 / 1000. - start) * 1000.) as i32;
            assert!(cut == 61_085 || cut == 61_084, "{cut}");
            cut_short += i32::from(cut != 61_085);
        }
    }
    assert!(cut_short > 0);
}

/// The route enforcement inside the touge score logic
/// (driftscorerouteenforcinglogicprefab) starts its two ConditionalInt
/// latches (#17, #18) at their authored ValueIfTrue 2147483647: the client
/// binds them at 0 and its activation publishes the selected authored branch
/// (0x1444eef40, 0x1444ef750 -> 0x1444f2370). Its CompareInt #14 ignores that
/// change while the road position is still unread (0x1437a7720), so nothing
/// latches the authored 0. On a forward run (remaining road distance falling,
/// imported through the production touge_imports under the persona) neither
/// replicated flag rises: SyncedBool #3 (drifting on the route) stays false
/// while Bool #9/#10 hold and SyncedBool #7 (wrong way) never rises, as on the
/// official host's finished forward runs (mro-easy 680, 6259, 1050;
/// drift-prestige 1559: created false/false, no state update). The human
/// still banks its slide.
// Proposal: specs/proposals/touge-route-flags-stay-down-on-a-forward-run.md
#[test]
fn the_touge_route_flags_stay_down_on_a_forward_run() {
    use nfs_world::scoring::{properties::Port, synced, value::Value};
    let Some(mut installed) = installed() else {
        return;
    };
    let id = "gameplay/gamemodes/touge_014_nar";
    let prepared = installed.prepare(&[id]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let scoring = Arc::new(
        prepared
            .scoring(crate::scoring::Content::new(installed.scoring.clone()).unwrap())
            .unwrap(),
    );
    let mut t = race_touge(
        &world,
        touge_content(&prepared, id),
        scoring.clone(),
        &DriftScores {
            human: 0,
            opponents: vec![0, 0, 0, 0],
        },
    );
    let (persona, human_id, car) = (t.h.listener.persona, t.h.participant, t.h.car);
    let start = t.h.race().start.unwrap();
    let racers: Vec<u16> = std::iter::once(human_id)
        .chain(t.members.iter().map(|m| m.0))
        .collect();
    unseeded_human(&mut t.h, &scoring);
    let entity =
        t.h.listener
            .scoring_state
            .live
            .get_mut(&human_id)
            .unwrap()
            .entities
            .iter_mut()
            .find(|e| matches!(e.which, crate::scoring::Which::EventLogic(_)))
            .unwrap();
    let which = entity.which;
    let program = scoring.program(which).unwrap();
    let find = |asset: &str, index: u32| {
        program
            .nodes
            .iter()
            .position(|n| n.identity.asset == asset && n.identity.index == index)
            .unwrap() as u16
    };
    let (tl, re) = (
        "gameplay/scoring/tougescorelogic",
        "gameplay/scoring/driftscorerouteenforcinglogicprefab",
    );
    let value = nfs_world::scoring::nodes::FLOAT_VALUE;
    let output = nfs_world::scoring::nodes::OUTPUT;
    let read = |session: &nfs_world::scoring::interpreter::Session, node: u16, field: u32| {
        session.read(Port { node, field }).unwrap()
    };
    for latch in [17, 18] {
        assert_eq!(
            read(&entity.session, find(re, latch), output),
            Some(Value::Integer(i32::MAX)),
            "ConditionalInt #{latch} starts at its authored ValueIfTrue"
        );
    }
    let flags = [
        (find(tl, 3), synced::OUT, false, "drifting on the route"),
        (find(tl, 7), synced::OUT, false, "wrong way"),
        (find(re, 9), value, true, "Bool #9"),
        (find(re, 10), value, true, "Bool #10 (moving forward)"),
    ];
    let bank_property = scoring.drift_result(which).unwrap().clone();
    let road_property =
        crate::net::players::events::touge::road_property(program.as_ref(), &bank_property)
            .unwrap();
    let mut walks = 0;
    let (bank_property, road_property, racers, flags) =
        (&bank_property, &road_property, &racers, &flags);
    let walks_seen = &mut walks;
    let (human, _) = bank_a_slide_with(
        &scoring,
        which,
        &mut entity.session,
        persona,
        car,
        start,
        40,
        |session, inputs, walk| {
            for (node, field, expected, name) in flags {
                assert_eq!(
                    session
                        .read(Port {
                            node: *node,
                            field: *field
                        })
                        .unwrap(),
                    Some(Value::Boolean(*expected)),
                    "{name} at walk {walk}"
                );
            }
            // The remaining road distance falls 400 mm a walk: forward.
            let road: BTreeMap<u16, i32> = racers
                .iter()
                .map(|&r| {
                    (
                        r,
                        if r == human_id {
                            2_000_000 - 400 * walk as i32
                        } else {
                            2_000_000
                        },
                    )
                })
                .collect();
            for (key, values) in crate::net::players::events::touge::touge_imports(
                session,
                human_id,
                persona,
                bank_property,
                Some(road_property),
                &BTreeMap::new(),
                &road,
            ) {
                session
                    .import_participant_values(key, &values, inputs)
                    .unwrap();
            }
            *walks_seen = walk;
        },
    );
    assert!(
        walks > 60,
        "the run outlasts the 2 s wrong-way delay: {walks}"
    );
    assert!(human > 0, "the human banks its slide: {human}");
}
