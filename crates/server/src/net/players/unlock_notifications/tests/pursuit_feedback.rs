// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::{
    messages::Manager,
    pursuit::{Outcome, PursuitResult},
};
use nfs_content::progression::pursuits::PursuitCompletion;

/// Use the original four objective contracts, senders, messages, manager
/// selectors and invitation gates. Only the fixture's scene key and its
/// single main objective slot differ from the installed world.
fn chapter(objective: u64) -> crate::progression::Content {
    static CONTENT: std::sync::OnceLock<(Vec<PursuitCompletion>, crate::messages::Content)> =
        std::sync::OnceLock::new();
    let (contracts, messages) = CONTENT.get_or_init(|| {
        let path = nfs_content::installed_fixture::game_dir().expect("installed Outlaw chapters");
        let mut index = nfs_content::assets::AssetIndex::open(&path, &Default::default()).unwrap();
        let contracts = index
            .pursuit_completions(&crate::progression::pursuits::PURSUIT_OBJECTIVES.into())
            .unwrap();
        let mut messages = crate::messages::Content::prepare(&mut index).unwrap();
        messages.managers.scene_key = 909;
        (contracts, messages)
    });
    let mut definition = crate::progression::tests::combined();
    definition["restoration"]["branches"][0]["objectives"][0]["id"] = objective.into();
    definition["entities"]["branches"][0]["roles"][2]["id"] = objective.into();
    let rule = contracts
        .iter()
        .find(|r| r.objective == objective)
        .unwrap()
        .clone();
    crate::progression::Content::from_json(&definition)
        .unwrap()
        .with_messages(messages.clone())
        .with_pursuit_completions(vec![rule])
        .unwrap()
}

async fn chase(objective: u64) -> Offer {
    offer_with(objective, Some(chapter(objective)), None).await
}

fn hash(f: &Offer, name: &str) -> u32 {
    f.progression
        .messages
        .as_ref()
        .unwrap()
        .catalog
        .get(&format!("gameplay/progression/messages/{name}"), 0)
        .unwrap()
        .hash
}
async fn deliver(f: &mut Offer, action: Action) {
    let mut request = f.request(0);
    request.action = action;
    let committed = f
        .profile
        .story_for_test(&request, Timestamp(20))
        .await
        .unwrap();
    f.listener.story_committed(&request, committed).unwrap();
}

async fn finish(f: &mut Offer, outcome: Outcome, total_fine: i64) {
    let result = PursuitResult {
        outcome,
        total_fine,
        created: 0.0,
        activated: None,
        ended: 20.0,
        roadblocks: 0,
        heat: 2,
        rep: 0,
    };
    report(f, result).await;
}

async fn report(f: &mut Offer, result: PursuitResult) {
    f.listener.outbound.rpcs.clear();
    f.listener.report_pursuit(Some((f.participant, result)));
    while let Some(request) = f.listener.story_pending.pop_front() {
        let committed = f
            .profile
            .story_for_test(&request, Timestamp(21))
            .await
            .unwrap();
        f.listener.story_committed(&request, committed).unwrap();
    }
}

fn phone(f: &Offer, hash: u32) -> HostRpc {
    f.progression
        .messages
        .as_ref()
        .unwrap()
        .added(f.listener.players.objects(), Manager::Normal, hash)
        .unwrap()
}
fn inbox(f: &Offer) -> Vec<u32> {
    nfs_services::messages::rows(
        &f.repository.snapshot(f.account).unwrap().tables,
        Manager::Normal.table(),
    )
    .unwrap()
    .into_iter()
    .map(|message| message.hash)
    .collect()
}

