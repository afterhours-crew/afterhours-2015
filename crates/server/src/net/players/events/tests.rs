// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! The event lifecycle on the synthetic event of `event_logic::tests`, driven by
//! constructed client calls; no captured bytes.
use super::*;
use crate::event_logic::tests as fixture;
use nfs_world::{bits::BitWriter, logic::EntityRef};
use std::sync::Arc;

mod ai;
pub(in crate::net::players) use ai::{running_race, solo_race_with_finish};
mod availability;
mod bust_pass;
mod catalog;
mod departures;
mod finish_bank;
mod flow;
mod installed;
mod outro;
mod peer_actions;
mod presence;
mod recovery;
mod release;
pub(in crate::net::players) use release::{leave_mode, outro_completed, outro_ready, race_view};
mod reporting;
mod restart;
mod restart_roadblocks;
mod touge;
pub(in crate::net::players) use restart::enter_free_roam;
mod restart_rest;
mod scenarios;
mod selection;
pub(in crate::net::players) mod speedwall;
mod start;
mod volumes;

struct Harness {
    listener: PlayerListener,
    participant: u16,
    car: u16,
    content: Arc<event_logic::Content>,
}
impl Harness {
    fn new() -> Self {
        Self::with(fixture::content())
    }
    fn with(content: event_logic::Content) -> Self {
        let (mut players, _, participant) = fixture::world();
        players
            .create_actor(HOST_SELECTOR as u8, fixture::PERSONA, participant)
            .unwrap();
        let mut listener = PlayerListener::new(fixture::PERSONA);
        listener.players = players;
        let content = Arc::new(content);
        let humans = listener.players.player_participants().count();
        content
            .invitation_update(&mut listener.players, humans)
            .unwrap();
        listener.events = Some(Arc::new(content.as_ref().clone().into()));
        listener.replication_origin_ms = Some(0);
        let car = 4000;
        listener.world_cars.insert(car, (participant, true));
        let thresholds = nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap();
        let mut presentation = crate::garage_logic::tests::presentation_json();
        // The event harness has its own persistent scene, separate from the
        // garage fixture. Route synthetic fade events to that live object.
        for phase in ["in_world_teleport", "in_world_arrival"] {
            for event in presentation[phase]["events"].as_array_mut().unwrap() {
                event["target"] = serde_json::json!({"scene_content_key": fixture::RACE});
            }
        }
        listener.logic = Some(Arc::new(
            crate::garage_logic::GarageLogic::from_json_with_reputation(
                &presentation,
                Some(thresholds),
            )
            .unwrap(),
        ));
        let mut state = listener.event_state.clone();
        let mut out = Out::default();
        listener
            .event_join(
                &content,
                &listener.players,
                &mut state,
                participant,
                &mut out,
            )
            .unwrap();
        listener.event_state = state;
        listener.outbound.extend_rpcs(out.rpcs);
        Self {
            listener,
            participant,
            car,
            content,
        }
    }
    fn world(&self) -> &nfs_world::replication::state::World {
        self.listener.players.objects()
    }
    fn selector(&self, serializer: usize) -> u16 {
        self.world()
            .scene_endpoint(fixture::RACE, serializer)
            .unwrap()
            .1
    }
    fn scene(&self) -> u16 {
        self.world().scene(fixture::RACE).unwrap()
    }
    /// The in-event flag calls with `method`, in request order.
    fn flags(&self, method: u32) -> Vec<(u16, u16, u32, Option<u16>)> {
        fixture::FLAGS
            .iter()
            .map(|&(key, serializer)| {
                let (scene, selector) = self.world().scene_endpoint(key, serializer).unwrap();
                (scene, selector, method, None)
            })
            .collect()
    }
    fn actor(&self) -> u16 {
        self.listener
            .players
            .owned_actor(HOST_SELECTOR as u8, fixture::PERSONA, self.participant)
            .unwrap()
    }
    fn buffer_scoring_update(&mut self, ghost: u16) {
        let update = self
            .listener
            .players
            .objects()
            .get(ghost)
            .unwrap()
            .current
            .clone();
        self.listener.scoring_state.dirty.insert(
            ghost,
            replication::Record {
                id: ghost,
                initial: None,
                update,
            },
        );
    }
    /// Deliver inputs at `now` and take everything queued for the session.
    fn run(&mut self, now: u64, inputs: Vec<Input>) -> Delivered {
        self.listener.event_state.inputs.extend(inputs);
        self.listener
            .advance_events(now)
            .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
        Delivered {
            sections: self.listener.outbound.sections.drain(..).collect(),
            rpcs: self.listener.outbound.rpcs.drain(..).collect(),
            entries: self.listener.outbound.entries.drain(..).collect(),
        }
    }
    fn race(&self) -> &Race {
        self.listener.event_state.entries[&self.participant]
            .race
            .as_ref()
            .unwrap()
    }
    fn start_crossing(&self, method: u32) -> Input {
        let t = 12.5f64.to_bits();
        rpc(
            &[self.scene(), self.participant],
            self.selector(2),
            method,
            &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 32), (0, 7)],
        )
    }
    fn checkpoint(&self, serializer: usize, seconds: f64) -> Input {
        let t = seconds.to_bits();
        rpc(
            &[self.scene(), self.car],
            self.selector(serializer),
            2,
            &[(t >> 32, 32), (t & 0xffff_ffff, 32), (0, 7)],
        )
    }
    fn completed(&self, sequence: u16) -> Input {
        rpc(&[sequence, self.participant], 0, 1, &[(0, 7)])
    }
    fn leave(&self) -> Input {
        rpc(&[self.race().game_mode, self.participant], 0, 0, &[(0, 7)])
    }
}
struct Delivered {
    sections: Vec<Section>,
    rpcs: Vec<HostRpc>,
    entries: Vec<(Section, Vec<HostRpc>)>,
}
impl Delivered {
    fn created(&self) -> Vec<u16> {
        self.sections
            .iter()
            .chain(self.entries.iter().map(|e| &e.0))
            .flat_map(|s| s.records.iter().map(|r| r.id))
            .collect()
    }
    fn deleted(&self) -> Vec<u16> {
        self.sections
            .iter()
            .chain(self.entries.iter().map(|e| &e.0))
            .flat_map(|s| s.deleted.clone())
            .collect()
    }
    fn calls(&self) -> Vec<(u16, u16, u32, Option<u16>)> {
        self.rpcs
            .iter()
            .filter_map(|r| match r {
                HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
                _ => None,
            })
            .collect()
    }
}
fn rpc(refs: &[u16], selector: u16, method: u32, args: &[(u64, usize)]) -> Input {
    let mut payload = BitWriter::new();
    payload.put(selector.into(), 9).put(method.into(), 32);
    for (v, n) in args {
        payload.put(*v, *n);
    }
    let mut body = BitWriter::new();
    body.put(0, 32).put(0, 32).put(refs.len() as u64, 8);
    for r in refs {
        body.put((*r).into(), 13);
    }
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    PlayerListener::event_input_rpc(body.span())
}
/// A sequence creation's number, participants and stopping bit.
fn sequence_root(record: &replication::Record) -> Option<(u32, Vec<u16>, bool)> {
    initial_root(record.initial.as_ref()?)
}
fn initial_root(initial: &nfs_world::replication::Initial) -> Option<(u32, Vec<u16>, bool)> {
    use nfs_world::replication::{Initial, entity::Initial as Field};
    let Initial::Entity { fields, .. } = initial else {
        return None;
    };
    match fields.first()? {
        Field::SequenceRoot {
            sequence,
            participants,
            stopping,
            ..
        }
        | Field::VehicleSequenceRoot {
            sequence,
            participants,
            stopping,
            ..
        } => Some((*sequence, participants.clone(), *stopping)),
        _ => None,
    }
}
fn logic(event: u32, ghost: u16) -> Input {
    Input::Logic(Message::Reached {
        event,
        target: EntityRef { ghost, entity: 1 },
        player: 0,
    })
}

