// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The listener's narrative hooks through the real input frame, the
//! session queue and its flush: `advance_narrative` (enable, prompt),
//! `narrative_signal` (accept, video events) and `narrative_input` (the
//! intro's start report), on a participant driving in free roam whose
//! mission's `Enabled` is open in committed state (constructed content:
//! `crate::narrative::tests` places, `synced_bools::tests` gate).
use super::*;
use crate::narrative::tests as places;
use crate::net::items::story::{Action, Request as Story};
use crate::progression::synced_bools::tests as gates;
use nfs_storage::Timestamp;
use nfs_world::{
    bits::BitWriter,
    logic::{EntityRef, Message},
    participants::{Bindings, Call, Lifecycle, Notification, Outcome, Stage},
    replication::sublevel,
};
use std::sync::Arc;

/// Level ids of the scenes this fixture adds.
const PSM_LEVEL: u16 = 3100;
const LOCATIONS_LEVEL: u16 = 3101;
const AUTHORED_LEVEL: u16 = 3102;
/// The presentation capture the constructed in-world teleport retires.
const RETIRED_CAPTURE: u16 = 319;
const EXIT_LEVEL: u16 = 3103;

/// A client call `[scene, participant]` with selector, method and the
/// client's seven alignment bits.
fn call(scene: u16, selector: u16, method: u32, participant: u16) -> BitWriter {
    let mut payload = BitWriter::new();
    payload
        .put(selector.into(), 9)
        .put(method.into(), 32)
        .put(crate::net::players::test_wire::client_padding(), 7);
    let mut body = BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(participant.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

struct Drive {
    listener: PlayerListener,
    participant: u16,
    host: nfs_world::session::Host,
    now: u64,
    sequence: u8,
}
impl Drive {
    /// One world-loop pass: the narrative step, then the flush and a poll.
    /// Returns the calls it queued.
    fn pass(&mut self) -> Vec<HostRpc> {
        self.now += 50;
        self.listener.world_ms = self.now;
        self.listener.advance_narrative(self.now).unwrap();
        self.flush().2
    }
    /// The world loop's flush and a poll: the host replication and call
    /// index ranges this flush queued, and the calls themselves.
    fn flush(&mut self) -> (std::ops::Range<usize>, std::ops::Range<usize>, Vec<HostRpc>) {
        let calls: Vec<HostRpc> = self
            .listener
            .outbound
            .rpcs
            .iter()
            .copied()
            .chain(
                self.listener
                    .outbound
                    .entries
                    .iter()
                    .flat_map(|(_, c)| c.iter().copied()),
            )
            .collect();
        let (rs, rq) = self.host.replication_progress();
        let (cs, cq) = self.host.rpc_progress();
        assert!(crate::net::queue_owned(&mut self.listener, &mut self.host, self.now, 1).is_ok());
        let (rs2, rq2) = self.host.replication_progress();
        let (cs2, cq2) = self.host.rpc_progress();
        self.host.poll(self.now);
        (rs + rq..rs2 + rq2, cs + cq..cs2 + cq2, calls)
    }
    /// Poll until the host has sent everything up to `replication` sections
    /// and `calls` calls; the world time it took.
    fn until_sent(&mut self, replication: usize, calls: usize) -> u64 {
        for _ in 0..200 {
            if self.host.replication_progress().0 >= replication
                && self.host.rpc_progress().0 >= calls
            {
                return self.now;
            }
            self.now += 50;
            self.host.poll(self.now);
        }
        panic!("not sent: {replication} sections, {calls} calls");
    }
    /// One client message through the listener's input frame.
    fn input(&mut self, index: u8, body: BitWriter) {
        self.sequence += 1;
        assert!(super::prologue::tests::send(
            &mut self.listener,
            self.sequence,
            index,
            body.span()
        ));
    }
    fn logic(&mut self, ghost: u16, event: u32) {
        let body = Message::Reached {
            event,
            target: EntityRef { ghost, entity: 1 },
            player: 0,
        }
        .encode()
        .unwrap();
        self.input(82, body);
    }
}

/// An Enter on the participant state machine `psm` (IntroState: its only
/// Enter at this stage).
fn intro_enter(psm: u16) -> impl Fn(&HostRpc) -> bool {
    move |call| {
        matches!(call, HostRpc::Participant(Notification { endpoint, call: Call::Enter, .. })
            if endpoint.scene == psm)
    }
}

/// A participant driving in free roam (the ordinary garage exit) with the
/// narrative places, a mission on the constructed gate and committed state
/// with the gate open: intro complete (objective 30 active) and the
/// invitation read.
async fn drive() -> Drive {
    drive_with(false).await
}

/// [`drive`]; with `retiring`, the participant also holds one free-roam
/// presentation logic ghost that the accept retires (the in-world teleport
/// batch deletes its capture, as the installed content's does for
/// freeroamstats and the rest; Manu 113.982 s).
async fn drive_with(retiring: bool) -> Drive {
    let (mut listener, participant, _) = super::prologue::tests::setup();
    listener.prologue = None;
    // The narrative's own output only (no free-roam presentation logic).
    listener.logic = None;
    if retiring {
        let key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
        let mut json: serde_json::Value = crate::garage_logic::tests::presentation_json()
            .to_string()
            .replace(
                "\"scene_content_key\":101",
                &format!("\"scene_content_key\":{key}"),
            )
            .parse()
            .unwrap();
        json["in_world_teleport"]["delete_capture_ids"] = serde_json::json!([RETIRED_CAPTURE]);
        // The arrival recreates it, as the content's own pair does.
        json["in_world_arrival"]["entities"] = serde_json::json!([json["entry"]["entities"][0]]);
        listener.logic = Some(Arc::new(
            crate::garage_logic::GarageLogic::from_json(&json).unwrap(),
        ));
        // The setup's own entity stands in for the held logic ghost.
        let held = listener
            .players
            .objects()
            .iter()
            .find_map(|(id, o)| {
                matches!(&o.initial, replication::Initial::Entity { prefix, .. }
                    if prefix.asset.bundle == 30)
                .then_some(id)
            })
            .expect("setup entity");
        listener
            .logic_ghosts
            .insert(participant, BTreeMap::from([(RETIRED_CAPTURE, held)]));
    }
    let mut kinds = vec![sublevel::Kind::Rpc; 10];
    kinds[0] = sublevel::Kind::Noop;
    let exit = sublevel::Content::new(vec![(910, sublevel::Profile::new(false, &kinds).unwrap())])
        .unwrap();
    let creation = sublevel::passive::creation(
        EXIT_LEVEL,
        910,
        nfs_protocol::world::rpc::Serial::new(1).unwrap(),
        &exit,
    )
    .unwrap();
    listener
        .players
        .create_scenes(&[EXIT_LEVEL], vec![creation], &exit)
        .unwrap();
    let item_key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
    let records = listener.players.objects().snapshot();
    let bindings = Bindings::from_records(&records, item_key, 909)
        .unwrap()
        .unwrap();
    let mut lifecycle = Lifecycle::default();
    lifecycle.bind(&records, item_key, 909).unwrap();
    lifecycle.bind_intro(&records, 909).unwrap();
    lifecycle.bind_exit(&records, 909, 910).unwrap();
    lifecycle.begin(participant).unwrap();
    lifecycle.set_garage([None; 5]).unwrap();
    let inventory = bindings.inventory;
    lifecycle
        .receive(
            call(inventory.scene, inventory.selector, 3, participant).span(),
            |_| true,
        )
        .unwrap();
    lifecycle.take_garage_bindings();
    lifecycle.finish_persistent(|_| true);
    assert!(lifecycle.begin_progression(participant));
    lifecycle.enter_garage_loading(participant);
    assert!(matches!(
        lifecycle.enter_customization(participant),
        Outcome::Advanced(_)
    ));
    let exit = lifecycle.exit_bindings().unwrap();
    for (endpoint, method) in [
        (exit.exit_request, 0),
        (exit.state_77, 3),
        (exit.ready_request, 0),
    ] {
        lifecycle
            .receive(
                call(endpoint.scene, endpoint.selector, method, participant).span(),
                |_| true,
            )
            .unwrap();
    }
    lifecycle.take_exited();
    lifecycle.take_arriving();
    assert!(matches!(
        lifecycle.arrived(participant),
        Outcome::Advanced(_)
    ));
    assert_eq!(lifecycle.stage(participant), Some(Stage::FreeRoam));
    listener.participants = lifecycle;
    // The scene roles a frame needs; the actor lives on the item scene, the
    // layout's gameplay stand-in.
    let asset = |bundle| nfs_world::replication::entity::creation::Asset {
        bundle,
        type_id: 2,
        local_index: 0,
    };
    listener.roles = Some(crate::scene_roles::SceneRoles {
        level: b"constructed/level".to_vec(),
        gameplay: item_key,
        startup: 909,
        garage: 910,
        progression: 909,
        traffic: [0; 10],
        customization_timer: asset(1),
        streaming_gate: asset(2),
        spawn_points: None,
        free_roam: None,
        bank: None,
        seen_points: None,
    });
    // The places, the movie's sequence manager and the participant's
    // sequence channel.
    places::add_scenes(&mut listener.players, [PSM_LEVEL, LOCATIONS_LEVEL]);
    crate::sequence_content::authored::tests::add_scene(&mut listener.players, AUTHORED_LEVEL);
    crate::sequence_content::authored::tests::add_participant(&mut listener.players, participant);
    let mut mission = places::mission(gates::OBJECTIVE, 0, vec![(2, 38)]);
    mission.enabled = gates::node(gates::GATE);
    let content = places::content_with(
        vec![mission],
        crate::sequence_content::authored::tests::authored(),
    );
    let progression = Arc::new(
        crate::progression::Content::from_json(&gates::gated())
            .unwrap()
            .with_messages(gates::messages())
            .with_narrative(content)
            .unwrap(),
    );
    listener.progression = Some(progression.clone());
    let (repository, account, _) = crate::progression::tests::local();
    let profile = crate::net::items::Service::new(
        Arc::new(repository),
        Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
    )
    .with_persistent(Arc::new(gates::tables()))
    .bind(account);
    for action in [
        Action::Complete { objective: 10 },
        Action::Complete { objective: 20 },
        Action::Message {
            hash: gates::INVITE,
            manager: crate::messages::Manager::Normal,
        },
        Action::MessageRead {
            hash: gates::INVITE,
            manager: crate::messages::Manager::Normal,
            read: true,
        },
    ] {
        let request = Story {
            participant,
            player_index: 0,
            progression: progression.clone(),
            action,
        };
        listener.persistent = Some(
            profile
                .story_for_test(&request, Timestamp(10))
                .await
                .unwrap()
                .loaded,
        );
    }
    listener.outbound.rpcs.clear();
    listener.outbound.sections.clear();
    listener.outbound.entries.clear();
    let (host, clock) = crate::net::players::test_wire::session_with_world(&listener);
    let now = clock.max(listener.world_ms);
    Drive {
        listener,
        participant,
        host,
        now,
        sequence: 0,
    }
}

/// Regression (fmv-r3): the accept frame entered IntroState before the
/// intro sequence existed on the wire (ours +50 ms against the sequence's
/// +150 ms; officially the sequence at +168 ms, IntroState at +367 ms after
/// the client's start report, Manu 113.814-114.181 s). Through the session
/// queue the intro sequence's record is sent before IntroState enter, which
/// only the client's start report releases.
#[tokio::test]
async fn the_intro_sequence_leaves_before_intro_state_through_the_session_queue() {
    let mut d = drive().await;
    let p = d.participant;
    // Enable: the committed gate creates the trigger and the marker.
    let calls = d.pass();
    let trigger = d.listener.narrative.trigger(p, 0).expect("trigger created");
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, HostRpc::ModeNotification(n) if n.enabled)),
        "{calls:?}"
    );
    // Prompt: inside the location's volume set, [4,6] on the trigger.
    let site = nfs_content::events::discovery::Endpoint {
        scene_key: places::LOCATIONS,
        serializer: 4,
    };
    d.listener.world_volumes.publish_for_test(p, site);
    d.listener.activity_inside.insert((p, site), true);
    let calls = d.pass();
    assert!(
        calls.iter().any(|c| matches!(c, HostRpc::Event(f)
            if f.target.ghost == trigger && f.events.as_slice() == [4, 6])),
        "{calls:?}"
    );
    // Accept through the input frame: Alive leave and the intro's records;
    // IntroState enter waits for the client.
    d.logic(trigger, places::ACCEPT);
    assert_eq!(d.listener.narrative.playing(p), Some(gates::OBJECTIVE));
    let intro = d.listener.narrative.sequence(p).unwrap();
    let entered = intro_enter(d.listener.players.objects().scene(places::PSM).unwrap());
    let (records, calls, queued) = d.flush();
    assert!(!queued.iter().any(&entered), "{queued:?}");
    assert!(
        queued.iter().any(|c| matches!(c,
            HostRpc::Participant(Notification { call: Call::Leave, participant, .. })
                if *participant == p)),
        "Alive leave: {queued:?}"
    );
    assert!(!records.is_empty());
    let sequence_sent = d.until_sent(records.end, calls.end);
    // A pass before the report sends no IntroState either.
    assert!(!d.pass().iter().any(&entered));
    // The client's start report on the sequence (Manu +32 ms) releases it,
    // once; the session sends it after the sequence's record.
    d.input(47, call(intro, 3, 0, p));
    let (_, calls, queued) = d.flush();
    let at = queued.iter().position(&entered).expect("IntroState enter");
    let enter_sent = d.until_sent(0, calls.start + at + 1);
    assert!(enter_sent > sequence_sent);
    d.input(47, call(intro, 3, 0, p));
    assert!(!d.flush().2.iter().any(&entered));
    // VideoFinished on the accepted trigger completes the mission and
    // retires the trigger in that frame.
    d.logic(trigger, places::FINISHED);
    assert!(d.listener.story_pending.iter().any(
        |r| matches!(r.action, Action::Complete { objective } if objective == gates::OBJECTIVE)
    ));
    assert_eq!(d.listener.narrative.trigger(p, 0), None);
}

