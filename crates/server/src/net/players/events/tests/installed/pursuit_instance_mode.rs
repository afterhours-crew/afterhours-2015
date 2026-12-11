// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An event's pursuit instance game mode on the installed catalog (#409,
//! round 33, lane inst): its content, its creation one frame after the
//! event's own mode, the instance launcher's call, the racer's way through
//! its three states and the mode's end.
//!
//! OBSERVED (mro-easy, time_trial_020_nar, world seconds): the rows are in
//! `events::instance_mode`. Proposal
//! `specs/proposals/event-pursuit-instance-game-mode.md`; no approved
//! scenario states this object, so no scenario is cited.
use super::*;
use crate::net::players::events::instance_mode::{LEAVE_FALLBACK_MS, PURSUIT_RELEASE_MS, Stage};
use nfs_world::replication::entity::{Initial as Field, Kind};

const NAR: &str = "gameplay/gamemodes/time_trial_020_nar";
/// The ordinary time trial of the same route: its start area links no
/// instance launcher.
const ORDINARY: &str = "gameplay/gamemodes/time_trial_020";
/// A time trial of another scene: the official host created no instance
/// mode beside it (mro-easy mode 3640, 703.249).
const WITHOUT: &str = "gameplay/gamemodes/time_trial_027_nar";

/// Every game-mode call of a delivery in wire order: the pass's calls, then
/// each entry's calls ahead of its section.
fn wire_calls(delivered: &Delivered) -> Vec<(u16, u16, u32, Option<u16>)> {
    delivered
        .rpcs
        .iter()
        .chain(delivered.entries.iter().flat_map(|(_, before)| before))
        .filter_map(|r| match r {
            HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
            _ => None,
        })
        .collect()
}

fn on(calls: &[(u16, u16, u32, Option<u16>)], target: u16) -> Vec<(u16, u32, Option<u16>)> {
    calls
        .iter()
        .filter(|c| c.0 == target)
        .map(|c| (c.1, c.2, c.3))
        .collect()
}

fn the_instance(h: &Harness) -> (u16, Stage) {
    match h.listener.event_state.instance_modes(h.participant)[..] {
        [one] => one,
        ref other => panic!("one instance mode expected: {other:?}"),
    }
}

/// The instance mode's selectors: external, pursuit and end state.
fn state_selectors(content: &event_logic::Content) -> [u16; 3] {
    let mode = content.event().instance_mode.as_ref().unwrap();
    [mode.external, mode.pursuit, mode.end]
        .map(|index| event_logic::selector(&mode.layout, index).unwrap())
}

/// One prepared event driven to its awaited leave, with the delivery of the
/// pass that ended its mode (root `m1`). None for a story result: its
/// completion needs the storage worker, which is not configured here.
fn to_leave(
    world: &World,
    content: &event_logic::Content,
) -> Option<(Harness, Run, u64, Delivered)> {
    to_leave_at(world, content, SPEED)
}

/// `to_leave` at the human's `speed` in metres per second.
fn to_leave_at(
    world: &World,
    content: &event_logic::Content,
    speed: f64,
) -> Option<(Harness, Run, u64, Delivered)> {
    let (h, run, now, frame, _) = drive_to_intro_end(world, Arc::new(content.clone()));
    let (h, run, now, end) = drive_to_report_frame(h, run, now, frame, &mut |_, _| {}, speed);
    if h.race().story.is_some() {
        return None;
    }
    assert!(h.race().awaiting_leave, "departure requested");
    Some((h, run, now, end))
}

