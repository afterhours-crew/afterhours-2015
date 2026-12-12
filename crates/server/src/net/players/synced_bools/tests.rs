// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The main progression ghost's synced bools on a constructed account: two
//! modelled gates (fields 3 and 5) and one unmodelled role (field 6) on the
//! main ghost, both gates And(invitation read, objective 30 active).
use super::*;
use crate::net::items::story::{Action, Committed, Request};
use crate::progression::synced_bools::tests::{
    self as fixture, EITHER, GATE, INVITE, OBJECTIVE, OTHER, UNMODELLED,
};
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::{participants::HostRpc, sequences::Completed};
use replication::entity::{Initial as Field, Update as FieldUpdate};
use std::sync::Arc;

struct Session {
    listener: PlayerListener,
    participant: u16,
    profile: crate::net::items::Profile,
    progression: Arc<crate::progression::Content>,
    tables: Arc<crate::persistent::Catalog>,
    repository: Arc<nfs_storage::MemoryRepository>,
    account: nfs_storage::AccountId,
    clock: u64,
}
impl Session {
    fn request(&self, action: Action) -> Request {
        Request {
            participant: self.participant,
            player_index: 0,
            progression: self.progression.clone(),
            action,
        }
    }
    /// Commit `action` through the account worker without applying it.
    async fn commit(&mut self, action: Action) -> (Request, Committed) {
        let request = self.request(action);
        self.clock += 1;
        let committed = self
            .profile
            .story_for_test(&request, Timestamp(self.clock))
            .await
            .unwrap();
        (request, committed)
    }
    /// Commit `action` and adopt it as if committed elsewhere (no
    /// `story_committed` output).
    async fn adopt(&mut self, action: Action) {
        let (_, committed) = self.commit(action).await;
        self.listener.persistent = Some(committed.loaded);
    }
    fn read(hash: u32) -> Action {
        Action::MessageRead {
            hash,
            manager: crate::messages::Manager::Normal,
            read: true,
        }
    }
    /// The main progression root, created through the listener's own
    /// progression start (`progress`) from the committed state.
    fn create(&mut self) -> u16 {
        let listener = &mut self.listener;
        let item_key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
        listener.roles = Some(roles(item_key));
        let records = listener.players.objects().snapshot();
        let b = nfs_world::participants::Bindings::from_records(&records, item_key, 909)
            .unwrap()
            .unwrap();
        let mut life = nfs_world::participants::Lifecycle::default();
        life.bind(&records, item_key, 909).unwrap();
        life.begin(self.participant).unwrap();
        life.set_garage([None; 5]).unwrap();
        life.receive(
            inventory_ack(b.inventory.scene, b.inventory.selector, self.participant).span(),
            |_| true,
        )
        .unwrap();
        life.take_garage_bindings();
        life.finish_persistent(|_| true);
        let mut players = listener.players.clone();
        let mut ghosts = listener.logic_ghosts.clone();
        let loaded = listener.persistent.clone().unwrap();
        let progression = listener.progression.clone().unwrap();
        let (sections, _) = listener
            .progress(&progression, &mut players, &mut life, &loaded, &mut ghosts)
            .unwrap();
        assert!(!sections.is_empty());
        listener.players = players;
        listener.participants = life;
        listener.logic_ghosts = ghosts;
        main_root(&listener.players, &progression, self.participant).unwrap()
    }
    /// The Bool initial values of the participant's main root.
    fn bools(&self, root: u16) -> BTreeMap<usize, Option<bool>> {
        bools_of(&self.listener.players, root)
    }
    /// Every queued update of `root`, as its fields.
    fn updates(&self, root: u16) -> Vec<Vec<Option<FieldUpdate>>> {
        self.listener
            .outbound
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .filter(|r| r.id == root && r.initial.is_none())
            .map(|r| match &r.update {
                replication::Update::Entity { fields, .. } => fields.clone(),
                other => panic!("not an entity update: {other:?}"),
            })
            .collect()
    }
}

fn bools_of(players: &Players, root: u16) -> BTreeMap<usize, Option<bool>> {
    let Some(replication::Initial::Entity { fields, .. }) =
        players.objects().get(root).map(|o| &o.initial)
    else {
        panic!("root {root}");
    };
    fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match f {
            Field::BoolProperty(v) => Some((i, *v)),
            _ => None,
        })
        .collect()
}

