// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The story Time Attack (`timeattack_014_nar`, Amy's Build 02 `Obj01b
//! Circuit Race`) frame by frame against the official order (Amy Medium
//! flow 9, story root 6413): the mode's start frame, the countdown frame
//! that creates the result tracking (row 75383), laps over the route, and the
//! timer frame that creates the result analysis and the awards selector
//! 180.006 s after the tracking (row 85283). Installed content
//! (`AFTERHOURS_GAME_DIR`); crossings and the client's sequence reports are
//! constructed. This drives the server alone.
use super::*;
use crate::net::players::events::tests::touge::touge_content;

const STORY: &str = "gameplay/gamemodes/timeattack_014_nar";
const ORDINARY: &str = "gameplay/gamemodes/timeattack_014";
const TRACKING: &str = "gameplay/scoring/timeattackresulttrackinglogic";
const ANALYSIS: &str = "gameplay/scoring/timeattackresultanalysislogic";

fn crossing(h: &Harness, vehicle: u16, checkpoint: usize, seconds: f64) -> Input {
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

/// The I32 fields of the creation of `id` that `delivered` carries (None
/// for other kinds and unsent values).
fn i32_fields(delivered: &Delivered, id: u16) -> Vec<Option<i32>> {
    let record = delivered
        .sections
        .iter()
        .chain(delivered.entries.iter().map(|e| &e.0))
        .flat_map(|s| s.records.iter())
        .find(|r| r.id == id)
        .expect("created in this frame");
    match &record.initial {
        Some(nfs_world::replication::Initial::Entity { fields, .. }) => fields
            .iter()
            .map(|f| match f {
                nfs_world::replication::entity::Initial::I32Property(v) => *v,
                _ => None,
            })
            .collect(),
        other => panic!("{id}: {other:?}"),
    }
}

/// The blueprint the race creates for `logic`.
fn blueprint(h: &Harness, logic: Logic) -> Option<&'static str> {
    logic.name(h.content.family()).map(|(name, _)| name)
}

struct Attack {
    h: Harness,
    run: Run,
    now: u64,
    /// The world ms of the countdown frame (where the tracking is created).
    countdown_ms: u64,
    /// What the countdown frame created and deleted.
    countdown_created: Vec<u16>,
    countdown_deleted: Vec<u16>,
    /// What the mode's start frame created.
    started: Vec<u16>,
    /// The participant set the start frame created.
    start_set: Option<u16>,
    /// The result tracking's creation fields, from the countdown frame.
    tracking_initial: Vec<nfs_world::replication::entity::Initial>,
}

/// Drive the time attack from its start volume to racing.
fn race_attack(world: &World, content: Arc<event_logic::Content>) -> Attack {
    let mut h = harness(world, content);
    let mut run = Run::default();
    let mut now = 1_000;
    let input = start_crossing(&h);
    step(&mut h, vec![input], &mut run, &mut now);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    let started = step(&mut h, vec![logic(START, area[1])], &mut run, &mut now).created();
    assert_eq!(h.race().phase, Phase::Intro);
    let start_set = h.race().logics.get(&Logic::AddSet(0)).copied();
    step(&mut h, vec![], &mut run, &mut now);
    now += 10_400;
    let intro = h.race().sequence.unwrap().1;
    let ready = h.content.family().intro_ready();
    step(&mut h, vec![logic(ready, intro)], &mut run, &mut now);
    let input = h.completed(intro);
    let mut countdown_created = Vec::new();
    let mut countdown_deleted = Vec::new();
    let mut countdown_ms = 0;
    let mut tracking_initial = Vec::new();
    for inputs in [vec![input], vec![]] {
        let delivered = step(&mut h, inputs, &mut run, &mut now);
        if let Some(&tracking) = h.race().logics.get(&Logic::ResultTracking)
            && countdown_ms == 0
        {
            countdown_ms = now;
            tracking_initial = initial_fields(&delivered, tracking);
        }
        countdown_created.extend(delivered.created());
        countdown_deleted.extend(delivered.deleted());
    }
    // The installed countdown is over as it starts (created stopping), so
    // the race may already run; otherwise the client reports its end.
    if h.race().phase == Phase::Countdown {
        let countdown = h.race().sequence.unwrap().1;
        let input = h.completed(countdown);
        step(&mut h, vec![input], &mut run, &mut now);
        step(&mut h, vec![], &mut run, &mut now);
    }
    assert_eq!(h.race().phase, Phase::Racing);
    Attack {
        h,
        run,
        now,
        countdown_ms,
        countdown_created,
        countdown_deleted,
        started,
        start_set,
        tracking_initial,
    }
}

/// The creation fields of `id` that `delivered` carries.
fn initial_fields(delivered: &Delivered, id: u16) -> Vec<nfs_world::replication::entity::Initial> {
    let record = delivered
        .sections
        .iter()
        .chain(delivered.entries.iter().map(|e| &e.0))
        .flat_map(|s| s.records.iter())
        .find(|r| r.id == id)
        .expect("created in this frame");
    match &record.initial {
        Some(nfs_world::replication::Initial::Entity { fields, .. }) => fields.clone(),
        other => panic!("{id}: {other:?}"),
    }
}

