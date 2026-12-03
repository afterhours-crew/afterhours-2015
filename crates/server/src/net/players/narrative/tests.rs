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
    let (mut listener, participant, _) = super::prologue::tests::setup();
    listener.prologue = None;
    // The narrative's own output only (no free-roam presentation logic).
    listener.logic = None;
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
