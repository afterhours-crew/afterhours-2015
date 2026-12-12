// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::progression::synced_bools::tests::{self as gated, EITHER, GATE, UNMODELLED};
use nfs_content::messages::out_driving::OutDriving;
use nfs_world::{
    logic::EntityRef,
    replication::{entity::creation::Asset, players::Players},
    scoring::event_sync::Binding,
    sequences::Completed,
};

const HASH: u32 = gated::INVITE;
const OBJECTIVE: u64 = gated::OBJECTIVE;

fn messages(senders: Vec<OutDriving>) -> crate::messages::Content {
    crate::messages::Content {
        out_driving: senders,
        ..gated::messages()
    }
}
fn sender() -> OutDriving {
    OutDriving {
        objective: OBJECTIVE,
        seconds: 30.,
        hash: HASH,
        manager: 3,
    }
}

fn parent_of(players: &Players, asset: Asset, participant: u16) -> u16 {
    let found: Vec<_> = players
        .objects()
        .iter()
        .filter_map(|(id, o)| match &o.initial {
            replication::Initial::Entity { prefix, fields }
                if prefix.asset == asset
                    && matches!(fields.first(), Some(replication::entity::Initial::Root { reference, .. }) if *reference == participant) =>
            {
                Some(id)
            }
            _ => None,
        })
        .collect();
    let [id] = found.as_slice() else {
        panic!("one parent of {participant}");
    };
    *id
}

/// A constructed composite whose completion is the main-root binding
/// (entity 64, event 21758796) and whose `Enabled` is the constructed
/// main ghost's gate field.
fn constructed(
    objective: u64,
    sequence: crate::sequence_content::authored::Authored,
    parent: Asset,
) -> composite::Content {
    with_enabled(objective, sequence, parent, Some(gated::node(GATE)))
}
fn with_enabled(
    objective: u64,
    sequence: crate::sequence_content::authored::Authored,
    parent: Asset,
    enabled: Option<nfs_content::scoring::events::Identity>,
) -> composite::Content {
    composite::Content::for_test(
        nfs_content::prologue::composite::Composite {
            objective,
            sequence: nfs_content::prologue::movies::Sequence {
                blueprint: "test".into(),
                reference: nfs_content::scoring::events::Identity {
                    asset: "test".into(),
                    index: 1,
                    instances: vec![],
                },
                state: (7, 2),
            },
            completion: Binding {
                entity: 64,
                event: 21_758_796,
                node: 2667,
            },
            enabled,
        },
        sequence,
        parent,
    )
}