fn roles(gameplay: u32) -> crate::scene_roles::SceneRoles {
    let dummy = replication::entity::creation::Asset {
        bundle: 1,
        type_id: 1,
        local_index: 0,
    };
    crate::scene_roles::SceneRoles {
        level: b"test".to_vec(),
        gameplay,
        startup: 909,
        garage: 909,
        progression: 909,
        traffic: [0; 10],
        customization_timer: dummy,
        streaming_gate: dummy,
        spawn_points: None,
        free_roam: None,
        bank: None,
        seen_points: None,
    }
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

/// A constructed account past the prologue (objective 30 active) with both
/// invitations stored and unread.
async fn session() -> Session {
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let (listener, participant) = fresh_participant(listener);
    session_with(listener, participant).await
}

/// The constructed session's account, on a second player of its own whose
/// progression has not started (the prologue fixture's participant has its
/// actor bound already).
fn fresh_participant(mut listener: PlayerListener) -> (PlayerListener, u16) {
    let persona = listener.persona;
    let player = listener
        .players
        .create(
            HOST_SELECTOR as u8,
            persona,
            nfs_world::replication::players::Request {
                name: b"Synced".to_vec(),
                flag: false,
                slot: 1,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let participant = listener
        .players
        .join(HOST_SELECTOR as u8, persona, player)
        .unwrap()
        .unwrap()
        .id;
    (listener, participant)
}

async fn session_with(listener: PlayerListener, participant: u16) -> Session {
    session_on(listener, participant, &fixture::gated()).await
}

/// [`session_with`] on the constructed progression content `content`.
async fn session_on(
    mut listener: PlayerListener,
    participant: u16,
    content: &serde_json::Value,
) -> Session {
    // The constructed account is past the prologue: the boot load is an
    // ordinary garage load, without the garage logic presentation.
    listener.prologue = None;
    listener.logic = None;
    let (repository, account, snapshot) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let progression = Arc::new(
        crate::progression::Content::from_json(content)
            .unwrap()
            .with_messages(fixture::messages()),
    );
    let tables = Arc::new(fixture::tables());
    let profile = crate::net::items::Service::new(
        repository.clone(),
        Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
    )
    .with_persistent(tables.clone())
    .bind(account);
    listener.progression = Some(progression.clone());
    listener.persistent = Some(Arc::new(tables.view(&snapshot).unwrap()));
    let mut session = Session {
        listener,
        participant,
        profile,
        progression,
        tables,
        repository,
        account,
        clock: 10,
    };
    for objective in [10, 20] {
        session.adopt(Action::Complete { objective }).await;
    }
    for hash in [INVITE, OTHER] {
        session
            .adopt(Action::Message {
                hash,
                manager: crate::messages::Manager::Normal,
            })
            .await;
    }
    let restored = session
        .progression
        .catalog
        .restore(
            session.listener.persistent.as_deref().unwrap(),
            session.progression.settings,
        )
        .unwrap();
    let objective = restored.branch(Branch::Main).objectives()[&OBJECTIVE];
    assert!(objective.active && !objective.completed);
    session
}

/// E1288 research round 4, synced bools 1.2: the creation carries every
/// main-ghost Bool as a present initial value, false when its gate is
/// closed or the role is not modelled, with the update part absent.
#[tokio::test]
async fn the_creation_carries_every_main_bool_as_a_present_value() {
    let mut s = session().await;
    let root = s.create();
    assert_eq!(
        s.bools(root),
        BTreeMap::from([
            (GATE, Some(false)),
            (EITHER, Some(false)),
            (UNMODELLED, Some(false)),
        ])
    );
    let Some(replication::Update::Entity { fields, .. }) =
        s.listener.players.objects().get(root).map(|o| &o.current)
    else {
        panic!()
    };
    for field in [GATE, EITHER, UNMODELLED] {
        assert_eq!(fields[field], Some(FieldUpdate::BoolProperty(None)));
    }
    // The creation already carries the committed values: nothing follows.
    s.listener.outbound.sections.clear();
    s.listener.advance_synced_bools().unwrap();
    assert!(s.updates(root).is_empty());
}

/// Synced bools 1.4: the READ of a gate's invitation commits TRUE in that
/// commit's own pass, as one update carrying only the Bool fields that
/// changed (both gates read that invitation: two fields, MRO row 110352
/// carries three); a repeated commit, a later evaluation or a read that
/// changes no gate sends nothing, and the unmodelled role never moves.
#[tokio::test]
async fn a_read_commit_sends_true_once_in_one_bool_only_update() {
    let mut s = session().await;
    let root = s.create();
    s.listener.outbound.sections.clear();
    let (request, committed) = s.commit(Session::read(INVITE)).await;
    s.listener
        .story_committed(&request, committed.clone())
        .unwrap();
    let updates = s.updates(root);
    let [fields] = updates.as_slice() else {
        panic!("one update: {updates:?}");
    };
    for (index, field) in fields.iter().enumerate() {
        let expected = [GATE, EITHER]
            .contains(&index)
            .then_some(FieldUpdate::BoolProperty(Some(true)));
        assert_eq!(*field, expected, "field {index}");
    }
    assert_eq!(
        s.bools(root),
        BTreeMap::from([
            (GATE, Some(true)),
            (EITHER, Some(true)),
            (UNMODELLED, Some(false)),
        ])
    );
    // The same commit again, and the generation catch-up: no re-send.
    s.listener.story_committed(&request, committed).unwrap();
    s.listener.advance_synced_bools().unwrap();
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.updates(root).len(), 1);
    // The second invitation's read changes no gate value: nothing is sent.
    let (request, committed) = s.commit(Session::read(OTHER)).await;
    s.listener.story_committed(&request, committed).unwrap();
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.updates(root).len(), 1);
}

/// Synced bools 1.4: the gate returns to FALSE in the commit that completes
/// its objective (13 official samples at the completion's row time or up to
/// 200 ms before its method-2 RPC).
#[tokio::test]
async fn the_gate_objective_completion_commits_false() {
    let mut s = session().await;
    let root = s.create();
    let (request, committed) = s.commit(Session::read(INVITE)).await;
    s.listener.story_committed(&request, committed).unwrap();
    s.listener.outbound.sections.clear();
    let calls = s.listener.outbound.rpcs.len();
    let (request, committed) = s
        .commit(Action::Complete {
            objective: OBJECTIVE,
        })
        .await;
    s.listener.story_committed(&request, committed).unwrap();
    let updates = s.updates(root);
    let [fields] = updates.as_slice() else {
        panic!("one update: {updates:?}");
    };
    let changed: Vec<_> = fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.clone().map(|f| (i, f)))
        .collect();
    assert_eq!(
        changed,
        [
            (GATE, FieldUpdate::BoolProperty(Some(false))),
            (EITHER, FieldUpdate::BoolProperty(Some(false))),
        ]
    );
    // The completion's own method-2 call is in the same pass.
    assert!(s.listener.outbound.rpcs.len() > calls);
}

/// The modelled values of the committed state the session holds; every
/// input is answerable.
fn committed_values(s: &Session) -> BTreeMap<usize, bool> {
    let values = s
        .progression
        .synced_bools(s.listener.persistent.as_deref().unwrap())
        .unwrap();
    assert!(values.unavailable.is_empty(), "{values:?}");
    values.values
}

/// The read flag of `hash`'s rows in `table` of the committed state.
fn read_rows(s: &Session, table: &str, hash: u32) -> Vec<bool> {
    nfs_services::messages::rows(s.listener.persistent.as_deref().unwrap().tables(), table)
        .unwrap()
        .into_iter()
        .filter(|row| row.hash == hash)
        .map(|row| row.read)
        .collect()
}

/// Synced bools 2.2: a gate's `In1` is the MessageRead of a sender on one
/// manager, so the same hash read on the other (underground) manager's
/// table opens nothing; its `In2` is the objective's IsActive, so the gate
/// closes when the objective completes although the read stays stored.
#[tokio::test]
async fn a_gate_reads_only_its_own_managers_table_and_closes_with_its_objective() {
    let mut s = session().await;
    let underground = crate::messages::Manager::Underground;
    s.adopt(Action::Message {
        hash: INVITE,
        manager: underground,
    })
    .await;
    s.adopt(Action::MessageRead {
        hash: INVITE,
        manager: underground,
        read: true,
    })
    .await;
    assert_eq!(
        read_rows(&s, nfs_services::messages::UNDERGROUND, INVITE),
        [true]
    );
    assert_eq!(
        read_rows(&s, nfs_services::messages::STATIC, INVITE),
        [false]
    );
    assert_eq!(
        committed_values(&s),
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
    // The gate's own manager: both gates open.
    s.adopt(Session::read(INVITE)).await;
    assert_eq!(
        committed_values(&s),
        BTreeMap::from([(GATE, true), (EITHER, true)])
    );
    // The objective completes; the read stays, the gates close.
    s.adopt(Action::Complete {
        objective: OBJECTIVE,
    })
    .await;
    assert_eq!(
        read_rows(&s, nfs_services::messages::STATIC, INVITE),
        [true]
    );
    assert_eq!(
        committed_values(&s),
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
}

/// A committed state adopted without its own synced-bool pass (a story
/// result refused because a newer generation was adopted first, say)
/// reaches the ghost once on the listener's next pass for that generation.
#[tokio::test]
async fn a_commit_made_elsewhere_reaches_the_ghost_once_per_generation() {
    let mut s = session().await;
    let root = s.create();
    s.listener.advance_synced_bools().unwrap();
    s.listener.outbound.sections.clear();
    s.adopt(Session::read(INVITE)).await;
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.updates(root).len(), 1);
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.updates(root).len(), 1);
    // Queue pressure defers the update without losing it.
    s.adopt(Action::Complete {
        objective: OBJECTIVE,
    })
    .await;
    s.listener.outbound.sections.clear();
    s.listener
        .outbound
        .resize_sections(MAX_PENDING, super::super::returning::empty_section());
    s.listener.advance_synced_bools().unwrap();
    assert!(s.updates(root).is_empty());
    assert_eq!(s.bools(root)[&GATE], Some(true));
    s.listener.outbound.sections.clear();
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.updates(root).len(), 1);
    assert_eq!(s.bools(root)[&GATE], Some(false));
}