/// The host calls on `target` in `delivered`: (selector, method, reference,
/// the one-word argument).
fn word_calls(delivered: &Delivered, target: u16) -> Vec<(u16, u32, Option<u16>, Option<u32>)> {
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|e| e.1.iter()))
        .filter_map(|r| match r {
            HostRpc::GameMode(c) if c.target == target => Some((
                c.selector,
                c.method,
                c.reference,
                match c.arguments {
                    Arguments::Word(w) => Some(w),
                    _ => None,
                },
            )),
            _ => None,
        })
        .collect()
}

impl Attack {
    /// Drive every plan together in race-time order: (vehicle, crossings,
    /// lap seconds); each crossing comes `lap_s / n` after the previous one
    /// and arrives in the world frame of its time.
    fn drive(&mut self, plans: &[(u16, usize, f64)]) {
        let start = self.h.race().start.unwrap();
        let n = self.h.content.event().game_mode.checkpoints.len();
        let mut crossings: Vec<(f64, u16, usize)> = plans
            .iter()
            .flat_map(|&(vehicle, count, lap_s)| {
                (0..count).map(move |k| (start + lap_s * (k + 1) as f64 / n as f64, vehicle, k % n))
            })
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (seconds, vehicle, checkpoint) in crossings {
            let input = crossing(&self.h, vehicle, checkpoint, seconds);
            self.now = self.now.max((seconds * 1000.) as u64 - 100);
            step(&mut self.h, vec![input], &mut self.run, &mut self.now);
        }
    }
    /// Drive each vehicle's laps of the given lengths (seconds) together in
    /// race-time order, the crossings of a lap evenly spaced; each crossing
    /// arrives in the world frame of its time. Returns (race seconds,
    /// vehicle, what that frame delivered) per crossing.
    fn drive_laps(&mut self, plans: &[(u16, &[f64])]) -> Vec<(f64, u16, Delivered)> {
        let start = self.h.race().start.unwrap();
        let n = self.h.content.event().game_mode.checkpoints.len();
        let mut crossings: Vec<(f64, u16, usize)> = Vec::new();
        for &(vehicle, laps) in plans {
            let mut lap_start = start;
            for (j, &lap_s) in laps.iter().enumerate() {
                for m in 0..n {
                    let at = lap_start + lap_s * (m + 1) as f64 / n as f64;
                    crossings.push((at, vehicle, (j * n + m) % n));
                }
                lap_start += lap_s;
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Vec::new();
        for (seconds, vehicle, checkpoint) in crossings {
            let input = crossing(&self.h, vehicle, checkpoint, seconds);
            self.now = self.now.max((seconds * 1000.) as u64 - 100);
            let delivered = step(&mut self.h, vec![input], &mut self.run, &mut self.now);
            out.push((seconds - start, vehicle, delivered));
        }
        out
    }
    /// Step to world ms `at` (one step).
    fn step_to(&mut self, at: u64) -> Delivered {
        assert!(self.now < at);
        self.now = at - 100;
        step(&mut self.h, vec![], &mut self.run, &mut self.now)
    }
}

/// The story Time Attack's frames in the official order (flow 9, root
/// 6413): the mode's start frame creates the race sound logic (6415, row
/// 74661); the countdown frame creates the result tracking (6478) beside the
/// driving style (6472) (row 75383); checkpoints and laps are tracked with
/// no finish at the route's end (seven laps declared); nothing ends before
/// the timer; the first frame at or after 180 s from the tracking (official
/// 180.006 s, row 85283) deletes the tracking and the driving style and
/// creates the result analysis (7484) and the awards selector (7483). The
/// finish is at the EventTime, placed by best lap (INFERRED rule).
// Spec: EVT-TAK-002
// Spec: EVT-TAK-003
#[test]
fn the_build02_story_time_attack_tracks_laps_and_presents_results_at_its_180_s_timer() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = touge_content(&prepared, STORY);
    assert_eq!(content.family(), event_logic::Family::TimeAttack);
    let event_time = content.event().game_mode.event_time.unwrap();
    assert_eq!(event_time, 180.);
    let mut t = race_attack(&world, content);
    let h = &t.h;
    // The mode's start frame: the race sound logic.
    let sound = h.race().logics[&Logic::Sound];
    assert!(t.started.contains(&sound), "sound with the mode");
    assert_eq!(blueprint(h, Logic::Sound), Some(names::SOUND));
    // The participant set comes with the mode (official 6417, row 74661)
    // and goes with the intro in the countdown frame, which creates none
    // (row 75383: only the tracking 6478 and the driving style 6472).
    let start_set = t.start_set.expect("participant set in the start frame");
    assert!(t.started.contains(&start_set));
    assert!(t.countdown_deleted.contains(&start_set));
    assert!(!h.race().logics.contains_key(&Logic::AddSet(0)));
    // The countdown frame: tracking beside the driving style.
    let tracking = h.race().logics[&Logic::ResultTracking];
    let style = h.race().logics[&Logic::DrivingStyle];
    assert_eq!(blueprint(h, Logic::ResultTracking), Some(TRACKING));
    assert!(t.countdown_created.contains(&tracking));
    assert!(t.countdown_created.contains(&style));
    assert!(!h.race().logics.contains_key(&Logic::OngoingScore));
    assert!(!h.race().logics.contains_key(&Logic::Score));
    assert!(t.countdown_ms > 0);
    let opponents: Vec<(u16, u16)> = h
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
    eprintln!(
        "countdown frame at {} ms: created {:?} deleted {:?}; opponents {opponents:?}",
        t.countdown_ms, t.countdown_created, t.countdown_deleted
    );
    // Laps: the human drives the seven declared laps of 20 s (its last
    // crossing at 140 s keeps the 80 s DNF deadline beyond the timer).
    let car = t.h.car;
    // The first opponent laps in 45 s until its DNF deadline lies beyond the
    // timer; the others never cross and leave at theirs (still counted).
    let n = t.h.content.event().game_mode.checkpoints.len();
    let mut plans = vec![(car, 7 * n, 20.)];
    plans.extend(opponents.first().map(|&(_, vehicle)| (vehicle, 3 * n, 45.)));
    t.drive(&plans);
    // All seven declared laps are driven (lap 8 is next) and the time
    // attack still runs: the route's end is not its finish.
    assert_eq!((t.h.race().lap, t.h.race().next), (8, 0));
    assert_eq!(t.h.race().laps.best_ms(t.h.participant), Some(20_000));
    assert_eq!(t.h.race().phase, Phase::Racing);
    assert!(t.h.race().finish.is_none());
    // One frame before 180 s from the tracking: still racing.
    let due = t.countdown_ms + 180_000;
    // The leave and restart logics the timer frame deletes (official row
    // 85283 deletes leave 6420 and restart 7011 with the tracking 6478 and
    // the driving style 6472).
    let leave = t.h.race().logics.get(&Logic::Leave).copied();
    let restart = t.h.race().logics.get(&Logic::Restart).copied();
    let before = t.step_to(due - 100);
    assert_eq!(t.h.race().phase, Phase::Racing, "before the timer");
    assert!(t.h.race().exit.is_none() && t.h.race().finish.is_none());
    assert!(!before.deleted().contains(&tracking));
    // The timer frame.
    let delivered = t.step_to(due + 6);
    let race = t.h.race().clone();
    assert_eq!(race.phase, Phase::Outro, "the timer ends the time attack");
    let deleted = delivered.deleted();
    for ghost in [Some(tracking), Some(style), leave, restart] {
        let ghost = ghost.expect("present before the timer");
        assert!(deleted.contains(&ghost), "{ghost} deleted at the timer");
    }
    let created = delivered.created();
    let analysis = race.logics[&Logic::Outro];
    let awards = race.logics[&Logic::Awards];
    assert_eq!(blueprint(&t.h, Logic::Outro), Some(ANALYSIS));
    assert_eq!(blueprint(&t.h, Logic::Awards), Some(names::AWARDS));
    assert!(created.contains(&analysis) && created.contains(&awards));
    // In the official order: participant set 7482, awards 7483, result
    // analysis 7484 (row 85283).
    let set = race.logics[&Logic::AddSet(1)];
    let order: Vec<u16> = created
        .iter()
        .copied()
        .filter(|id| [set, awards, analysis].contains(id))
        .collect();
    assert_eq!(order, [set, awards, analysis], "timer frame creation order");
    // The timer ends the human's race: no DNF deadline outlives it.
    assert_eq!(race.deadline, None);
    let finish = race.finish.unwrap();
    assert_eq!(finish.race_ms, 180_000);
    assert_eq!(finish.score, None);
    assert_eq!(finish.participants, opponents.len() + 1);
    // The human's 20 s lap beats the 45 s lap; departed opponents are not
    // placed above it.
    assert_eq!(finish.position, 1);
    assert_eq!(race.laps.best_ms(opponents[0].0), Some(45_000));
    // The first tier pays the start area's offer (7,000 cash, 18,000 REP).
    let award = t.h.listener.scoring_state.pending_awards.back().unwrap();
    assert_eq!(award.event.as_ref().unwrap().cash, 7_000);
    assert_eq!(t.h.content.rewards_for_finish(finish).unwrap().rep, 18_000);
    // The result analysis presents the place, the place's cash and the
    // human's best lap (official 7484 at row 85283: field 3 = 1, field 4 =
    // 7000, field 24 = 24934, the best lap driven; fields 25 and 32 = 0).
    let fields = i32_fields(&delivered, analysis);
    assert_eq!(fields[3], Some(1), "place");
    assert_eq!(fields[4], Some(7_000), "cash");
    assert_eq!(fields[24], Some(20_000), "best lap");
    assert_eq!((fields[25], fields[32]), (Some(0), Some(0)));
    eprintln!(
        "timer frame at {} ms: created {created:?} deleted {deleted:?}",
        t.now
    );
}

/// A human without a completed lap is placed after every opponent with one;
/// with no opponent lap either, join order keeps the human first (INFERRED
/// rule). The ordinary `timeattack_014` ends on its timer too, under its own
/// record.
// Spec: EVT-TAK-001
// Spec: EVT-TAK-003
#[test]
fn a_build02_time_attack_lapless_human_places_after_lapped_opponents_and_the_ordinary_variant_is_timed_too()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    for id in [STORY, ORDINARY] {
        let content = touge_content(&prepared, id);
        let record = content.record_id();
        let mut t = race_attack(&world, content);
        assert_eq!(t.h.content.record_id(), record);
        let opponents: Vec<u16> =
            t.h.race()
                .ai
                .iter()
                .flat_map(|g| g.racers.members.iter().map(|m| m.ids.vehicle))
                .collect();
        // Every opponent laps in 50 s; the human passes all but the last
        // checkpoint of its first lap, one every 20 s (inside its 80 s DNF
        // deadline), and completes no lap.
        let n = t.h.content.event().game_mode.checkpoints.len();
        let car = t.h.car;
        let mut plans: Vec<(u16, usize, f64)> =
            opponents.iter().map(|&v| (v, 3 * n, 50.)).collect();
        plans.push((car, n - 1, 20. * n as f64));
        t.drive(&plans);
        assert_eq!(t.h.race().laps.best_ms(t.h.participant), None);
        let due = t.countdown_ms + 180_000;
        let delivered = t.step_to(due);
        let finish = t.h.race().finish.unwrap();
        assert_eq!(finish.race_ms, 180_000, "{id}");
        assert_eq!(
            usize::try_from(finish.position).unwrap(),
            opponents.len() + 1,
            "{id}: lapless human last"
        );
        // The results present that place and its tier's cash (the
        // official field roles of row 85283; the lapless lap display is
        // open).
        let analysis = t.h.race().logics[&Logic::Outro];
        let fields = i32_fields(&delivered, analysis);
        let cash = t.h.content.rewards_for_finish(finish).unwrap().cash;
        assert_eq!(
            (fields[3], fields[4]),
            (Some(finish.position), Some(cash)),
            "{id}"
        );
    }
}

