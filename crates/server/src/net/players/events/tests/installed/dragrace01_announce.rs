// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! dragrace01's advice through the connection's announcement (#409, gap
//! 22): `TravisIntroDelay`'s expiry job, committed by the account worker,
//! is announced by `story_committed` -> `invited_completion_calls` on the
//! INSTALLED story (`story_session`). That announcement refused the job
//! with `Shape` while it accepted only direct and conditional senders (RAN,
//! lane travcases run1: every story case reaching the 120 s expiry at REP
//! level 10 stopped there).
//!
//! OBSERVED, official spike-easy (world time 1,702.338 s): one row holds
//! `TravisIntro`'s activation (s251 m0), the advice (s106 m2, flat 431) and
//! `TravisIntroDelay`'s completion (s252 m2), in that order.
//! CONSTRUCTED: the save (`story_session::Save`), the session listener
//! (`prologue::tests::setup`), a scene under the installed gameplay scene's
//! key (`messages.managers.scene_key`) whose fields all publish an RPC, so
//! the installed managers' serializers (113, 114) resolve, and the
//! progression entities' scene endpoints (`prologue::tests` scene 909,
//! selector 1, as `objective_timers` and `delay_tests` build them).
use super::story_session::{Save, installed_story};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::dragrace01::{TRAVIS_INTRO, TRAVIS_INTRO_DELAY};
use crate::net::items::story::{Action, Committed, Invitation};
use nfs_content::progression::conditions::Fact;

/// A session listener on `loaded` with the installed story, as
/// `dragrace01_session` builds it (the installed REP thresholds in the
/// garage logic).
pub(super) fn session(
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

/// The (selector, method) of a progression query or the flat of an added
/// phone message.
fn shape(call: &HostRpc) -> (&'static str, u32, Option<u16>) {
    match call {
        HostRpc::Query(q) => ("query", q.method, None),
        HostRpc::GameMode(c) => match c.arguments {
            nfs_world::game_mode::Arguments::Message { flat, .. } => {
                ("message", c.method, Some(flat))
            }
            _ => ("game mode", c.method, None),
        },
        _ => ("other", 0, None),
    }
}

/// `TravisIntroDelay`'s expiry job (completion plus the guarded advice for
/// `TravisIntro`), committed, is announced: `story_committed` accepts it
/// and sends `TravisIntro`'s activation, the advice's add (flat 431) and
/// `TravisIntroDelay`'s completion, the official row's order, and
/// publishes the committed save. Fails with `Shape` when
/// `invited_completion_calls` takes the job's hashes from
/// `messages::Content::delay_invitation_hashes` alone.
#[test]
fn the_travis_intro_delay_expiry_job_is_announced_with_its_guarded_advice() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let [plan] = &story.guarded_invitations[..] else {
        panic!("one guarded sender")
    };
    assert_eq!(plan.objective, TRAVIS_INTRO);
    let hash = plan.hash;
    let message = story
        .messages
        .as_ref()
        .unwrap()
        .catalog
        .by_hash(hash)
        .unwrap();
    assert!(message.name.ends_with("dragracing_01_pho_advice_3"));
    assert_eq!(message.flat, 431);
    let save = Save::new(&story, &[Fact::Active(TRAVIS_INTRO_DELAY)], &[], 0);
    let (mut listener, _, items) = session(&installed, &story, save.loaded());
    let start = listener.world_ms;
    // The first evaluation arms the 120 s timer; its expiry queues the job.
    listener.advance_objective_timers(start).unwrap();
    listener.advance_objective_timers(start + 120_000).unwrap();
    let jobs: Vec<_> = listener
        .story_pending
        .iter()
        .filter(|r| {
            matches!(r.action, Action::CompleteAndInvite { objective, .. }
                if objective == TRAVIS_INTRO_DELAY)
        })
        .cloned()
        .collect();
    let [job] = &jobs[..] else {
        panic!("one expiry job: {:?}", listener.story_pending)
    };
    assert_eq!(
        job.action,
        Action::CompleteAndInvite {
            objective: TRAVIS_INTRO_DELAY,
            invitations: vec![Invitation {
                objective: TRAVIS_INTRO,
                hash,
                manager: Manager::Normal,
            }],
        }
    );
    let loaded = save.commit(job);
    let generation = loaded.generation();
    let committed = Committed {
        loaded,
        items,
        notifications: vec![],
        reward: None,
    };
    let sent = listener.outbound.rpcs.len();
    assert_eq!(listener.story_committed(job, committed), Ok(()));
    assert_eq!(
        listener.persistent.as_ref().unwrap().generation(),
        generation
    );
    let calls: Vec<HostRpc> = listener.outbound.rpcs.iter().skip(sent).cloned().collect();
    let row: Vec<_> = calls.iter().map(shape).collect();
    let [activation, advice, completion] = &calls[..] else {
        panic!("{row:?}")
    };
    assert_eq!(
        row,
        [
            ("query", 0, None),
            ("message", 2, Some(431)),
            ("query", 2, None)
        ]
    );
    // The activation and the completion name the one progression entity,
    // with different objective selectors (`TravisIntro`, `TravisIntroDelay`).
    let (HostRpc::Query(a), HostRpc::Query(c)) = (activation, completion) else {
        panic!()
    };
    assert_eq!(a.entity, c.entity);
    assert_ne!(a.selector, c.selector);
    assert!(matches!(advice, HostRpc::GameMode(_)));
}
