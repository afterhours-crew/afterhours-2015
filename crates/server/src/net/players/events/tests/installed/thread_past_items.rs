// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! dragrace01's `ThreadStartDelay` completion (#409, gap 22) through the
//! connection's Items exchanges on the INSTALLED story (`story_session`):
//! a timer Delay completion is taken, committed and announced while the
//! REP-level credit's Items notifications are still queued or in flight
//! (`Exchanges::start`, `story::Request::timer_completion`).
//!
//! OBSERVED, official spike-easy (world time; RAN lane-thread
//! scripts/findfile2.py on the uncut re-decode with frame hex, which finds
//! each Items Start by its file name and each Items block by its record
//! header): the level call s5 m0 carrying 10 at 1,581.581 s; nine Items
//! files start at 1,581.509, 1,581.837, 1,582.138, 1,582.438, 1,582.739,
//! 1,583.038, 1,583.349, 1,583.639 and 1,583.939 s (about 300 ms apart);
//! `ThreadStartDelay`'s completion s253 m2 at 1,582.541 s, 960 ms after the
//! level call, in the frame of the fourth file's blocks, five files still
//! to start.
//! CONSTRUCTED: the save (`story_session::Save`), the session listener
//! (`prologue::tests::setup`), the nine notifications' bytes, and their
//! sending one per 300 ms (the official spacing above) with no client.
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::chapters::dragrace01::{THREAD_START_DELAY, TRAVIS_INTRO, TRAVIS_INTRO_DELAY};
use crate::net::items::{
    Exchanges,
    story::{Action, Request},
};
use nfs_content::progression::conditions::Fact;
use nfs_storage::Timestamp;

/// The official level-10 crossing's Items files.
const FILES: u8 = 9;
/// The official spacing of those files' Starts.
const FILE_MS: u64 = 300;

/// A session listener on `loaded` with the installed story, its scene and
/// progression entities, and the garage logic carrying the installed REP
/// thresholds, as `dragrace01_announce` builds it.
fn session(
    installed: &Installed,
    story: &Arc<crate::progression::Content>,
    loaded: Arc<crate::persistent::Loaded>,
) -> (PlayerListener, u16, Arc<nfs_world::items::Collection>) {
    let thresholds =
        nfs_services::reputation::Thresholds::load(&installed.generated.reputation_thresholds)
            .unwrap();
    let (mut listener, participant, items) = crate::net::players::prologue::tests::setup();
    use nfs_world::replication::sublevel::{self, Kind, Profile};
    let key = story.messages.as_ref().unwrap().managers.scene_key;
    let mut fields = vec![Kind::RpcReferences; 117];
    fields[0] = Kind::Noop;
    let scenes =
        sublevel::Content::new(vec![(key, Profile::new(false, &fields).unwrap())]).unwrap();
    listener
        .players
        .create_scenes(
            &[78],
            vec![
                sublevel::ordinary::creation(
                    78,
                    key,
                    None,
                    nfs_protocol::world::rpc::Serial::new(0).unwrap(),
                    &sublevel::ordinary::unpopulated(scenes.profile(key).unwrap()).unwrap(),
                    &scenes,
                )
                .unwrap(),
            ],
            &scenes,
        )
        .unwrap();
    let restored = story.catalog.restore(&loaded, story.settings).unwrap();
    let scene = listener.players.objects().scene(909).unwrap();
    for branch in [
        crate::progression::Branch::Intro,
        crate::progression::Branch::Main,
    ] {
        let creation = story
            .construction
            .build(
                branch,
                restored.branch(branch),
                participant,
                scene,
                |_, _| {
                    Some(crate::progression::entities::SceneEndpoint {
                        ghost: scene,
                        selector: 1,
                    })
                },
            )
            .unwrap();
        listener
            .players
            .spawn_entities(vec![creation], story.construction.content())
            .unwrap();
    }
    listener.outbound.rpcs.clear();
    listener.outbound.entries.clear();
    listener.outbound.sections.clear();
    listener.progression = Some(story.clone());
    listener.persistent = Some(loaded);
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(thresholds),
        )
        .unwrap(),
    ));
    (listener, participant, items)
}

/// A save at REP level 10 with `ThreadStartDelay` active, its session
/// and the session's Items exchanges holding the crossing's nine Items
/// notifications, the first on the request handler.
fn crossed(
    installed: &mut Installed,
) -> (Arc<crate::progression::Content>, PlayerListener, Exchanges) {
    let (story, listener, exchanges, _) = crossed_with_profile(installed);
    (story, listener, exchanges)
}