/// A time attack's human without progress for the authored 80 s leaves as a
/// DNF without failing the server's tick (READ: the mode's Dnf transition
/// leaves Waypoints for its DNF state 85).
// Spec: EVT-TAK-002
#[test]
fn a_build02_time_attack_without_progress_for_80_s_ends_as_a_dnf() {
    let Some(mut installed) = installed() else {
        return;
    };
    let _ = tracing_subscriber::fmt()
        .with_test_writer()
        .without_time()
        .try_init();
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = touge_content(&prepared, STORY);
    let mut t = race_attack(&world, content);
    let deadline = t.h.race().deadline.unwrap();
    t.step_to((deadline * 1000.) as u64 + 100);
    assert_eq!(t.h.race().exit, Some(Exit::TimedOut));
    for _ in 0..40 {
        step(&mut t.h, vec![], &mut t.run, &mut t.now);
    }
}

/// The story Time Attack's live best-lap board, frame by frame (official
/// flow 9, tracking 6478; check_finish.py): the countdown frame creates the
/// tracking with the three sorter queries empty, their indices (fields
/// 11-13) 1, 2 and 3 and field 4 at 0 (row 75383). Each completed lap that
/// changes a slot sends that slot's query `[tracking, participant]` method 0
/// with the racer's best lap ms, in the frame of the lap: 14 updates for
/// these constructed laps, shaped as the official 14 (the human's first
/// slot 30516 -> 26929 -> 25976 -> 24934; a lap that reorders two slots
/// sends slot 3 then slot 2, row 79373; the fourth entrant takes slot 3; a
/// slower lap sends nothing). Lap values are the official ones; the
/// crossing times are constructed.
// Proposal: specs/proposals/time-attack-wall-time-and-lap-board.md, TAK-BOARD-001.
#[test]
fn the_build02_time_attack_publishes_its_best_lap_board_on_the_tracking_each_frame() {
    use nfs_world::replication::entity::Initial;
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = touge_content(&prepared, STORY);
    let mut t = race_attack(&world, content);
    let tracking = t.h.race().logics[&Logic::ResultTracking];
    // The creation (row 75383).
    let fields = &t.tracking_initial;
    assert_eq!(fields.len(), 15);
    assert_eq!(fields[4], Initial::I32Property(Some(0)));
    assert_eq!(
        fields[11..14],
        [
            Initial::I32Property(Some(1)),
            Initial::I32Property(Some(2)),
            Initial::I32Property(Some(3))
        ]
    );
    for (i, field) in fields.iter().enumerate() {
        match field {
            Initial::RpcOptionalReferenceI32 { rpc, value } => {
                assert!((8..=10).contains(&i), "{i}");
                assert_eq!(
                    rpc.selector,
                    i as u16 - 4,
                    "query {i} publishes selector 4-6"
                );
                assert_eq!(*value, None, "query {i} starts empty");
            }
            Initial::I32Property(v) if ![4, 11, 12, 13].contains(&i) => {
                assert_eq!(*v, None, "{i}")
            }
            _ => {}
        }
    }
    let racers: Vec<(u16, u16)> =
        t.h.race()
            .ai
            .iter()
            .flat_map(|g| {
                g.racers
                    .members
                    .iter()
                    .map(|m| (m.ids.participant, m.ids.vehicle))
            })
            .collect();
    assert_eq!(racers.len(), 3, "three opponents");
    let human = (t.h.participant, t.h.car);
    let [a, b, c] = [racers[0], racers[1], racers[2]];
    let human_laps = [30.516, 26.929, 25.976, 24.934, 30., 30.];
    let a_laps = [37.014, 35.932, 34.144, 29.667];
    let b_laps = [36.714, 36.630, 34.379, 32.732];
    let c_laps = [40., 36.564];
    let frames = t.drive_laps(&[
        (human.1, &human_laps),
        (a.1, &a_laps),
        (b.1, &b_laps),
        (c.1, &c_laps),
    ]);
    /// (selector, participant, lap ms) of one board update.
    type Slot = (u16, u16, u32);
    let mut updates: Vec<(f64, Vec<Slot>)> = Vec::new();
    for (seconds, _, delivered) in &frames {
        let calls = word_calls(delivered, tracking);
        if calls.is_empty() {
            continue;
        }
        let slots = calls
            .into_iter()
            .map(|(selector, method, reference, word)| {
                assert_eq!(method, 0);
                (
                    selector,
                    reference.expect("names the racer"),
                    word.expect("the lap"),
                )
            })
            .collect();
        updates.push((*seconds, slots));
    }
    let expected: Vec<Vec<Slot>> = vec![
        vec![(4, human.0, 30_516)],
        vec![(5, b.0, 36_714)],
        vec![(6, a.0, 37_014)],
        vec![(4, human.0, 26_929)],
        vec![(6, b.0, 36_714), (5, a.0, 35_932)],
        vec![(6, b.0, 36_630)],
        vec![(6, c.0, 36_564)],
        vec![(4, human.0, 25_976)],
        vec![(5, a.0, 34_144)],
        vec![(6, b.0, 34_379)],
        vec![(4, human.0, 24_934)],
        vec![(5, a.0, 29_667)],
        vec![(6, b.0, 32_732)],
    ];
    eprintln!("board updates (race s, [(selector, participant, ms)]): {updates:?}");
    assert_eq!(updates.len(), expected.len(), "{updates:?}");
    assert_eq!(updates.iter().map(|u| u.1.len()).sum::<usize>(), 14);
    for ((seconds, got), want) in updates.iter().zip(&expected) {
        assert_eq!(got.len(), want.len(), "at {seconds}: {got:?}");
        for (g, w) in got.iter().zip(want) {
            assert_eq!((g.0, g.1), (w.0, w.1), "at {seconds}: {got:?}");
            // The accepted lap, within the race clock's f32 truncation.
            assert!(
                g.2.abs_diff(w.2) <= 1,
                "at {seconds}: {got:?} against {want:?}"
            );
        }
    }
    // The final board is the accepted bests, ascending (official final
    // slots 24934, 29667, 32732).
    let race = t.h.race();
    for (participant, ms) in [(human.0, 24_934), (a.0, 29_667), (b.0, 32_732)] {
        let best = race.laps.best_ms(participant).unwrap();
        assert!(best.abs_diff(ms) <= 1, "{participant}: {best}");
    }
}