/// Regression (fmv-r4, Manu OutlawFMV01 380.679 s): a narrative input's
/// calls left as plain answers, ahead of the sections the same input
/// produced, and later producers' calls with them. Officially no call of
/// the narrative cycle leads the records it depends on: the accept frame's
/// goal and intro sequence precede the world deactivation's
/// narrative-locations leaves (r18892 380.800 s, then r18897 380.898 s),
/// the outro's creation precedes FMV leave and OutroState enter (r22671
/// 458.784 s, then r22680 458.982 s) and the outro's deletion precedes
/// OutroState leave and Alive (r22781 461.084 s, then r22785 461.183 s);
/// Manu's StyleFMV01 cycle sends each pair in one frame. Here the accept's
/// Alive leave and a call another producer queues after it (standing in
/// for the deactivation's zero refresh) leave no earlier than the frame
/// that carries the accept's last section, also when the session still
/// holds earlier sections.
#[tokio::test]
async fn narrative_calls_and_later_calls_follow_the_sections_of_their_input() {
    let mut d = drive().await;
    let p = d.participant;
    d.pass();
    let trigger = d.listener.narrative.trigger(p, 0).expect("trigger created");
    let site = nfs_content::events::discovery::Endpoint {
        scene_key: places::LOCATIONS,
        serializer: 4,
    };
    d.listener.world_volumes.publish_for_test(p, site);
    d.listener.activity_inside.insert((p, site), true);
    d.pass();
    // Earlier output still waiting in the session (the live accept's goal
    // and sequence left 100 ms after its calls): two empty sections.
    for _ in 0..2 {
        d.host
            .queue_replication(Section {
                float_bits: None,
                flag: false,
                setup: None,
                records: Vec::new(),
                deleted: Vec::new(),
            })
            .unwrap();
    }
    d.logic(trigger, places::ACCEPT);
    let leave = d
        .listener
        .outbound
        .rpcs
        .iter()
        .copied()
        .find(|c| {
            matches!(c,
                HostRpc::Participant(Notification { call: Call::Leave, participant, .. })
                    if *participant == p)
        })
        .expect("Alive leave queued");
    assert!(
        !d.listener.outbound.sections.is_empty(),
        "the accept produced sections"
    );
    // Another producer's call in the next pass.
    d.listener.outbound.push_rpc(leave);
    let (records, calls, queued) = d.flush();
    assert_eq!(queued.len(), 2, "{queued:?}");
    // Poll frame by frame: the first of these calls is sent only once
    // every section of the accept frame has been sent.
    for _ in 0..200 {
        let (r, _) = d.host.replication_progress();
        let (c, _) = d.host.rpc_progress();
        if c > calls.start {
            assert!(
                r >= records.end,
                "call {} sent with sections {r} of {}",
                calls.start,
                records.end
            );
            assert_eq!(calls.len(), 2);
            return;
        }
        d.now += 50;
        d.host.poll(d.now);
    }
    panic!("calls not sent");
}

