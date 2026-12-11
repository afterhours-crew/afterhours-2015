// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Proposal: specs/proposals/rep-level-achievement-calls.md. The achievement
//! manager's award calls of committed credits on a constructed Gameplay
//! scene whose serializer 7 is the manager. Constructed values only: levels
//! 2 and 3 of the constructed thresholds (5,000 and 25,000) stand for the
//! installed bounds, flats 6 and 9 for their AchievementData.
use super::*;
use nfs_content::achievements::{LevelAward, LevelAwards};

const BUNDLE: u16 = 1;
const MANAGER: usize = 7;

/// One call of a committed credit, in wire order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Seen {
    /// (selector, reference, bundle, flat, flag)
    Award(u16, Option<u16>, u16, u16, bool),
    /// (selector, reference, total, amount)
    Score(u16, Option<u16>, u32, u32),
}

fn seen(rpcs: &[HostRpc]) -> Vec<Seen> {
    rpcs.iter()
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call) => {
                call.encode().unwrap();
                match call.arguments {
                    Arguments::ScoreAward { total, amount } => {
                        assert_eq!(call.method, 0);
                        Some(Seen::Score(call.selector, call.reference, total, amount))
                    }
                    Arguments::Achievement { bundle, flat, flag } => {
                        assert_eq!(call.method, 0);
                        Some(Seen::Award(
                            call.selector,
                            call.reference,
                            bundle,
                            flat,
                            flag,
                        ))
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// `add_keeper_scene` with one more RPC serializer, the manager's.
fn add_scene(players: &mut Players, level: u16) -> [u16; 7] {
    use nfs_world::replication::sublevel::{
        self, Content as SceneContent, Kind as SceneKind, Profile, ordinary,
    };
    let key = nfs_content::assets::scene_key("levels/genesis01/gameplay");
    let mut kinds = vec![SceneKind::Rpc; 8];
    kinds[0] = SceneKind::Noop;
    let profiles = SceneContent::new(vec![(key, Profile::new(false, &kinds).unwrap())]).unwrap();
    let profile = profiles.profile(key).unwrap();
    let creation = ordinary::creation(
        level,
        key,
        None,
        nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        &ordinary::unpopulated(profile).unwrap(),
        &profiles,
    )
    .unwrap();
    players
        .create_scenes(&[level], vec![creation], &profiles)
        .unwrap();
    let scene = players.objects().scene(key).unwrap();
    let Some(replication::Initial::SubLevel { fields, .. }) =
        players.objects().get(scene).map(|o| &o.initial)
    else {
        panic!("gameplay scene")
    };
    std::array::from_fn(|i| fields[i + 1].clone())
        .map(|f: sublevel::Initial| f.rpc().unwrap().selector)
}

struct Awards {
    case: Case,
    /// The manager's selector.
    manager: u16,
    /// The participant's Player.
    player: Option<u16>,
}

/// `case_on` with the manager scene and the level awards attached.
fn awards(bounds: &[(i32, u16)]) -> Awards {
    let repository: Arc<dyn InventoryRepository> = Arc::new(MemoryRepository::new());
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let all = add_scene(&mut players, LEVEL);
    let selectors: [u16; 6] = std::array::from_fn(|i| all[i]);
    let Some(replication::Initial::Participant(owner)) =
        players.objects().get(participant).map(|o| &o.initial)
    else {
        panic!("participant")
    };
    let player = Some(owner.player);
    let account = AccountId::from_owned_config([81; 16]).unwrap();
    let inventory = Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap());
    let tables = tables();
    let initial =
        nfs_services::inventory::load(repository.as_ref(), account, &inventory, 1, Timestamp(1))
            .unwrap();
    let initial = tables
        .ensure_loaded(repository.as_ref(), account, initial, Timestamp(2))
        .unwrap()
        .0;
    let profile = Service::new(repository.clone(), inventory)
        .with_persistent(tables.clone())
        .bind(account);
    let mut listener = PlayerListener::new(crate::event_logic::tests::PERSONA);
    listener.players = players;
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(Thresholds::new(vec![0, 5000, 25000]).unwrap()),
        )
        .unwrap(),
    ));
    listener.persistent = Some(Arc::new(tables.view(&initial).unwrap()));
    listener.scoring_state.batch_base = nfs_services::batch_ids::session_base(1_234_567);
    listener.scoring = Some(Arc::new(
        with_keeper_scene(content_with_event_bank(0), selectors).with_level_awards(LevelAwards {
            bundle: BUNDLE,
            manager: MANAGER,
            awards: bounds
                .iter()
                .map(|&(level, flat)| LevelAward { level, flat })
                .collect(),
        }),
    ));
    Awards {
        case: Case {
            listener,
            profile,
            repository,
            account,
            participant,
            selectors,
        },
        manager: all[6],
        player,
    }
}