/// The tracking state updates `delivered` carries for `id` (not its
/// creation): each as its I32 (field, value) pairs.
fn tracking_states(delivered: &Delivered, id: u16) -> Vec<Vec<(usize, i32)>> {
    use nfs_world::replication::{Update, entity::Update as Field};
    delivered
        .sections
        .iter()
        .chain(delivered.entries.iter().map(|e| &e.0))
        .flat_map(|s| s.records.iter())
        .filter(|r| r.id == id && r.initial.is_none())
        .map(|r| match &r.update {
            Update::Entity { fields, .. } => fields
                .iter()
                .enumerate()
                .filter_map(|(i, f)| match f {
                    Some(Field::I32Property(Some(v))) => Some((i, *v)),
                    None => None,
                    other => panic!("field {i}: {other:?}"),
                })
                .collect(),
            other => panic!("{id}: {other:?}"),
        })
        .collect()
}

/// The tracking's I32 (field, value) pairs of one state update.
type Fields = &'static [(usize, i32)];
/// (row, race s, waypoint passed, waypoint next, the tracking fields).
type OfficialCrossing = (u32, f64, u32, u32, Fields);

/// Official flow 9 (narrative 014): the player's accepted crossings before the
/// results (row, race s, waypoint passed, waypoint next) and the tracking fields of the state update
/// in that crossing's row (50 updates; tracking created at 1493224 ms).
const FLOW9: &[OfficialCrossing] = &[
    (75616, 4.126478672027588, 0, 1, &[(4, 2147479522)]),
    (75742, 6.260313510894775, 1, 2, &[(4, 2147477388)]),
    (75824, 7.958749294281006, 2, 3, &[(4, 2147475690)]),
    (75927, 9.925454139709473, 3, 4, &[(4, 2147473723)]),
    (76145, 13.826544761657715, 4, 5, &[(4, 2147469822)]),
    (76274, 16.19314193725586, 5, 6, &[(4, 2147467455)]),
    (76676, 23.382905960083008, 6, 7, &[(4, 2147460266)]),
    (
        77069,
        30.516572952270508,
        7,
        0,
        &[(2, 1), (4, 0), (5, 30516), (6, 1), (14, 30516)],
    ),
    (77295, 34.848384857177734, 0, 1, &[(4, -205)]),
    (77400, 36.71504211425781, 1, 2, &[(4, 62)]),
    (77488, 38.34714126586914, 2, 3, &[(4, 128)]),
    (77603, 40.41537094116211, 3, 4, &[(4, 27)]),
    (77806, 44.214603424072266, 4, 5, &[(4, 128)]),
    (77937, 46.480751037597656, 5, 6, &[(4, 229)]),
    (78224, 51.913700103759766, 6, 7, &[(4, 1985)]),
    (
        78527,
        57.446044921875,
        7,
        0,
        &[(4, 0), (5, 26929), (14, 26929)],
    ),
    (78735, 61.14704132080078, 0, 1, &[(4, 631)]),
    (78838, 63.14687728881836, 1, 2, &[(4, 498)]),
    (78923, 64.68110656738281, 2, 3, &[(4, 595)]),
    (79049, 66.88125610351562, 3, 4, &[(4, 463)]),
    (79267, 70.77941131591797, 4, 5, &[(4, 365)]),
    (79386, 73.08123016357422, 5, 6, &[(4, 329)]),
    (79691, 78.48001861572266, 6, 7, &[(4, 364)]),
    (80329, 90.0474624633789, 7, 0, &[(4, -5672)]),
    (80545, 94.2188491821289, 0, 1, &[(4, 160)]),
    (80642, 96.05366516113281, 1, 2, &[(4, 192)]),
    (80733, 97.62217712402344, 2, 3, &[(4, 256)]),
    (80830, 99.55677795410156, 3, 4, &[(4, 389)]),
    (81033, 103.29113006591797, 4, 5, &[(4, 455)]),
    (81177, 105.72480773925781, 5, 6, &[(4, 287)]),
    (81447, 110.79117584228516, 6, 7, &[(4, 654)]),
    (
        81728,
        116.02388000488281,
        7,
        0,
        &[(4, 0), (5, 25976), (14, 25976)],
    ),
    (81950, 120.02437591552734, 0, 1, &[(4, 171)]),
    (82055, 121.8586654663086, 1, 2, &[(4, 172)]),
    (82147, 123.42474365234375, 2, 3, &[(4, 174)]),
    (82255, 125.3577880859375, 3, 4, &[(4, 176)]),
    (82460, 128.7921600341797, 4, 5, &[(4, 475)]),
    (82567, 131.05892944335938, 5, 6, &[(4, 642)]),
    (82830, 135.7918701171875, 6, 7, &[(4, 976)]),
    (
        83119,
        140.95858764648438,
        7,
        0,
        &[(4, 0), (5, 24934), (14, 24934)],
    ),
    (83306, 144.45947265625, 0, 1, &[(4, 500)]),
    (83404, 146.2587890625, 1, 2, &[(4, 534)]),
    (83736, 152.15988159179688, 2, 3, &[(4, -3801)]),
    (83887, 154.75839233398438, 3, 4, &[(4, -4466)]),
    (84099, 158.6920928955078, 4, 5, &[(4, -4965)]),
    (84225, 161.0257110595703, 5, 6, &[(4, -5032)]),
    (84481, 165.65907287597656, 6, 7, &[(4, -4933)]),
    (84868, 172.39068603515625, 7, 0, &[(4, -6498)]),
    (85095, 176.52450561523438, 0, 1, &[(4, -133)]),
    (85199, 178.3892822265625, 1, 2, &[(4, -164)]),
];
/// Official flow 18 (ordinary 014): the player's accepted crossings before the
/// results (row, race s, waypoint passed, waypoint next) and the tracking fields of the state update
/// in that crossing's row (55 updates; tracking created at 162459 ms).
const FLOW18: &[OfficialCrossing] = &[
    (8020, 5.093555450439453, 0, 1, &[(4, 2147478555)]),
    (8115, 7.026087760925293, 1, 2, &[(4, 2147476622)]),
    (8199, 8.693037986755371, 2, 3, &[(4, 2147474955)]),
    (8293, 10.726764678955078, 3, 4, &[(4, 2147472922)]),
    (8539, 15.825929641723633, 4, 5, &[(4, 2147467823)]),
    (8681, 18.326187133789062, 5, 6, &[(4, 2147465322)]),
    (8886, 22.725923538208008, 6, 7, &[(4, 2147460923)]),
    (
        9153,
        27.758617401123047,
        7,
        0,
        &[(2, 1), (4, 0), (5, 27758), (6, 1), (14, 27758)],
    ),
    (9331, 31.525604248046875, 0, 1, &[(4, 1327)]),
    (9408, 33.25880432128906, 1, 2, &[(4, 1526)]),
    (9487, 34.924991607666016, 2, 3, &[(4, 1527)]),
    (9589, 36.99238204956055, 3, 4, &[(4, 1493)]),
    (9801, 41.293365478515625, 4, 5, &[(4, 2291)]),
    (9930, 43.75959396362305, 5, 6, &[(4, 2326)]),
    (10140, 48.36009216308594, 6, 7, &[(4, 2124)]),
    (
        10411,
        53.758296966552734,
        7,
        0,
        &[(4, 0), (5, 25999), (14, 25999)],
    ),
    (10602, 57.49351501464844, 0, 1, &[(4, 31)]),
    (10689, 59.292762756347656, 1, 2, &[(4, -34)]),
    (10751, 60.72587203979492, 2, 3, &[(4, 199)]),
    (10849, 62.62528991699219, 3, 4, &[(4, 367)]),
    (11022, 66.22624969482422, 4, 5, &[(4, 1067)]),
    (11135, 68.49427795410156, 5, 6, &[(4, 1265)]),
    (11346, 72.8851547241211, 6, 7, &[(4, 1475)]),
    (
        11630,
        78.66206359863281,
        7,
        0,
        &[(4, 0), (5, 24903), (14, 24903)],
    ),
    (11896, 84.1257095336914, 0, 1, &[(4, -1728)]),
    (11997, 86.25931549072266, 1, 2, &[(4, -2063)]),
    (12096, 88.02487182617188, 2, 3, &[(4, -2395)]),
    (12187, 90.0914306640625, 3, 4, &[(4, -2563)]),
    (12382, 93.75959014892578, 4, 5, &[(4, -2630)]),
    (12490, 96.05973052978516, 5, 6, &[(4, -2662)]),
    (12739, 101.32575225830078, 6, 7, &[(4, -3537)]),
    (13017, 106.76030731201172, 7, 0, &[(4, -3195)]),
    (13201, 110.52648162841797, 0, 1, &[(4, -31)]),
    (13281, 112.22598266601562, 1, 2, &[(4, 69)]),
    (13348, 113.59198760986328, 2, 3, &[(4, 136)]),
    (13439, 115.42570495605469, 3, 4, &[(4, 201)]),
    (13615, 118.89263916015625, 4, 5, &[(4, 335)]),
    (13733, 121.04940795898438, 5, 6, &[(4, 446)]),
    (14041, 127.75982666015625, 6, 7, &[(4, -1873)]),
    (14317, 133.05828857421875, 7, 0, &[(4, -1394)]),
    (14476, 136.64964294433594, 0, 1, &[(4, 144)]),
    (14566, 138.3488311767578, 1, 2, &[(4, 244)]),
    (14628, 139.85797119140625, 2, 3, &[(4, 168)]),
    (14719, 141.75877380371094, 3, 4, &[(4, 166)]),
    (14904, 145.5478515625, 4, 5, &[(4, -22)]),
    (15016, 147.91734313964844, 5, 6, &[(4, -124)]),
    (15253, 152.65078735351562, 6, 7, &[(4, -466)]),
    (
        15520,
        157.8819122314453,
        7,
        0,
        &[(4, 0), (5, 24823), (14, 24823)],
    ),
    (15712, 161.98133850097656, 0, 1, &[(4, -508)]),
    (15807, 163.88002014160156, 1, 2, &[(4, -708)]),
    (15885, 165.44622802734375, 2, 3, &[(4, -765)]),
    (15979, 167.3795166015625, 3, 4, &[(4, -797)]),
    (16161, 171.11451721191406, 4, 5, &[(4, -743)]),
    (16268, 173.3817901611328, 5, 6, &[(4, -640)]),
    (16508, 178.3826141357422, 6, 7, &[(4, -908)]),
];