// Spec: PUR-OBJ-MSG-001
#[tokio::test]
#[ignore = "reads the installed Outlaw chapter, senders and message catalog"]
async fn executes_pur_obj_msg_001() {
    let objective = crate::progression::pursuits::PURSUIT_OBJECTIVES[0];
    let mut f = chase(objective).await;
    let reply = hash(&f, "outlaw_01_obj01_msg_feedback_escaped_01");
    finish(&mut f, Outcome::Evaded, 749).await;
    assert!(!f.completed(objective));
    assert!(inbox(&f).is_empty());
    assert!(!f.listener.outbound.rpcs.contains(&phone(&f, reply)));
    finish(&mut f, Outcome::Evaded, 750).await;
    assert!(f.completed(objective));
    assert_eq!(inbox(&f), [reply]);
    let calls: Vec<_> = f.listener.outbound.rpcs.drain(..).collect();
    assert!(
        calls.windows(2).any(
            |p| matches!(&p[0], HostRpc::Query(q) if q.method == 2) && p[1] == phone(&f, reply)
        ),
        "{calls:?}"
    );
    finish(&mut f, Outcome::Evaded, 810).await;
    assert_eq!(inbox(&f), [reply]);
    assert!(!f.listener.outbound.rpcs.contains(&phone(&f, reply)));
}

// Spec: PUR-OBJ-MSG-002
#[tokio::test]
#[ignore = "reads the installed Outlaw chapters, senders and message catalog"]
async fn executes_pur_obj_msg_002() {
    let [_, timed, fines, roadblocks] = crate::progression::pursuits::PURSUIT_OBJECTIVES;
    for (objective, invite, retry) in [
        (
            timed,
            "outlaw_01_obj02_msg_invite_01",
            "outlaw_01_obj02_msg_invite_retry_lost_busted_01",
        ),
        (
            fines,
            "outlaw_01_obj03_msg_invite_01",
            "outlaw_01_obj03_msg_invite_retry_lost_busted_01",
        ),
        (
            roadblocks,
            "outlaw_02_obj01_msg_invite_01",
            "outlaw_02_obj01_msg_feedback_lost_busted_01",
        ),
    ] {
        for outcome in [Outcome::Busted, Outcome::Surrendered] {
            let mut f = chase(objective).await;
            let invite = hash(&f, invite);
            let retry = hash(&f, retry);
            let manager = Manager::Normal;
            deliver(
                &mut f,
                Action::Message {
                    hash: invite,
                    manager,
                },
            )
            .await;
            finish(&mut f, outcome, 810).await;
            assert_eq!(inbox(&f), [invite]);
            deliver(
                &mut f,
                Action::MessageRead {
                    hash: invite,
                    manager,
                    read: true,
                },
            )
            .await;
            finish(&mut f, outcome, 810).await;
            assert_eq!(inbox(&f), [invite, retry]);
            let call = phone(&f, retry);
            assert_eq!(
                f.listener
                    .outbound
                    .rpcs
                    .iter()
                    .filter(|&r| r == &call)
                    .count(),
                1
            );
            assert!(!f.completed(objective));
            finish(&mut f, outcome, 810).await;
            assert_eq!(inbox(&f), [invite, retry]);
            assert!(!f.listener.outbound.rpcs.contains(&call));
        }
    }
}

// Spec: PUR-OBJ-MSG-003
#[tokio::test]
#[ignore = "reads the installed Outlaw chapter, senders and message catalog"]
async fn executes_pur_obj_msg_003() {
    let objective = crate::progression::pursuits::PURSUIT_OBJECTIVES[1];
    let manager = Manager::Normal;
    for (outcome, expected) in [
        (
            Outcome::Evaded,
            "outlaw_01_obj02_msg_invite_retry_lost_tooshort_01",
        ),
        (
            Outcome::Surrendered,
            "outlaw_01_obj02_msg_invite_retry_lost_busted_01",
        ),
    ] {
        let mut f = chase(objective).await;
        let invite = hash(&f, "outlaw_01_obj02_msg_invite_01");
        let expected = hash(&f, expected);
        deliver(
            &mut f,
            Action::Message {
                hash: invite,
                manager,
            },
        )
        .await;
        deliver(
            &mut f,
            Action::MessageRead {
                hash: invite,
                manager,
                read: true,
            },
        )
        .await;
        finish(&mut f, outcome, 810).await;
        assert_eq!(inbox(&f), [invite, expected]);
        assert!(f.listener.outbound.rpcs.contains(&phone(&f, expected)));
        assert!(!f.completed(objective));
    }
}

mod roadblock_objective;