/// Synced bools 1.3: a gate opened in an earlier session is TRUE in the new
/// session's creation (the initial-value form, MRO field 16), with no
/// update after it.
#[tokio::test]
async fn a_restart_restores_an_open_gate_in_the_creation() {
    let mut s = session().await;
    let root = s.create();
    let (request, committed) = s.commit(Session::read(INVITE)).await;
    s.listener.story_committed(&request, committed).unwrap();
    assert_eq!(s.bools(root)[&GATE], Some(true));
    // A new session on the saved account.
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let (mut listener, participant) = fresh_participant(listener);
    listener.prologue = None;
    listener.logic = None;
    listener.progression = Some(s.progression.clone());
    listener.persistent = Some(Arc::new(
        s.tables
            .view(&s.repository.snapshot(s.account).unwrap())
            .unwrap(),
    ));
    let mut restarted = Session {
        listener,
        participant,
        ..s
    };
    let root = restarted.create();
    assert_eq!(
        restarted.bools(root),
        BTreeMap::from([
            (GATE, Some(true)),
            (EITHER, Some(true)),
            (UNMODELLED, Some(false)),
        ])
    );
    restarted.listener.outbound.sections.clear();
    restarted.listener.advance_synced_bools().unwrap();
    assert!(restarted.updates(root).is_empty());
}

