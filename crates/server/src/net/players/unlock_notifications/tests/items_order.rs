// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A main objective completion's Items file on the wire: its Start record
//! is the host frame directly after the frame carrying the completion's
//! calls. Officially the Start shares that frame or follows it and never
//! precedes it (E1026 flow 9: 269.798/269.891 s, 809.698/809.698 s, and the
//! Obj04 feedback and Items Start in one frame). The scenarios run the world
//! loop's own pass order on a real session and read the frames back from
//! its datagrams.

use super::*;
use crate::net::players::test_wire::{session_with_world_and_client, warnings};
use nfs_world::session::{Event, testing::host_masks};

const MESSAGES: u8 = 1 << 1;
const MOVEMENT: u8 = 1 << 2;
const FILE: u8 = 1 << 4;
/// The world loop's tick.
const STEP_MS: u64 = 20;

fn feedback(objective: u64) -> Action {
    Action::CompleteWithFeedback {
        objective,
        hash: 17,
        manager: crate::messages::Manager::Normal,
    }
}

/// What one run observed around the announcement.
struct Observed {
    /// The first poll after the announcement published none of its calls:
    /// the replication slot was not due.
    busy: bool,
    /// The movement grants left in the poll of the completion frame.
    movement: bool,
}

/// Commit `action` for objective 30 (one story-grant notification) on a
/// session with a continuous replication stream and movement grants, after
/// `idle` passes that shift the commit against the 50 ms replication slot.
/// The movement grants begin in pass `moving`, which shifts their 100 ms
/// timer against that slot.
async fn run(action: Action, idle: usize, moving: usize) -> Observed {
    let mut f = offer(30).await;
    f.listener.outbound.rpcs.clear();
    f.listener.outbound.entries.clear();
    f.listener.outbound.sections.clear();
    let (mut host, client, mut clock) = session_with_world_and_client(&f.listener);
    let mover = f.listener.players.objects().snapshot()[0].id;
    let before = f.generation();
    let mut request = f.request(30);
    request.action = action;
    let mut request = Some(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    // Every host frame as (pass, mask), and the first frame that can carry
    // the announcement's calls.
    let mut frames: Vec<(usize, u8)> = Vec::new();
    let mut announced: Option<(usize, usize)> = None;
    let mut busy = false;
    let mut started = None;
    for pass in 0..400 {
        if exchanges.working() {
            assert!(exchanges.completed(&mut f.listener).await);
        } else {
            f.listener.world_ms += STEP_MS;
        }
        if pass == idle {
            f.listener.story_pending.push_back(request.take().unwrap());
        }
        if pass == moving {
            host.set_movement([mover].into_iter().collect()).unwrap();
        }
        // The motion stream: a section waits at every replication slot.
        if host.replication_progress().1 == 0 {
            host.queue_replication(crate::net::players::Section {
                float_bits: None,
                flag: false,
                deleted: vec![],
                setup: None,
                records: vec![],
            })
            .unwrap();
        }
        clock += STEP_MS;
        let output = host.poll(clock);
        frames.extend(
            host_masks(&client, &output.send)
                .into_iter()
                .map(|mask| (pass, mask)),
        );
        if announced.is_some_and(|(at, _)| at + 1 == pass) {
            busy = !output
                .events
                .iter()
                .any(|event| matches!(event, Event::RpcNotifications { .. }));
        }
        if output.events.contains(&Event::FileRecord {
            handler: 4,
            kind: 1,
        }) {
            assert_eq!(host.rpc_progress().1, 0, "every call left first");
            started = Some(pass);
            break;
        }
        assert!(exchanges.advance(&mut host, &output.events, clock));
        exchanges.start(&mut f.listener, clock, Timestamp(10));
        let now_announced = announced.is_none() && f.generation() > before;
        if now_announced {
            announced = Some((pass, frames.len()));
            assert_eq!(exchanges.queued_items(), 1, "one grant notification held");
            assert!(f.listener.outbound.rpcs.iter().any(|call| matches!(
                call,
                HostRpc::Query(q) if q.method == 2
            )));
        }
        crate::net::queue_owned(&mut f.listener, &mut host, clock, 1).unwrap();
        assert!(exchanges.announce(&f.listener, &mut host, clock));
        if now_announced {
            // The session took the file while it still holds the calls.
            assert!(f.listener.outbound.rpcs.is_empty());
            assert!(host.rpc_progress().1 > 0);
            assert_eq!(exchanges.queued_items(), 0);
            assert_eq!(host.files_pending(), 1);
        }
    }
    let started = started.expect("the Items file starts");
    assert!(
        frames.iter().any(|(_, mask)| mask & MOVEMENT != 0),
        "the movement grants flow: {frames:?}"
    );
    let (_, first) = announced.expect("the commit is announced");
    let file = frames
        .iter()
        .position(|(_, mask)| mask & FILE != 0)
        .unwrap();
    assert!(file >= first, "no Items Start before the announcement");
    let completion = frames[first..]
        .iter()
        .rposition(|(_, mask)| mask & MESSAGES != 0)
        .map(|index| index + first)
        .expect("a frame carries the completion calls");
    assert_eq!(
        file,
        completion + 1,
        "the Items Start is the host frame after the completion frame: {:?}",
        &frames[first..]
    );
    assert_eq!(frames[completion].0, started, "one poll sends both");
    Observed {
        busy,
        movement: frames[file + 1..]
            .iter()
            .any(|(pass, mask)| *pass == started && mask & MOVEMENT != 0),
    }
}

/// Every phase of the commit against the slot and the movement timer; the
/// run must have met a busy slot and a poll that also sent movement grants.
async fn every_phase(action: impl Fn() -> Action) {
    let (mut busy, mut movement) = (0, 0);
    for idle in 0..5 {
        for moving in 0..5 {
            let observed = run(action(), idle, moving).await;
            busy += usize::from(observed.busy);
            movement += usize::from(observed.movement);
        }
    }
    assert!(busy > 0, "no phase met a busy replication slot");
    assert!(movement > 0, "no phase sent movement grants with the Start");
}

#[tokio::test]
async fn a_feedback_completions_items_start_is_the_frame_after_its_calls() {
    every_phase(|| feedback(30)).await;
}

#[tokio::test]
async fn a_plain_completions_items_start_is_the_frame_after_its_calls() {
    every_phase(|| Action::Complete { objective: 30 }).await;
}

/// An announcement the listener has no room for (`Bound`) keeps the commit
/// and its held notification as before: nothing is announced, queued or
/// marked, and the retry delivers both.
#[tokio::test]
async fn an_announcement_without_queue_room_holds_its_notification_unmarked() {
    let mut f = offer(30).await;
    f.listener.outbound.rpcs.clear();
    f.listener.outbound.entries.clear();
    f.listener.outbound.sections.clear();
    let (mut host, _, clock) = session_with_world_and_client(&f.listener);
    let before = f.generation();
    let mut request = f.request(30);
    request.action = feedback(30);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, clock, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    let filler = HostRpc::Launcher(nfs_world::launchers::Enabled {
        scene: 1,
        selector: 0,
        serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
    });
    f.listener
        .outbound
        .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, filler);
    for step in 1..=3 {
        exchanges.start(&mut f.listener, clock + step, Timestamp(10));
        assert!(exchanges.announce(&f.listener, &mut host, clock + step));
        assert_eq!(f.generation(), before, "not announced");
        assert_eq!(exchanges.queued_items(), 0);
        assert_eq!(host.files_pending(), 0);
        assert!(exchanges.advance(&mut host, &[], clock + step));
        assert_eq!(host.files_pending(), 0);
    }
    // Room again: the same commit is announced and its file marked.
    f.listener.outbound.rpcs.clear();
    exchanges.start(&mut f.listener, clock + 10, Timestamp(10));
    assert_eq!(f.generation(), before + 1);
    assert_eq!(exchanges.queued_items(), 1);
    crate::net::queue_owned(&mut f.listener, &mut host, clock + 10, 1).unwrap();
    assert!(exchanges.announce(&f.listener, &mut host, clock + 10));
    assert_eq!(exchanges.queued_items(), 0);
    assert_eq!(host.files_pending(), 1);
}