/// The calls of the end row from the event root's `m1` on: the release from
/// the external state and the pursuit state's entry on `mode`, then the
/// root's `m7` on `gm` when `ends` (event_ended).
fn assert_end_row(
    end: &Delivered,
    gm: u16,
    mode: u16,
    [external, pursuit]: [u16; 2],
    participant: u16,
    ends: bool,
    id: &str,
) {
    let calls = wire_calls(end);
    let m1 = calls
        .iter()
        .position(|c| *c == (gm, 0, 1, None))
        .unwrap_or_else(|| panic!("{id}: no root m1 in the end row: {calls:?}"));
    let p = Some(participant);
    let mut tail: Vec<_> = calls[m1..]
        .iter()
        .filter(|c| c.0 == gm || c.0 == mode)
        .copied()
        .collect();
    let mut expected = vec![
        (gm, 0, 1, None),
        (mode, external, 1, p),
        (mode, pursuit, 0, p),
    ];
    if ends {
        expected.push((gm, 0, 7, None));
    }
    tail.truncate(expected.len() + 1);
    assert_eq!(tail, expected, "{id}: {calls:?}");
    assert!(
        !calls[..m1].iter().any(|c| c.0 == mode),
        "{id}: released before the end: {calls:?}"
    );
}

/// The installed time trials whose start area has an instance mode, with a
/// world to run them in.
fn instance_time_trials(installed: &mut Installed) -> (World, Vec<event_logic::Content>) {
    let ids = installed.family(event_logic::request::TIME_TRIAL_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(installed, &sprint);
    let with = prepared
        .contents()
        .filter(|c| c.event().instance_mode.is_some())
        .cloned()
        .collect();
    (world, with)
}

/// Every installed event whose start area has an instance launcher of the
/// cops kind gets the instance mode, whatever its family; the others none.
#[test]
fn every_family_resolves_its_instance_modes() {
    let Some(mut installed) = installed() else {
        return;
    };
    let mut with = Vec::new();
    let mut total = 0;
    for mode in [
        event_logic::request::SPRINT_MODE,
        event_logic::request::CIRCUIT_MODE,
        event_logic::request::TIME_TRIAL_MODE,
        event_logic::request::DRIFT_TRIAL_MODE,
        event_logic::request::DRIFT_CONTEST_MODE,
        event_logic::request::TOUGE_MODE,
    ] {
        let ids = installed.family(mode);
        let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        for refusal in prepared.refused() {
            eprintln!("refused: {} ({})", refusal.id, refusal.reason);
        }
        for content in prepared.contents() {
            total += 1;
            let event = content.event();
            if let Some(instance) = &event.instance_mode {
                // An instance launcher without patrols or a heat instance
                // (sprint_race_032_nar) gives no pursuit instance; the mode
                // is the launcher's all the same.
                with.push(format!(
                    "{} (launcher serializer {}, patrols {:?})",
                    event.game_mode_id,
                    instance.launcher,
                    event.pursuit_instance.as_ref().map(|i| i.patrols.len())
                ));
            }
        }
    }
    eprintln!("instance modes: {} of {total} events", with.len());
    for line in &with {
        eprintln!("  {line}");
    }
    assert!(with.iter().any(|l| l.starts_with(NAR)), "{with:?}");
}

#[test]
fn the_tt020_start_areas_resolve_the_instance_mode_of_the_official_creation() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[NAR, ORDINARY, WITHOUT]);
    assert_eq!(prepared.refused(), [], "the three time trials prepare");
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let mut seen = 0;
    for content in prepared.contents() {
        let event = content.event();
        let id = event.game_mode_id.as_str();
        if id != NAR {
            assert_eq!(event.instance_mode, None, "{id}");
            continue;
        }
        let mode = event.instance_mode.as_ref().expect(id);
        // Official 6773: 15 serializers of these kinds, sub-ID 2 and the
        // root's value 1 as the time trial mode's, local index 1.
        assert_eq!(
            mode.layout
                .fields
                .iter()
                .map(|f| f.kind)
                .collect::<Vec<_>>(),
            [
                Kind::GameModeRoot,
                Kind::RpcReference,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::Rpc,
                Kind::RpcReferences,
                Kind::Rpc,
                Kind::Rpc,
                Kind::RpcReferences,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::RpcReference,
                Kind::RpcReferences,
            ],
            "{id}"
        );
        assert_eq!((mode.external, mode.pursuit, mode.end), (10, 2, 9), "{id}");
        assert_eq!(mode.layout.sub_id, event.game_mode.layout.sub_id, "{id}");
        assert_eq!(mode.layout.bus_count, 1, "{id}");
        assert_eq!(mode.root_bindings, event.game_mode.root_bindings, "{id}");
        assert_eq!(
            (mode.layout.asset.bundle, mode.layout.asset.local_index),
            (event.game_mode.layout.asset.bundle, 1),
            "{id}"
        );
        let objects = world.players.objects();
        let scene = objects.scene(event.scene_content_key).unwrap();
        let gameplay = objects.scene(event.game_mode.root_bindings[1].0).unwrap();
        let bound: Vec<(u16, u16)> = mode
            .layout
            .fields
            .iter()
            .filter_map(|f| match f.binding {
                Some(nfs_content::events::Binding::Scene {
                    content_key,
                    serializer,
                }) => Some(objects.scene_endpoint(content_key, serializer).unwrap()),
                _ => None,
            })
            .collect();
        let launcher = objects
            .scene_endpoint(event.scene_content_key, mode.launcher)
            .unwrap();
        {
            // Official: launcher call `s3`; references (233, 10), (186, 47),
            // (253, 4), (253, 5), (186, 118), (186, 117), where 253 is the
            // event scene and 186 Gameplay.
            assert_eq!(launcher, (scene, 3), "{id}");
            assert_eq!(bound.len(), 6, "{id}");
            assert_eq!(bound[0].1, 10, "{id}: the Cops scene's channel");
            assert!(bound[0].0 != scene && bound[0].0 != gameplay, "{id}");
            assert_eq!(
                bound[1..],
                [
                    (gameplay, 47),
                    (scene, 4),
                    (scene, 5),
                    (gameplay, 118),
                    (gameplay, 117)
                ],
                "{id}"
            );
        }
        seen += 1;
    }
    assert_eq!(seen, 1);
}