/// Each participant's main ghost follows its own account's commits: a read
/// committed for one participant leaves another participant's ghost alone.
#[tokio::test]
async fn another_participants_main_ghost_is_untouched() {
    let mut s = session().await;
    let root = s.create();
    // A second player on another connection with its own main root.
    let players = &mut s.listener.players;
    let player = players
        .create(
            2,
            0x200000003,
            nfs_world::replication::players::Request {
                name: b"Other".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let other = players.join(2, 0x200000003, player).unwrap().unwrap().id;
    let loaded = s.listener.persistent.clone().unwrap();
    let restored = s
        .progression
        .catalog
        .restore(&loaded, s.progression.settings)
        .unwrap();
    let scene = players.objects().scene(909).unwrap();
    let creation = s
        .progression
        .construction
        .build(
            Branch::Main,
            restored.branch(Branch::Main),
            other,
            scene,
            |_, _| {
                Some(crate::progression::entities::SceneEndpoint {
                    ghost: scene,
                    selector: 1,
                })
            },
        )
        .unwrap();
    players
        .spawn_entities(vec![creation], s.progression.construction.content())
        .unwrap();
    let other_root = main_root(players, &s.progression, other).unwrap();
    assert_ne!(other_root, root);
    let before = bools_of(players, other_root);
    s.listener.outbound.sections.clear();
    let (request, committed) = s.commit(Session::read(INVITE)).await;
    s.listener.story_committed(&request, committed).unwrap();
    s.listener.advance_synced_bools().unwrap();
    assert_eq!(s.bools(root)[&GATE], Some(true));
    assert_eq!(bools_of(&s.listener.players, other_root), before);
    assert!(s.updates(other_root).is_empty());
    assert_eq!(s.updates(root).len(), 1);
}

/// The garage composite's gate is the committed value of its synced
/// `Enabled` field (build01 `#6 syncedand`, field 150 installed): the boot
/// garage entry selects the composite exactly when the creation carries
/// that field TRUE, here after the invitation was read in an earlier
/// session.
#[tokio::test]
async fn the_boot_entry_selects_the_composite_from_its_synced_field() {
    let (_, sequence, _, _) = crate::sequence_content::authored::tests::fixture();
    let attach = |s: &mut Session| {
        let messages = crate::messages::Content {
            out_driving: vec![nfs_content::messages::out_driving::OutDriving {
                objective: OBJECTIVE,
                seconds: 30.,
                hash: INVITE,
                manager: 3,
            }],
            ..fixture::messages()
        };
        let parent = s
            .progression
            .construction
            .blueprint(Branch::Main)
            .unwrap()
            .asset();
        let composite = crate::prologue::composite::Content::for_test(
            nfs_content::prologue::composite::Composite {
                objective: OBJECTIVE,
                sequence: nfs_content::prologue::movies::Sequence {
                    blueprint: "test".into(),
                    reference: nfs_content::scoring::events::Identity {
                        asset: "test".into(),
                        index: 1,
                        instances: vec![],
                    },
                    state: (7, 2),
                },
                completion: nfs_world::scoring::event_sync::Binding {
                    entity: 64,
                    event: 21_758_796,
                    node: 0,
                },
                enabled: Some(fixture::node(GATE)),
            },
            sequence.clone(),
            parent,
        );
        let attached = crate::progression::Content::from_json(&fixture::gated())
            .unwrap()
            .with_messages(messages)
            .with_garage_composite(composite)
            .unwrap();
        s.progression = Arc::new(attached);
        s.listener.progression = Some(s.progression.clone());
    };
    let mut s = session().await;
    attach(&mut s);
    s.create();
    assert!(!s.listener.participants.composite_selected(s.participant));
    let (request, committed) = s.commit(Session::read(INVITE)).await;
    s.listener.story_committed(&request, committed).unwrap();
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let (mut listener, participant) = fresh_participant(listener);
    listener.prologue = None;
    listener.logic = None;
    listener.persistent = Some(Arc::new(
        s.tables
            .view(&s.repository.snapshot(s.account).unwrap())
            .unwrap(),
    ));
    let mut restarted = Session {
        listener,
        participant,
        ..s
    };
    attach(&mut restarted);
    let root = restarted.create();
    assert_eq!(restarted.bools(root)[&GATE], Some(true));
    assert!(
        restarted
            .listener
            .participants
            .composite_selected(restarted.participant)
    );
}

/// Attach a constructed garage composite (objective 30, `Enabled` the gate
/// field, completion entity 64 / event 21758796 on the main root) whose
/// sequence is `sequence` and whose Composite State is `state`.
fn attach_composite(
    s: &mut Session,
    sequence: crate::sequence_content::authored::Authored,
    state: (u32, usize),
) {
    let messages = crate::messages::Content {
        out_driving: vec![nfs_content::messages::out_driving::OutDriving {
            objective: OBJECTIVE,
            seconds: 30.,
            hash: INVITE,
            manager: 3,
        }],
        ..fixture::messages()
    };
    let parent = s
        .progression
        .construction
        .blueprint(Branch::Main)
        .unwrap()
        .asset();
    let composite = crate::prologue::composite::Content::for_test(
        nfs_content::prologue::composite::Composite {
            objective: OBJECTIVE,
            sequence: nfs_content::prologue::movies::Sequence {
                blueprint: "test/garage".into(),
                reference: nfs_content::scoring::events::Identity {
                    asset: "test/garage".into(),
                    index: 1,
                    instances: vec![],
                },
                state,
            },
            completion: nfs_world::scoring::event_sync::Binding {
                entity: 64,
                event: 21_758_796,
                node: 0,
            },
            enabled: Some(fixture::node(GATE)),
        },
        sequence,
        parent,
    );
    s.progression = Arc::new(
        crate::progression::Content::from_json(&fixture::gated())
            .unwrap()
            .with_messages(messages)
            .with_garage_composite(composite)
            .unwrap(),
    );
    s.listener.progression = Some(s.progression.clone());
}

/// A root of the prologue fixture's parent asset (30/8/0) for
/// `participant`: the constructed opening sequence binds its channel there.
fn opening_parent(listener: &mut PlayerListener, participant: u16) {
    use replication::entity::{self, creation};
    let parent = creation::Asset {
        bundle: 30,
        type_id: 8,
        local_index: 0,
    };
    let content = creation::Content::new(
        vec![creation::Catalog::new(30, &[(8, 1), (9, 1)]).unwrap()],
        vec![(
            parent,
            entity::Profile::new(&[entity::Kind::Root, entity::Kind::Rpc]).unwrap(),
        )],
    )
    .unwrap();
    let serial = nfs_protocol::world::rpc::Serial::new(1).unwrap();
    listener
        .players
        .spawn_entities(
            vec![creation::Creation {
                prefix: creation::Prefix {
                    parent: None,
                    blueprint: 1,
                    sub_id: 1,
                    owner: None,
                    asset: parent,
                },
                body: entity::Body {
                    initial: Some(vec![
                        Field::Root {
                            value: 1,
                            rpc: entity::Rpc {
                                selector: 0,
                                serial,
                            },
                            reference: participant,
                        },
                        Field::Rpc(entity::Rpc {
                            selector: 1,
                            serial,
                        }),
                    ]),
                    updates: vec![Some(FieldUpdate::Noop); 2],
                },
            }],
            &content,
        )
        .unwrap();
}

/// The participant's state calls among `rpcs`, as (selector, call).
fn state_calls(rpcs: &[HostRpc], participant: u16) -> Vec<(u16, nfs_world::participants::Call)> {
    rpcs.iter()
        .filter_map(|r| match r {
            HostRpc::Participant(n) if n.participant == participant => {
                Some((n.endpoint.selector, n.call))
            }
            _ => None,
        })
        .collect()
}

fn reached(ghost: u16, entity: u32, event: u32, player: u8) -> nfs_world::bits::BitWriter {
    nfs_world::logic::Message::Reached {
        event,
        target: nfs_world::logic::EntityRef { ghost, entity },
        player,
    }
    .encode()
    .unwrap()
}

/// The listener-level garage composite (E1288 research round 4, build01
/// composite appendix 57 review, precondition 3), driven by frames as the
/// live connection is: with the synced `Enabled` TRUE in the creation the
/// boot load selects the composite; the waiting sequence's completion
/// holds Composite State (`89 m1, 88 m0` in one entry that replaces the
/// waiting ghost with the composite sequence); the composite sequence's
/// native completion leaves it (`88 m1, 85 m0, 85 m1, 86 m0`, the garage
/// logic entry after them); the client's EventSync on the main root (entity
/// 64, event 21758796) then queues exactly one completion of the objective,
/// and a second EventSync finds no composite and is refused.
#[tokio::test]
async fn a_selected_garage_composite_holds_composite_state_and_completes_once() {
    use crate::net::players::prologue::tests::{drain, native_completion, send};
    use nfs_world::participants::{Call, Stage};
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let opening = listener.prologue.as_ref().unwrap().opening.clone();
    let logic = listener.logic.clone();
    let (mut listener, participant) = fresh_participant(listener);
    opening_parent(&mut listener, participant);
    let mut s = session_with(listener, participant).await;
    attach_composite(&mut s, opening, (909, 89));
    // The invitation was read before this session: the gate is open.
    s.adopt(Session::read(INVITE)).await;
    // The ordinary garage presentation spawns at the boot entry, as in
    // production, so its entry can follow the hold.
    s.listener.logic = logic;
    let root = s.create();
    assert_eq!(s.bools(root)[&GATE], Some(true));
    assert!(s.listener.participants.composite_selected(participant));
    assert_eq!(
        s.listener.participants.stage(participant),
        Some(Stage::LoadingGarage)
    );
    let listener = &mut s.listener;
    let mut sequences = listener.sequences.take().unwrap();
    PlayerListener::start_sequences(
        &mut listener.players,
        &listener.participants,
        Some(&mut sequences),
        listener.persona,
    )
    .unwrap();
    let waiting = sequences.ghost(participant).unwrap();
    listener.world_ms += 300_000;
    assert_eq!(sequences.poll(listener.world_ms, 1).unwrap().len(), 1);
    listener.sequences = Some(sequences);
    drain(listener);
    // The waiting sequence's completion: Composite State is held.
    let waited = native_completion(Completed {
        sequence: waiting,
        participant,
    });
    assert!(send(listener, 0, 47, waited.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::GarageComposite)
    );
    let entries: Vec<_> = listener.outbound.entries.iter().cloned().collect();
    let [(section, rpcs)] = entries.as_slice() else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(
        state_calls(rpcs, participant),
        [(89, Call::Leave), (88, Call::Enter)]
    );
    assert_eq!(section.deleted, [waiting]);
    let sequence = listener.garage_composites[&participant].ghost();
    assert!(section.records.iter().any(|r| r.id == sequence));
    assert!(listener.players.objects().get(waiting).is_none());
    // A repeated waiting completion starts nothing again.
    drain(listener);
    send(listener, 1, 47, waited.span());
    assert!(listener.outbound.entries.is_empty());
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::GarageComposite)
    );
    // The composite's stop signal, then the client's native completion.
    let slot = listener
        .players
        .local_slot(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    let stop = reached(sequence, 1, 37, slot);
    assert!(send(listener, 2, 82, stop.span()));
    assert!(
        listener
            .outbound
            .rpcs
            .iter()
            .any(|r| matches!(r, HostRpc::SequenceStop(s) if s.sequence == sequence))
    );
    drain(listener);
    let ack = native_completion(Completed {
        sequence,
        participant,
    });
    assert!(send(listener, 3, 47, ack.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::Customization)
    );
    assert!(listener.players.objects().get(sequence).is_none());
    let sent: Vec<HostRpc> = listener
        .outbound
        .rpcs
        .iter()
        .copied()
        .chain(
            listener
                .outbound
                .entries
                .iter()
                .flat_map(|(_, rpcs)| rpcs.iter().copied()),
        )
        .collect();
    assert_eq!(
        state_calls(&sent, participant),
        [
            (88, Call::Leave),
            (85, Call::Enter),
            (85, Call::Leave),
            (86, Call::Enter),
        ]
    );
    // The ordinary garage logic entry follows the Composite leave.
    let entered = sent
        .iter()
        .position(|r| matches!(r, HostRpc::Participant(n) if n.endpoint.selector == 86))
        .unwrap();
    assert!(
        sent[entered..]
            .iter()
            .any(|r| matches!(r, HostRpc::Event(_)))
    );
    assert!(listener.story_pending.is_empty());
    // The client's completion EventSync on the main root: one completion.
    drain(listener);
    let world_ms = listener.world_ms;
    let wrong_driver = reached(root, 64, 21_758_796, slot ^ 1);
    let (_, warnings) = crate::net::players::test_wire::warnings(|| {
        send(listener, 4, 82, wrong_driver.span());
        listener.advance_garage_composites(world_ms).unwrap();
    });
    assert!(warnings.contains("garage composite completion signal refused"));
    assert!(listener.story_pending.is_empty());
    let completion = reached(root, 64, 21_758_796, slot);
    assert!(send(listener, 5, 82, completion.span()));
    listener.advance_garage_composites(world_ms).unwrap();
    let queued: Vec<_> = listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    assert_eq!(
        queued,
        [Action::Complete {
            objective: OBJECTIVE
        }]
    );
    assert!(listener.garage_composites.is_empty());
    // A second EventSync finds no composite: refused, nothing queued.
    let (_, warnings) = crate::net::players::test_wire::warnings(|| {
        send(listener, 6, 82, completion.span());
        listener.advance_garage_composites(world_ms).unwrap();
    });
    assert!(
        warnings.contains("garage composite completion signal refused"),
        "{warnings}"
    );
    assert_eq!(listener.story_pending.len(), 1);
}

/// Two chapters' garage composites on one listener (#409 round 37: build01
/// field 150, build02 field 169; `garage-dual-registration.log`), attached
/// with the closed chapter first: the boot load selects the open chapter
/// (index 1), the waiting sequence's completion starts that chapter's
/// composite, not the first attached, and only that chapter's completion
/// EventSync queues its objective.
// Spec: STY-GVD-001 (partly: the hold starts the chapter selected at the garage entry)
#[tokio::test]
async fn the_hold_starts_the_composite_of_the_chapter_selected_at_the_entry() {
    use crate::net::players::garage_composite::tests::{SECOND, SECOND_GATE, two_chapters};
    use crate::net::players::prologue::tests::{drain, native_completion, send};
    use nfs_world::participants::Stage;
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let opening = listener.prologue.as_ref().unwrap().opening.clone();
    let logic = listener.logic.clone();
    let (mut listener, participant) = fresh_participant(listener);
    opening_parent(&mut listener, participant);
    let mut s = session_with(listener, participant).await;
    let parent = s
        .progression
        .construction
        .blueprint(Branch::Main)
        .unwrap()
        .asset();
    let chapter = |objective, entity, gate| {
        crate::prologue::composite::Content::for_test(
            nfs_content::prologue::composite::Composite {
                objective,
                sequence: nfs_content::prologue::movies::Sequence {
                    blueprint: "test/garage".into(),
                    reference: nfs_content::scoring::events::Identity {
                        asset: "test/garage".into(),
                        index: 1,
                        instances: vec![],
                    },
                    state: (909, 89),
                },
                completion: nfs_world::scoring::event_sync::Binding {
                    entity,
                    event: 21_758_796,
                    node: 0,
                },
                enabled: Some(fixture::node(gate)),
            },
            opening.clone(),
            parent,
        )
    };
    s.progression = Arc::new(
        two_chapters()
            .with_garage_composite(chapter(SECOND, 71, SECOND_GATE))
            .unwrap()
            .with_garage_composite(chapter(OBJECTIVE, 64, GATE))
            .unwrap(),
    );
    s.listener.progression = Some(s.progression.clone());
    s.adopt(Session::read(INVITE)).await;
    s.listener.logic = logic;
    let root = s.create();
    assert_eq!(s.bools(root)[&GATE], Some(true));
    assert_eq!(s.bools(root)[&SECOND_GATE], Some(false));
    assert_eq!(
        s.listener.participants.selected_composite(participant),
        Some(1)
    );
    let progression = s.progression.clone();
    let listener = &mut s.listener;
    let mut sequences = listener.sequences.take().unwrap();
    PlayerListener::start_sequences(
        &mut listener.players,
        &listener.participants,
        Some(&mut sequences),
        listener.persona,
    )
    .unwrap();
    let waiting = sequences.ghost(participant).unwrap();
    listener.world_ms += 300_000;
    assert_eq!(sequences.poll(listener.world_ms, 1).unwrap().len(), 1);
    listener.sequences = Some(sequences);
    drain(listener);
    let waited = native_completion(Completed {
        sequence: waiting,
        participant,
    });
    assert!(send(listener, 0, 47, waited.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::GarageComposite)
    );
    // The held composite is the selected chapter's, not the first attached.
    let active = &listener.garage_composites[&participant];
    assert!(active.is_of(&progression.garage_composites[1].0));
    assert!(!active.is_of(&progression.garage_composites[0].0));
    let sequence = active.ghost();
    let slot = listener
        .players
        .local_slot(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    assert!(send(listener, 1, 82, reached(sequence, 1, 37, slot).span()));
    drain(listener);
    let ack = native_completion(Completed {
        sequence,
        participant,
    });
    assert!(send(listener, 2, 47, ack.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::Customization)
    );
    drain(listener);
    let world_ms = listener.world_ms;
    // The other chapter's completion (entity 71) queues nothing.
    let (_, warnings) = crate::net::players::test_wire::warnings(|| {
        send(listener, 3, 82, reached(root, 71, 21_758_796, slot).span());
        listener.advance_garage_composites(world_ms).unwrap();
    });
    assert!(listener.story_pending.is_empty(), "{warnings}");
    assert!(send(
        listener,
        4,
        82,
        reached(root, 64, 21_758_796, slot).span()
    ));
    listener.advance_garage_composites(world_ms).unwrap();
    let queued: Vec<_> = listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    assert_eq!(
        queued,
        [Action::Complete {
            objective: OBJECTIVE
        }]
    );
    assert!(listener.garage_composites.is_empty());
}

// Executes: STY-SYN-001
// Spec: STY-SYN-001
#[test]
fn executes_sty_syn_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/synced-switches.feature"
        )),
        "STY-SYN-001",
        &[
            "Given a story condition requires a read invitation and an active objective, and the driver has the objective but has not read the invitation",
            "When the driver reads the invitation and the server saves that change",
            "Then the server tells the game once that the condition is now true, even if it processes the same saved change again",
            "When the driver completes the objective and the server saves that change",
            "Then the server tells the game that the condition is now false",
        ],
        || {
            a_read_commit_sends_true_once_in_one_bool_only_update();
            the_gate_objective_completion_commits_false();
        },
    );
}