/// [`crossed`], with the save's account worker.
fn crossed_with_profile(
    installed: &mut Installed,
) -> (
    Arc<crate::progression::Content>,
    PlayerListener,
    Exchanges,
    crate::net::items::Profile,
) {
    let story = installed_story(installed);
    let ten =
        nfs_services::reputation::Thresholds::load(&installed.generated.reputation_thresholds)
            .unwrap()
            .score_for_level(10)
            .unwrap();
    let save = Save::new(&story, &[Fact::Active(THREAD_START_DELAY)], &[], ten);
    save.set_rep_level(ten, 10);
    let (listener, _, _) = session(installed, &story, save.loaded());
    let mut exchanges = Exchanges::new(Some(save.profile()), 7);
    exchanges.queue_items_for_test(FILES);
    assert_eq!(exchanges.unsent_items_for_test(), usize::from(FILES));
    (story, listener, exchanges, save.profile())
}

/// Run the session's world ticks from the credit, without its Items
/// exchanges, to `ThreadStartDelay`'s 1 s deadline: its expiry job is the
/// only story request queued and the listener holds no unpublished entry
/// or section.
fn expire_thread_start_delay(listener: &mut PlayerListener) {
    let credit = listener.world_ms;
    let mut tick = credit;
    while tick <= credit + 1_000 {
        listener.world_ms = tick;
        listener.advance_objective_timers(tick).unwrap();
        tick += crate::net::players::traffic::WORLD_TICK_MS;
    }
    assert_eq!(listener.story_pending.len(), 1);
    let request = listener.story_pending.front().unwrap();
    assert!(request.timer_completion());
    assert_eq!(
        request.action.completed_objective(),
        Some(THREAD_START_DELAY)
    );
    assert!(listener.outbound.entries.is_empty());
    assert!(listener.outbound.sections.is_empty());
}

/// The installed `ThreadStartDelay`'s expiry job is a timer completion;
/// `TravisIntro`'s completion (no timer) is not.
#[test]
fn the_thread_start_delay_completion_is_a_timer_completion() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let request = |action| Request {
        participant: 1,
        player_index: 6,
        progression: story.clone(),
        action,
    };
    for objective in [THREAD_START_DELAY, TRAVIS_INTRO_DELAY] {
        assert!(request(Action::Complete { objective }).timer_completion());
    }
    assert!(
        !request(Action::Complete {
            objective: TRAVIS_INTRO
        })
        .timer_completion()
    );
}

/// From the REP-level-10 credit (world tick `credit`, the timer's first
/// evaluation) the connection sends one Items file per 300 ms and runs its
/// world ticks; `ThreadStartDelay`'s completion is committed and announced
/// on the tick its 1 s timer expires, 1,000 ms after the credit (official
/// 960 ms), while six of the nine files are still unsent (official: five
/// still to start and the fourth in flight). Waiting for the files, as
/// every other story request does, would announce it after the last file,
/// at 2,700 ms or later: the asserted tick is 1,700 ms before that, far
/// outside the one-tick (50 ms) world step.
#[tokio::test]
async fn the_thread_start_delay_completion_is_announced_while_the_level_items_are_sent() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, mut listener, mut exchanges) = crossed(&mut installed);
    let tick_ms = crate::net::players::traffic::WORLD_TICK_MS;
    let credit = listener.world_ms;
    let mut announced = None;
    let mut tick = credit;
    while announced.is_none() {
        assert!(tick <= credit + 5_000, "no completion announced");
        listener.world_ms = tick;
        listener.advance_objective_timers(tick).unwrap();
        let since = tick - credit;
        if since > 0 && since % FILE_MS == 0 && exchanges.unsent_items_for_test() > 0 {
            exchanges.send_item_for_test();
        }
        exchanges.start(&mut listener, tick, Timestamp(10));
        while exchanges.working() {
            assert!(exchanges.completed(&mut listener).await);
            exchanges.start(&mut listener, tick, Timestamp(10));
        }
        let states = objective_states(
            &story,
            listener.persistent.as_ref().unwrap(),
            &[THREAD_START_DELAY, TRAVIS_INTRO_DELAY],
        );
        if states[0] == (THREAD_START_DELAY, false, true) {
            assert_eq!(states[1], (TRAVIS_INTRO_DELAY, true, false));
            announced = Some((since, exchanges.unsent_items_for_test()));
        }
        tick += tick_ms;
    }
    let (since, unsent) = announced.unwrap();
    assert_eq!(since, 1_000, "completion {since} ms after the credit");
    assert_eq!(unsent, 6, "Items files unsent at the completion");
    // The completion's calls left with the commit: s253 m2 is a progression
    // query, method 2.
    assert!(listener.outbound.rpcs.iter().any(|call| matches!(
        call,
        nfs_world::participants::HostRpc::Query(q) if q.method == 2
    )));
}