#[test]
fn an_instance_event_creates_its_instance_mode_a_frame_later_and_launches_it_first() {
    let Some(mut installed) = installed() else {
        return;
    };
    let prepared = installed.prepare(&[NAR, ORDINARY, WITHOUT]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    for content in prepared.contents() {
        let id = content.event().game_mode_id.clone();
        let mut h = harness(&world, Arc::new(content.clone()));
        let mut run = Run::default();
        let mut now = 1_000;
        let input = start_crossing(&h);
        step(&mut h, vec![input], &mut run, &mut now);
        let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
            .area
            .clone();
        let started = step(&mut h, vec![logic(START, area[1])], &mut run, &mut now);
        let gm = h.race().game_mode;
        let scene = h
            .world()
            .scene(h.content.event().scene_content_key)
            .unwrap();
        let event_launcher = endpoint(
            &h,
            h.content.event().scene_content_key,
            h.content.event().launcher,
        );
        // The launch calls come with the Started step.
        let mut launch = Vec::new();
        for _ in 0..5 {
            let calls = wire_calls(&step(&mut h, vec![], &mut run, &mut now));
            if calls.iter().any(|c| c.2 == 4 && c.0 == scene) {
                launch = calls
                    .into_iter()
                    .filter(|c| c.2 == 4 && c.0 == scene)
                    .collect();
                break;
            }
        }
        if id != NAR {
            assert!(
                h.listener
                    .event_state
                    .instance_modes(h.participant)
                    .is_empty(),
                "{id}"
            );
            assert_eq!(
                launch,
                [(event_launcher.0, event_launcher.1, 4, Some(gm))],
                "{id}"
            );
            continue;
        }
        let (mode, stage) = the_instance(&h);
        assert_eq!(stage, Stage::External, "{id}");
        // One frame after the event's own mode, in a section of its own.
        let frame = |ghost: u16| {
            started
                .sections
                .iter()
                .position(|s| s.records.iter().any(|r| r.id == ghost))
        };
        let (own, instance) = (frame(gm).expect("mode frame"), frame(mode).expect(&id));
        assert!(own < instance, "{id}: frames {own} and {instance}");
        assert_eq!(started.sections[instance].records.len(), 1, "{id}");
        // The emitted creation: the root with the event mode's bindings and
        // the racer; the racer in the external state alone.
        let record = &started.sections[instance].records[0];
        let Some(nfs_world::replication::Initial::Entity { prefix, fields }) = &record.initial
        else {
            panic!("{id}: {record:?}")
        };
        let layout = &h.content.event().instance_mode.as_ref().unwrap().layout;
        assert_eq!(prefix.asset, layout.asset, "{id}");
        assert_eq!(prefix.sub_id, 2, "{id}");
        assert!(prefix.parent.is_none() && prefix.owner.is_none(), "{id}");
        let gameplay = endpoint(
            &h,
            h.content.event().game_mode.root_bindings[1].0,
            h.content.event().game_mode.root_bindings[1].1,
        );
        assert_eq!(prefix.blueprint, gameplay.0, "{id}");
        let Field::GameModeRoot(root) = &fields[0] else {
            panic!("{id}: root")
        };
        let event_root = match &h.world().get(gm).unwrap().initial {
            nfs_world::replication::Initial::Entity { fields, .. } => match &fields[0] {
                Field::GameModeRoot(root) => root.clone(),
                _ => panic!("{id}: event root"),
            },
            _ => panic!("{id}: event mode"),
        };
        assert_eq!(root.bindings, event_root.bindings, "{id}");
        assert_eq!(root.bindings.map(|b| b.1), [5, 4, 0], "{id}");
        assert_eq!(
            (
                root.value,
                root.participants.as_slice(),
                root.others.len(),
                root.flag
            ),
            (1, [h.participant].as_slice(), 0, false),
            "{id}"
        );
        let lists: Vec<(usize, Vec<u16>)> = fields
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match f {
                Field::RpcReferences { references, .. } => Some((i, references.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            lists,
            [
                (2, vec![]),
                (6, vec![]),
                (9, vec![]),
                (10, vec![h.participant]),
                (14, vec![])
            ],
            "{id}"
        );
        // The instance launcher's call right before the event launcher's.
        let instance_launcher = endpoint(
            &h,
            h.content.event().scene_content_key,
            h.content.event().instance_mode.as_ref().unwrap().launcher,
        );
        assert_eq!(
            launch,
            [
                (instance_launcher.0, instance_launcher.1, 4, Some(mode)),
                (event_launcher.0, event_launcher.1, 4, Some(gm)),
            ],
            "{id}"
        );
    }
}

// The release from the external state comes with the event mode's end (its
// root `m1`), never at the client's leave. RESTATED (round 33c): the test
// expected the release and the root's `m7` in the client leave's frame; the
// official rows put them in the root `m1` row (outlaw-medium-long 181.387,
// 473.497, 1793.309, 2262.115, 2587.420) or one host row after it, before
// the deletion (mro-easy 3041.280 then 3041.381).
#[test]
fn the_end_moves_the_racer_through_the_states_and_the_client_ends_the_mode() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (world, contents) = instance_time_trials(&mut installed);
    let mut ran = 0;
    for content in &contents {
        let id = content.event().game_mode_id.clone();
        let [external, pursuit, end] = state_selectors(content);
        let Some((mut h, mut run, mut now, ended)) = to_leave(&world, content) else {
            continue;
        };
        eprintln!("{id}: leave");
        ran += 1;
        let p = Some(h.participant);
        let (mode, stage) = the_instance(&h);
        let gm = h.race().game_mode;
        // The end row: root m1, the release, then the end event (the lone
        // racer leaves nobody in the mode).
        assert_end_row(
            &ended,
            gm,
            mode,
            [external, pursuit],
            h.participant,
            true,
            &id,
        );
        assert!(matches!(stage, Stage::Pursuit { .. }), "{id}: {stage:?}");
        let leave = h.leave();
        let left = step(&mut h, vec![leave], &mut run, &mut now);
        // The leave's frame deletes the event's mode and sends it nothing
        // more; the instance mode stays. Not pursued: the pursuit state's
        // update releases the racer into the end state and ends the mode.
        let calls = wire_calls(&left);
        assert!(on(&calls, gm).is_empty(), "{id}: {calls:?}");
        assert!(left.deleted().contains(&gm), "{id}");
        assert!(!left.deleted().contains(&mode), "{id}");
        assert_eq!(
            on(&calls, mode),
            [(pursuit, 1, p), (end, 0, p), (0, 1, None), (0, 7, None)]
        );
        assert!(matches!(the_instance(&h).1, Stage::Ended { .. }));
        // The client's leave of the instance mode is an event input and deletes it.
        let leave = rpc(&[mode, h.participant], 0, 0, &[(0, 7)]);
        let Input::Rpc(bytes, bits) = &leave else {
            panic!("leave")
        };
        assert!(
            h.listener
                .event_claims_rpc(BitSpan::new(bytes, 0, *bits).unwrap())
        );
        let gone = step(&mut h, vec![leave], &mut run, &mut now);
        assert!(gone.deleted().contains(&mode));
        assert!(h.world().get(mode).is_none());
        assert!(
            h.listener
                .event_state
                .instance_modes(h.participant)
                .is_empty()
        );
    }
    assert!(
        ran > 0,
        "no time trial with an instance mode and an ordinary result"
    );
}

/// A completed race whose rivals are still racing is not the event's end:
/// the racer is released in the root `m1` row without the root's `m7`
/// (outlaw-medium-long race 2339, 1793.309, and touge 7767, 2587.420).
#[test]
fn a_win_with_rivals_still_racing_releases_the_racer_without_the_end_event() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::SPRINT_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let world = world(&mut installed, &prepared);
    let mut ran = 0;
    for content in prepared.contents() {
        if content.event().instance_mode.is_none() || content.event().ai.spawns.is_empty() {
            continue;
        }
        let id = content.event().game_mode_id.clone();
        let [external, pursuit, _] = state_selectors(content);
        // Fast enough that the rivals' first DNF deadline has not passed
        // at the human's end (they never cross).
        let Some((mut h, mut run, mut now, ended)) = to_leave_at(&world, content, 1_000.) else {
            continue;
        };
        ran += 1;
        assert!(
            h.race().ai.as_ref().is_some_and(|g| g.racing()),
            "{id}: the rivals never crossed: {:?} at {now}",
            h.race()
                .ai
                .as_ref()
                .map(|g| (&g.all, &g.deadlines, &g.outros, g.racers.members.len()))
        );
        let (mode, _) = the_instance(&h);
        let gm = h.race().game_mode;
        assert_end_row(
            &ended,
            gm,
            mode,
            [external, pursuit],
            h.participant,
            false,
            &id,
        );
        let leave = h.leave();
        let left = step(&mut h, vec![leave], &mut run, &mut now);
        assert!(
            !wire_calls(&left).contains(&(gm, 0, 7, None)),
            "{id}: end event at the leave"
        );
    }
    assert!(
        ran > 0,
        "no sprint with an instance mode, rivals and an ordinary result"
    );
}

/// A win after every rival left the mode (its DNF deadline passed) leaves
/// nobody in it: the end row carries the root's `m7`, as a lone racer's.
#[test]
fn a_win_after_every_rival_left_is_the_end_event() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(event_logic::request::SPRINT_MODE);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let world = world(&mut installed, &prepared);
    let mut ran = 0;
    for content in prepared.contents() {
        if content.event().instance_mode.is_none() || content.event().ai.spawns.is_empty() {
            continue;
        }
        let id = content.event().game_mode_id.clone();
        let [external, pursuit, _] = state_selectors(content);
        let Some((h, _, _, ended)) = to_leave(&world, content) else {
            continue;
        };
        if h.race().ai.as_ref().is_some_and(|g| g.racing()) {
            continue;
        }
        ran += 1;
        let (mode, _) = the_instance(&h);
        let gm = h.race().game_mode;
        assert_end_row(
            &ended,
            gm,
            mode,
            [external, pursuit],
            h.participant,
            true,
            &id,
        );
    }
    assert!(
        ran > 0,
        "no sprint with an instance mode whose rivals all left"
    );
}