/// The mission and the invitation that enables it are attached together
/// (E1288 story-save 5.7.5), and the mission's `Enabled` is a modelled Bool
/// field of the main progression ghost whose value is exactly that
/// invitation's read and the objective active (build01 `#6 syncedand`:
/// `In1` MessageRead, `In2` IsActive; research round 4 synced bools 2.2).
#[test]
fn the_composite_attaches_only_with_its_invitation_and_its_synced_enabled_field() {
    let (_, sequence, _, _) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let base = crate::progression::Content::from_json(&gated::gated()).unwrap();
    let composite = |objective| constructed(objective, sequence.clone(), parent);
    assert!(
        base.clone()
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    assert!(
        base.clone()
            .with_messages(messages(vec![]))
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    // An unknown objective, or a prologue (intro branch) one.
    for objective in [999_999, 20] {
        let other = OutDriving {
            objective,
            ..sender()
        };
        assert!(
            base.clone()
                .with_messages(messages(vec![other]))
                .with_garage_composite(composite(objective))
                .is_err()
        );
    }
    // Two invitations name the objective.
    assert!(
        base.clone()
            .with_messages(messages(vec![
                sender(),
                OutDriving {
                    hash: gated::OTHER,
                    ..sender()
                },
            ]))
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    // No `Enabled` node, an unknown node, an unmodelled Bool, a gate that
    // reads another invitation too, or another invitation's read.
    for enabled in [
        None,
        Some(gated::node(99)),
        Some(gated::node(UNMODELLED)),
        Some(gated::node(EITHER)),
    ] {
        assert!(
            base.clone()
                .with_messages(messages(vec![sender()]))
                .with_garage_composite(with_enabled(OBJECTIVE, sequence.clone(), parent, enabled))
                .is_err()
        );
    }
    assert!(
        base.clone()
            .with_messages(messages(vec![OutDriving {
                hash: gated::OTHER,
                ..sender()
            }]))
            .with_garage_composite(composite(OBJECTIVE))
            .is_err()
    );
    let attached = base
        .with_messages(messages(vec![sender()]))
        .with_garage_composite(composite(OBJECTIVE))
        .unwrap();
    assert_eq!(attached.garage_composites.len(), 1);
    let attached = attached.garage_composites.first().unwrap();
    assert_eq!(attached.0.data.objective, OBJECTIVE);
    assert_eq!(attached.1, GATE);
}

/// E1288 research round 4, build01 composite: the main-root EventSync
/// (entity 64, event 21758796 on the main progression ghost) completes the
/// objective only after the selected composite played and its native
/// completion was acknowledged; without a composite it is only recognized
/// (and refused by the frame with a WARN), never claimed.
#[test]
fn the_main_root_completion_needs_a_played_composite_and_is_claimed_once() {
    let (mut players, sequence, a, b) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let content = constructed(17, sequence, parent);
    let root_a = parent_of(&players, parent, a.participant);
    let root_b = parent_of(&players, parent, b.participant);
    let signal = |ghost, entity, event, player| nfs_world::logic::Message::Reached {
        event,
        target: EntityRef { ghost, entity },
        player,
    };
    let completion = signal(root_a, 64, 21_758_796, 0);
    assert!(is_completion(&content, &players, &completion));
    assert!(is_completion(
        &content,
        &players,
        &signal(root_b, 64, 21_758_796, 1)
    ));
    for other in [
        signal(root_a, 63, 21_758_796, 0),
        signal(root_a, 64, 21_758_797, 0),
        signal(8000, 64, 21_758_796, 0),
    ] {
        assert!(!is_completion(&content, &players, &other));
    }
    // No composite: nothing claims the signal.
    let mut composites = Composites::new();
    let mut calls = vec![];
    assert_eq!(
        finale::signal_with(
            |_| Some(&content),
            &mut composites,
            &players,
            a.persona,
            &completion,
            &mut calls,
        ),
        Ok(false)
    );
    assert!(calls.is_empty());
    // A played composite: the signal alone, before the native completion,
    // claims nothing; after it, exactly once.
    let (mut active, record) = composite::Active::start(&content, &mut players, a, 5.).unwrap();
    assert!(!is_completion(
        &content,
        &players,
        &signal(record.id, 64, 21_758_796, 0)
    ));
    assert_eq!(active.completion(&players, &completion).unwrap(), None);
    // The other participant's signal is not this composite's.
    assert_eq!(
        active
            .completion(&players, &signal(root_b, 64, 21_758_796, 1))
            .unwrap(),
        None
    );
    let ack = Completed {
        sequence: record.id,
        participant: a.participant,
    };
    assert!(active.completed(&mut players, ack).is_err());
    assert!(
        active
            .signal(&content, &players, &signal(record.id, 1, 37, 0))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        active.completed(&mut players, ack).unwrap(),
        Some(record.id)
    );
    assert_eq!(active.pending_completion(), Some(17));
    assert_eq!(active.pending_completion(), None);
    assert_eq!(active.completion(&players, &completion).unwrap(), None);
}

/// The second constructed chapter: main objective 31 (active once 30
/// completed), its gate field 8 = And(read OTHER, 31 active), and the
/// invitation OTHER as its out-driving sender (build02's shape: field 169,
/// completion entity 71; #409 round 37 `garage-bindings.log`).
pub(in crate::net::players) const SECOND: u64 = 31;
pub(in crate::net::players) const SECOND_GATE: usize = 8;
pub(in crate::net::players) fn two_chapters() -> crate::progression::Content {
    let mut v = gated::gated();
    v["restoration"]["branches"][0]["objectives"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"id":SECOND,"active":{"completed":OBJECTIVE}}));
    v["entities"]["content"]["profiles"][0]["serializers"]
        .as_array_mut()
        .unwrap()
        .extend([
            serde_json::json!("rpc_flags"),
            serde_json::json!("bool_property"),
        ]);
    let roles = v["entities"]["branches"][0]["roles"]
        .as_array_mut()
        .unwrap();
    roles.push(serde_json::json!({"kind":"objective","id":SECOND}));
    assert_eq!(roles.len(), SECOND_GATE);
    roles.push(
        serde_json::json!({"kind":"bool","node":gated::node(SECOND_GATE),
        "condition":{"ops":[{"Fact":{"MessageRead":{"hash":gated::OTHER,"manager":3}}},
            {"Fact":{"Active":SECOND}}, {"All":[0,1]}]}}),
    );
    crate::progression::Content::from_json(&v)
        .unwrap()
        .with_messages(messages(vec![
            sender(),
            OutDriving {
                objective: SECOND,
                hash: gated::OTHER,
                ..sender()
            },
        ]))
}
fn chapter(
    objective: u64,
    entity: u32,
    gate: usize,
    sequence: crate::sequence_content::authored::Authored,
    parent: Asset,
) -> composite::Content {
    let mut content = with_enabled(objective, sequence, parent, Some(gated::node(gate)));
    content.data.completion.entity = entity;
    content
}

/// Both chapters' garage composites attach to one server, neither replacing
/// the other (#409 round 37: two calls kept only build02's field 169,
/// `garage-dual-registration.log`); the same chapter twice is refused. The
/// chapter enabled in committed state is the one a garage entry selects.
// Spec: STY-GVD-001 (partly: both attach, and the enabled chapter is the one selected)
#[test]
pub(crate) fn both_chapters_attach_and_the_enabled_one_is_selected() {
    let (_, sequence, _, _) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let first = chapter(OBJECTIVE, 64, GATE, sequence.clone(), parent);
    let second = chapter(SECOND, 71, SECOND_GATE, sequence.clone(), parent);
    let both = two_chapters()
        .with_garage_composite(first.clone())
        .unwrap()
        .with_garage_composite(second.clone())
        .unwrap();
    let kept: Vec<_> = both
        .garage_composites
        .iter()
        .map(|c| (c.0.data.objective, c.0.data.completion.entity, c.1))
        .collect();
    assert_eq!(kept, [(OBJECTIVE, 64, GATE), (SECOND, 71, SECOND_GATE)]);
    // The same chapter again (its objective and field) is refused.
    assert!(both.clone().with_garage_composite(first.clone()).is_err());
    assert!(both.clone().with_garage_composite(second.clone()).is_err());
    let values = |a, b| BTreeMap::from([(GATE, a), (SECOND_GATE, b), (EITHER, a)]);
    assert_eq!(enabled_in(&both, &values(false, false)), None);
    assert_eq!(enabled_in(&both, &values(true, false)), Some(0));
    assert_eq!(enabled_in(&both, &values(false, true)), Some(1));
    assert_eq!(enabled_in(&both, &BTreeMap::new()), None);
    // Attached in the other order, the indices follow the attachment.
    let reversed = two_chapters()
        .with_garage_composite(second)
        .unwrap()
        .with_garage_composite(first)
        .unwrap();
    assert_eq!(enabled_in(&reversed, &values(false, true)), Some(0));
}

/// Each participant's composite answers with its own chapter's definition
/// from the start through completion: the native end stops the sequence it
/// was started from (no timer stands in for it), and the completion
/// EventSync of that chapter's entity (build01 64, build02 71; event
/// 21758796) queues that chapter's objective only (#409 round 37, official
/// Amy Medium flows 9 and 21).
// Spec: STY-GVD-001 (partly: each composite answers with its own chapter through completion)
// Spec: STY-GVD-002 (partly: the reported end; the fallback without it is prologue::composite fallback_only_stops_and_still_requires_native_ack_and_story_signal)
#[test]
fn each_composite_completes_its_own_chapter_on_the_native_end() {
    let (mut players, sequence, a, b) = crate::sequence_content::authored::tests::fixture();
    let parent = Asset {
        bundle: 4,
        type_id: 8,
        local_index: 0,
    };
    let progression = two_chapters()
        .with_garage_composite(chapter(OBJECTIVE, 64, GATE, sequence.clone(), parent))
        .unwrap()
        .with_garage_composite(chapter(SECOND, 71, SECOND_GATE, sequence, parent))
        .unwrap();
    let first = progression.garage_composites[0].0.clone();
    let second = progression.garage_composites[1].0.clone();
    let mut composites = Composites::new();
    let (active, record_a) = composite::Active::start(&first, &mut players, a, 5.).unwrap();
    composites.insert(a.participant, active);
    let (active, record_b) = composite::Active::start(&second, &mut players, b, 5.).unwrap();
    composites.insert(b.participant, active);
    assert!(
        content_of(&progression, &composites[&a.participant]).is_some_and(|c| c.data == first.data)
    );
    assert!(
        content_of(&progression, &composites[&b.participant])
            .is_some_and(|c| c.data == second.data)
    );
    // An unattached definition resolves to nothing.
    let other = chapter(
        99,
        64,
        GATE,
        crate::sequence_content::authored::tests::fixture().1,
        parent,
    );
    let (stray, _) = composite::Active::start(&other, &mut players.clone(), a, 5.).unwrap();
    assert!(content_of(&progression, &stray).is_none());
    let signal = |ghost, entity, event, player| nfs_world::logic::Message::Reached {
        event,
        target: EntityRef { ghost, entity },
        player,
    };
    let root_a = parent_of(&players, parent, a.participant);
    let root_b = parent_of(&players, parent, b.participant);
    // b's native end (entity 1, event 37 of the constructed sequence; b is
    // local slot 0 of its own connection) stops
    // b's sequence through its own chapter's content; the other chapter's
    // content is refused for it, and a's sequence keeps playing.
    let end_b = signal(record_b.id, 1, 37, 0);
    let content_b = content_of(&progression, &composites[&b.participant]).unwrap();
    let active_b = composites.get_mut(&b.participant).unwrap();
    assert!(active_b.signal(&first, &players, &end_b).is_err());
    assert!(
        active_b
            .signal(content_b, &players, &end_b)
            .unwrap()
            .is_some()
    );
    // Repeated end reports after the stop (official: every 33 ms until the
    // Composite leave) stop nothing again.
    assert!(
        active_b
            .signal(content_b, &players, &end_b)
            .unwrap()
            .is_none()
    );
    let ack = |record: &replication::Record, participant| Completed {
        sequence: record.id,
        participant,
    };
    // a was not stopped: its acknowledgement is refused.
    assert!(
        composites
            .get_mut(&a.participant)
            .unwrap()
            .completed(&mut players, ack(&record_a, a.participant))
            .is_err()
    );
    let active_b = composites.get_mut(&b.participant).unwrap();
    assert_eq!(
        active_b
            .completed(&mut players, ack(&record_b, b.participant))
            .unwrap(),
        Some(record_b.id)
    );
    // The first chapter's EventSync (entity 64) is not the second's.
    assert!(
        !active_b
            .observe_completion(&players, &signal(root_b, 64, 21_758_796, 0))
            .unwrap()
    );
    assert_eq!(active_b.pending_completion(), None);
    assert!(
        active_b
            .observe_completion(&players, &signal(root_b, 71, 21_758_796, 0))
            .unwrap()
    );
    assert_eq!(active_b.pending_completion(), Some(SECOND));
    assert_eq!(active_b.pending_completion(), None);
    // The completion signal of either chapter is recognized by its own
    // content only.
    assert!(is_completion(
        &first,
        &players,
        &signal(root_a, 64, 21_758_796, 0)
    ));
    assert!(!is_completion(
        &second,
        &players,
        &signal(root_a, 64, 21_758_796, 0)
    ));
    assert!(is_completion(
        &second,
        &players,
        &signal(root_a, 71, 21_758_796, 0)
    ));
}

fn inventory_ack(scene: u16, selector: u16, participant: u16) -> nfs_world::bits::BitWriter {
    let mut payload = nfs_world::bits::BitWriter::new();
    payload.put(selector.into(), 9).put(3, 32);
    for _ in 0..7 {
        payload.put_bool(false);
    }
    payload.align();
    let mut body = nfs_world::bits::BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(scene.into(), 13)
        .put(participant.into(), 13);
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

/// The garage streaming membership (`prologue::loading::Loading::sync`, run
/// every frame) counts the held garage composite as a garage state, as it
/// counts the prologue's IntroComposite: entering LoadingGarage adds the
/// membership once, and neither the held Composite State nor the
/// customization after its completion sends `false` in between.
#[test]
fn a_held_garage_composite_keeps_the_garage_streaming_membership() {
    let (mut listener, participant, _) = super::super::prologue::tests::setup();
    let load = crate::prologue::loading::Loading::new(nfs_content::participant_logic::Layout {
        asset: Asset {
            bundle: 32,
            type_id: 10,
            local_index: 0,
        },
        catalog: vec![(10, 1)],
        scene_content_key: 909,
        owner: nfs_content::participant_logic::Owner::Scene,
        bus_count: 1,
        fields: vec![
            nfs_content::participant_logic::Field {
                kind: replication::entity::Kind::Root,
                channel: None,
            },
            nfs_content::participant_logic::Field {
                kind: replication::entity::Kind::BoolProperty,
                channel: None,
            },
            nfs_content::participant_logic::Field {
                kind: replication::entity::Kind::RpcReference,
                channel: Some(nfs_content::participant_logic::Channel::Scene {
                    content_key: 909,
                    serializer: 1,
                }),
            },
        ],
    })
    .unwrap();
    let records = listener.players.objects().snapshot();
    let item_key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
    let b = nfs_world::participants::Bindings::from_records(&records, item_key, 909)
        .unwrap()
        .unwrap();
    let mut life = Lifecycle::default();
    life.bind(&records, item_key, 909).unwrap();
    life.set_composite_enabled(participant, true);
    life.begin(participant).unwrap();
    life.set_garage([None; 5]).unwrap();
    life.receive(
        inventory_ack(b.inventory.scene, b.inventory.selector, participant).span(),
        |_| true,
    )
    .unwrap();
    life.take_garage_bindings();
    life.finish_persistent(|_| true);
    assert!(life.begin_progression(participant));
    assert!(!life.enter_garage_loading(participant).is_empty());
    assert!(life.composite_selected(participant));
    let persona = listener.persona;
    let owner = Owner {
        connection: HOST_SELECTOR as u8,
        persona,
        participant,
    };
    assert!(load.spawn(&mut listener.players, owner).unwrap().is_some());
    let mut sync = |life: &Lifecycle| {
        load.sync(&mut listener.players, life, HOST_SELECTOR as u8, persona)
            .unwrap()
    };
    assert_eq!(sync(&life).len(), 1, "LoadingGarage adds the membership");
    assert!(sync(&life).is_empty());
    assert!(matches!(
        life.garage_composite_ready(participant, b.composite),
        Outcome::Advanced(_)
    ));
    assert_eq!(
        life.stage(participant),
        Some(nfs_world::participants::Stage::GarageComposite)
    );
    assert!(sync(&life).is_empty(), "held Composite State keeps it");
    assert!(matches!(
        life.garage_composite_complete(participant),
        Outcome::Advanced(_)
    ));
    assert!(sync(&life).is_empty(), "customization keeps it");
}

/// One driver's held chapter video for the STY-GVD-002 binding: the
/// constructed build02-shaped chapter (completion entity 71, event
/// 21758796; native end entity 1 event 37), started at 5 s with the 300 s
/// fallback of `composite::Content::for_test`.
struct HeldVideo {
    players: Players,
    content: composite::Content,
    owner: nfs_world::sequences::Owner,
    active: composite::Active,
    record: nfs_world::replication::Record,
    root: u16,
    stopped: Option<f64>,
}
impl HeldVideo {
    const START: f64 = 5.;
    fn start() -> Self {
        let (mut players, sequence, _, owner) = crate::sequence_content::authored::tests::fixture();
        let parent = Asset {
            bundle: 4,
            type_id: 8,
            local_index: 0,
        };
        let content = chapter(SECOND, 71, SECOND_GATE, sequence, parent);
        let (active, record) =
            composite::Active::start(&content, &mut players, owner, Self::START).unwrap();
        let root = parent_of(&players, parent, owner.participant);
        Self {
            players,
            content,
            owner,
            active,
            record,
            root,
            stopped: None,
        }
    }
    fn signal(ghost: u16, entity: u32, event: u32) -> nfs_world::logic::Message {
        nfs_world::logic::Message::Reached {
            event,
            target: EntityRef { ghost, entity },
            player: 0,
        }
    }
    /// The chapter's completion signal, before and after the driver's game
    /// acknowledges the stop: refused before, the chapter's objective once
    /// after, and the driver left the video.
    fn acknowledge_and_complete(&mut self) {
        let completion = Self::signal(self.root, 71, 21_758_796);
        assert_eq!(
            self.active.completion(&self.players, &completion).unwrap(),
            None,
            "no completion before the acknowledgement"
        );
        let ack = Completed {
            sequence: self.record.id,
            participant: self.owner.participant,
        };
        assert_eq!(
            self.active.completed(&mut self.players, ack).unwrap(),
            Some(self.record.id)
        );
        assert!(self.active.finished(), "the driver left the video");
        assert_eq!(
            self.active.completion(&self.players, &completion).unwrap(),
            Some(SECOND)
        );
        assert_eq!(
            self.active.completion(&self.players, &completion).unwrap(),
            None,
            "completed once"
        );
    }
}

// Executes: STY-GVD-002
// Spec: STY-GVD-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_gvd_002() {
    assert!(
        nfs_content::installed_fixture::game_dir().is_some(),
        "requires AFTERHOURS_GAME_DIR"
    );
    // Installed: each chapter's sequence stops on its own reported end
    // (build01 entity 1 event 17944838, build02 entity 1 event 6772889)
    // and falls back after 300 s.
    crate::prologue::composite::tests::installed_build01_and_build02_garage_composites_attach_together();
    crate::prologue::composite::tests::installed_garage_videos_fall_back_after_300_s();
    // Each composite stops only on its own chapter's end.
    each_composite_completes_its_own_chapter_on_the_native_end();
    crate::feature_steps::run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/garage-videos-of-both-chapters.feature"
        )),
        "STY-GVD-002",
        || None::<HeldVideo>,
        |world, keyword, step| {
            match (keyword, step) {
                ("Given", "the server holds a chapter's garage video for the driver") => {
                    *world = Some(HeldVideo::start());
                }
                ("When", "the driver's game reports that chapter's video end") => {
                    let v = world.as_mut().unwrap();
                    let at = HeldVideo::START + 80.996;
                    assert!(
                        v.active
                            .advance(&v.content, &v.players, at)
                            .unwrap()
                            .is_none()
                    );
                    let end = HeldVideo::signal(v.record.id, 1, 37);
                    assert!(
                        v.active
                            .signal(&v.content, &v.players, &end)
                            .unwrap()
                            .is_some()
                    );
                    v.stopped = Some(at);
                    // Repeated end reports stop nothing again.
                    assert!(
                        v.active
                            .signal(&v.content, &v.players, &end)
                            .unwrap()
                            .is_none()
                    );
                }
                (
                    "Then",
                    "the server stops the video at once instead of waiting for its fallback timer",
                ) => {
                    let v = world.as_mut().unwrap();
                    assert!(v.stopped.unwrap() < HeldVideo::START + 300.);
                    // The fallback does not stop it a second time.
                    assert!(
                        v.active
                            .advance(&v.content, &v.players, HeldVideo::START + 300.)
                            .unwrap()
                            .is_none()
                    );
                }
                (
                    "Then",
                    "after the game acknowledges the stop the driver leaves the video and the chapter can complete",
                ) => world.as_mut().unwrap().acknowledge_and_complete(),
                ("When", "the driver's game never reports the video end") => {
                    let mut v = HeldVideo::start();
                    for at in [100., 299.999] {
                        assert!(
                            v.active
                                .advance(&v.content, &v.players, HeldVideo::START + at)
                                .unwrap()
                                .is_none(),
                            "no stop at {at} s"
                        );
                    }
                    *world = Some(v);
                }
                (
                    "Then",
                    "the server stops the video after its 300 s fallback, and the chapter can still complete after the acknowledgement",
                ) => {
                    let v = world.as_mut().unwrap();
                    assert!(
                        v.active
                            .advance(&v.content, &v.players, HeldVideo::START + 300.)
                            .unwrap()
                            .is_some()
                    );
                    assert!(
                        !v.active.finished(),
                        "the stop waits for its acknowledgement"
                    );
                    v.acknowledge_and_complete();
                }
                _ => return false,
            }
            true
        },
    );
}