#[test]
fn invitation_initialization_retries_after_queue_pressure_and_tracks_human_joins() {
    use nfs_world::replication::{Initial, players::Request, sublevel};
    let (players, _, _) = fixture::world();
    let mut listener = PlayerListener::new(fixture::PERSONA);
    listener.players = players;
    listener.events = Some(Arc::new(fixture::content().into()));
    listener.replication_origin_ms = Some(0);
    let scene = listener.players.objects().scene(fixture::EVENTS).unwrap();
    let value = |listener: &PlayerListener| {
        let Initial::SubLevel { fields, .. } =
            &listener.players.objects().get(scene).unwrap().initial
        else {
            panic!("scene")
        };
        fields[3].clone()
    };
    listener.outbound.sections.clear();
    listener
        .outbound
        .resize_sections(MAX_PENDING, returning::empty_section());
    listener.advance_events(1000).unwrap();
    assert_eq!(value(&listener), sublevel::Initial::BoolProperty(None));
    listener.outbound.sections.clear();
    listener.advance_events(1100).unwrap();
    assert_eq!(
        value(&listener),
        sublevel::Initial::BoolProperty(Some(false))
    );
    let delivered = listener.outbound.sections.pop_front().unwrap();
    assert_eq!(delivered.records.len(), 1);
    assert_eq!(delivered.records[0].id, scene);
    assert!(listener.outbound.sections.is_empty());
    listener.advance_events(1200).unwrap();
    assert!(listener.outbound.sections.is_empty());

    let player = listener
        .players
        .create(
            2,
            88,
            Request {
                name: b"Other".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    listener.players.join(2, 88, player).unwrap().unwrap();
    assert_eq!(listener.players.player_participants().count(), 2);
    listener.advance_events(1300).unwrap();
    assert_eq!(
        value(&listener),
        sublevel::Initial::BoolProperty(Some(true))
    );
    assert_eq!(
        listener.outbound.sections.pop_front().unwrap().records[0].id,
        scene
    );
}

/// From the start area to the countdown's end; returns the harness at the race.
fn started() -> Harness {
    started_with(Harness::new())
}

fn started_with(mut h: Harness) -> Harness {
    let joined: Vec<HostRpc> = h.listener.outbound.rpcs.drain(..).collect();
    // Eligibility notifications, the start-volume subscription, the free-roam
    // notification.
    assert!(matches!(
        joined[2],
        HostRpc::WorldActivation(world_activation::Notification {
            call: world_activation::Call::Subscribe {
                token: 0,
                inside: false
            },
            ..
        })
    ));
    assert_eq!(joined.len(), 4);
    let entered = h.run(1_000, vec![h.start_crossing(2)]);
    assert_eq!(
        entered.created().len(),
        5,
        "three start-area logics and two filters"
    );
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    assert_eq!(area.len(), 3);
    // PageDown on the start prompt.
    let start = h.run(2_000, vec![logic(START, area[1])]);
    assert_eq!(
        start.created().len(),
        4,
        "game mode, sound, intro logic, intro sequence"
    );
    assert_eq!(start.deleted(), area);
    assert_eq!(
        start.calls(),
        h.flags(0)[..3],
        "Events and UI flags at once"
    );
    assert!(h.listener.event_suspended.contains(&h.participant));
    let gm = h.race().game_mode;
    let followed = h.run(2_100, vec![]);
    assert_eq!(
        followed.created().len(),
        9,
        "scene and game-mode logics, two goals and the Actor"
    );
    let goals = h.race().goals.clone();
    assert_eq!(goals.len(), 2);
    let records: Vec<_> = followed.sections.iter().flat_map(|s| &s.records).collect();
    assert!(matches!(
        records[6].initial,
        Some(nfs_world::replication::Initial::GotoWaypointGoal(ref g))
            if g.points == vec![fixture::GOTO.point.map(f32::to_bits)]
                && g.radius == 150f32.to_bits()
    ));
    assert!(matches!(
        records[7].initial,
        Some(nfs_world::replication::Initial::SpeedLimitGoal(ref g))
            if g.limit == 22.35f32.to_bits()
    ));
    assert_eq!(records[8].id, h.actor());
    assert!(matches!(
        &records[8].update,
        nfs_world::replication::Update::Actor(a)
            if a.flag_a == Some(true) && a.references_a.as_deref() == Some(goals.as_slice())
    ));
    let calls = followed.calls();
    assert_eq!(
        calls[0],
        (h.scene(), h.selector(1), 4, Some(gm)),
        "launcher learns its game mode"
    );
    assert_eq!(
        &calls[1..],
        &[
            (h.scene(), h.selector(6), 0, None),
            (h.scene(), h.selector(7), 0, None)
        ]
    );
    // The game mode starts two host frames after the launcher's call: one
    // fire on its telemetry logic (E1288 R11).
    let telemetry = h.race().logics[&Logic::Telemetry];
    let fired = h.run(2_300, vec![]);
    assert_eq!(fired.rpcs, vec![telemetry_fire(telemetry)]);
    assert!(h.race().telemetry_started);
    // The intro plays: Stop once, then the completion.
    let intro = h.race().sequence.unwrap().1;
    let stop = h.run(
        3_000,
        vec![logic(INTRO_READY, intro), logic(INTRO_READY, intro)],
    );
    assert_eq!(stop.rpcs.len(), 3);
    assert!(
        matches!(stop.rpcs[0], HostRpc::SequenceStop(Stop { sequence, .. }) if sequence == intro)
    );
    assert_eq!(stop.calls(), h.flags(0)[3..], "the delayed flags");
    // The countdown frame (E1288): the countdown created stopping with the
    // human alone, the race logics and the route in the frame that deletes
    // the intro; then the human's countdown calls.
    let counting = h.run(3_100, vec![h.completed(intro)]);
    let countdown_ghost = h.race().sequence.unwrap().1;
    let route = h.race().route.as_ref().unwrap();
    let (group, members) = (route.pacing().unwrap(), route.members().to_vec());
    assert_eq!(members, [h.participant]);
    let logics: Vec<u16> = [
        Logic::AddSet(0),
        Logic::OngoingScore,
        Logic::ResultTracking,
        Logic::DrivingStyle,
    ]
    .iter()
    .map(|l| h.race().logics[l])
    .collect();
    let created = counting.created();
    assert_eq!(created[..2], [h.actor(), countdown_ghost]);
    assert_eq!(
        created[2..6],
        logics[..],
        "race logics in the countdown frame"
    );
    assert_eq!(created[6], group, "the lone human's pacing group");
    assert_eq!(created[8], h.actor(), "the Actor lists the route goal");
    assert_eq!(created.len(), 9);
    assert_eq!(
        h.race().sequence,
        Some((Sequence::Countdown, countdown_ghost, true))
    );
    let record = counting
        .sections
        .iter()
        .flat_map(|s| &s.records)
        .find(|r| r.id == countdown_ghost)
        .unwrap();
    assert_eq!(
        sequence_root(record),
        Some((1, vec![h.participant], true)),
        "stopping, the human alone, numbered after the still registered intro"
    );
    assert!(counting.deleted().contains(&intro));
    assert!(goals.iter().all(|g| counting.deleted().contains(g)));
    assert!(h.race().goals.is_empty());
    assert!(h.world().get(goals[0]).is_none());
    let calls = counting.calls();
    let countdown = h.content.state(Gm::Countdown) as u16;
    let intro_state = h.content.spawner(names::INTRO_SEQUENCE).unwrap() as u16;
    assert_eq!(
        &calls[..2],
        &[
            (gm, intro_state, 1, Some(h.participant)),
            (gm, countdown, 0, Some(h.participant)),
        ],
        "leave the intro before entering the countdown"
    );
    assert_eq!(calls[2].2, 2, "countdown start time");
    assert_eq!(counting.rpcs.len(), 3);
    let HostRpc::GameMode(start_call) = counting.rpcs[2] else {
        panic!("start call")
    };
    assert_eq!(
        start_call.arguments,
        Arguments::time(3.1 + COUNTDOWN_LEAD_S)
    );
    // One host frame later the race starts on the host's timer, before the
    // client's completion, and the host never stops the countdown.
    let racing = h.run(3_200, vec![]);
    assert!(racing.created().is_empty());
    assert!(
        !racing
            .rpcs
            .iter()
            .any(|r| matches!(r, HostRpc::SequenceStop(_)))
    );
    let waypoints = h.content.state(Gm::Waypoints) as u16;
    assert!(
        racing
            .calls()
            .contains(&(gm, waypoints, 0, Some(h.participant)))
    );
    assert_eq!(h.race().phase, Phase::Racing);
    assert_eq!(h.race().deadline, Some(3.2 + 80.));
    let done = h.run(3_300, vec![h.completed(countdown_ghost)]);
    assert_eq!(done.deleted(), vec![countdown_ghost]);
    assert!(done.rpcs.is_empty());
    assert!(h.race().sequence.is_none());
    h
}
fn telemetry_fire(telemetry: u16) -> HostRpc {
    HostRpc::Event(nfs_world::logic::Fire {
        events: nfs_world::logic::Events::one(2),
        player: None,
        target: EntityRef {
            ghost: telemetry,
            entity: 1,
        },
    })
}

#[test]
fn a_finish_without_the_final_checkpoint_rejects_late_human_progress() {
    let mut h = started();
    // A timer finish takes this path without completing the route roster.
    // Use the synthetic event so this regression is portable.
    let mut players = h.listener.players.clone();
    let mut state = h.listener.event_state.clone();
    let mut out = Out::default();
    let mut completions = vec![];
    h.listener
        .event_human_finished(
            &h.content,
            &mut players,
            &mut state,
            h.participant,
            Finish {
                race_ms: 2_000,
                position: 1,
                participants: 1,
                score: None,
            },
            8_000,
            &mut out,
            &mut completions,
        )
        .unwrap();
    h.listener.players = players;
    h.listener.event_state = state;
    assert_eq!(h.race().phase, Phase::Outro);
    assert_eq!(h.race().deadline, None);
    let before = h.race().progress.clone();
    let finish = h.race().finish;
    assert_eq!(
        before
            .as_ref()
            .unwrap()
            .participant(h.participant)
            .unwrap()
            .finished,
        None
    );
    for now in [8_100, 8_200] {
        let delivered = h.run(now, vec![h.checkpoint(6, now as f64 / 1_000.)]);
        assert_eq!(h.race().progress, before);
        assert_eq!(h.race().deadline, None);
        assert_eq!(h.race().finish, finish);
        assert!(
            delivered
                .calls()
                .iter()
                .all(|&(target, selector, method, p)| {
                    target != h.race().game_mode
                        || p != Some(h.participant)
                        || ![
                            (h.content.state(Gm::Waypoints) as u16, 2),
                            (h.content.state(Gm::Dnf) as u16, 0),
                        ]
                        .contains(&(selector, method))
                })
        );
    }
    assert_eq!(completions.len(), 1);
    assert_eq!(h.listener.event_state.completed, 1);
}

#[test]
fn unfinished_opponents_keep_checkpoint_progress_during_the_human_outro() {
    let mut h = ai::harness();
    ai::race(&mut h);
    let member = h.race().ai.as_ref().unwrap().racers.members[0];
    h.run(10_000, vec![h.checkpoint(6, 10.)]);
    h.run(11_000, vec![h.checkpoint(7, 11.)]);
    assert_eq!(h.race().phase, Phase::Outro);
    let delivered = h.run(12_000, vec![ai::checkpoint(&h, member.ids.vehicle, 6, 12.)]);
    let progress = h
        .race()
        .progress
        .as_ref()
        .unwrap()
        .participant(member.ids.participant)
        .unwrap();
    assert_eq!(progress.next, 1);
    assert_eq!(progress.finished, None);
    assert!(delivered.calls().contains(&(
        h.race().game_mode,
        h.content.state(Gm::Waypoints) as u16,
        2,
        Some(member.ids.participant),
    )));
}

#[test]
fn a_win_runs_the_official_order_and_pays_once() {
    let mut h = started();
    let gm = h.race().game_mode;
    // Out-of-order and outside crossings are ignored.
    let wrong = h.run(5_000, vec![h.checkpoint(7, 20.)]);
    assert!(wrong.rpcs.is_empty());
    let first = h.run(6_000, vec![h.checkpoint(6, 30.)]);
    let dnf = (gm, h.content.state(Gm::Dnf) as u16, 0, Some(h.participant));
    let waypoint = (
        gm,
        h.content.state(Gm::Waypoints) as u16,
        2,
        Some(h.participant),
    );
    assert_eq!(&first.calls()[..2], &[dnf, waypoint]);
    let HostRpc::GameMode(progress) = first.rpcs[1] else {
        panic!("progress")
    };
    assert_eq!(
        progress.arguments,
        Arguments::Progress {
            passed: 0,
            next: 1,
            seconds: ((30. - (3.1 + COUNTDOWN_LEAD_S)) as f32).to_bits(),
            lap: 1
        }
    );
    // The last checkpoint finishes: results, outro and one durable credit.
    let finish = h.run(7_000, vec![h.checkpoint(7, 60.)]);
    assert_eq!(&finish.calls()[..2], &[dnf, waypoint]);
    let HostRpc::GameMode(last) = finish.rpcs[1] else {
        panic!("progress")
    };
    assert!(matches!(
        last.arguments,
        Arguments::Progress {
            passed: 1,
            next: 0,
            lap: 2,
            ..
        }
    ));
    assert_eq!(
        finish.created().len(),
        5,
        "the Actor's route release, add-set, results, awards, outro sequence"
    );
    assert_eq!(finish.deleted().len(), 8, "six race logics, goal and group");
    let awards: Vec<_> = h.listener.scoring_state.pending_awards.iter().collect();
    let [award] = awards.as_slice() else {
        panic!("one credit")
    };
    let event = award.event.as_ref().unwrap();
    assert_eq!(
        (
            event.event_id,
            event.kind.as_str(),
            event.position,
            event.cash,
            event.rep.total
        ),
        (1_761_118_161, "SpeedWall_SprintRace", 0, 500, 1500)
    );
    assert_eq!(event.batch_id, award.batch_id);
    assert_eq!(award.credit.total, 1500);
    assert!(
        h.race().finish.is_some_and(|f| f.race_ms
            == ((60. - (3.1 + COUNTDOWN_LEAD_S)) as f32 as f64 * 1000.).round() as i32)
    );
    let calls = h.run(7_200, vec![]).calls();
    let finish_state = h.content.state(Gm::Finish) as u16;
    let outro_state = h.content.spawner(names::OUTRO_SEQUENCE).unwrap() as u16;
    assert_eq!(
        &calls[..5],
        &[
            (
                gm,
                h.content.state(Gm::Waypoints) as u16,
                1,
                Some(h.participant)
            ),
            (
                gm,
                h.content.state(Gm::Positions) as u16,
                0,
                Some(h.participant)
            ),
            (gm, finish_state, 0, Some(h.participant)),
            (gm, finish_state, 1, Some(h.participant)),
            (gm, outro_state, 0, Some(h.participant)),
        ],
        "leave waypoints and complete the finish transition before entering the outro"
    );
    // A repeated last crossing pays nothing more.
    h.run(7_300, vec![h.checkpoint(7, 61.)]);
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    // The outro plays and completes: scoring resumes, the cooldown appears.
    let outro = h.race().sequence.unwrap().1;
    h.run(8_000, vec![logic(OUTRO_READY, outro)]);
    let ended = h.run(8_100, vec![h.completed(outro)]);
    assert!(ended.deleted().contains(&outro));
    assert_eq!(ended.created().len(), 1, "cooldown logic");
    assert!(!h.listener.event_suspended.contains(&h.participant));
    let ending = h.run(8_300, vec![]).calls();
    assert_eq!(
        &ending[..5],
        &[
            (gm, outro_state, 1, Some(h.participant)),
            (
                gm,
                h.content.state(Gm::ResultReporting) as u16,
                0,
                Some(h.participant)
            ),
            (
                gm,
                h.content.state(Gm::ResultReporting) as u16,
                1,
                Some(h.participant)
            ),
            (
                gm,
                h.content.state(Gm::Final) as u16,
                0,
                Some(h.participant)
            ),
            (gm, 0, 1, None),
        ],
        "leave the outro, report results, enter final and request departure; retain the human membership until departure"
    );
    assert!(!ending.contains(&(gm, 0, 3, Some(h.participant))));
    assert_eq!(
        ending[ending.len() - 4],
        (gm, 0, 1, None),
        "root method 1 asks the client to leave"
    );
    assert_eq!(
        ending[ending.len() - 3..],
        h.flags(1)[..3],
        "flags clear with it"
    );
    // A completed mode is deleted when the client acknowledges its departure.
    // Do not manufacture participant-state exits while it is still alive.
    let left = h.run(8_400, vec![h.leave()]);
    let (section, before) = &left.entries[0];
    assert!(section.deleted.contains(&gm));
    let mut calls: Vec<_> = left.calls();
    calls.extend(before.iter().filter_map(|r| match r {
        HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
        _ => None,
    }));
    assert!(
        calls.iter().all(|call| call.0 != gm),
        "completed departure must not invoke the game mode: {calls:?}"
    );
    assert!(
        calls.contains(&(h.scene(), h.selector(6), 1, None)),
        "checkpoints disabled"
    );
    assert!(
        h.listener.event_state.entries[&h.participant]
            .race
            .is_none()
    );
    assert!(h.listener.players.objects().get(gm).is_none());
    // The delayed flags clear after the leave; the cooldown goes after its lifetime.
    assert_eq!(h.run(9_200, vec![]).calls(), h.flags(1)[3..]);
    let cooled = h.run(8_100 + COOLDOWN_MS, vec![]);
    assert_eq!(cooled.deleted().len(), 1);
}

/// E1288: every official single-human event carries only the outro player
/// provider's empty form (bits `1 0`), which the client ignores. From the race to
/// the game mode's deletion the host keeps that form and sends no full update.
#[test]
fn single_human_event_never_sends_a_full_outro_update() {
    use nfs_world::replication::{Update as Wire, entity::Update as Field};
    type Outro = Option<Option<nfs_world::replication::entity::OutroPlayers>>;
    fn outro(update: &Wire) -> Vec<Outro> {
        match update {
            Wire::Entity { fields, .. } => fields
                .iter()
                .filter_map(|field| match field {
                    Some(Field::EventOutroPlayers(value)) => Some(value.clone()),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        }
    }
    let mut h = started();
    let gm = h.race().game_mode;
    let current = |h: &Harness| h.world().get(gm).map(|object| outro(&object.current));
    assert_eq!(current(&h), Some(vec![Some(None)]));
    let mut sent = Vec::new();
    let mut keep = |h: &Harness, delivered: Delivered| {
        for section in delivered
            .sections
            .iter()
            .chain(delivered.entries.iter().map(|e| &e.0))
        {
            section.encode().unwrap();
            sent.extend(section.records.iter().flat_map(|r| outro(&r.update)));
        }
        if let Some(fields) = current(h) {
            assert_eq!(fields, vec![Some(None)]);
        }
    };
    let delivered = h.run(6_000, vec![h.checkpoint(6, 30.)]);
    keep(&h, delivered);
    let delivered = h.run(7_000, vec![h.checkpoint(7, 60.)]);
    keep(&h, delivered);
    assert_eq!(h.race().phase, Phase::Outro);
    let delivered = h.run(7_200, vec![]);
    keep(&h, delivered);
    let sequence = h.race().sequence.unwrap().1;
    let delivered = h.run(8_000, vec![logic(OUTRO_READY, sequence)]);
    keep(&h, delivered);
    let delivered = h.run(8_100, vec![h.completed(sequence)]);
    keep(&h, delivered);
    let delivered = h.run(8_300, vec![]);
    keep(&h, delivered);
    let delivered = h.run(8_400, vec![h.leave()]);
    keep(&h, delivered);
    assert_eq!(current(&h), None, "the game mode is deleted");
    assert!(
        sent.iter().all(|value| value == &Some(None)),
        "only the empty form: {sent:?}"
    );
}

/// E1280: at the human's finish the host puts the Actor under the outro's
/// authored wander and speed-limit goals (consecutive allocation serials, the
/// Actor's first flag set with both) and releases it when the outro completes.
// Spec: EVT-FIN-001
#[test]
fn the_results_screen_drives_the_car_under_the_outro_goals_until_the_outro_ends() {
    use nfs_world::replication::{Initial, Update};
    let mut h = started();
    h.content = Arc::new(fixture::wander_content());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    let finish = h.run(7_000, vec![h.checkpoint(7, 60.)]);
    let records: Vec<_> = finish
        .sections
        .iter()
        .chain(finish.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .collect();
    let wander = records
        .iter()
        .find(|r| matches!(r.initial, Some(Initial::WanderGoal(_))))
        .expect("a wander goal is created at the finish");
    let speed = records
        .iter()
        .find(|r| matches!(r.initial, Some(Initial::SpeedLimitGoal(_))))
        .expect("a speed-limit goal is created at the finish");
    let (Some(Initial::WanderGoal(w)), Some(Initial::SpeedLimitGoal(s))) =
        (&wander.initial, &speed.initial)
    else {
        panic!()
    };
    assert_eq!(w.flags, [false, true, true]);
    assert_eq!(s.limit, 25f32.to_bits(), "the authored outro speed limit");
    assert_eq!(
        (w.allocation_serial + 1) & 63,
        s.allocation_serial,
        "consecutive allocation serials"
    );
    let goals = vec![wander.id, speed.id];
    assert_eq!(h.race().goals, goals, "the race holds both goals");
    // The lone human's route is released first in the finish frame, then the
    // outro's goals are listed.
    let actor: Vec<_> = records.iter().filter(|r| r.id == h.actor()).collect();
    assert_eq!(actor.len(), 2, "route release, then the outro goals");
    assert!(matches!(
        &actor[0].update,
        Update::Actor(a) if a.flag_a != Some(true) && a.references_a.as_deref() == Some(&[])
    ));
    assert!(matches!(
        &actor[1].update,
        Update::Actor(a)
            if a.flag_a == Some(true) && a.references_a.as_deref() == Some(goals.as_slice())
    ));
    assert_eq!(
        finish.created().len(),
        8,
        "the Actor's route release, add-set, results, awards, outro sequence, two goals and the Actor"
    );
    assert_eq!(finish.deleted().len(), 8, "six race logics, goal and group");
    // The Actor keeps the goals through the results screen.
    h.run(7_200, vec![]);
    let outro = h.race().sequence.unwrap().1;
    h.run(8_000, vec![logic(OUTRO_READY, outro)]);
    assert_eq!(h.race().goals, goals);
    let ended = h.run(8_100, vec![h.completed(outro)]);
    assert!(ended.deleted().contains(&outro));
    assert!(
        goals.iter().all(|g| ended.deleted().contains(g)),
        "both goals go with the outro"
    );
    let records: Vec<_> = ended
        .sections
        .iter()
        .chain(ended.entries.iter().map(|e| &e.0))
        .flat_map(|s| &s.records)
        .collect();
    let released = records
        .iter()
        .find(|r| r.id == h.actor())
        .expect("the Actor is released at the outro's end");
    assert!(matches!(
        &released.update,
        Update::Actor(a) if a.flag_a == Some(false) && a.references_a.as_deref() == Some(&[])
    ));
    assert_eq!(
        ended.created().len(),
        2,
        "cooldown logic and the Actor's release"
    );
    assert!(h.race().goals.is_empty());
    assert!(goals.iter().all(|g| h.world().get(*g).is_none()));
}

/// An Actor that still holds goals the race does not own is not re-goaled at
/// the finish: the results and outro are unchanged and the race still ends.
#[test]
fn a_finish_with_goals_still_held_is_refused_and_still_finishes() {
    use nfs_world::replication::{Initial, Update, speed_limit};
    let mut h = started();
    h.content = Arc::new(fixture::wander_content());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    // Foreign goals need a free Actor: take the race's route away first, as
    // if it had never started (the route refuses an Actor it does not hold).
    let mut route = h
        .listener
        .event_state
        .entries
        .get_mut(&h.participant)
        .unwrap()
        .race
        .as_mut()
        .unwrap()
        .route
        .take()
        .unwrap();
    route.clear(&mut h.listener.players).unwrap();
    let held = h
        .listener
        .players
        .start_controlled_goals(
            HOST_SELECTOR as u8,
            fixture::PERSONA,
            h.participant,
            vec![Initial::SpeedLimitGoal(speed_limit::Initial {
                selector: 0,
                serial: 1,
                allocation_serial: 0,
                limit: 10f32.to_bits(),
            })],
        )
        .unwrap()[0]
        .id;
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    let finish = h.run(7_000, vec![h.checkpoint(7, 60.)]);
    assert_eq!(
        finish.created().len(),
        4,
        "add-set, results, awards, outro sequence; no outro goals"
    );
    assert!(h.race().goals.is_empty());
    let Update::Actor(actor) = &h.world().get(h.actor()).unwrap().current else {
        panic!()
    };
    assert_eq!(actor.references_a.as_deref(), Some(&[held][..]));
    h.run(7_200, vec![]);
    let outro = h.race().sequence.unwrap().1;
    h.run(8_000, vec![logic(OUTRO_READY, outro)]);
    let ended = h.run(8_100, vec![h.completed(outro)]);
    assert_eq!(ended.deleted(), vec![outro]);
    assert_eq!(ended.created().len(), 1, "cooldown logic only");
    assert!(h.world().get(held).is_some());
}

#[test]
fn selected_award_is_presented_and_credited_once_with_the_finish() {
    let mut h = started();
    h.content = Arc::new((*h.content).clone().with_awards(fixture::awards()).unwrap());
    h.listener.events = Some(Arc::new(h.content.as_ref().clone().into()));
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    let pending = &h.listener.scoring_state.pending_awards;
    assert_eq!(pending.len(), 1);
    let award = pending.front().unwrap();
    assert_eq!(award.credit.total, 2500);
    assert_eq!(award.event.as_ref().unwrap().rep.total, 2500);
    let batch = award.batch_id;
    let selected = h
        .content
        .evaluate_awards(
            h.participant,
            &[(u64::from(h.participant), BTreeMap::new())],
        )
        .unwrap()
        .unwrap();
    assert_eq!(selected.fields, BTreeMap::from([(2, 1000)]));
    let outro = h
        .content
        .game_mode_logic(
            h.content.logic(Owner::GameMode, names::OUTRO, 0).unwrap(),
            h.world(),
            h.participant,
            h.race().game_mode,
            Some(event_logic::Results {
                finish: h.race().finish.unwrap(),
                properties: &BTreeMap::new(),
                awards: Some(&selected),
            }),
        )
        .unwrap();
    assert!(outro.body.initial.as_ref().unwrap().contains(
        &nfs_world::replication::entity::Initial::I32Property(Some(2500))
    ));
    let layout = h.content.logic(Owner::GameMode, names::AWARDS, 0).unwrap();
    let creation = h
        .content
        .game_mode_logic(
            layout,
            h.world(),
            h.participant,
            h.race().game_mode,
            Some(event_logic::Results {
                finish: h.race().finish.unwrap(),
                properties: &BTreeMap::new(),
                awards: Some(&selected),
            }),
        )
        .unwrap();
    assert_eq!(
        creation.body.initial.as_ref().unwrap()[2],
        nfs_world::replication::entity::Initial::I32Property(Some(1000))
    );
    h.run(7_300, vec![h.checkpoint(7, 61.)]);
    assert_eq!(h.listener.scoring_state.pending_awards.len(), 1);
    assert_eq!(
        h.listener
            .scoring_state
            .pending_awards
            .front()
            .unwrap()
            .batch_id,
        batch
    );
}

#[test]
fn restart_and_leave_choices_exit_through_the_dnf_transition() {
    for (choice, exit) in [(RESTART, Exit::Restart), (LEAVE, Exit::Abandon)] {
        let mut h = started();
        if choice == RESTART {
            restart::configure(&mut h);
        }
        let gm = h.race().game_mode;
        let target = h.race().logics[&if choice == RESTART {
            Logic::Restart
        } else {
            Logic::Leave
        }];
        let group = h.race().route.as_ref().unwrap().pacing().unwrap();
        let chosen = h.run(5_000, vec![logic(choice, target)]);
        assert_eq!(h.race().exit, Some(exit));
        assert!(chosen.deleted().contains(&target));
        assert_eq!(
            chosen.created().len(),
            if choice == RESTART { 6 } else { 2 },
            "cooldown and the Actor's route release, plus the restart's four loading roles"
        );
        // The lone human's route goes with the choice (E1288 §5.3.7).
        assert!(chosen.deleted().contains(&group));
        assert!(h.race().route.is_none());
        assert!(h.world().get(group).is_none());
        assert_eq!(
            h.listener.event_suspended.contains(&h.participant),
            exit == Exit::Restart
        );
        let calls = h.run(5_100, vec![]).calls();
        let triggered = h.content.state(Gm::DnfTriggered) as u16;
        assert_eq!(calls[0], (gm, triggered, 0, Some(h.participant)));
        assert_eq!(
            calls.contains(&(gm, 0, 3, Some(h.participant))),
            exit == Exit::Abandon
        );
        assert_eq!(calls[calls.len() - 4], (gm, 0, 1, None));
        assert_eq!(calls[calls.len() - 3..], h.flags(1)[..3]);
        let left = h.run(5_200, vec![h.leave()]);
        // E994: the mode is deleted in the frame after the leave; root m7,
        // Final m1, Main m0 and root m4 only follow to the deleted object
        // (rows 7066 and 10078), where the client drops them. None precedes
        // the deletion, and the deletion is a section that unrelated queued
        // calls cannot hold.
        assert!(left.sections.iter().any(|s| s.deleted.contains(&gm)));
        assert!(left.entries.iter().all(|e| !e.0.deleted.contains(&gm)));
        assert!(
            left.rpcs
                .iter()
                .chain(left.entries.iter().flat_map(|e| &e.1))
                .all(|rpc| !matches!(rpc, HostRpc::GameMode(c) if c.target == gm)),
            "no call on the leaving mode"
        );
        assert!(
            h.listener.scoring_state.pending_awards.is_empty(),
            "no rewards"
        );
    }
}

#[test]
fn a_reached_dnf_deadline_uses_the_deadline_notification() {
    let mut h = started();
    let deadline = h.race().deadline.unwrap();
    h.run((deadline * 1000.) as u64 - 1, vec![]);
    assert_eq!(h.race().exit, None);
    h.run((deadline * 1000.) as u64, vec![]);
    assert_eq!(h.race().exit, Some(Exit::TimedOut));
    let calls = h.run((deadline * 1000.) as u64 + FOLLOW_MS, vec![]).calls();
    assert_eq!(
        calls[0],
        (
            h.race().game_mode,
            h.content.state(Gm::Dnf) as u16,
            1,
            Some(h.participant)
        )
    );
    assert!(h.listener.scoring_state.pending_awards.is_empty());
}

/// Spec: events leave must commit even when ambient sections left only one
/// free slot (Spike circuitrace_005_nar 2026-12-15: DNF exit rolled back every
/// tick while pending=31 room=1).
#[test]
fn a_dnf_exit_commits_when_the_section_queue_has_only_one_free_slot() {
    let mut h = started();
    let deadline = h.race().deadline.unwrap();
    h.run((deadline * 1000.) as u64 - 1, vec![]);
    assert_eq!(h.race().exit, None);
    h.listener.outbound.sections.clear();
    h.listener
        .outbound
        .resize_sections(MAX_PENDING - 1, returning::empty_section());
    h.listener
        .advance_events((deadline * 1000.) as u64)
        .unwrap();
    assert_eq!(h.race().exit, Some(Exit::TimedOut));
    assert!(
        h.listener.outbound.sections.len() <= MAX_PENDING,
        "{} sections after exit",
        h.listener.outbound.sections.len()
    );
}

#[test]
fn leaving_free_roam_mid_race_removes_every_event_object() {
    let mut h = started();
    let race = h.race().clone();
    let mut state = h.listener.event_state.clone();
    let mut players = h.listener.players.clone();
    let mut suspended = h.listener.event_suspended.clone();
    let mut out = Out::default();
    h.listener
        .event_part(
            h.listener.events.as_deref().unwrap(),
            &mut players,
            &mut state,
            &mut suspended,
            h.participant,
            &mut out,
        )
        .unwrap();
    assert!(out.deleted.contains(&race.game_mode));
    for ghost in race.logics.values().chain(&race.scene) {
        assert!(out.deleted.contains(ghost));
    }
    assert!(matches!(
        out.rpcs[0],
        HostRpc::WorldActivation(world_activation::Notification {
            call: world_activation::Call::Unsubscribe,
            ..
        })
    ));
    let cleared: Vec<_> = out
        .rpcs
        .iter()
        .filter_map(|r| match r {
            HostRpc::GameMode(c) => Some((c.target, c.selector, c.method, c.reference)),
            _ => None,
        })
        .filter(|c| c.2 == 1)
        .collect();
    assert!(h.flags(1).iter().all(|f| cleared.contains(f)));
    assert!(!suspended.contains(&h.participant));
    assert!(!state.entries.contains_key(&h.participant));
    // A late start-volume report after the release changes nothing.
    h.listener.event_state = state;
    h.listener.players = players;
    let late = h.run(9_000, vec![h.start_crossing(2)]);
    assert!(late.sections.is_empty() && late.rpcs.is_empty());
}

#[test]
fn malformed_and_foreign_calls_change_nothing() {
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    // A start crossing with the wrong argument size, a stranger's crossing, a
    // logic event on an unknown object: ignored, the event stays enabled.
    let short = rpc(&[h.scene(), h.participant], h.selector(2), 2, &[(0, 7)]);
    let stranger = rpc(
        &[h.scene(), 7000],
        h.selector(2),
        2,
        &[(0, 32), (0, 32), (0, 32), (0, 7)],
    );
    let out = h.run(1_000, vec![short, stranger, logic(START, 7777)]);
    assert!(out.sections.is_empty() && out.rpcs.is_empty());
    assert!(h.listener.events.is_some());
    // Leaving the start area before PageDown deletes what entering created.
    let entered = h.run(1_100, vec![h.start_crossing(2)]);
    let left = h.run(1_200, vec![h.start_crossing(3)]);
    let mut created = entered.created();
    let mut deleted = left.deleted();
    created.sort();
    deleted.sort();
    assert_eq!(created, deleted);
    // A repeated outside report changes nothing.
    assert!(h.run(1_300, vec![h.start_crossing(3)]).sections.is_empty());
    assert!(
        !h.listener
            .event_claims_rpc(BitSpan::new(&[0u8; 16], 0, 128).unwrap())
    );
}

#[test]
fn an_unreported_intro_stops_after_the_fallback() {
    let mut h = Harness::new();
    h.listener.outbound.rpcs.clear();
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    h.run(2_000, vec![logic(START, area[1])]);
    h.run(2_100, vec![]);
    assert_eq!(h.run(3_000, vec![]).calls(), h.flags(0)[3..]);
    let intro = h.race().sequence.unwrap().1;
    assert!(h.run(2_000 + INTRO_FALLBACK_MS - 1, vec![]).rpcs.is_empty());
    assert_eq!(
        h.listener
            .observation(0, 0, 0, false)
            .health
            .event_intro_fallbacks,
        0
    );
    let stop = h.run(2_000 + INTRO_FALLBACK_MS, vec![]);
    assert!(
        matches!(stop.rpcs.as_slice(), [HostRpc::SequenceStop(Stop { sequence, .. })] if *sequence == intro)
    );
    // A late ready report after the fallback sends no second Stop.
    assert!(
        h.run(40_000, vec![logic(INTRO_READY, intro)])
            .rpcs
            .is_empty()
    );
    assert_eq!(
        h.listener
            .observation(40_000, 0, 0, false)
            .health
            .event_intro_fallbacks,
        1
    );
}

#[test]
fn a_restart_during_the_intro_releases_the_goals_and_drops_pending_flags() {
    let mut h = Harness::new();
    // The choice binds the relocation (startup chain, destination), so the
    // event needs its restart content.
    restart::configure(&mut h);
    h.listener.outbound.rpcs.clear();
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    h.run(2_000, vec![logic(START, area[1])]);
    h.run(2_100, vec![]);
    let goals = h.race().goals.clone();
    assert_eq!(goals.len(), 2);
    // Restart before the delayed flags are set: the goals go with the Actor's
    // release, the immediate flags clear with the root, the pending sets drop.
    let restart = h.race().logics[&Logic::Restart];
    let chosen = h.run(2_200, vec![logic(RESTART, restart)]);
    assert!(goals.iter().all(|g| chosen.deleted().contains(g)));
    assert!(chosen.created().contains(&h.actor()));
    let exiting = h.run(2_300, vec![]).calls();
    assert_eq!(exiting[exiting.len() - 3..], h.flags(1)[..3]);
    let later = h.run(3_500, vec![]).calls();
    assert_eq!(later, h.flags(1)[3..], "no late set after the clear");
    assert!(
        h.listener
            .players
            .release_controlled_goals(HOST_SELECTOR as u8, fixture::PERSONA, h.participant, &goals)
            .is_err(),
        "released once"
    );
}

#[test]
fn a_participant_without_an_actor_still_races_without_goals() {
    let (players, _, participant) = fixture::world();
    let mut h = Harness::new();
    h.listener.players = players;
    h.listener.outbound.rpcs.clear();
    assert_eq!(h.participant, participant);
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    h.run(2_000, vec![logic(START, area[1])]);
    let followed = h.run(2_100, vec![]);
    assert_eq!(followed.created().len(), 6);
    assert!(h.race().goals.is_empty());
    assert!(h.listener.events.is_some());
}

/// A time-trial-mode event on the synthetic layout (E1284 time_trial_027): no
/// standings or finish state, no secondary root state.
fn time_trial_content() -> event_logic::Content {
    let mut trial = fixture::event();
    trial.game_mode.layout.blueprint = "gameplay/gamemodes/timetrialgamemode".into();
    for field in &mut trial.game_mode.layout.fields {
        if field.asset == "gameplay/gamemodes/ongoingscoringprefab" {
            field.asset = "synthetic/no-standings".into();
        }
    }
    trial.game_mode.standings_interval = None;
    trial.game_mode.target_time = Some(100.);
    trial.game_mode.lifecycle.root_state = None;
    // The time trial's finish line leads to the outro.
    let finish = fixture::content().state(Gm::Finish);
    let outro = fixture::content().spawner(names::OUTRO_SEQUENCE).unwrap();
    trial
        .game_mode
        .lifecycle
        .states
        .retain(|s| s.serializer != finish);
    trial
        .game_mode
        .lifecycle
        .transitions
        .retain(|t| !t.sources.iter().any(|e| e.serializer == finish));
    for t in &mut trial.game_mode.lifecycle.transitions {
        if t.target.is_some_and(|e| e.serializer == finish) {
            t.target = Some(nfs_content::events::lifecycle::Endpoint {
                serializer: outro,
                port: 0,
            });
        }
    }
    // The fixture's results logic stands in for the time trial's.
    for logic in &mut trial.game_mode_logics {
        if logic.blueprint == names::OUTRO {
            logic.blueprint = "gameplay/scoring/timetrialeventresultanalysislogic".into();
        }
        if logic.blueprint == names::RESULT_TRACKING {
            logic.blueprint = "gameplay/scoring/timetrialeventresulttrackinglogic".into();
        }
    }
    event_logic::Content::new(
        trial,
        "SpeedWall_TimeTrial".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

/// The time trial's lifecycle: the countdown sequence as in every family
/// (E1288: four official time trials, the human alone, created stopping),
/// no standings or finish state, result reporting before the final state, and
/// no departure calls once the client leaves (the mode has no secondary root
/// state; E1284 time_trial_027).
#[test]
fn a_time_trial_runs_its_countdown_sequence_without_standings_or_departure_calls() {
    let mut h = Harness::with(time_trial_content());
    h.listener.outbound.rpcs.clear();
    h.run(1_000, vec![h.start_crossing(2)]);
    let area = h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
        .area
        .clone();
    let started = h.run(2_000, vec![logic(START, area[1])]);
    assert_eq!(
        started.created().len(),
        3,
        "game mode, intro logic, intro sequence: no sound logic"
    );
    h.run(2_100, vec![]);
    let intro = h.race().sequence.unwrap().1;
    h.run(3_000, vec![logic(INTRO_READY, intro)]);
    let input = h.completed(intro);
    let counting = h.run(3_100, vec![input]);
    let Some((Sequence::Countdown, countdown_ghost, true)) = h.race().sequence else {
        panic!("a stopping countdown: {:?}", h.race().sequence)
    };
    // The Actor's release, the countdown, add-set, the time-trial result
    // tracking and the driving style (no ongoing score), the lone human's
    // group, its route goal and the Actor listing them.
    let created = counting.created();
    assert_eq!(created[..2], [h.actor(), countdown_ghost]);
    assert_eq!(created.len(), 8, "{created:?}");
    let gm = h.race().game_mode;
    let racing = h.run(3_200, vec![]);
    assert_eq!(h.race().phase, Phase::Racing);
    let calls = racing.calls();
    let countdown = h.content.state(Gm::Countdown) as u16;
    let waypoints = h.content.state(Gm::Waypoints) as u16;
    assert!(calls.contains(&(gm, countdown, 1, Some(h.participant))));
    assert!(calls.contains(&(gm, waypoints, 0, Some(h.participant))));
    assert!(
        !calls.iter().any(|c| c.3.is_none() && c.1 != 0),
        "no local-position notification: {calls:?}"
    );
    assert!(racing.created().is_empty(), "the logics exist already");
    let done = h.run(3_250, vec![h.completed(countdown_ghost)]);
    assert_eq!(done.deleted(), vec![countdown_ghost]);
    h.run(6_000, vec![h.checkpoint(6, 30.)]);
    h.run(7_000, vec![h.checkpoint(7, 60.)]);
    let finish = h.race().finish.unwrap();
    assert_eq!(finish.position, 1);
    assert!(h.content.target_beaten(finish).unwrap());
    let finished = h.run(7_200, vec![]).calls();
    let outro_state = h.content.spawner(names::OUTRO_SEQUENCE).unwrap() as u16;
    assert_eq!(
        finished,
        [
            (gm, waypoints, 1, Some(h.participant)),
            (gm, outro_state, 0, Some(h.participant))
        ],
        "no finish state and no standings removal"
    );
    let outro = h.race().sequence.unwrap().1;
    h.run(8_000, vec![logic(OUTRO_READY, outro)]);
    h.run(8_100, vec![h.completed(outro)]);
    let ending = h.run(8_300, vec![]).calls();
    let reporting = h.content.state(Gm::ResultReporting) as u16;
    assert_eq!(
        &ending[..5],
        &[
            (gm, outro_state, 1, Some(h.participant)),
            (gm, reporting, 0, Some(h.participant)),
            (gm, reporting, 1, Some(h.participant)),
            (
                gm,
                h.content.state(Gm::Final) as u16,
                0,
                Some(h.participant)
            ),
            (gm, 0, 1, None),
        ]
    );
    let left = h.run(8_400, vec![h.leave()]);
    assert!(left.deleted().contains(&gm));
    assert!(
        left.calls().iter().all(|c| c.0 != gm),
        "no departure calls: {:?}",
        left.calls()
    );
}