/// Every other story request still waits for the queued Items files: a
/// `TravisIntro` completion (no timer) stays queued until the last file
/// went out, then the connection takes it.
#[tokio::test]
async fn a_story_request_without_a_timer_waits_for_the_items_files() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, mut listener, mut exchanges) = crossed(&mut installed);
    listener.story_pending.push_back(Request {
        participant: 1,
        player_index: 6,
        progression: story.clone(),
        action: Action::Complete {
            objective: TRAVIS_INTRO,
        },
    });
    for _ in 0..FILES {
        exchanges.start(&mut listener, 0, Timestamp(10));
        assert!(!exchanges.working());
        assert_eq!(listener.story_pending.len(), 1);
        exchanges.send_item_for_test();
    }
    assert_eq!(exchanges.unsent_items_for_test(), 0);
    exchanges.start(&mut listener, 0, Timestamp(10));
    assert!(exchanges.working());
    assert!(listener.story_pending.is_empty());
}

/// A timer completion passes the queued Items files, not an entry
/// notification or a section the listener has not published yet: those
/// stay ordering barriers for it, as for every story request
/// (`PlayerListener::take_story`). SERVER RULE (READ prologue/story.rs
/// `take_timer_story`), not an official row. CONSTRUCTED: the empty entry
/// and section.
#[tokio::test]
async fn a_timer_completion_waits_for_unpublished_entries_and_sections() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (_, mut listener, mut exchanges) = crossed(&mut installed);
    expire_thread_start_delay(&mut listener);
    let now = listener.world_ms;
    let section = crate::net::players::returning::empty_section();
    listener.outbound.push_entry((section.clone(), Vec::new()));
    exchanges.start(&mut listener, now, Timestamp(10));
    assert!(!exchanges.working(), "taken past an unpublished entry");
    assert_eq!(listener.story_pending.len(), 1);
    listener.outbound.entries.clear();
    listener.outbound.push_section(section);
    exchanges.start(&mut listener, now, Timestamp(10));
    assert!(!exchanges.working(), "taken past an unpublished section");
    assert_eq!(listener.story_pending.len(), 1);
    listener.outbound.sections.clear();
    exchanges.start(&mut listener, now, Timestamp(10));
    assert!(exchanges.working());
    assert!(listener.story_pending.is_empty());
    assert_eq!(exchanges.unsent_items_for_test(), usize::from(FILES));
}

/// A timer completion whose commit carries an Items notification of its
/// own is held until the earlier Items files went out, as every other
/// story commit is; then it is announced. SERVER RULE (READ net/items.rs
/// `Exchanges::completed`), not an official row: the official level-10
/// `ThreadStartDelay` completion carries no Items file. CONSTRUCTED: the
/// commit's notification (the installed completion carries none).
#[tokio::test]
async fn a_timer_completion_with_items_of_its_own_waits_for_the_items_files() {
    let Some(mut installed) = installed() else {
        return;
    };
    let (story, mut listener, mut exchanges, profile) = crossed_with_profile(&mut installed);
    expire_thread_start_delay(&mut listener);
    let now = listener.world_ms;
    let request = listener.story_pending.pop_front().unwrap();
    let mut committed = profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    assert!(committed.notifications.is_empty());
    committed.notifications.push(vec![0xa5]);
    exchanges.deliver_story_for_test(request, committed);
    assert!(exchanges.completed(&mut listener).await);
    while exchanges.unsent_items_for_test() > 0 {
        exchanges.start(&mut listener, now, Timestamp(10));
        assert!(
            exchanges.story_held_for_test(),
            "announced with {} Items files unsent",
            exchanges.unsent_items_for_test()
        );
        exchanges.send_item_for_test();
    }
    exchanges.start(&mut listener, now, Timestamp(10));
    assert!(!exchanges.story_held_for_test(), "never announced");
    let states = objective_states(
        &story,
        listener.persistent.as_ref().unwrap(),
        &[THREAD_START_DELAY],
    );
    assert_eq!(states[0], (THREAD_START_DELAY, false, true));
}