// Executes: STY-SYN-002
// Spec: STY-SYN-002
#[test]
fn executes_sty_syn_002() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/synced-switches.feature"
        )),
        "STY-SYN-002",
        &[
            "Given the driver’s save records the invitation as read and the required objective as active",
            "When the server starts a new world session for that driver",
            "Then the initial story state sent to the game already shows that condition as true",
            "Then the next update does not announce it again",
        ],
        a_restart_restores_an_open_gate_in_the_creation,
    );
}

// Executes: STY-CMP-001
// Spec: STY-CMP-001
#[test]
fn executes_sty_cmp_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/chapter-end-garage-video.feature"
        )),
        "STY-CMP-001",
        &[
            "Given the driver’s save shows the chapter-end invitation has been read and its objective is active",
            "When the driver enters the garage",
            "Then the server starts the chapter-end video and keeps the driver in the video until their game reports that playback has finished",
            "When that driver’s game reports the chapter-end objective complete after the video",
            "Then the server queues one completion for the objective",
            "Then a report for another player or a repeated completion cannot queue another",
        ],
        || {
            the_boot_entry_selects_the_composite_from_its_synced_field();
            a_selected_garage_composite_holds_composite_state_and_completes_once();
        },
    );
}

// Executes: PHO-LIC-002
// Spec: PHO-LIC-002
#[test]
fn executes_pho_lic_002() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/phone/licence-messages.feature"
        )),
        "PHO-LIC-002",
        &[
            "Given the driver has completed the intro objective for the pre-order message and has not received it",
            "When that driver’s game reports the pre-order licence during the intro",
            "Then the server saves one unread parts-claim message in the Underground inbox",
            "Then it tells the game that a new Underground message has arrived",
            "Then repeating the licence report cannot produce a second message",
        ],
        || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(verify_preorder_licence())
        },
    );
}
async fn verify_preorder_licence() {
    use crate::messages::{Licensed, Manager};
    use nfs_content::messages::{Catalog, Message};
    let mut s = session().await;
    s.create();
    let mut messages = fixture::messages();
    const PREORDER: u32 = 985_423_157;
    const REPORT: u32 = 23_126_408;
    messages.catalog = Catalog::new(
        3,
        [
            (INVITE, 10, "fixture/invite"),
            (OTHER, 11, "fixture/other"),
            (PREORDER, 205, "preorderclaimparts"),
        ]
        .into_iter()
        .map(|(hash, flat, name)| {
            (
                (name.to_owned(), 0),
                Message {
                    name: name.to_owned(),
                    hash,
                    flat,
                    persisted: true,
                },
            )
        })
        .collect(),
    )
    .unwrap();
    messages.licensed.push(Licensed {
        accept: REPORT,
        objective: 20,
        hash: PREORDER,
        manager: Manager::Underground,
    });
    s.progression = Arc::new(s.progression.as_ref().clone().with_messages(messages));
    s.listener.progression = Some(s.progression.clone());
    let owner = s.participant;
    let asset = s
        .progression
        .construction
        .blueprint(crate::progression::Branch::Intro)
        .unwrap()
        .asset();
    let ghost=s.listener.players.objects().iter().find_map(|(id, o)| match &o.initial {
        replication::Initial::Entity { prefix,fields } if prefix.asset==asset && matches!(fields.first(), Some(Field::Root { reference,.. }) if *reference==owner) => Some(id),
        _=>None,
    }).unwrap();
    let report = nfs_world::logic::Message::Reached {
        target: nfs_world::logic::EntityRef { ghost, entity: 1 },
        event: REPORT,
        player: 0,
    };
    let mut seen = BTreeSet::new();
    let mut pending = std::collections::VecDeque::new();
    assert!(read_rows(&s, "UgStaticMessages", PREORDER).is_empty());
    assert!(
        s.listener
            .licence_report(&mut seen, &s.listener.players, &mut pending, &report)
            .unwrap()
    );
    assert_eq!(seen, BTreeSet::from([owner]));
    let request = pending.pop_front().unwrap();
    assert_eq!(request.participant, owner);
    assert_eq!(
        request.action,
        Action::Message {
            hash: PREORDER,
            manager: Manager::Underground
        }
    );
    s.clock += 1;
    let committed = s
        .profile
        .story_for_test(&request, Timestamp(s.clock))
        .await
        .unwrap();
    s.listener.outbound.rpcs.clear();
    s.listener.story_committed(&request, committed).unwrap();
    assert_eq!(read_rows(&s, "UgStaticMessages", PREORDER), [false]);
    assert!(read_rows(&s, "StaticMessage", PREORDER).is_empty());
    let messages = s.progression.messages.as_ref().unwrap();
    let endpoint = s
        .listener
        .players
        .objects()
        .scene_endpoint(messages.managers.scene_key, messages.managers.underground)
        .unwrap();
    assert!(s.listener.outbound.rpcs.iter().any(|rpc| matches!(rpc,HostRpc::GameMode(call) if (call.target,call.selector)==endpoint && call.method==2 && matches!(call.arguments,nfs_world::game_mode::Arguments::Message { flat:205,.. }))));
    assert!(
        s.listener
            .licence_report(&mut seen, &s.listener.players, &mut pending, &report)
            .unwrap()
    );
    assert!(pending.is_empty());
}

