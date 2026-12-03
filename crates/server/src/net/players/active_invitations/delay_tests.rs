// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A timer Delay objective's expiry on the shared world path: its completion,
//! the next objective's activation and the conditional invitation the
//! session chose leave in one poll (E1026 flow 9: 279,692 and 819,593 ms).

use super::*;
use crate::net::items::story::Invitation;
use nfs_storage::{InventoryRepository, Timestamp};
use nfs_world::participants::HostRpc;
use std::sync::Arc;

const HASH: u32 = 71;
const DELAY_MS: u64 = 10_000;
/// The main Delay objective (active once intro 20 completes).
const DELAY: u64 = 30;
/// The main objective the Delay's completion activates; its result plan
/// chooses one of `HASH..HASH + 2` (flats 10..12).
const NEXT: u64 = 40;
/// The objective whose recorded result the plan reads.
const RESULT: u64 = 20;

/// The combined progression with a second main objective that the Delay's
/// completion activates.
fn chain_json() -> serde_json::Value {
    let mut v = crate::progression::tests::combined();
    add_successor(&mut v, DELAY, NEXT);
    v
}

fn add_successor(v: &mut serde_json::Value, predecessor: u64, successor: u64) {
    v["restoration"]["branches"][0]["objectives"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"id": successor, "active": {"completed": predecessor}}));
    v["entities"]["branches"][0]["roles"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"kind": "objective", "id": successor}));
    v["entities"]["content"]["profiles"][0]["serializers"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("rpc_flags"));
}