/// The result tracking's own HUD state, frame by frame, against every
/// official tracking state update of both 014 recordings (flow 9 narrative,
/// flow 18 ordinary; check_splits.py): the player's crossings are the
/// official race clocks and waypoints, each in its own frame; the tracking
/// publishes in that crossing's frame exactly the official fields: field 4
/// the split against the fastest completed lap (2^31 ms before one exists,
/// 0 on a new fastest lap), fields 5 and 14 the new best lap, fields 2 and 6
/// = 1 on the first completed lap. An opponent lapping beside the player
/// changes nothing on the player's tracking. The opponent's crossings are
/// constructed.
// Proposal: specs/proposals/time-attack-wall-time-and-lap-board.md, TAK-HUD-001.
#[test]
fn the_build02_time_attack_tracking_publishes_the_official_splits_and_best_laps_each_frame() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[STORY, ORDINARY]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    for (id, official) in [(STORY, FLOW9), (ORDINARY, FLOW18)] {
        let content = touge_content(&prepared, id);
        let mut t = race_attack(&world, content);
        let tracking = t.h.race().logics[&Logic::ResultTracking];
        let start = t.h.race().start.unwrap();
        let n = t.h.content.event().game_mode.checkpoints.len();
        let opponent =
            t.h.race()
                .ai
                .iter()
                .flat_map(|g| g.racers.members.iter().map(|m| m.ids.vehicle))
                .next()
                .expect("an opponent");
        // (race s, vehicle, waypoint, the official fields for the player).
        let mut crossings: Vec<(f64, u16, usize, Option<Fields>)> = official
            .iter()
            .map(|&(_, seconds, passed, _, fields)| {
                (seconds, t.h.car, passed as usize, Some(fields))
            })
            .collect();
        crossings
            .extend((0..3 * n).map(|k| (40. * (k + 1) as f64 / n as f64, opponent, k % n, None)));
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let timer = t.countdown_ms + 180_000;
        let mut published = 0;
        for (seconds, vehicle, checkpoint, want) in crossings {
            let at = start + seconds;
            assert!(
                ((at * 1000.) as u64) < timer,
                "{id}: {seconds} s before the timer"
            );
            let input = crossing(&t.h, vehicle, checkpoint, at);
            t.now = t.now.max((at * 1000.) as u64 - 100);
            let delivered = step(&mut t.h, vec![input], &mut t.run, &mut t.now);
            let states = tracking_states(&delivered, tracking);
            match want {
                Some(fields) => {
                    assert_eq!(states, [fields.to_vec()], "{id}: player at {seconds} s");
                    published += 1;
                }
                None => assert!(
                    states.is_empty(),
                    "{id}: opponent at {seconds} s: {states:?}"
                ),
            }
        }
        assert_eq!(published, official.len(), "{id}");
        assert_eq!(t.h.race().phase, Phase::Racing, "{id}");
        eprintln!("{id}: {published} tracking state updates, all official");
    }
}

