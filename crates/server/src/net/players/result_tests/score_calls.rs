// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ScoreKeeper calls of committed credits on a constructed Gameplay scene:
//! an event finish pays its REP and the 1,000 award as separate Total calls
//! in the family's order, a driving bank calls every keeper in the official
//! group order, zero retire banks follow earlier credits, and a replayed
//! commit repeats its own calls. Constructed values only; the E1026 numbers
//! (13,419 before, 13,500 REP, 1,000 award) are used as plain integers.
use super::*;
use crate::net::players::scoring::{AwardRequest, Credited, Grant, GrantKind};
use crate::scoring::tests::{add_keeper_scene, content_with_event_bank, with_keeper_scene};
use nfs_world::game_mode::Arguments;

const LEVEL: u16 = 40;

struct Case {
    listener: PlayerListener,
    profile: crate::net::items::Profile,
    repository: Arc<dyn InventoryRepository>,
    account: AccountId,
    participant: u16,
    /// Selectors of the keeper fields 10..15 (Total, Build, Crew, Outlaw,
    /// Speed, Style).
    selectors: [u16; 6],
}

fn case_with(bank: i32) -> Case {
    case_on(Arc::new(MemoryRepository::new()), bank)
}

/// A session on `repository` (its account opened and initialized if new).
fn case_on(repository: Arc<dyn InventoryRepository>, bank: i32) -> Case {
    let (mut players, _, participant) = crate::event_logic::tests::world();
    let selectors = add_keeper_scene(&mut players, LEVEL);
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
    // A session's credit base, as the session start sets it.
    listener.scoring_state.batch_base = nfs_services::batch_ids::session_base(1_234_567);
    listener.scoring = Some(Arc::new(with_keeper_scene(
        content_with_event_bank(bank),
        selectors,
    )));
    Case {
        listener,
        profile,
        repository,
        account,
        participant,
        selectors,
    }
}

fn case() -> Case {
    case_with(0)
}