/// Regression (intro-r2, police-r12 trace `intro`): the accept's output
/// left over several frames, one queued section each (police-r11 run-fix1
/// won-crew-01-stage: suppressvoip at 80,450 ms, the goal, the actor's goal
/// list and the intro sequence at 80,500, the retired presentation logic
/// and the Alive leave at 80,550). In 4 of 4 decoded official accepts one
/// host row carries all of it with the accept's calls (Manu r5578
/// 113.982 s, r18892 380.800 s; MRO r34199 671.049 s, r96921
/// 1,877.962 s). Through the session queue the accept is one section:
/// the first frame after the accept carries the goal, the actor's goal
/// list, the intro and the retirement, and the Alive leave rides in it.
#[tokio::test]
async fn the_accept_leaves_in_one_frame_with_its_retirements_and_calls() {
    let mut d = drive_with(true).await;
    let p = d.participant;
    d.pass();
    let trigger = d.listener.narrative.trigger(p, 0).expect("trigger created");
    let site = nfs_content::events::discovery::Endpoint {
        scene_key: places::LOCATIONS,
        serializer: 4,
    };
    d.listener.world_volumes.publish_for_test(p, site);
    d.listener.activity_inside.insert((p, site), true);
    d.pass();
    let held = d.listener.logic_ghosts[&p][&RETIRED_CAPTURE];
    d.logic(trigger, places::ACCEPT);
    let intro = d.listener.narrative.sequence(p).expect("intro sequence");
    assert!(d.listener.players.objects().get(held).is_none(), "retired");
    let sections: Vec<Section> = d.listener.outbound.sections.iter().cloned().collect();
    let goal = sections
        .iter()
        .flat_map(|s| &s.records)
        .find(|r| matches!(r.initial, Some(replication::Initial::ScriptedSplineGoal(_))))
        .expect("goal created")
        .id;
    let carries = |s: &Section| {
        let created = |id| s.records.iter().any(|r| r.id == id && r.initial.is_some());
        let assigned = s.records.iter().any(|r| {
            r.initial.is_none()
                && matches!(&r.update, replication::Update::Actor(u)
                    if u.references_a.as_deref() == Some(&[goal][..]))
        });
        created(goal) && created(intro) && assigned && s.deleted.contains(&held)
    };
    assert_eq!(
        sections.len(),
        1,
        "the accept's output in one section: {:?}",
        sections
            .iter()
            .map(|s| (
                s.records.iter().map(|r| r.id).collect::<Vec<_>>(),
                s.deleted.clone()
            ))
            .collect::<Vec<_>>()
    );
    assert!(carries(&sections[0]), "{:?}", sections[0]);
    let (records, calls, queued) = d.flush();
    assert_eq!(records.len(), 1);
    let leave = queued
        .iter()
        .position(|c| {
            matches!(c,
                HostRpc::Participant(Notification { call: Call::Leave, participant, .. })
                    if *participant == p)
        })
        .expect("Alive leave");
    // The frame that sends the section sends the Alive leave with it.
    for _ in 0..200 {
        let (r, _) = d.host.replication_progress();
        if r >= records.end {
            let (c, _) = d.host.rpc_progress();
            assert!(
                c > calls.start + leave,
                "leave {leave} not in the section's frame: {c}"
            );
            return;
        }
        d.now += 50;
        d.host.poll(d.now);
    }
    panic!("accept section not sent");
}