/// The DRAFT time attack feature (`specs/events/time-attack.feature`).
const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/events/time-attack.feature"
));

/// The installed tests above return early without a game directory; a
/// scenario binding must fail instead.
fn require_installation() {
    assert!(
        nfs_content::installed_fixture::game_dir().is_some(),
        "requires AFTERHOURS_GAME_DIR"
    );
}

// Executes: EVT-TAK-001
// Spec: EVT-TAK-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_tak_001() {
    crate::feature_steps::example(
        FEATURE,
        "EVT-TAK-001",
        &[
            "Given the installation holds the story time attack of Amy's Build 02 and its ordinary version",
            "When the server prepares the events it offers",
            "Then both time attacks are offered with a start prompt as time attacks",
            "Then the story version and the ordinary version keep separate event records",
        ],
        || {
            require_installation();
            // Both variants select, prepare as the time-attack family with
            // their own records (2089716292 and 3837778086), and the story
            // one is build02's `Obj01b Circuit Race` event.
            crate::event_logic::installed_tests::the_build02_time_attack_014_variants_prepare_as_the_timed_family_with_their_own_records();
            crate::event_logic::tests::the_build02_time_attack_family_follows_its_official_creations();
            // Each variant's start area is entered from its start volume
            // under its own record and races to its timer.
            a_build02_time_attack_lapless_human_places_after_lapped_opponents_and_the_ordinary_variant_is_timed_too();
        },
    );
}