/// An abandon (the leave choice) ends the event: the rivals left at the
/// choice, so the end row releases the racer and sends the root's `m7`
/// (outlaw-medium-long drift trial 619 quit by phone, 181.387; touge 6030
/// quit, 2262.115).
#[test]
fn an_abandon_releases_the_racer_with_the_end_event_in_the_end_row() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (world, contents) = instance_time_trials(&mut installed);
    let mut ran = 0;
    for content in &contents {
        let id = content.event().game_mode_id.clone();
        let [external, pursuit, _] = state_selectors(content);
        let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        step(&mut h, vec![], &mut run, &mut now);
        let target = *h.race().logics.get(&Logic::Leave).expect("leave logic");
        let (mode, _) = the_instance(&h);
        let gm = h.race().game_mode;
        step(&mut h, vec![logic(LEAVE, target)], &mut run, &mut now);
        assert_eq!(h.race().exit, Some(Exit::Abandon), "{id}");
        let mut ended = None;
        for _ in 0..10 {
            let delivered = step(&mut h, vec![], &mut run, &mut now);
            if wire_calls(&delivered).contains(&(gm, 0, 1, None)) {
                ended = Some(delivered);
                break;
            }
        }
        let ended = ended.unwrap_or_else(|| panic!("{id}: no root m1 after the leave choice"));
        assert_end_row(
            &ended,
            gm,
            mode,
            [external, pursuit],
            h.participant,
            true,
            &id,
        );
        ran += 1;
    }
    assert!(ran > 0, "no time trial with an instance mode");
}