fn chain_messages(result_plan: bool) -> crate::messages::Content {
    let mut content = super::tests::messages();
    content.active.clear();
    content.catalog = nfs_content::messages::Catalog::new(
        3,
        (0..3)
            .map(|i| {
                (
                    (format!("constructed/{i}"), 0),
                    nfs_content::messages::Message {
                        name: format!("constructed/{i}"),
                        hash: HASH + i,
                        flat: 10 + i as u16,
                        persisted: true,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    if !result_plan {
        return content;
    }
    content
        .with_result(vec![
            nfs_content::messages::result::Invitation::new(
                NEXT,
                RESULT,
                3,
                [HASH, HASH + 1, HASH + 2],
                123,
                std::time::Duration::from_secs(1),
                std::time::Duration::from_secs(7),
            )
            .unwrap(),
        ])
        .unwrap()
}

struct Chain {
    listener: PlayerListener,
    participant: u16,
    repository: Arc<nfs_storage::MemoryRepository>,
    account: nfs_storage::AccountId,
    tables: Arc<crate::persistent::Catalog>,
    progression: Arc<crate::progression::Content>,
    profile: crate::net::items::Profile,
}

/// A connection on `repository`'s account viewing `loaded` (or the current
/// account), with both progression roots built from that view.
fn connection(
    repository: Arc<nfs_storage::MemoryRepository>,
    account: nfs_storage::AccountId,
    progression: Arc<crate::progression::Content>,
    tables: Arc<crate::persistent::Catalog>,
    loaded: Option<Arc<crate::persistent::Loaded>>,
) -> Chain {
    let (mut listener, participant, _) = super::super::prologue::tests::setup();
    let profile = crate::net::items::Service::new(
        repository.clone(),
        Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap()),
    )
    .with_persistent(tables.clone())
    .bind(account);
    let loaded = loaded
        .unwrap_or_else(|| Arc::new(tables.view(&repository.snapshot(account).unwrap()).unwrap()));
    listener.progression = Some(progression.clone());
    listener.persistent = Some(loaded.clone());
    let restored = progression
        .catalog
        .restore(&loaded, progression.settings)
        .unwrap();
    let scene = listener.players.objects().scene(909).unwrap();
    for branch in [Branch::Intro, Branch::Main] {
        let creation = progression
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
            .spawn_entities(vec![creation], progression.construction.content())
            .unwrap();
    }
    listener.outbound.rpcs.clear();
    listener.outbound.entries.clear();
    listener.outbound.sections.clear();
    Chain {
        listener,
        participant,
        repository,
        account,
        tables,
        progression,
        profile,
    }
}

/// A fresh account with intro 10 completed: completing intro 20 activates
/// the 10 s Delay objective 30, whose completion activates objective 40.
async fn chain(result_plan: bool) -> Chain {
    chain_with_messages(chain_json(), chain_messages(result_plan)).await
}

async fn chain_with_messages(json: serde_json::Value, messages: crate::messages::Content) -> Chain {
    let (repository, account, _) = crate::progression::tests::local();
    let repository = Arc::new(repository);
    let progression = Arc::new(
        crate::progression::Content::from_json(&json)
            .unwrap()
            .with_messages(messages)
            .with_objective_delays(vec![nfs_content::progression::delays::Delay {
                objective: DELAY,
                duration: std::time::Duration::from_millis(DELAY_MS),
            }])
            .unwrap(),
    );
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        let column = match table["name"].as_str().unwrap() {
            "StaticMessage" => "Asset",
            "UgStaticMessages" => "MessageHash",
            _ => continue,
        };
        table["columns"] = serde_json::json!([
            {"name":column,"key":crate::persistent::key(column),"value_type":"int","default":"0"},
            {"name":"Read","key":crate::persistent::key("Read"),"value_type":"int","default":"0"}
        ]);
    }
    let tables = Arc::new(crate::persistent::Catalog::from_json(&definition).unwrap());
    let f = connection(
        repository.clone(),
        account,
        progression.clone(),
        tables.clone(),
        None,
    );
    let request = Request {
        participant: f.participant,
        player_index: 0,
        progression: progression.clone(),
        action: Action::Complete { objective: 10 },
    };
    f.profile
        .story_for_test(&request, Timestamp(9))
        .await
        .unwrap();
    connection(repository, account, progression, tables, None)
}

/// One announced commit on the session: its job's action, the world calls it
/// queued (in order), and the polls that sent its first and its last call.
#[derive(Debug)]
struct Announced {
    action: Action,
    calls: Vec<HostRpc>,
    queued: (usize, usize),
    first_sent: Option<u64>,
    last_sent: Option<u64>,
}

struct Session {
    host: nfs_world::session::Host,
    exchanges: crate::net::items::Exchanges,
    now: u64,
    announced: Vec<Announced>,
    in_flight: Option<Action>,
}
impl Session {
    fn new(f: &Chain) -> Self {
        let (host, clock) = crate::net::players::test_wire::session_with_world(&f.listener);
        Self {
            host,
            exchanges: crate::net::items::Exchanges::new(Some(f.profile.clone()), 7),
            now: clock.max(f.listener.world_ms),
            announced: vec![],
            in_flight: None,
        }
    }
    /// The world loop's order (`net.rs`): a pass either takes a finished
    /// job (polling at the same time, as a worker answers within the tick)
    /// or runs the next 50 ms tick (objective timers, then active
    /// invitations, as `advance_sequences` does) and polls; then advance,
    /// start and `queue_owned`.
    async fn pass(&mut self, f: &mut Chain) {
        let output = if self.exchanges.working() {
            assert!(self.exchanges.completed(&mut f.listener).await);
            self.host.poll(self.now)
        } else {
            self.now += 50;
            f.listener.advance_objective_timers(self.now).unwrap();
            f.listener.advance_active_invitations(self.now).unwrap();
            f.listener.world_ms = self.now;
            self.host.poll(self.now)
        };
        let sent = self.host.rpc_progress().0;
        for a in &mut self.announced {
            if sent > a.queued.0 {
                a.first_sent.get_or_insert(self.now);
            }
            if sent >= a.queued.1 {
                a.last_sent.get_or_insert(self.now);
            }
        }
        assert!(
            self.exchanges
                .advance(&mut self.host, &output.events, self.now)
        );
        let generation = f.listener.persistent.as_ref().unwrap().generation();
        let front = f.listener.story_pending.front().map(|r| r.action.clone());
        let pending = f.listener.story_pending.len();
        self.exchanges
            .start(&mut f.listener, self.now, Timestamp(10));
        // `start` announces a delivered commit, then may take the next job.
        let announced = (f.listener.persistent.as_ref().unwrap().generation() != generation)
            .then(|| self.in_flight.take())
            .flatten();
        if f.listener.story_pending.len() < pending {
            assert!(self.in_flight.is_none());
            self.in_flight = front;
        }
        let calls: Vec<HostRpc> = f.listener.outbound.rpcs.iter().cloned().collect();
        let (s, q) = self.host.rpc_progress();
        crate::net::queue_owned(&mut f.listener, &mut self.host, self.now, 1).unwrap();
        let (s2, q2) = self.host.rpc_progress();
        if let Some(action) = announced {
            self.announced.push(Announced {
                action,
                calls,
                queued: (s + q, s2 + q2),
                first_sent: None,
                last_sent: None,
            });
        }
    }
    async fn until(&mut self, f: &mut Chain, done: impl Fn(&Self) -> bool, limit: usize) {
        for _ in 0..limit {
            if done(self) {
                return;
            }
            self.pass(f).await;
        }
        panic!("not reached in {limit} passes: {:#?}", self.announced);
    }
}

fn is_query(call: &HostRpc, method: u32) -> Option<(u16, u16)> {
    match call {
        HostRpc::Query(q) if q.method == method => Some((q.entity, q.selector)),
        _ => None,
    }
}
/// The flat of an added phone message (`HASH + i` has flat `10 + i`).
fn message_flat(call: &HostRpc) -> Option<u16> {
    match call {
        HostRpc::GameMode(c) if c.method == 2 => match c.arguments {
            nfs_world::game_mode::Arguments::Message { flat, .. } => Some(flat),
            _ => None,
        },
        _ => None,
    }
}
fn held(f: &Chain) -> Vec<u32> {
    held_by(f, Manager::Normal)
}
fn held_by(f: &Chain, manager: Manager) -> Vec<u32> {
    nfs_services::messages::rows(
        &f.repository.snapshot(f.account).unwrap().tables,
        manager.table(),
    )
    .unwrap()
    .into_iter()
    .map(|r| r.hash)
    .collect()
}

/// Complete intro 20 through the session (arming the Delay at its commit's
/// tick), then run until the Delay's own job is announced and sent.
async fn expire(f: &mut Chain, s: &mut Session) -> u64 {
    let request = Request {
        participant: f.participant,
        player_index: 0,
        progression: f.progression.clone(),
        action: Action::Complete { objective: 20 },
    };
    f.listener.story_pending.push_back(request);
    s.until(
        f,
        |s| s.announced.first().is_some_and(|a| a.last_sent.is_some()),
        20,
    )
    .await;
    let (_, commit_tick) = f.listener.story_commit_ms.unwrap();
    s.until(
        f,
        |s| s.announced.get(1).is_some_and(|a| a.last_sent.is_some()),
        260,
    )
    .await;
    commit_tick
}

/// E1026 flow 9: the Delay's expiry sends the next objective's activation
/// call, the invitation and the Delay's completion call in one frame,
/// 10,000 ms after the previous completion's calls (official 9,894 / 9,895
/// from those calls; 10,000 / 10,001 from the host tick before them).
/// One commit holds both; no second invitation job follows.
#[tokio::test]
async fn a_delay_expiry_sends_the_activation_and_its_invitation_in_one_poll() {
    let mut f = chain(true).await;
    // Won, not recommended: the result plan's first tier, chosen at once.
    f.listener
        .active_invitations
        .results
        .insert(RESULT, (1, true));
    let mut s = Session::new(&f);
    let commit_tick = expire(&mut f, &mut s).await;
    // Run on until an invitation has been sent, wherever it is committed.
    s.until(
        &mut f,
        |s| {
            s.announced
                .iter()
                .any(|a| a.last_sent.is_some() && a.calls.iter().any(|c| message_flat(c).is_some()))
        },
        200,
    )
    .await;
    // The one-frame property first: the poll that sends the Delay's
    // completion calls also sends the invitation.
    let polls = |completes: bool| {
        s.announced
            .iter()
            .filter(|a| {
                if completes {
                    a.action.completed_objective() == Some(DELAY)
                } else {
                    a.calls.iter().any(|c| message_flat(c).is_some())
                }
            })
            .map(|a| (a.first_sent, a.last_sent))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        polls(true),
        polls(false),
        "(first, last) polls of the Delay calls vs the invitation"
    );
    let [intro, delay] = s.announced.as_slice() else {
        panic!("{:#?}", s.announced)
    };
    assert_eq!(intro.action, Action::Complete { objective: 20 });
    assert_eq!(
        delay.action,
        Action::CompleteAndInvite {
            objective: DELAY,
            invitations: vec![Invitation {
                objective: NEXT,
                hash: HASH,
                manager: Manager::Normal,
            }],
        }
    );
    // Official order: activation (m0), invitation (m2 on the manager),
    // completion (m2).
    let [activation, invitation, completion] = delay.calls.as_slice() else {
        panic!("{:#?}", delay.calls)
    };
    let (entity, next_selector) = is_query(activation, 0).expect("activation of 40");
    assert_eq!(message_flat(invitation), Some(10));
    assert_eq!(is_query(completion, 2).map(|(e, _)| e), Some(entity));
    assert_ne!(is_query(completion, 2).unwrap().1, next_selector);
    // One poll carries all three.
    assert_eq!(delay.first_sent, delay.last_sent, "{delay:#?}");
    let sent = delay.last_sent.unwrap();
    assert_eq!(intro.first_sent, intro.last_sent);
    assert_eq!(
        sent - intro.last_sent.unwrap(),
        DELAY_MS,
        "from the completion calls"
    );
    // The Delay's job came due at the commit's own tick + 10 s; like every
    // announced commit its calls leave in the next tick's poll.
    assert_eq!(sent - commit_tick, DELAY_MS + 50);
    // No second invitation job, one tier on the account.
    for _ in 0..40 {
        s.pass(&mut f).await;
    }
    assert_eq!(s.announced.len(), 2, "{:#?}", s.announced);
    assert!(f.listener.story_pending.is_empty());
    assert_eq!(held(&f), [HASH]);
}

/// E1026 flow 9, 2 of 2 opening sprints (Obj02, Obj04): a Delay activated by
/// the participant's own event result sent its expiry (activation s84 m0,
/// invitation s106 m2, completion s88 m2) 9,894 / 9,895 ms after the
/// result's completion calls and one host frame before the deletion of the
/// cooldown created with those calls (279,692 vs 279,793 ms; 819,593 vs
/// 819,693 ms). Here the result's calls are queued on tick `end` (the
/// outro's end, with the cooldown's creation) and leave in the next poll;
/// the expiry is committed a tick ahead, announced on 'end + 9,950' and
/// leaves in the poll of 'end + 10,000', the tick that deletes the cooldown
/// and whose own output leaves one poll later.
#[tokio::test]
async fn a_result_delay_expiry_leaves_one_poll_before_its_cooldowns_deletion() {
    const COOLDOWN_MS: u64 = 10_000;
    let mut f = chain(true).await;
    f.listener
        .active_invitations
        .results
        .insert(RESULT, (1, true));
    let mut s = Session::new(&f);
    f.listener.story_pending.push_back(Request {
        participant: f.participant,
        player_index: 0,
        progression: f.progression.clone(),
        action: Action::Complete { objective: 20 },
    });
    // The pass that announces the result.
    s.until(&mut f, |s| !s.announced.is_empty(), 20).await;
    let end = s.now;
    let generation = f.listener.persistent.as_ref().unwrap().generation();
    f.listener
        .objective_timers
        .get_mut(&f.participant)
        .expect("the participant's timers ran before the result")
        .confirm_result(generation, PlayerListener::result_delay_origin(end));
    s.until(
        &mut f,
        |s| s.announced.get(1).is_some_and(|a| a.last_sent.is_some()),
        260,
    )
    .await;
    let [result, delay] = s.announced.as_slice() else {
        panic!("{:#?}", s.announced)
    };
    assert_eq!(result.action, Action::Complete { objective: 20 });
    assert_eq!(result.first_sent, result.last_sent);
    let calls_sent = result.last_sent.unwrap();
    assert_eq!(calls_sent, end + 50, "the poll after the outro's end tick");
    assert_eq!(
        delay.action,
        Action::CompleteAndInvite {
            objective: DELAY,
            invitations: vec![Invitation {
                objective: NEXT,
                hash: HASH,
                manager: Manager::Normal,
            }],
        }
    );
    // Activation, invitation and completion in one poll, as before.
    let [activation, invitation, completion] = delay.calls.as_slice() else {
        panic!("{:#?}", delay.calls)
    };
    assert!(is_query(activation, 0).is_some());
    assert_eq!(message_flat(invitation), Some(10));
    assert!(is_query(completion, 2).is_some());
    assert_eq!(delay.first_sent, delay.last_sent, "{delay:#?}");
    let expiry_sent = delay.last_sent.unwrap();
    // From the completion calls: inside the official 9,894..=10,000 ms
    // with 50 ms to either bound.
    assert_eq!(expiry_sent - calls_sent, 9_950);
    assert!((9_894 + 50..=10_000 - 50).contains(&(expiry_sent - calls_sent)));
    // The cooldown created on `end` is deleted by tick 'end + 10,000'; a
    // tick's output is queued after its own poll and leaves in the next.
    let deletion_tick = end + COOLDOWN_MS;
    let deletion_sent = deletion_tick + 50;
    assert_eq!(expiry_sent, deletion_tick, "the deleting tick's own poll");
    assert_eq!(
        expiry_sent + 50,
        deletion_sent,
        "one poll before the deletion"
    );
    // One commit, one tier, no second job.
    for _ in 0..40 {
        s.pass(&mut f).await;
    }
    assert_eq!(s.announced.len(), 2, "{:#?}", s.announced);
    assert!(f.listener.story_pending.is_empty());
    assert_eq!(held(&f), [HASH]);
}

#[tokio::test]
async fn a_delay_publishes_only_its_new_direct_invitation_between_the_objective_calls() {
    use nfs_content::messages::active::Invitation as Direct;
    const LATER: u64 = 50;
    let mut json = chain_json();
    add_successor(&mut json, NEXT, LATER);
    // The normal manager independently has a result plan for NEXT. With no
    // recorded result, it sends its own default seven seconds after activation.
    let messages = chain_messages(true)
        .with_active(vec![
            Direct {
                objective: NEXT,
                hash: HASH,
                manager: 4,
            },
            Direct {
                objective: NEXT,
                hash: HASH + 1,
                manager: 4,
            },
            Direct {
                objective: LATER,
                hash: HASH + 2,
                manager: 4,
            },
        ])
        .unwrap();
    let initial = chain_with_messages(json, messages).await;
    let before = initial.repository.snapshot(initial.account).unwrap();
    let held_invitation =
        nfs_services::messages::append(&before, Manager::Underground.table(), HASH + 1)
            .unwrap()
            .unwrap();
    initial
        .repository
        .apply(initial.account, &held_invitation, Timestamp(10))
        .unwrap();
    let mut f = connection(
        initial.repository,
        initial.account,
        initial.progression,
        initial.tables,
        None,
    );
    let mut s = Session::new(&f);
    expire(&mut f, &mut s).await;
    let [intro, delay] = s.announced.as_slice() else {
        panic!("{:#?}", s.announced);
    };
    assert_eq!(
        delay.action,
        Action::CompleteAndInvite {
            objective: DELAY,
            invitations: vec![Invitation {
                objective: NEXT,
                hash: HASH,
                manager: Manager::Underground
            }],
        }
    );
    let [activation, addition, completion] = delay.calls.as_slice() else {
        panic!("{:#?}", delay.calls);
    };
    let (entity, next_selector) = is_query(activation, 0).unwrap();
    let (completed_entity, predecessor_selector) = is_query(completion, 2).unwrap();
    assert_eq!(entity, completed_entity);
    assert_ne!(next_selector, predecessor_selector);
    let underground = f.listener.players.objects().scene_endpoint(909, 4).unwrap();
    assert!(matches!(addition, HostRpc::GameMode(c) if (c.target, c.selector) == underground));
    assert_eq!(message_flat(addition), Some(10));
    assert_eq!(delay.first_sent, delay.last_sent);
    let sent = delay.last_sent.unwrap();
    assert_eq!(sent - intro.last_sent.unwrap(), DELAY_MS);
    assert_eq!(held_by(&f, Manager::Underground), [HASH + 1, HASH]);
    assert!(held(&f).is_empty());

    let committed = f.repository.snapshot(f.account).unwrap();
    let replay = Request {
        participant: f.participant,
        player_index: 0,
        progression: f.progression.clone(),
        action: delay.action.clone(),
    };
    let repeated = f
        .profile
        .story_for_test(&replay, Timestamp(11))
        .await
        .unwrap();
    f.listener.story_committed(&replay, repeated).unwrap();
    assert!(f.listener.outbound.rpcs.is_empty());
    assert_eq!(f.repository.snapshot(f.account).unwrap(), committed);
    s.until(
        &mut f,
        |s| s.announced.get(2).is_some_and(|a| a.last_sent.is_some()),
        200,
    )
    .await;
    let deferred = &s.announced[2];
    assert_eq!(
        deferred.action,
        Action::ConditionalMessage {
            objective: NEXT,
            hash: HASH,
            manager: Manager::Normal,
        }
    );
    assert!(deferred.last_sent.unwrap() >= sent + 7_000);
    assert_eq!(held(&f), [HASH]);
    assert_eq!(held_by(&f, Manager::Underground), [HASH + 1, HASH]);
}

#[tokio::test]
async fn a_direct_delay_invitation_requires_its_authored_edge_and_a_still_active_successor() {
    let messages = chain_messages(false)
        .with_active(vec![nfs_content::messages::active::Invitation {
            objective: NEXT,
            hash: HASH,
            manager: 3,
        }])
        .unwrap();
    let f = chain_with_messages(chain_json(), messages).await;
    let mut request = Request {
        participant: f.participant,
        player_index: 0,
        progression: f.progression.clone(),
        action: Action::Complete { objective: 20 },
    };
    f.profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let before = f.repository.snapshot(f.account).unwrap();
    let direct = Invitation {
        objective: NEXT,
        hash: HASH,
        manager: Manager::Normal,
    };
    for (predecessor, invitation) in [
        (20, direct),
        (
            DELAY,
            Invitation {
                hash: HASH + 1,
                ..direct
            },
        ),
        (
            DELAY,
            Invitation {
                manager: Manager::Underground,
                ..direct
            },
        ),
    ] {
        request.action = Action::CompleteAndInvite {
            objective: predecessor,
            invitations: vec![invitation],
        };
        assert!(
            f.profile
                .story_for_test(&request, Timestamp(11))
                .await
                .is_err()
        );
        assert_eq!(f.repository.snapshot(f.account).unwrap(), before);
    }

    // Another session advances beyond the successor before the originally
    // selected invitation reaches the worker.
    for objective in [DELAY, NEXT] {
        request.action = Action::Complete { objective };
        f.profile
            .story_for_test(&request, Timestamp(12))
            .await
            .unwrap();
    }
    let after = f.repository.snapshot(f.account).unwrap();
    request.action = Action::CompleteAndInvite {
        objective: DELAY,
        invitations: vec![direct],
    };
    f.profile
        .story_for_test(&request, Timestamp(13))
        .await
        .unwrap();
    assert_eq!(f.repository.snapshot(f.account).unwrap(), after);
    assert!(held(&f).is_empty());
}

/// A Delay expiry without a chosen invitation (the result plan has no
/// answer yet: no recorded result) is a plain completion whose calls still
/// leave 10,000 ms after the previous completion's; the invitation keeps
/// its own path from the activation edge (default tier after 7 s).
#[tokio::test]
async fn a_delay_expiry_without_an_invitation_still_sends_its_calls_at_ten_seconds() {
    for result_plan in [false, true] {
        let mut f = chain(result_plan).await;
        let mut s = Session::new(&f);
        expire(&mut f, &mut s).await;
        let [intro, delay] = &s.announced[..] else {
            panic!("{:#?}", s.announced)
        };
        assert_eq!(delay.action, Action::Complete { objective: DELAY });
        let [activation, completion] = delay.calls.as_slice() else {
            panic!("{:#?}", delay.calls)
        };
        assert!(is_query(activation, 0).is_some() && is_query(completion, 2).is_some());
        assert_eq!(delay.first_sent, delay.last_sent);
        assert_eq!(
            delay.last_sent.unwrap() - intro.last_sent.unwrap(),
            DELAY_MS
        );
        if result_plan {
            // The default tier follows on its own commit, 7 s after the
            // activation edge.
            s.until(
                &mut f,
                |s| s.announced.get(2).is_some_and(|a| a.last_sent.is_some()),
                200,
            )
            .await;
            let invitation = &s.announced[2];
            assert_eq!(
                invitation.action,
                Action::ConditionalMessage {
                    objective: NEXT,
                    hash: HASH,
                    manager: Manager::Normal,
                }
            );
            assert_eq!(
                invitation
                    .calls
                    .iter()
                    .filter_map(message_flat)
                    .collect::<Vec<_>>(),
                [10]
            );
            assert_eq!(held(&f), [HASH]);
        } else {
            assert!(held(&f).is_empty());
        }
    }
}

/// Two sessions on one account: the first commits the Delay's completion
/// with its tier; the second, whose view predates that commit and whose
/// choice differs (lost result: the second tier), expires its own timer.
/// Its worker finds the completion done and the plan's tier held, writes
/// nothing, and its one frame names the committed winner.
#[tokio::test]
async fn a_second_session_on_the_account_sends_no_second_tier_and_names_the_winner() {
    let mut a = chain(true).await;
    a.listener
        .active_invitations
        .results
        .insert(RESULT, (1, true));
    let mut sa = Session::new(&a);
    let request = Request {
        participant: a.participant,
        player_index: 0,
        progression: a.progression.clone(),
        action: Action::Complete { objective: 20 },
    };
    a.listener.story_pending.push_back(request);
    sa.until(
        &mut a,
        |s| s.announced.first().is_some_and(|x| x.last_sent.is_some()),
        20,
    )
    .await;
    // The second connection opens on the generation with the Delay active.
    let stale = a.listener.persistent.clone();
    sa.until(
        &mut a,
        |s| s.announced.get(1).is_some_and(|x| x.last_sent.is_some()),
        260,
    )
    .await;
    assert_eq!(held(&a), [HASH]);
    let saved = a.repository.snapshot(a.account).unwrap();
    let mut b = connection(
        a.repository.clone(),
        a.account,
        a.progression.clone(),
        a.tables.clone(),
        stale,
    );
    b.listener
        .active_invitations
        .results
        .insert(RESULT, (2, false));
    let mut sb = Session::new(&b);
    sb.until(
        &mut b,
        |s| s.announced.first().is_some_and(|x| x.last_sent.is_some()),
        260,
    )
    .await;
    let delay = &sb.announced[0];
    assert_eq!(
        delay.action,
        Action::CompleteAndInvite {
            objective: DELAY,
            invitations: vec![Invitation {
                objective: NEXT,
                hash: HASH + 1,
                manager: Manager::Normal,
            }],
        }
    );
    assert_eq!(
        delay
            .calls
            .iter()
            .filter_map(message_flat)
            .collect::<Vec<_>>(),
        [10],
        "the winner, not the second tier"
    );
    assert_eq!(delay.first_sent, delay.last_sent);
    assert_eq!(a.repository.snapshot(a.account).unwrap(), saved);
    assert_eq!(held(&b), [HASH]);
    for _ in 0..40 {
        sb.pass(&mut b).await;
    }
    assert_eq!(sb.announced.len(), 1);
    assert!(b.listener.story_pending.is_empty());
}

/// The worker refuses a malformed invitation before any write, and skips an
/// invitation whose objective the completion did not activate.
#[tokio::test]
async fn the_worker_checks_invitations_before_writing_and_skips_inactive_objectives() {
    let f = chain(true).await;
    let profile = &f.profile;
    let mut request = Request {
        participant: f.participant,
        player_index: 0,
        progression: f.progression.clone(),
        action: Action::Complete { objective: 20 },
    };
    profile
        .story_for_test(&request, Timestamp(10))
        .await
        .unwrap();
    let before = f.repository.snapshot(f.account).unwrap();
    for invitations in [
        vec![],
        vec![Invitation {
            objective: NEXT,
            hash: 999,
            manager: Manager::Normal,
        }],
        vec![Invitation {
            objective: NEXT,
            hash: HASH,
            manager: Manager::Underground,
        }],
        vec![
            Invitation {
                objective: NEXT,
                hash: HASH,
                manager: Manager::Normal,
            };
            crate::net::items::story::MAX_INVITATIONS + 1
        ],
    ] {
        request.action = Action::CompleteAndInvite {
            objective: DELAY,
            invitations,
        };
        assert!(
            profile
                .story_for_test(&request, Timestamp(11))
                .await
                .is_err()
        );
        assert_eq!(f.repository.snapshot(f.account).unwrap(), before);
    }
    // Objective 40 is not yet active before 30 completes, and stays the
    // only invitation: completing 20 again (inert) writes nothing.
    request.action = Action::CompleteAndInvite {
        objective: 20,
        invitations: vec![Invitation {
            objective: NEXT,
            hash: HASH,
            manager: Manager::Normal,
        }],
    };
    let committed = profile
        .story_for_test(&request, Timestamp(12))
        .await
        .unwrap();
    assert_eq!(committed.loaded.generation(), before.generation);
    assert_eq!(f.repository.snapshot(f.account).unwrap(), before);
}

/// Regression (fmv-r3), official Manu r48531 (963.094 s): crew01's Obj01
/// Delay expiry sends Obj01 Drift trial's activation (s140 m0), restrictor
/// #52's open gate member `crew_01_obj01_pho_invite_highrep_01` (flat 223,
/// s106 m2) and the Delay's completion (s143 m2) in one host frame. The
/// expiry carries the member its completion opens; with the gate closed the
/// completion leaves alone and the delayed member follows 5 s after the
/// activation. The old expiry never considered restrictor groups, so the
/// gate member left in a later commit than the activation.
#[tokio::test]
async fn a_delay_expiry_carries_the_open_gate_member_of_the_restrictor_it_activates() {
    use nfs_content::messages::chapters::{Chapters, Gate, Member, Restricted, Trigger};
    let restrictor = |gate: Gate| {
        chain_messages(false)
            .with_chapters(Chapters {
                restricted: vec![Restricted {
                    objective: NEXT,
                    manager: 3,
                    members: vec![
                        Member {
                            hash: HASH,
                            trigger: Trigger::Gate(Gate::And(
                                Box::new(gate),
                                Box::new(Gate::Active(NEXT)),
                            )),
                        },
                        Member {
                            hash: HASH + 1,
                            trigger: Trigger::DelayedActive(std::time::Duration::from_secs(5)),
                        },
                    ],
                }],
                ..Chapters::default()
            })
            .unwrap()
    };
    // The gate (the Delay completed, the objective active) is open once the
    // Delay completes: only the expiry's own state opens it.
    let mut f = chain_with_messages(chain_json(), restrictor(Gate::Completed(DELAY))).await;
    let mut s = Session::new(&f);
    expire(&mut f, &mut s).await;
    let [intro, delay] = s.announced.as_slice() else {
        panic!("{:#?}", s.announced)
    };
    assert_eq!(intro.action, Action::Complete { objective: 20 });
    assert_eq!(
        delay.action,
        Action::CompleteAndInvite {
            objective: DELAY,
            invitations: vec![Invitation {
                objective: NEXT,
                hash: HASH,
                manager: Manager::Normal,
            }],
        }
    );
    let [activation, invitation, completion] = delay.calls.as_slice() else {
        panic!("{:#?}", delay.calls)
    };
    assert!(is_query(activation, 0).is_some());
    assert_eq!(message_flat(invitation), Some(10));
    assert!(is_query(completion, 2).is_some());
    assert_eq!(delay.first_sent, delay.last_sent, "{delay:#?}");
    // The delayed member never follows: the group holds its gate member.
    for _ in 0..200 {
        s.pass(&mut f).await;
    }
    assert_eq!(s.announced.len(), 2, "{:#?}", s.announced);
    assert_eq!(held(&f), [HASH]);
    // A closed gate: the completion alone, then the delayed member.
    let mut f = chain_with_messages(
        chain_json(),
        restrictor(Gate::Not(Box::new(Gate::Completed(DELAY)))),
    )
    .await;
    let mut s = Session::new(&f);
    expire(&mut f, &mut s).await;
    assert_eq!(s.announced[1].action, Action::Complete { objective: DELAY });
    s.until(
        &mut f,
        |s| s.announced.get(2).is_some_and(|a| a.last_sent.is_some()),
        200,
    )
    .await;
    assert_eq!(
        s.announced[2].action,
        Action::ConditionalMessage {
            objective: NEXT,
            hash: HASH + 1,
            manager: Manager::Normal,
        }
    );
    let after = s.announced[2].last_sent.unwrap() - s.announced[1].last_sent.unwrap();
    assert!(
        (5_000..=5_300).contains(&after),
        "{after} ms after the activation"
    );
    assert_eq!(held(&f), [HASH + 1]);
}