// Executes: EVT-TAK-002
// Spec: EVT-TAK-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_tak_002() {
    crate::feature_steps::example(
        FEATURE,
        "EVT-TAK-002",
        &[
            "Given the driver has started a time attack whose EventTime is 180 seconds",
            "Given the driver keeps passing checkpoints over several laps",
            "When 180 seconds have passed since the countdown frame that created the result tracking",
            "Then in that frame the server ends the time attack and presents its results and awards",
            "Then driving all declared laps before then does not end it early",
            "Then a driver who passes no checkpoint for the authored 80 seconds leaves the time attack as not finished",
        ],
        || {
            require_installation();
            {
                // The authored progress deadline the DNF test drives to.
                let mut installed = installed().expect("requires the installed time attacks");
                let prepared = installed.prepare(&[STORY, ORDINARY]);
                assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
                for id in [STORY, ORDINARY] {
                    let content = touge_content(&prepared, id);
                    assert_eq!(content.event().dnf_timeout, 80., "{id}");
                    assert_eq!(content.event().game_mode.event_time, Some(180.), "{id}");
                }
            }
            crate::event_logic::tests::the_build02_time_attack_family_follows_its_official_creations();
            the_build02_story_time_attack_tracks_laps_and_presents_results_at_its_180_s_timer();
            a_build02_time_attack_without_progress_for_80_s_ends_as_a_dnf();
        },
    );
}

// Executes: EVT-TAK-003
// Spec: EVT-TAK-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_tak_003() {
    crate::feature_steps::example(
        FEATURE,
        "EVT-TAK-003",
        &[
            "Given the driver and the opponents have each driven laps of a time attack",
            "When its timer runs out",
            "Then the driver with the fastest completed lap places first",
            "Then a driver who completed no lap places after every driver who did",
            "Then the payout follows the placement tiers of the time attack's reward channel",
        ],
        || {
            require_installation();
            // The fastest lap (20 s against 45 s) places first and is paid
            // the first tier (7,000 cash, 18,000 REP) at the timer.
            the_build02_story_time_attack_tracks_laps_and_presents_results_at_its_180_s_timer();
            // A lapless human places after every lapped opponent, in both
            // variants, and the results present that place's tier cash.
            a_build02_time_attack_lapless_human_places_after_lapped_opponents_and_the_ordinary_variant_is_timed_too();
            // The tiers come from `gameplay/timeattackrewards` and the REP
            // channel, the first being the start area's offer.
            crate::event_logic::installed_tests::the_build02_time_attack_014_variants_prepare_as_the_timed_family_with_their_own_records();
        },
    );
}