/// The input frame's scene membership output (installed: suppressvoip)
/// joins the accept's section before the intro's creation, the decoded
/// official order (Manu r5578: goal 693, suppressvoip 691, intro 692),
/// with its deletions; without the accept's section it stays separate.
#[tokio::test]
async fn the_membership_output_joins_the_accept_section_before_the_intro() {
    let mut d = drive_with(true).await;
    let p = d.participant;
    d.pass();
    let trigger = d.listener.narrative.trigger(p, 0).expect("trigger created");
    let site = nfs_content::events::discovery::Endpoint {
        scene_key: places::LOCATIONS,
        serializer: 4,
    };
    d.listener.world_volumes.publish_for_test(p, site);
    d.listener.activity_inside.insert((p, site), true);
    d.pass();
    d.logic(trigger, places::ACCEPT);
    let intro = d.listener.narrative.sequence(p).expect("intro sequence");
    let mut sections: Vec<Section> = d.listener.outbound.sections.iter().cloned().collect();
    let before = sections[0].records.iter().map(|r| r.id).collect::<Vec<_>>();
    // The trigger's creation stands in for the membership's presentation.
    let stand_in = d
        .listener
        .players
        .objects()
        .snapshot()
        .into_iter()
        .find(|r| r.id == trigger)
        .unwrap();
    let batch = || super::prologue::movies::sections(vec![stand_in.clone()], vec![4000]).unwrap();
    assert_eq!(batch().len(), 2);
    // No accept section in the frame: the batch stays as it was.
    let mut other = sections[1..].to_vec();
    assert_eq!(
        super::narrative::join_accept(&mut other, intro, batch()).unwrap(),
        batch()
    );
    let rest = super::narrative::join_accept(&mut sections, intro, batch()).unwrap();
    assert!(rest.is_empty());
    let at = before.iter().position(|&id| id == intro).unwrap();
    let mut expected = before.clone();
    expected.insert(at, trigger);
    assert_eq!(
        sections[0].records.iter().map(|r| r.id).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(sections[0].deleted.last(), Some(&4000));
}