fn sprint(rep: i32) -> crate::event_logic::Content {
    let mut event = crate::event_logic::tests::event();
    event.rewards = nfs_content::events::Rewards { cash: 2000, rep };
    event.placement_rewards = Some([event.rewards; 4]);
    crate::event_logic::Content::new(
        event,
        "SpeedWall_SprintRace".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap()
}

fn finish(position: i32, race_ms: i32) -> crate::event_logic::Finish {
    crate::event_logic::Finish {
        score: None,
        race_ms,
        position,
        participants: 4,
    }
}

/// One ScoreAward call: (selector, reference, total, amount).
type Score = (u16, Option<u16>, u32, u32);

fn scores(rpcs: &[HostRpc]) -> Vec<Score> {
    rpcs.iter()
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call) => match call.arguments {
                Arguments::ScoreAward { total, amount } => {
                    call.encode().unwrap();
                    Some((call.selector, call.reference, total, amount))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

impl Case {
    fn total(&self) -> u16 {
        self.selectors[0]
    }
    /// The official group order on this scene: Total, Crew, Outlaw, Build,
    /// Speed, Style.
    fn group_order(&self) -> [u16; 6] {
        let s = self.selectors;
        [s[0], s[2], s[3], s[1], s[4], s[5]]
    }
    fn driving(&self, batch: u64, total: i32, speed: i32, style: i32) -> AwardRequest {
        AwardRequest {
            participant: self.participant,
            credit: Scores {
                total,
                build: 0,
                crew: 0,
                outlaw: 0,
                speed,
                style,
            },
            batch_id: 0x2000_0000 + batch,
            thresholds: Thresholds::new(vec![0, 5000, 25000]).unwrap(),
            player_index: None,
            event: None,
            story: None,
            grants: Vec::new(),
            withdrawal: None,
        }
    }
    async fn commit(&self, request: &AwardRequest) -> Credited {
        self.profile
            .credit_for_test(request, Timestamp(30))
            .await
            .unwrap()
    }
    async fn adopt(&mut self, request: &AwardRequest) -> Vec<Score> {
        let committed = self.commit(request).await;
        self.listener.awarded(request, committed).unwrap();
        scores(&self.drain())
    }
    fn drain(&mut self) -> Vec<HostRpc> {
        let mut rpcs: Vec<HostRpc> = self.listener.outbound.rpcs.drain(..).collect();
        rpcs.extend(self.listener.scoring_state.held_rpcs.drain(..));
        rpcs
    }
    fn completion(
        &self,
        content: &crate::event_logic::Content,
        ordinal: u64,
        finish: crate::event_logic::Finish,
        award: i32,
    ) -> AwardRequest {
        self.listener
            .event_completion(content, self.participant, ordinal, finish, award, None)
            .unwrap()
            .unwrap()
    }
    fn generation(&self) -> u64 {
        self.repository.snapshot(self.account).unwrap().generation
    }
    /// Run the participant's event driving-style session on its race logic.
    fn race_session(&mut self, ghost: u16) {
        use crate::net::players::scoring::{Entity, Live};
        use crate::scoring::Which;
        let content = self.listener.scoring.clone().unwrap();
        let inputs = nfs_world::scoring::interpreter::Inputs {
            participant: u64::from(self.participant),
            vehicle: None,
            others: Vec::new(),
            participants: Vec::new(),
            road: None,
            stats: None,
            now: 1.0,
            time_scale: 1.0,
        };
        let (session, _) = content
            .start(Which::Event, &inputs, &self.listener.scoring_state.delays)
            .unwrap();
        self.listener.scoring_state.live.insert(
            self.participant,
            Live {
                car: 4000,
                entities: vec![Entity {
                    which: Which::Event,
                    ghost,
                    session,
                    reports: Vec::new(),
                    started_ms: 0,
                }],
                last_ms: 0,
            },
        );
    }
}

/// E1288: an event finish sends the event REP and the 1,000 award as two
/// ScoreAward calls on the Total keeper (26 of 28 official finishes; never
/// one call of their sum), REP first in races (E1026 260.293 s: totals
/// 26,919 then 27,919 after 13,419), and no call on any other keeper.
#[tokio::test]
async fn race_finish_sends_rep_then_award_as_separate_total_calls() {
    let mut c = case();
    let earlier = c.driving(1, 13_419, 13_419, 0);
    c.adopt(&earlier).await;
    let content = sprint(13_500);
    let request = c.completion(&content, 1, finish(1, 147_062), 1_000);
    assert_eq!(request.credit.total, 14_500, "one credit, one transaction");
    assert_eq!(request.grants, [Grant::rep(13_500), Grant::award(1_000)]);
    let calls = c.adopt(&request).await;
    // Both calls come from one committed credit of 14,500.
    let committed = Scores::load(c.listener.persistent.as_ref().unwrap()).unwrap();
    assert_eq!(committed.total, 27_919);
    let replay = c.commit(&request).await;
    assert!(replay.replayed, "one batch id for both calls");
    let p = Some(c.participant);
    assert_eq!(
        calls,
        [
            (c.total(), p, 26_919, 13_500),
            (c.total(), p, 27_919, 1_000)
        ]
    );
}

/// E1288: drift contest, touge, drift trial, drift train and time trial
/// finishes send the award before the REP (12 of 12); the order is resolved
/// from the finish's result-analysis logic when the event is prepared.
#[tokio::test]
async fn result_analysis_finish_sends_award_then_rep() {
    use crate::event_logic::{ScoreOrder, tests::time_trial_event};
    for logic in [
        "gameplay/scoring/driftcontesteventresultanalysislogic",
        "gameplay/scoring/drifttrialeventresultanalysislogic",
        "gameplay/scoring/timetrialeventresultanalysislogic",
    ] {
        assert_eq!(
            ScoreOrder::resolve(logic, "SpeedWall_DriftContest"),
            Ok(ScoreOrder::AwardFirst)
        );
    }
    assert_eq!(
        ScoreOrder::resolve(
            "gameplay/scoring/raceeventoutrologic",
            "SpeedWall_SprintRace"
        ),
        Ok(ScoreOrder::RepFirst)
    );
    // Holds no score; not a suffix match of the listed analyses.
    assert_eq!(
        ScoreOrder::resolve(
            "gameplay/scoring/raceeventresultanalysislogic",
            "SpeedWall_SprintRace"
        ),
        Err(replication::Error::Unsupported)
    );
    let mut c = case();
    let trial = crate::event_logic::Content::new(
        time_trial_event(9_000),
        "SpeedWall_TimeTrial".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    assert_eq!(trial.score_order(), ScoreOrder::AwardFirst);
    let request = c.completion(&trial, 1, finish(1, 90_000), 1_000);
    assert_eq!(request.grants, [Grant::award(1_000), Grant::rep(9_000)]);
    let p = Some(c.participant);
    assert_eq!(
        c.adopt(&request).await,
        [(c.total(), p, 1_000, 1_000), (c.total(), p, 10_000, 9_000)]
    );
}

/// No award: one Total call of the REP. A REP of 0 is still a call (logged
/// `event_rep=0 untraced`), and an award never goes without its REP call.
/// A missed trial target pays its failed REP (1,500 at RepLevel 0-10, E1288
/// O5: the official failed time trial's lone call), after the award only
/// when the awards evaluation selects one (the recorded divergence, C10).
#[tokio::test]
async fn finish_without_award_sends_only_rep() {
    let mut c = case();
    let p = Some(c.participant);
    let request = c.completion(&sprint(7_500), 1, finish(3, 150_000), 0);
    assert_eq!(request.grants, [Grant::rep(7_500)]);
    assert_eq!(c.adopt(&request).await, [(c.total(), p, 7_500, 7_500)]);
    // A REP of 0 without an award: the credit is empty, so the store refuses
    // it; the request's single call is still shaped.
    let zero = c.completion(&sprint(0), 2, finish(3, 150_000), 0);
    assert_eq!(zero.grants, [Grant::rep(0)]);
    assert!(zero.check_grants().is_ok());
    // An award with REP 0: the REP call (0) and then the award, in a race.
    let request = c.completion(&sprint(0), 3, finish(3, 150_000), 1_000);
    assert_eq!(request.grants, [Grant::rep(0), Grant::award(1_000)]);
    assert_eq!(
        c.adopt(&request).await,
        [(c.total(), p, 7_500, 0), (c.total(), p, 8_500, 1_000)]
    );
    // A missed trial target pays its failed REP alone, as the official
    // failed trial did; an award the evaluation selects keeps the family's
    // award-first order.
    let trial = crate::event_logic::Content::new(
        crate::event_logic::tests::time_trial_event(9_000),
        "SpeedWall_TimeTrial".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    // On its own account: the constructed trial shares the sprint's event
    // record under another category.
    let mut t = case();
    let failed = t.completion(&trial, 1, finish(1, 100_001), 0);
    assert_eq!(failed.grants, [Grant::rep(1_500)]);
    assert_eq!(failed.credit.total, 1_500);
    let tp = Some(t.participant);
    assert_eq!(t.adopt(&failed).await, [(t.total(), tp, 1_500, 1_500)]);
    let awarded = t.completion(&trial, 2, finish(1, 100_001), 1_000);
    assert_eq!(awarded.grants, [Grant::award(1_000), Grant::rep(1_500)]);
    assert_eq!(awarded.credit.total, 2_500);
}

/// E1288 R5: the finished race's driving-style session banks before the
/// completion, as its own held credit; its six-keeper group (official order)
/// leaves before the REP and award calls.
#[tokio::test]
async fn finish_bank_group_precedes_the_rep_and_award_calls() {
    let mut c = case_with(104);
    c.race_session(3_000);
    let content = sprint(1_500);
    let completion = c.completion(&content, 1, finish(4, 150_000), 0);
    c.listener.bank_event_scoring(c.participant, 2_000).unwrap();
    c.listener
        .scoring_state
        .pending_awards
        .push_back(completion);
    assert!(
        c.listener
            .scoring_state
            .live
            .get(&c.participant)
            .is_none_or(|l| l.entities.iter().all(|e| !e.which.is_event())),
        "retired once; the scoring pass finds nothing to retire"
    );
    let bank = c.listener.take_award().unwrap();
    assert!(bank.event.is_none() && bank.grants.is_empty());
    assert!(c.listener.scoring_state.held.contains(&bank.batch_id));
    assert_eq!((bank.credit.total, bank.credit.style), (104, 104));
    let mut wire = c.adopt(&bank).await;
    let completion = c.listener.take_award().unwrap();
    assert!(completion.event.is_some());
    wire.extend(c.adopt(&completion).await);
    let p = Some(c.participant);
    let [t, crew, outlaw, build, speed, style] = c.group_order();
    assert_eq!(
        wire,
        [
            (t, p, 104, 104),
            (crew, p, 0, 0),
            (outlaw, p, 0, 0),
            (build, p, 0, 0),
            (speed, p, 0, 0),
            (style, p, 104, 104),
            (t, p, 1_604, 1_500),
        ]
    );
}

/// E1288 R5/R6: a finish whose session has nothing pending still sends its
/// six-call group of zeros (7 of 25 official non-touge finishes), with no
/// transaction, before the pair.
#[tokio::test]
async fn zero_finish_bank_sends_its_group_without_a_transaction() {
    let mut c = case();
    c.race_session(3_000);
    let content = sprint(13_500);
    let completion = c.completion(&content, 1, finish(1, 140_000), 1_000);
    c.listener.bank_event_scoring(c.participant, 2_000).unwrap();
    c.listener
        .scoring_state
        .pending_awards
        .push_back(completion);
    assert_eq!(
        c.listener.scoring_state.pending_awards.len(),
        1,
        "no credit"
    );
    assert_eq!(c.listener.scoring_state.zero_banks.len(), 1);
    let generation = c.generation();
    let completion = c.listener.take_award().unwrap();
    let mut wire = scores(&c.drain());
    assert_eq!(c.generation(), generation, "a zero bank is not stored");
    wire.extend(c.adopt(&completion).await);
    let p = Some(c.participant);
    let group: Vec<Score> = c.group_order().map(|s| (s, p, 0, 0)).to_vec();
    assert_eq!(wire[..6], group[..]);
    assert_eq!(
        wire[6..],
        [
            (c.total(), p, 13_500, 13_500),
            (c.total(), p, 14_500, 1_000)
        ]
    );
}

/// C4: a zero retire bank queued while an earlier credit is pending leaves
/// after that credit, with totals that include it; no keeper total ever
/// goes down (the client overwrites its stored total).
#[tokio::test]
async fn zero_retire_bank_queues_behind_pending_credits() {
    let mut c = case();
    let earlier = c.driving(1, 300, 0, 300);
    c.listener.scoring_state.pending_awards.push_back(earlier);
    c.race_session(3_000);
    c.listener.bank_event_scoring(c.participant, 2_000).unwrap();
    assert_eq!(c.listener.scoring_state.zero_banks.len(), 1);
    // The earlier credit goes first; the zero bank waits for its commit.
    let earlier = c.listener.take_award().unwrap();
    assert!(c.drain().is_empty());
    let generation = c.generation();
    let committed = c.commit(&earlier).await;
    c.listener.awarded(&earlier, committed).unwrap();
    let wire = scores(&c.drain());
    assert_eq!(c.generation(), generation + 1, "only the earlier credit");
    assert!(c.listener.scoring_state.zero_banks.is_empty());
    let p = Some(c.participant);
    let [t, crew, outlaw, build, speed, style] = c.group_order();
    assert_eq!(
        wire,
        [
            (t, p, 300, 300),
            (crew, p, 0, 0),
            (outlaw, p, 0, 0),
            (build, p, 0, 0),
            (speed, p, 0, 0),
            (style, p, 300, 300),
            (t, p, 300, 0),
            (crew, p, 0, 0),
            (outlaw, p, 0, 0),
            (build, p, 0, 0),
            (speed, p, 0, 0),
            (style, p, 300, 0),
        ]
    );
    let mut last: BTreeMap<u16, u32> = BTreeMap::new();
    for (selector, _, total, _) in wire {
        assert!(last.get(&selector).is_none_or(|&t| t <= total));
        last.insert(selector, total);
    }
}

/// C5: every bank group, credit or zero, follows the keeper table's order,
/// not serializer order; a table whose selector disagrees with the scene
/// refuses the calls before anything is adopted.
#[tokio::test]
async fn bank_group_keeps_the_installed_keeper_order() {
    let mut c = case();
    let request = AwardRequest {
        credit: Scores {
            total: 60,
            build: 10,
            crew: 20,
            outlaw: 30,
            speed: 0,
            style: 0,
        },
        ..c.driving(1, 0, 0, 0)
    };
    let p = Some(c.participant);
    let [t, crew, outlaw, build, speed, style] = c.group_order();
    assert_eq!(
        c.adopt(&request).await,
        [
            (t, p, 60, 60),
            (crew, p, 20, 20),
            (outlaw, p, 30, 30),
            (build, p, 10, 10),
            (speed, p, 0, 0),
            (style, p, 0, 0),
        ]
    );
    // Serializer order would be Total, Build, Crew, Outlaw, Speed, Style.
    assert_ne!(c.group_order(), c.selectors);
    // A table expecting another selector for the Total keeper.
    let mut wrong = c.selectors;
    wrong[0] = wrong[0].wrapping_add(100);
    c.listener.scoring = Some(Arc::new(with_keeper_scene(
        content_with_event_bank(0),
        wrong,
    )));
    let next = c.driving(2, 5, 5, 0);
    let committed = c.commit(&next).await;
    let before = c.listener.persistent.as_ref().map(|l| l.generation());
    assert_eq!(
        c.listener.awarded(&next, committed),
        Err(replication::Error::TypeMismatch)
    );
    assert_eq!(
        c.listener.persistent.as_ref().map(|l| l.generation()),
        before,
        "nothing adopted"
    );
    assert!(c.drain().is_empty());
}

/// C1: a commit answered as replayed (a lost response) sends the calls with
/// the totals its own first apply recorded, even after another credit
/// applied; nothing is credited twice. The Total comes from the store, not
/// from the listener's memory: a listener with fresh scoring state (a new
/// session) sends the same calls.
#[tokio::test]
async fn replayed_completion_commit_sends_the_same_calls_once() {
    let mut c = case();
    let content = sprint(13_500);
    let request = c.completion(&content, 1, finish(1, 147_062), 1_000);
    let first = c.adopt(&request).await;
    let later = c.driving(2, 400, 400, 0);
    c.adopt(&later).await;
    let generation = c.generation();
    let replay = c.commit(&request).await;
    assert!(replay.replayed);
    assert_eq!(replay.total, Some(14_500), "the batch's own Total");
    assert_eq!(c.generation(), generation, "no second credit");
    c.listener.awarded(&request, replay).unwrap();
    assert_eq!(scores(&c.drain()), first);
    let p = Some(c.participant);
    assert_eq!(
        first,
        [
            (c.total(), p, 13_500, 13_500),
            (c.total(), p, 14_500, 1_000)
        ]
    );
    // No session memory of the first apply: the same calls, never a total
    // from the current snapshot (14,900).
    let base = c.listener.scoring_state.batch_base;
    c.listener.scoring_state = Default::default();
    c.listener.scoring_state.batch_base = base;
    let replay = c.commit(&request).await;
    c.listener.awarded(&request, replay).unwrap();
    assert_eq!(scores(&c.drain()), first);
    assert_eq!(c.generation(), generation, "still no second credit");
}

/// C1 across a restart: the credit's Total is stored with its batch in the
/// account database, so a replay of the same batch id against a reopened
/// store, by a new listener, sends the two calls with the running totals the
/// first commit produced, after a later credit changed the account's Total;
/// nothing is credited twice. An activity credit (one grant) keeps its Total
/// the same way.
#[tokio::test]
async fn a_replayed_credit_after_a_restart_sends_the_calls_its_commit_recorded() {
    let root = std::env::temp_dir().join(format!(
        "nfs-replay-total-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let open = || -> Arc<dyn InventoryRepository> {
        Arc::new(nfs_storage::SqliteRepository::open_owned_directory(&root).unwrap())
    };
    let (request, activity, first, single) = {
        let mut c = case_on(open(), 0);
        let request = c.completion(&sprint(13_500), 1, finish(1, 147_062), 1_000);
        let first = c.adopt(&request).await;
        let mut activity = c.driving(3, 500, 0, 0);
        activity.grants = vec![Grant::rep(500)];
        let single = c.adopt(&activity).await;
        let later = c.driving(2, 400, 400, 0);
        c.adopt(&later).await;
        (request, activity, first, single)
    };
    let mut c = case_on(open(), 0);
    let p = Some(c.participant);
    assert_eq!(
        first,
        [
            (c.total(), p, 13_500, 13_500),
            (c.total(), p, 14_500, 1_000)
        ]
    );
    assert_eq!(single, [(c.total(), p, 15_000, 500)]);
    assert_eq!(
        c.listener
            .persistent
            .as_ref()
            .map(|l| { Scores::load(l).unwrap().total }),
        Some(15_400),
        "the account moved on"
    );
    let generation = c.generation();
    let replay = c.commit(&request).await;
    assert!(replay.replayed);
    assert_eq!(replay.total, Some(14_500));
    c.listener.awarded(&request, replay).unwrap();
    assert_eq!(scores(&c.drain()), first);
    let replay = c.commit(&activity).await;
    assert!(replay.replayed);
    c.listener.awarded(&activity, replay).unwrap();
    assert_eq!(scores(&c.drain()), single);
    assert_eq!(c.generation(), generation, "nothing credited twice");
    drop(c);
    let _ = std::fs::remove_dir_all(&root);
}

/// A replay of a batch the store holds no Total for (applied before storage
/// schema 6) sends no ScoreAward and says so, rather than a total from the
/// current snapshot; the rest of the commit is adopted.
#[tokio::test]
async fn a_replay_without_a_stored_total_omits_its_calls_with_a_warning() {
    let mut c = case();
    let request = c.completion(&sprint(13_500), 1, finish(1, 147_062), 1_000);
    c.adopt(&request).await;
    let mut replay = c.commit(&request).await;
    assert!(replay.replayed);
    replay.total = None;
    let (result, log) =
        crate::net::players::test_wire::warnings(|| c.listener.awarded(&request, replay));
    result.unwrap();
    assert!(scores(&c.drain()).is_empty());
    assert_eq!(
        log.matches("replayed credit's ScoreAward calls omitted")
            .count(),
        1,
        "{log}"
    );
    assert!(log.contains("owned reputation credit"), "{log}");
}

/// C1: a grant list that does not sum to the credit's Total, an award
/// without its REP, three grants, a negative or non-Total grant are refused
/// before the store mutates and before the listener adopts anything.
#[tokio::test]
async fn grant_sum_mismatch_is_rejected_before_adoption() {
    use nfs_world::scoring::interpreter::Category;
    let mut c = case();
    let good = c.completion(&sprint(13_500), 1, finish(1, 147_062), 1_000);
    let committed = c.commit(&good).await;
    let mut bad = Vec::new();
    let mut sum = good.clone();
    sum.grants[1].amount = 999;
    bad.push(sum);
    let mut lone = good.clone();
    lone.grants = vec![Grant::award(1_000)];
    lone.credit.total = 1_000;
    bad.push(lone);
    let mut three = good.clone();
    three.grants = vec![Grant::rep(13_500), Grant::award(500), Grant::award(500)];
    bad.push(three);
    let mut negative = good.clone();
    negative.grants = vec![Grant::rep(15_500), Grant::award(-1_000)];
    bad.push(negative);
    let mut category = good.clone();
    category.grants[1].category = Category::Style;
    bad.push(category);
    let mut doubled = good.clone();
    doubled.grants = vec![Grant::rep(13_500), Grant::rep(1_000)];
    bad.push(doubled);
    let before = c.listener.persistent.as_ref().map(|l| l.generation());
    let generation = c.generation();
    for request in &bad {
        assert_eq!(request.check_grants(), Err(replication::Error::Shape));
        let replay = Credited {
            loaded: committed.loaded.clone(),
            items: committed.items.clone(),
            replayed: false,
            total: committed.total,
            notifications: Vec::new(),
            unannounced: 0,
        };
        assert_eq!(
            c.listener.awarded(request, replay),
            Err(replication::Error::Shape)
        );
        assert_eq!(
            c.listener.persistent.as_ref().map(|l| l.generation()),
            before
        );
        assert!(c.drain().is_empty());
        let mut fresh = request.clone();
        fresh.batch_id += 1;
        if let Some(event) = &mut fresh.event {
            event.batch_id = fresh.batch_id;
            event.rep = fresh.credit;
        }
        assert!(
            c.profile
                .credit_for_test(&fresh, Timestamp(31))
                .await
                .is_err()
        );
        assert_eq!(c.generation(), generation, "nothing stored");
    }
    // The well-formed request is still accepted.
    assert_eq!(good.grants[0].kind, GrantKind::Rep);
    c.listener.awarded(&good, committed).unwrap();
}

/// Two participants of one connection: each credit's calls name its own
/// participant and carry the account's running total; a zero bank for a
/// participant that departed is dropped (logged) without holding back the
/// credits behind it.
#[tokio::test]
async fn participants_keep_their_own_calls_and_a_departed_zero_bank_is_dropped() {
    let mut c = case();
    let player = c
        .listener
        .players
        .create(
            nfs_world::application::HOST_SELECTOR as u8,
            crate::event_logic::tests::PERSONA,
            nfs_world::replication::players::Request {
                name: b"Second".to_vec(),
                flag: false,
                slot: 1,
            },
        )
        .unwrap()
        .unwrap()
        .id;
    let second_participant = c
        .listener
        .players
        .join(
            nfs_world::application::HOST_SELECTOR as u8,
            crate::event_logic::tests::PERSONA,
            player,
        )
        .unwrap()
        .unwrap()
        .id;
    let content = sprint(9_000);
    let first = c.completion(&content, 1, finish(1, 140_000), 1_000);
    let mut second = c.completion(&content, 2, finish(2, 141_000), 0);
    second.participant = second_participant;
    let p = Some(c.participant);
    let q = Some(second_participant);
    assert_eq!(
        c.adopt(&first).await,
        [(c.total(), p, 9_000, 9_000), (c.total(), p, 10_000, 1_000)]
    );
    assert_eq!(c.adopt(&second).await, [(c.total(), q, 19_000, 9_000)]);
    // An unknown participant reference cannot be called.
    let other = second_participant + 4_000;
    let mut third = c.completion(&content, 3, finish(2, 141_000), 0);
    third.participant = other;
    let committed = c.commit(&third).await;
    assert_eq!(
        c.listener.awarded(&third, committed),
        Err(replication::Error::UnknownObject)
    );
    c.listener
        .scoring_state
        .zero_banks
        .push_back(crate::net::players::scoring::ZeroBank {
            participant: other,
            after: 0,
        });
    let later = c.driving(3, 50, 50, 0);
    c.listener
        .scoring_state
        .pending_awards
        .push_back(later.clone());
    let taken = c.listener.take_award().unwrap();
    assert_eq!(taken.batch_id, later.batch_id);
    assert!(c.listener.scoring_state.zero_banks.is_empty());
    assert!(c.drain().is_empty(), "the departed participant's group");
}

/// E1288 addendum (E1285, 7 of 7 activity passes): an activity completion's
/// REP is one ScoreAward on the Total keeper with the running total, and no
/// row on the category keepers (the driving bank's zero rows are gone).
#[tokio::test]
async fn activity_completion_sends_one_total_call() {
    let mut c = case();
    let earlier = c.driving(1, 1_050, 499, 84);
    c.adopt(&earlier).await;
    let request = AwardRequest {
        credit: Scores {
            total: 500,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        },
        grants: vec![Grant::rep(500)],
        ..c.driving(2, 0, 0, 0)
    };
    let p = Some(c.participant);
    assert_eq!(c.adopt(&request).await, [(c.total(), p, 1_550, 500)]);
}

/// C4 (review regression): a zero bank, or a credit that is not held,
/// committed while an earlier held credit's calls still wait for a later
/// held batch queues behind those calls; the wire keeps commit order and no
/// keeper total goes down. Queue: B1 (held), zero bank, C (not held),
/// B2 (held).
#[tokio::test]
async fn calls_after_a_held_credit_wait_behind_its_held_calls() {
    let mut c = case();
    let b1 = c.driving(1, 100, 100, 0);
    let b2 = c.driving(2, 50, 0, 50);
    let activity = AwardRequest {
        credit: Scores {
            total: 500,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        },
        grants: vec![Grant::rep(500)],
        ..c.driving(3, 0, 0, 0)
    };
    let state = &mut c.listener.scoring_state;
    state.held.insert(b1.batch_id);
    state.held.insert(b2.batch_id);
    state.pending_awards.push_back(b1.clone());
    state
        .zero_banks
        .push_back(crate::net::players::scoring::ZeroBank {
            participant: c.participant,
            after: 1,
        });
    state.pending_awards.push_back(activity.clone());
    state.pending_awards.push_back(b2.clone());
    let outbound = |c: &Case| scores(&c.listener.outbound.rpcs.iter().cloned().collect::<Vec<_>>());
    let held = |c: &Case| {
        scores(
            &c.listener
                .scoring_state
                .held_rpcs
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
        )
    };
    let p = Some(c.participant);
    let [t, crew, outlaw, build, speed, style] = c.group_order();
    let group = |total: u32,
                 amount: u32,
                 style_total: u32,
                 style_amount: u32,
                 speed_total: u32,
                 speed_amount: u32| {
        vec![
            (t, p, total, amount),
            (crew, p, 0, 0),
            (outlaw, p, 0, 0),
            (build, p, 0, 0),
            (speed, p, speed_total, speed_amount),
            (style, p, style_total, style_amount),
        ]
    };
    // B1 commits; B2 is still held, so B1's group waits. The zero bank is
    // now due and queues behind it, not ahead of it on the wire.
    let taken = c.listener.take_award().unwrap();
    assert_eq!(taken.batch_id, b1.batch_id);
    let committed = c.commit(&b1).await;
    c.listener.awarded(&b1, committed).unwrap();
    assert!(outbound(&c).is_empty());
    let b1_group = group(100, 100, 0, 0, 100, 100);
    let zero_group = group(100, 0, 0, 0, 100, 0);
    assert_eq!(held(&c), [b1_group.clone(), zero_group.clone()].concat());
    assert!(c.listener.scoring_state.zero_banks.is_empty());
    // C is not held, but it follows B1 and the zero group.
    let taken = c.listener.take_award().unwrap();
    assert_eq!(taken.batch_id, activity.batch_id);
    let committed = c.commit(&activity).await;
    c.listener.awarded(&activity, committed).unwrap();
    assert!(outbound(&c).is_empty());
    let activity_call = vec![(t, p, 600, 500)];
    assert_eq!(
        held(&c),
        [b1_group.clone(), zero_group.clone(), activity_call.clone()].concat()
    );
    // B2's commit releases everything, in commit order.
    let taken = c.listener.take_award().unwrap();
    assert_eq!(taken.batch_id, b2.batch_id);
    let committed = c.commit(&b2).await;
    c.listener.awarded(&b2, committed).unwrap();
    assert!(held(&c).is_empty());
    assert!(c.listener.scoring_state.held.is_empty());
    let b2_group = group(650, 50, 50, 50, 100, 0);
    let wire = outbound(&c);
    assert_eq!(
        wire,
        [b1_group, zero_group, activity_call, b2_group].concat()
    );
    let mut last: BTreeMap<u16, u32> = BTreeMap::new();
    for (selector, _, total, _) in wire {
        assert!(last.get(&selector).is_none_or(|&t| t <= total));
        last.insert(selector, total);
    }
    // Nothing is held any more: the next credit goes out at once.
    let next = c.driving(4, 5, 5, 0);
    c.listener
        .scoring_state
        .pending_awards
        .push_back(next.clone());
    c.listener.outbound.rpcs.clear();
    let taken = c.listener.take_award().unwrap();
    let committed = c.commit(&taken).await;
    c.listener.awarded(&taken, committed).unwrap();
    assert_eq!(outbound(&c).len(), 6);
    assert!(held(&c).is_empty());
}

/// A busted pursuit's fine (police-r9, TRACED MRO ep2: 104732 -> 103532 for a
/// 1200 fine, updateBalance twice, no ScoreAward) commits alone through the
/// award queue: the bank drops by the fine, the adopted view follows, the
/// presentation is two updateBalance calls with the new balance and no
/// keeper call, and a retried batch takes the fine once.
// Spec: PUR-BST-BNK-001 (partly: starts from a queued withdrawal of 1200, not from a bust; the first example only.)
// Spec: PUR-BST-BNK-003 (partly: asserts two updates with 103532; when they go out relative to the bust's frame is not asserted.)
// Spec: PUR-SUR-BANK-002 (partly: a withdrawal with a bust's values (104732, 1200) is put in directly; no surrender is run and the balance 33054 is not used.)
#[tokio::test]
async fn a_pursuit_fine_leaves_the_bank_with_two_balance_updates() {
    let mut c = case();
    let generation = c.generation();
    nfs_services::bank::set_for_operator(
        c.repository.as_ref(),
        c.account,
        generation,
        nfs_services::bank::Balance(104_732),
        Timestamp(5),
    )
    .unwrap();
    let mut roles = crate::net::players::deployment_tests::content()
        .roles
        .unwrap();
    roles.bank = Some(crate::scene_roles::Bank {
        scene: nfs_content::assets::scene_key("levels/genesis01/gameplay"),
        serializer: 1,
    });
    c.listener.roles = Some(roles);
    let request = AwardRequest {
        withdrawal: Some(1_200),
        ..c.driving(7, 0, 0, 0)
    };
    let committed = c.commit(&request).await;
    assert!(!committed.replayed);
    c.listener.awarded(&request, committed).unwrap();
    let rpcs = c.drain();
    let banks: Vec<u32> = rpcs
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::Bank(balance) => Some(balance.amount),
            _ => None,
        })
        .collect();
    assert_eq!(banks, [103_532, 103_532]);
    assert!(scores(&rpcs).is_empty(), "{rpcs:?}");
    assert_eq!(rpcs.len(), 2, "{rpcs:?}");
    let persistent = c.listener.persistent.as_ref().unwrap();
    assert_eq!(persistent.balance().0, 103_532);
    let again = c.commit(&request).await;
    assert!(again.replayed);
    let saved = c.repository.snapshot(c.account).unwrap();
    assert_eq!(
        nfs_services::bank::Balance::from_snapshot(&saved)
            .unwrap()
            .0,
        103_532
    );
}

#[path = "achievement_calls.rs"]
mod achievement_calls;