/// Spec: none (proposal `event-pursuit-instance-game-mode.md`, the end
/// event). An abandon of a race with rivals ends the event too: each rival
/// still in the mode at the leave choice leaves it first (its root `m3`,
/// `rival_departure_calls` from `event_ai_stop`), and only then does the
/// end row release the racer and send the root's `m7`. OBSERVED, official
/// outlaw-medium-long touge 6030 quit: rival 6025's root `m3` at 2261.915,
/// the end row's root `m1`, release and `m7` at 2262.115.
#[test]
fn an_abandon_with_rivals_sends_their_departures_before_the_end_event() {
    let Some(mut installed) = installed() else {
        return;
    };
    let mut ids = installed.family(event_logic::request::SPRINT_MODE);
    ids.extend(installed.family(event_logic::request::TOUGE_MODE));
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let world = world(&mut installed, &prepared);
    let mut ran = 0;
    for content in prepared.contents() {
        if content.event().instance_mode.is_none() || content.event().ai.spawns.is_empty() {
            continue;
        }
        let id = content.event().game_mode_id.clone();
        let [external, pursuit, _] = state_selectors(content);
        let (mut h, mut run, mut now, _, _) = drive_to_intro_end(&world, Arc::new(content.clone()));
        step(&mut h, vec![], &mut run, &mut now);
        let rivals: Vec<u16> = h
            .race()
            .ai
            .as_ref()
            .map(|g| g.racers.members.iter().map(|m| m.ids.participant).collect())
            .unwrap_or_default();
        if rivals.is_empty() {
            continue;
        }
        let target = *h.race().logics.get(&Logic::Leave).expect("leave logic");
        let (mode, _) = the_instance(&h);
        let gm = h.race().game_mode;
        let chose = step(&mut h, vec![logic(LEAVE, target)], &mut run, &mut now);
        assert_eq!(h.race().exit, Some(Exit::Abandon), "{id}");
        let mut calls = wire_calls(&chose);
        let mut ended = None;
        for _ in 0..10 {
            if calls.contains(&(gm, 0, 1, None)) {
                break;
            }
            let delivered = step(&mut h, vec![], &mut run, &mut now);
            calls.extend(wire_calls(&delivered));
            if wire_calls(&delivered).contains(&(gm, 0, 1, None)) {
                ended = Some(delivered);
            }
        }
        let ended = ended.unwrap_or(chose);
        assert_end_row(
            &ended,
            gm,
            mode,
            [external, pursuit],
            h.participant,
            true,
            &id,
        );
        let m7 = calls
            .iter()
            .position(|c| *c == (gm, 0, 7, None))
            .unwrap_or_else(|| panic!("{id}: no root m7: {calls:?}"));
        for rival in &rivals {
            let m3 = calls
                .iter()
                .position(|c| *c == (gm, 0, 3, Some(*rival)))
                .unwrap_or_else(|| panic!("{id}: rival {rival} has no root m3: {calls:?}"));
            assert!(
                m3 < m7,
                "{id}: rival {rival} m3 after the end event: {calls:?}"
            );
        }
        ran += 1;
    }
    assert!(
        ran > 0,
        "no sprint or touge with an instance mode and rivals"
    );
}