/// The same two chapters as above: while the selected chapter's video is
/// held, the saved state changes so that the other chapter is enabled. The
/// held video stays the selected chapter's through its end, acknowledgement
/// and completion, and only that chapter's completion EventSync queues its
/// objective (DRAFT STY-GVD-001; the world model keeps the selection inside a
/// load, `nfs_world` participants tests).
// Spec: STY-GVD-001
#[tokio::test]
async fn the_held_chapter_video_survives_a_saved_state_change_until_its_own_completion() {
    use crate::net::players::garage_composite::tests::{SECOND, SECOND_GATE, two_chapters};
    use crate::net::players::prologue::tests::{drain, native_completion, send};
    use nfs_world::participants::Stage;
    let (listener, _, _) = crate::net::players::prologue::tests::setup();
    let opening = listener.prologue.as_ref().unwrap().opening.clone();
    let logic = listener.logic.clone();
    let (mut listener, participant) = fresh_participant(listener);
    opening_parent(&mut listener, participant);
    let mut s = session_with(listener, participant).await;
    let parent = s
        .progression
        .construction
        .blueprint(Branch::Main)
        .unwrap()
        .asset();
    let chapter = |objective, entity, gate| {
        crate::prologue::composite::Content::for_test(
            nfs_content::prologue::composite::Composite {
                objective,
                sequence: nfs_content::prologue::movies::Sequence {
                    blueprint: "test/garage".into(),
                    reference: nfs_content::scoring::events::Identity {
                        asset: "test/garage".into(),
                        index: 1,
                        instances: vec![],
                    },
                    state: (909, 89),
                },
                completion: nfs_world::scoring::event_sync::Binding {
                    entity,
                    event: 21_758_796,
                    node: 0,
                },
                enabled: Some(fixture::node(gate)),
            },
            opening.clone(),
            parent,
        )
    };
    s.progression = Arc::new(
        two_chapters()
            .with_garage_composite(chapter(SECOND, 71, SECOND_GATE))
            .unwrap()
            .with_garage_composite(chapter(OBJECTIVE, 64, GATE))
            .unwrap(),
    );
    s.listener.progression = Some(s.progression.clone());
    s.adopt(Session::read(INVITE)).await;
    s.listener.logic = logic;
    let root = s.create();
    assert_eq!(s.bools(root)[&GATE], Some(true));
    assert_eq!(s.bools(root)[&SECOND_GATE], Some(false));
    assert_eq!(
        s.listener.participants.selected_composite(participant),
        Some(1)
    );
    let progression = s.progression.clone();
    let listener = &mut s.listener;
    let mut sequences = listener.sequences.take().unwrap();
    PlayerListener::start_sequences(
        &mut listener.players,
        &listener.participants,
        Some(&mut sequences),
        listener.persona,
    )
    .unwrap();
    let waiting = sequences.ghost(participant).unwrap();
    listener.world_ms += 300_000;
    assert_eq!(sequences.poll(listener.world_ms, 1).unwrap().len(), 1);
    listener.sequences = Some(sequences);
    drain(listener);
    let waited = native_completion(Completed {
        sequence: waiting,
        participant,
    });
    assert!(send(listener, 0, 47, waited.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::GarageComposite)
    );
    // The held composite is the selected chapter's, not the first attached.
    let active = &listener.garage_composites[&participant];
    assert!(active.is_of(&progression.garage_composites[1].0));
    assert!(!active.is_of(&progression.garage_composites[0].0));
    let sequence = active.ghost();
    // The saved state changes during the video: the other chapter becomes
    // the enabled one, as the active invitations' sync records it for the
    // next garage entry (`set_composite_chapter`). The held video stays
    // this chapter's, on the same sequence.
    listener
        .participants
        .set_composite_chapter(participant, Some(0));
    let changed_ms = listener.world_ms;
    listener.advance_garage_composites(changed_ms).unwrap();
    let held = &listener.garage_composites[&participant];
    assert!(held.is_of(&progression.garage_composites[1].0));
    assert!(!held.is_of(&progression.garage_composites[0].0));
    assert_eq!(held.ghost(), sequence);
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::GarageComposite)
    );
    let slot = listener
        .players
        .local_slot(HOST_SELECTOR as u8, listener.persona, participant)
        .unwrap();
    assert!(send(listener, 1, 82, reached(sequence, 1, 37, slot).span()));
    drain(listener);
    let ack = native_completion(Completed {
        sequence,
        participant,
    });
    assert!(send(listener, 2, 47, ack.span()));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::Customization)
    );
    drain(listener);
    let world_ms = listener.world_ms;
    // The other chapter's completion (entity 71) queues nothing.
    let (_, warnings) = crate::net::players::test_wire::warnings(|| {
        send(listener, 3, 82, reached(root, 71, 21_758_796, slot).span());
        listener.advance_garage_composites(world_ms).unwrap();
    });
    assert!(listener.story_pending.is_empty(), "{warnings}");
    assert!(send(
        listener,
        4,
        82,
        reached(root, 64, 21_758_796, slot).span()
    ));
    listener.advance_garage_composites(world_ms).unwrap();
    let queued: Vec<_> = listener
        .story_pending
        .iter()
        .map(|r| r.action.clone())
        .collect();
    assert_eq!(
        queued,
        [Action::Complete {
            objective: OBJECTIVE
        }]
    );
    assert!(listener.garage_composites.is_empty());
}