/// A rejected announcement still drops its held notification and fails the
/// exchanges: the ordering step queues nothing for it.
#[tokio::test]
async fn a_rejected_announcement_queues_no_file() {
    let mut f = offer(30).await;
    let (mut host, _, clock) = session_with_world_and_client(&f.listener);
    let mut request = f.request(30);
    request.action = feedback(30);
    request.participant = f.participant.wrapping_add(1000);
    f.listener.story_pending.push_back(request);
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, clock, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    let ((), text) = warnings(|| exchanges.start(&mut f.listener, clock + 1, Timestamp(10)));
    assert!(
        text.contains("committed story snapshot rejected")
            && text.contains("dropped_notifications=1"),
        "{text}"
    );
    assert!(exchanges.announce(&f.listener, &mut host, clock + 1));
    assert_eq!(exchanges.queued_items(), 0);
    assert_eq!(host.files_pending(), 0);
    assert!(!exchanges.advance(&mut host, &[], clock + 2));
    assert_eq!(host.files_pending(), 0);
}

/// Calls that stay in the listener keep the notification back until the
/// bound, then it takes the plain path with a warning.
#[tokio::test]
async fn a_notification_whose_calls_never_reach_the_session_is_released_with_a_warning() {
    let mut f = offer(30).await;
    f.listener.outbound.rpcs.clear();
    f.listener.outbound.entries.clear();
    f.listener.outbound.sections.clear();
    let (mut host, _, clock) = session_with_world_and_client(&f.listener);
    let before = f.generation();
    f.listener.story_pending.push_back(f.request(30));
    let mut exchanges = crate::net::items::Exchanges::new(Some(f.profile.clone()), 7);
    exchanges.start(&mut f.listener, clock, Timestamp(10));
    assert!(exchanges.completed(&mut f.listener).await);
    exchanges.start(&mut f.listener, clock, Timestamp(10));
    assert_eq!(f.generation(), before + 1);
    // No flush: the calls stay in the listener.
    assert!(!f.listener.outbound.rpcs.is_empty());
    let wait = nfs_world::session::FILE_ORDER_WAIT_MS;
    let ((), text) = warnings(|| {
        assert!(exchanges.announce(&f.listener, &mut host, clock + wait - 1));
        assert!(exchanges.advance(&mut host, &[], clock + wait - 1));
    });
    assert_eq!(text, "");
    assert_eq!((exchanges.queued_items(), host.files_pending()), (1, 0));
    let ((), text) = warnings(|| {
        assert!(exchanges.announce(&f.listener, &mut host, clock + wait));
    });
    assert!(
        text.contains("released before its announcement's calls reached the session"),
        "{text}"
    );
    assert_eq!(host.files_pending(), 0);
    // The plain path takes it in the next pass.
    assert!(exchanges.advance(&mut host, &[], clock + wait));
    assert_eq!((exchanges.queued_items(), host.files_pending()), (0, 1));
}