/// Only a completed end without a racing rival, or an abandon, ends the
/// event; a restart, a timed-out end and a mode without an exit do not.
#[test]
fn only_a_completed_or_abandoned_end_is_the_end_event() {
    use crate::net::players::events::instance_mode::ends_event;
    assert!(ends_event(Some(Exit::Completed), None));
    assert!(ends_event(Some(Exit::Abandon), None));
    assert!(!ends_event(Some(Exit::Restart), None));
    assert!(!ends_event(Some(Exit::TimedOut), None));
    assert!(!ends_event(None, None));
}

#[test]
fn a_pursued_racer_stays_in_the_pursuit_state_and_an_unanswered_end_is_deleted() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (world, contents) = instance_time_trials(&mut installed);
    let mut ran = 0;
    for content in &contents {
        let [_, pursuit, end] = state_selectors(content);
        let Some((mut h, mut run, mut now, _)) = to_leave(&world, content) else {
            continue;
        };
        ran += 1;
        let p = Some(h.participant);
        let (mode, _) = the_instance(&h);
        h.listener
            .event_state
            .instance_pursued
            .insert(h.participant);
        let leave = h.leave();
        step(&mut h, vec![leave], &mut run, &mut now);
        // Held while pursued.
        for _ in 0..12 {
            let held = step(&mut h, vec![], &mut run, &mut now);
            assert!(on(&wire_calls(&held), mode).is_empty(), "held at {now}");
        }
        let last_pursued = now;
        h.listener.event_state.instance_pursued.clear();
        // Released PURSUIT_RELEASE_MS after the last pursued tick, not earlier.
        let ended_at = loop {
            let delivered = step(&mut h, vec![], &mut run, &mut now);
            let calls = on(&wire_calls(&delivered), mode);
            if now < last_pursued + PURSUIT_RELEASE_MS {
                assert!(
                    calls.is_empty(),
                    "released at {now}, pursued until {last_pursued}"
                );
                continue;
            }
            assert_eq!(
                calls,
                [(pursuit, 1, p), (end, 0, p), (0, 1, None), (0, 7, None)],
                "at {now}"
            );
            break now;
        };
        assert_eq!(ended_at, last_pursued + PURSUIT_RELEASE_MS);
        // No leave from the client: the mode goes after the fallback.
        loop {
            let delivered = step(&mut h, vec![], &mut run, &mut now);
            if now < ended_at + LEAVE_FALLBACK_MS {
                assert!(!delivered.deleted().contains(&mode), "deleted at {now}");
                continue;
            }
            assert!(delivered.deleted().contains(&mode), "kept at {now}");
            break;
        }
        assert!(
            h.listener
                .event_state
                .instance_modes(h.participant)
                .is_empty()
        );
    }
    assert!(
        ran > 0,
        "no time trial with an instance mode and an ordinary result"
    );
}