// Executes: STY-GVD-001
// Spec: STY-GVD-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_gvd_001() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/story/garage-videos-of-both-chapters.feature"
        )),
        "STY-GVD-001",
        &[
            "Given the server has prepared the Build 01 and the Build 02 garage videos together",
            "Given the driver's save shows one chapter's garage invitation read and that chapter's video objective active",
            "When the driver enters the garage",
            "Then the server holds that chapter's video, not the other chapter's",
            "Then it keeps that chapter's video until the video completes, even if the saved state changes during the video",
            "Then only that chapter's completion signal, sent by the driver's game after the video, queues that chapter's objective",
        ],
        || {
            assert!(
                nfs_content::installed_fixture::game_dir().is_some(),
                "requires AFTERHOURS_GAME_DIR"
            );
            // The installed build01 and build02 videos attach together, each
            // with its own `Enabled` field (150, 169), completion and end.
            crate::prologue::composite::tests::installed_build01_and_build02_garage_composites_attach_together();
            // Both stay attached; the enabled chapter is the one selected.
            crate::net::players::garage_composite::tests::both_chapters_attach_and_the_enabled_one_is_selected();
            // The read invitation and active objective select that chapter
            // at the entry; the hold plays it, not the first attached, and
            // only its completion queues its objective.
            the_hold_starts_the_composite_of_the_chapter_selected_at_the_entry();
            // A saved-state change during the video keeps the held chapter.
            the_held_chapter_video_survives_a_saved_state_change_until_its_own_completion();
        },
    );
}

/// Build 03 after invitation 309 (r37 build03-map-official.json, the
/// official main progression ghost): the constructed account with the
/// combined objective active and the 309 analogue stored unread; fields
/// [`GATE`] (177), [`TOUGE`] (179) and [`SPRINT`] (180).
mod race_legs {
    use super::*;
    use crate::progression::synced_bools::tests::{SPRINT, TOUGE};

    pub(super) async fn session() -> (Session, u16) {
        let (listener, _, _) = crate::net::players::prologue::tests::setup();
        let (listener, participant) = fresh_participant(listener);
        let mut s = session_on(listener, participant, &fixture::race_legs()).await;
        let root = s.create();
        (s, root)
    }