impl Awards {
    async fn adopt(&mut self, request: &AwardRequest) -> Vec<Seen> {
        let committed = self.case.commit(request).await;
        self.case.listener.awarded(request, committed).unwrap();
        seen(&self.case.drain())
    }
    fn award(&self, flat: u16) -> Seen {
        Seen::Award(self.manager, self.player, BUNDLE, flat, false)
    }
}

/// A bank whose Total gives a reached level: the award call directly before
/// each keeper call that carries an amount, with the Player (not the
/// Participant) and the flag clear; no award before a keeper call with
/// amount 0. The level is the one the bank's own Total gives: this bank
/// takes the Total from 0 to 6,000, past the bound at 5,000.
#[tokio::test]
async fn a_bank_at_a_reached_level_awards_before_each_keeper_call_with_an_amount() {
    let mut a = awards(&[(2, 6), (3, 9)]);
    assert_ne!(a.player, Some(a.case.participant));
    let request = a.case.driving(1, 6_000, 4_000, 2_000);
    let calls = a.adopt(&request).await;
    let p = Some(a.case.participant);
    let [total, crew, outlaw, build, speed, style] = a.case.group_order();
    assert_eq!(
        calls,
        [
            a.award(6),
            Seen::Score(total, p, 6_000, 6_000),
            Seen::Score(crew, p, 0, 0),
            Seen::Score(outlaw, p, 0, 0),
            Seen::Score(build, p, 0, 0),
            a.award(6),
            Seen::Score(speed, p, 4_000, 4_000),
            a.award(6),
            Seen::Score(style, p, 2_000, 2_000),
        ]
    );
}

/// Below the first bound nothing is awarded (official spike-easy 1,581.509
/// s: four keeper calls with amounts at level 9 and no award call).
#[tokio::test]
async fn a_bank_below_the_first_bound_awards_nothing() {
    let mut a = awards(&[(2, 6), (3, 9)]);
    let request = a.case.driving(1, 4_999, 4_999, 0);
    let calls = a.adopt(&request).await;
    assert_eq!(calls.len(), 6);
    assert!(calls.iter().all(|c| matches!(c, Seen::Score(..))));
}

/// Every reached bound is awarded, in the calculator's order (READ from the
/// installed wiring; no official run at a second bound was read).
#[tokio::test]
async fn every_reached_bound_is_awarded_in_the_calculator_s_order() {
    let mut a = awards(&[(2, 6), (3, 9)]);
    let request = a.case.driving(1, 25_000, 0, 25_000);
    let calls = a.adopt(&request).await;
    let p = Some(a.case.participant);
    let [total, .., style] = a.case.group_order();
    assert_eq!(
        calls[..3],
        [
            a.award(6),
            a.award(9),
            Seen::Score(total, p, 25_000, 25_000)
        ]
    );
    assert_eq!(
        calls[calls.len() - 3..],
        [
            a.award(6),
            a.award(9),
            Seen::Score(style, p, 25_000, 25_000)
        ]
    );
    assert_eq!(calls.len(), 10);
}

/// An event finish's grants: each Total call with an amount follows the
/// award calls of the level its own running Total gives (official
/// spike-easy 1,581.581 s: the award before both calls of the finish that
/// reached the bound). Here the REP call ends below the bound and the award
/// call reaches it; a grant of 0 has no award call.
#[tokio::test]
async fn a_finish_s_grants_award_by_each_call_s_own_total() {
    let mut a = awards(&[(2, 6)]);
    let p = Some(a.case.participant);
    let total = a.case.total();
    let earlier = a.case.driving(1, 4_000, 4_000, 0);
    assert!(
        a.adopt(&earlier)
            .await
            .iter()
            .all(|c| matches!(c, Seen::Score(..)))
    );
    let request = a
        .case
        .completion(&sprint(500), 1, finish(1, 147_062), 1_000);
    assert_eq!(request.grants, [Grant::rep(500), Grant::award(1_000)]);
    assert_eq!(
        a.adopt(&request).await,
        [
            Seen::Score(total, p, 4_500, 500),
            a.award(6),
            Seen::Score(total, p, 5_500, 1_000),
        ]
    );
    let request = a.case.completion(&sprint(0), 2, finish(3, 150_000), 1_000);
    assert_eq!(request.grants, [Grant::rep(0), Grant::award(1_000)]);
    assert_eq!(
        a.adopt(&request).await,
        [
            Seen::Score(total, p, 5_500, 0),
            a.award(6),
            Seen::Score(total, p, 6_500, 1_000),
        ]
    );
}

/// Without the installed awards attached no award call is sent, whatever
/// the level.
#[tokio::test]
async fn no_award_call_without_the_installed_awards() {
    let mut c = case();
    let request = c.driving(1, 26_000, 26_000, 0);
    let committed = c.commit(&request).await;
    c.listener.awarded(&request, committed).unwrap();
    let calls = seen(&c.drain());
    assert_eq!(calls.len(), 6);
    assert!(calls.iter().all(|c| matches!(c, Seen::Score(..))));
}