    /// The changed fields of each queued update of `root`.
    pub(super) fn changes(s: &Session, root: u16) -> Vec<Vec<(usize, bool)>> {
        s.updates(root)
            .into_iter()
            .map(|fields| {
                fields
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, f)| match f {
                        Some(FieldUpdate::BoolProperty(Some(v))) => Some((i, v)),
                        None => None,
                        other => panic!("field {i}: {other:?}"),
                    })
                    .collect()
            })
            .collect()
    }

    /// The three Build 03 fields of `root`'s current values.
    pub(super) fn flags(s: &Session, root: u16) -> [Option<bool>; 3] {
        let bools = s.bools(root);
        [GATE, TOUGE, SPRINT].map(|f| bools[&f])
    }

    /// A race result committed elsewhere: the legs' saved integers, adopted
    /// and passed to the ghost.
    pub(super) fn save_legs(s: &mut Session, touge: Option<i32>, sprint: Option<i32>) {
        let mut snapshot = s.repository.snapshot(s.account).unwrap();
        let op = fixture::save_legs(&mut snapshot, touge, sprint);
        s.clock += 1;
        s.repository
            .apply(
                s.account,
                &nfs_storage::Batch {
                    id: 7_000_000 + s.clock,
                    expected_generation: snapshot.generation,
                    ops: vec![op],
                },
                Timestamp(s.clock),
            )
            .unwrap();
        s.listener.persistent = Some(Arc::new(
            s.tables
                .view(&s.repository.snapshot(s.account).unwrap())
                .unwrap(),
        ));
        s.listener.advance_synced_bools().unwrap();
    }

    pub(super) async fn read_309(s: &mut Session) {
        let (request, committed) = s.commit(Session::read(INVITE)).await;
        s.listener.story_committed(&request, committed).unwrap();
    }

    /// 164 ms after the 309 read the official host turns on 177, 179 and
    /// 180 in one Bool-only update.
    #[tokio::test]
    pub(super) async fn reading_309_turns_on_the_build03_and_both_race_flags() {
        let (mut s, root) = session().await;
        assert_eq!(flags(&s, root), [Some(false); 3]);
        s.listener.outbound.sections.clear();
        read_309(&mut s).await;
        assert_eq!(
            changes(&s, root),
            [vec![(GATE, true), (TOUGE, true), (SPRINT, true)]]
        );
        s.listener.advance_synced_bools().unwrap();
        assert_eq!(changes(&s, root).len(), 1);
    }

    /// A won leg turns off only its own flag (official: Sprint 037 first,
    /// 180 off in its result packet, then 179 with Touge 010); the
    /// combined objective's completion then turns off 177.
    pub(super) async fn winning_each_race_then_completing(sprint_first: bool) {
        let (mut s, root) = session().await;
        read_309(&mut s).await;
        s.listener.outbound.sections.clear();
        let (first, second) = if sprint_first {
            ((None, Some(1)), SPRINT)
        } else {
            ((Some(1), None), TOUGE)
        };
        save_legs(&mut s, first.0, first.1);
        assert_eq!(changes(&s, root), [vec![(second, false)]]);
        let other = if sprint_first { TOUGE } else { SPRINT };
        assert_eq!(s.bools(root)[&other], Some(true));
        assert_eq!(s.bools(root)[&GATE], Some(true));
        s.listener.outbound.sections.clear();
        save_legs(&mut s, Some(1), Some(1));
        assert_eq!(changes(&s, root), [vec![(other, false)]]);
        assert_eq!(flags(&s, root), [Some(true), Some(false), Some(false)]);
        s.listener.outbound.sections.clear();
        let (request, committed) = s
            .commit(Action::Complete {
                objective: OBJECTIVE,
            })
            .await;
        s.listener.story_committed(&request, committed).unwrap();
        assert_eq!(changes(&s, root), [vec![(GATE, false)]]);
        assert_eq!(flags(&s, root), [Some(false); 3]);
    }

    #[tokio::test]
    async fn winning_sprint_037_then_touge_010_follows_the_official_order() {
        winning_each_race_then_completing(true).await;
    }

    #[tokio::test]
    async fn winning_touge_010_first_turns_off_only_its_flag() {
        winning_each_race_then_completing(false).await;
    }

    /// A new session on the saved account (309 read, Sprint 037 won) carries
    /// the three flags in its creation and announces nothing after it.
    #[tokio::test]
    pub(super) async fn a_new_session_restores_the_race_flags_from_the_save() {
        let (mut s, root) = session().await;
        read_309(&mut s).await;
        save_legs(&mut s, Some(0), Some(1));
        assert_eq!(flags(&s, root), [Some(true), Some(true), Some(false)]);
        let (listener, _, _) = crate::net::players::prologue::tests::setup();
        let (mut listener, participant) = fresh_participant(listener);
        listener.prologue = None;
        listener.logic = None;
        listener.progression = Some(s.progression.clone());
        listener.persistent = Some(Arc::new(
            s.tables
                .view(&s.repository.snapshot(s.account).unwrap())
                .unwrap(),
        ));
        let mut restarted = Session {
            listener,
            participant,
            ..s
        };
        let root = restarted.create();
        assert_eq!(
            flags(&restarted, root),
            [Some(true), Some(true), Some(false)]
        );
        restarted.listener.outbound.sections.clear();
        restarted.listener.advance_synced_bools().unwrap();
        assert!(restarted.updates(root).is_empty());
    }
}

fn build03_race_markers() -> &'static str {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/story/build-03-race-markers.feature"
    ))
}

/// Run an async scenario fixture on its own runtime.
fn block_on(future: impl std::future::Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future);
}

// Executes: STY-B3M-001
// Spec: STY-B3M-001
#[test]
fn executes_sty_b3m_001() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-001",
        &[
            "Given the driver has Amy's combined Sprint 037 and Touge 010 objective active and has not read her invitation to the two races",
            "When the driver reads the invitation and the server saves that change",
            "Then the server tells the game in one update that the Build 03 switch, the Touge 010 switch and the Sprint 037 switch are now true",
        ],
        race_legs::reading_309_turns_on_the_build03_and_both_race_flags,
    );
}

// Executes: STY-B3M-002
// Spec: STY-B3M-002 (partly: the race's saved result is committed directly, not by the race's result report)
#[test]
fn executes_sty_b3m_002() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-002",
        &[
            "Given the driver has read Amy's invitation to the two races and has won neither race",
            "When the driver wins Sprint 037 and the server saves that race's result",
            "Then the server tells the game in one update that only the Sprint 037 switch is now false",
            "Then the Touge 010 switch and the Build 03 switch stay true",
            "Given the driver has read Amy's invitation to the two races and has won neither race",
            "When the driver wins Touge 010 and the server saves that race's result",
            "Then the server tells the game in one update that only the Touge 010 switch is now false",
            "Then the Sprint 037 switch and the Build 03 switch stay true",
        ],
        || {
            block_on(race_legs::winning_each_race_then_completing(true));
            block_on(race_legs::winning_each_race_then_completing(false));
        },
    );
}

// Executes: STY-B3M-003
// Spec: STY-B3M-003
#[test]
fn executes_sty_b3m_003() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-003",
        &[
            "Given the driver has won both races, so only the Build 03 switch is still true",
            "When the combined objective is completed and the server saves that change",
            "Then the server tells the game that the Build 03 switch is now false",
        ],
        || {
            block_on(race_legs::winning_each_race_then_completing(true));
            block_on(race_legs::winning_each_race_then_completing(false));
        },
    );
}

// Executes: STY-B3M-005
// Spec: STY-B3M-005
#[test]
fn executes_sty_b3m_005() {
    crate::feature_steps::example(
        build03_race_markers(),
        "STY-B3M-005",
        &[
            "Given the driver's save records the invitation as read, the combined objective as active and Sprint 037 as won",
            "When the server starts a new world session for that driver",
            "Then the initial story state sent to the game shows the Build 03 and Touge 010 switches as true and the Sprint 037 switch as false",
            "Then the next update does not announce them again",
        ],
        race_legs::a_new_session_restores_the_race_flags_from_the_save,
    );
}
