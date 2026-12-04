// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The session's police pursuit (#409): the client's calls on the Cops
//! sub-level and the pursuit's ghosts are claimed here, passed to a
//! [`Session`] once per world tick, and its carriers go out through
//! [`wire`].
//!
//! The trigger: in all nine official fixture creations the client's Cops
//! sub-level selector 4 method 0 report `[Cops, cop, pursued]` comes
//! 0.05-0.24 s before the creation and names the creation's cop in 8 of 9
//! (research note "Pursuit specification - 2026-12-03" §11.7). Which report
//! starts a pursuit is untraced. INFERRED rule used here: the first report
//! naming a cop the session still has and a participant of one of its
//! players while no pursuit lives starts one, created inactive with
//! nothing remembered, at the free-roam heat range of the completed outlaw
//! chapters (none completed: [`crate::pursuit::free_roam_range`] with 0;
//! the chapter count is NOT MODELLED). The illegalactivityplb and the mode
//! go out together in the report's tick.
//!
//! A lead, not a rule (§11.9, the trigger lead): the official host often
//! works in two stages. It creates an illegalactivityplb 0.11-0.18 s after
//! the first report of a series naming the human, and the mode follows
//! only sometimes, after an untraced decision. The eight E1026 plbs
//! (human 362): 175.580 report `[222, 9, 362]` (row 8739) -> plb 983 AND
//! mode 985 in one row at 175.690 (row 8746), with no plb-only window;
//! plb 1686 at 298.892 (row 15282) -> mode 1692 at 299.093 (code 2 at
//! 301.793) with no client Cops selector 4 method 0 report anywhere in
//! 177.9-436.5 s (every target checked), a pursuit with no sighting
//! report at all; 436.579 -> plb 2314 at
//! 436.693, deleted 442.093 with no mode; 442.170 -> plb 2352 at 442.294,
//! the mode exactly 5.000 s later at 447.294; 547.831 -> plb 2943 at
//! 547.994, deleted 553.294 with no mode; 580.044 -> plb 3057 at 580.194,
//! the mode at 580.398; plb 3088 at 583.994, 0.1 s after the surrender
//! mode's deletion, deleted 590.095 with no mode; 871.810 -> plb 4134 at
//! 871.992, deleted 876.492. Plb and mode creations: E1026 8/4, Manu 10/8,
//! MRO 7/6, outlaw-drag 3/2. (Cop 2560's reports at 695.8-699.3 name
//! participant 108, not the human.) So the sighting report precedes most
//! creations but is not the whole trigger: 298.892 has none, and 175.690
//! has no plb-only stage. NOT MODELLED: the plb-only stage (a plb window
//! of about 5 s), the decision that adds the mode, and a pursuit started
//! without a report. Without them every first report starts a whole
//! pursuit, so a report less than one sighting period (0.87 s) after a
//! pursuit ends starts the next one, where officially only a plb follows
//! (the surrender case's second pursuit).
//!
//! The cops' goals follow the official lists ([`goal_steps`],
//! [`nfs_world::replication::players::ai::PoliceGoals`]): the creation's
//! cop chases, every chasing cop searches at the cooldown, chases again at
//! a re-spot, stops with the handbrake at a bust and wanders with a
//! targetless LookForLawbreakersGoal after the pursuit. NOT MODELLED: cops
//! joining a chase (CopJoin; E1026 462.793 a second cop takes the chase
//! pair) and cops chasing other participants.
//!
//! The held cops ([`Lane::held`]): the traffic keeps the cops the live
//! ghosts reference and the cops the host counts as seeing the racer. A
//! seeing cop that is gone anyway (any retirement the hold does not cover)
//! is reported to the host as removed ([`Session::remove_cop`]), so the
//! hidden time can start: without that a retired cop stays seeing for
//! good and the pursuit never cools down. INFERRED: the host's own
//! CopRemoved decision (`pursuit::host`), its despawn rules untraced.
//!
//! The client's LOGIC events reached on the live mode (the surrender
//! request) are the session's logic inputs. A finished pursuit completes the story
//! objectives its result satisfies; its REP, feedback messages and the
//! busted withdrawal from the bank are not applied. The world loop supplies
//! none of the fines the session leaves to its caller (the behaviour fines
//! Speeding, ExcessiveSpeeding, ObeyingSpeedLimit, WrongWayDriving, Hooning
//! and Racing, Spotted, CopJoin, the roadblock fines and ResistedArrest;
//! `pursuit::host`): they are NOT MODELLED, so a pursuit's total is its
//! activation top-up plus the offences of the client's reports and the
//! periodic fines.
use super::*;
use crate::pursuit::{
    self,
    session::{Carrier, ClientInput, Ghost, Session, Start},
    wire,
};
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};
use nfs_world::replication::players::ai::PoliceGoals;
use std::collections::{BTreeMap, BTreeSet};

/// The Cops sub-level's selector of the client's sighting report.
const SIGHTING_SELECTOR: u16 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Claim {
    /// Cops sub-level selector 4 method 0 `[Cops, cop, pursued]`.
    Sighting {
        cop: u16,
        pursued: u16,
    },
    Input(ClientInput),
    /// A call on a pursuit ghost the session does not model.
    Dropped,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Lane {
    session: Option<(Session, wire::Live, u16)>,
    /// The cops the live ghosts reference: every cop at the creation (the
    /// illegalactivityplb's fields 5 and 6; the mode's `[cop, pursued]`)
    /// and the cops of a later CopMap. Held from the traffic's distance
    /// retirement, with the seeing cops ([`Self::held`]).
    referenced: BTreeSet<u16>,
    /// The cops on the pursuit's goal lists, with their current list.
    chasers: BTreeMap<u16, PoliceGoals>,
    inputs: Vec<(u64, Claim)>,
    failed: bool,
}

impl Lane {
    /// The cops a live pursuit keeps from the traffic's distance
    /// retirement: the ones its ghosts reference and the ones the host
    /// counts as seeing the racer (a cop spawned after the creation that
    /// reports seeing is named by no ghost, but its method 3 or its removal
    /// is what lets the pursuit cool down). Not every session cop.
    fn held(&self) -> BTreeSet<u16> {
        let Some((session, ..)) = &self.session else {
            return BTreeSet::new();
        };
        self.referenced
            .iter()
            .chain(session.host().seeing())
            .copied()
            .collect()
    }

    /// Stop taking pursuits: the queued inputs go, and the live pursuit is
    /// handed back for its ghosts' deletion and its chasers' resumption
    /// (its referenced cops and its chasers are kept until that succeeds).
    fn disable(&mut self) -> Option<(Session, wire::Live, u16)> {
        self.failed = true;
        self.inputs.clear();
        self.session.take()
    }
}

/// The sighting that starts a pursuit: the first one naming a cop the
/// session still has (`cops`, after this tick's traffic retirement) and a
/// participant of one of its players (`players`). A cop retired in the
/// same tick, or every cop gone at a garage entry, starts nothing.
fn starting_sighting(inputs: &[(u64, Claim)], cops: &[u16], players: &[u16]) -> Option<(u16, u16)> {
    inputs.iter().find_map(|(_, claim)| match *claim {
        Claim::Sighting { cop, pursued } if cops.contains(&cop) && players.contains(&pursued) => {
            Some((cop, pursued))
        }
        _ => None,
    })
}

/// Whose goals one carrier changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Chasers {
    /// The creation's cop joins the chasers.
    Join(u16),
    /// Every chaser.
    All,
    /// Every chaser halted at a bust.
    Halted,
}

/// The police goal lists a frame's carriers give the cops, in carrier
/// order, after the carrier at the same index (official rows):
///
/// - the mode's creation: its cop chases the pursued (outlaw-drag row
///   41422, E1026 row 23014; E1026 ep4 one frame later, row 30049);
/// - the cooldown (pursuitstatsplb entity 1 `[8]`): every chaser searches
///   (outlaw-drag rows 44062 and 49550, E1026 row 24064: both cops 1119
///   and 1219);
/// - the re-spot (pursuitstatsplb `[10]`): every chaser chases again
///   (outlaw-drag row 44151, one frame after the `[10]` at row 44145,
///   where the goals are emptied; here in its frame, DIVERGENCE);
/// - the outcome (mode entity 5): evaded and surrendered resume the wander
///   pair (E1026 row 30173 with the code 2; row 24599, one frame before
///   the code 3, here in its frame); busted halts the cop with a
///   handbrake ScriptedInputGoal (MRO 608.949 row 30927, actor 1695);
/// - the end row (the illegalactivityplb's deletion): a halted cop takes
///   the wander pair (MRO 621.047 row 31563, actor 1695, 0.1 s before the
///   end row of 621.147; the ScriptedInputGoal was deleted alone one frame
///   earlier, row 31558). Observed for the same cop: actor 1695 takes the
///   chase pair at the creation (row 29293), the halt at the bust and the
///   wander pair at the end.
///
/// INFERRED, from one cop per outcome: that every chaser follows the
/// outcome step. E1026 ep3's evade rests on the creation cop 1119 alone
/// (row 24599); its joining cop 1219 took the wander pair during the
/// cooldown at 469.792 (row 24220), 7.1 s before the code 3. The bust
/// rests on MRO's one cop 1695. A joining cop's own release is NOT
/// MODELLED with CopJoin.
fn goal_steps(pursued: u16, carriers: &[(f64, Carrier)]) -> Vec<(usize, Chasers, PoliceGoals)> {
    use pursuit::Outcome;
    let mut steps = Vec::new();
    for (n, (_, carrier)) in carriers.iter().enumerate() {
        let step = match carrier {
            Carrier::CreateMode(mode) => {
                Some((Chasers::Join(mode.cop), PoliceGoals::Chase(pursued)))
            }
            Carrier::Logic {
                ghost: Ghost::Stats,
                entity: 1,
                events,
            } => match events.as_slice() {
                [8] => Some((Chasers::All, PoliceGoals::Search(pursued))),
                [10] => Some((Chasers::All, PoliceGoals::Chase(pursued))),
                _ => None,
            },
            Carrier::Logic {
                ghost: Ghost::Mode,
                entity: 5,
                events,
            } => match events.as_slice() {
                [code] if *code == Outcome::Busted as u32 => {
                    Some((Chasers::All, PoliceGoals::Halted))
                }
                [_] => Some((Chasers::All, PoliceGoals::Resume)),
                _ => None,
            },
            Carrier::Delete(Ghost::IllegalActivity) => Some((Chasers::Halted, PoliceGoals::Resume)),
            _ => None,
        };
        steps.extend(step.map(|(who, goals)| (n, who, goals)));
    }
    steps
}

fn route(body: BitSpan<'_>) -> Option<(Vec<u16>, u16, u32)> {
    let e = Envelope::decode(
        body,
        Limits {
            max_input_bits: 4096,
            max_references: 32,
            max_payload_bytes: 256,
        },
    )
    .ok()?;
    let r = e.route(RouteProfile::ClientSend).ok()?;
    Some((e.references().to_vec(), r.selector(), r.method_index()))
}

/// What one client call is to the pursuit lane, if anything.
pub(super) fn claim(
    players: &Players,
    cops: &[u16],
    live: Option<&wire::Live>,
    body: BitSpan<'_>,
) -> Option<Claim> {
    let (refs, selector, method) = route(body)?;
    let target = *refs.first()?;
    let cops_scene = players
        .objects()
        .scene(crate::traffic_content::population::COPS_SCENE);
    if Some(target) == cops_scene {
        let cop = *refs.get(1)?;
        if !cops.contains(&cop) {
            return None;
        }
        if selector == SIGHTING_SELECTOR
            && method == 0
            && let &[_, _, pursued] = refs.as_slice()
            && players.player_participants().any(|p| p == pursued)
        {
            return Some(Claim::Sighting { cop, pursued });
        }
        // The client's other Cops sub-level reports naming one of the
        // session's cops (nine fixtures: selector 0 methods 6, 7 and 8
        // `[Cops, cop]`, selector 11 method 0 `[Cops, cop, vehicle]`, and
        // sightings of non-players). NOT MODELLED: no official host answer
        // to them is identified; they are accepted without effect.
        return matches!(selector, 0 | SIGHTING_SELECTOR | 11).then_some(Claim::Dropped);
    }
    let live = live?;
    let role = live
        .ids
        .iter()
        .find_map(|(ghost, &id)| (id == target).then_some(*ghost))?;
    let method8 = u8::try_from(method).ok();
    Some(match (role, selector, method8) {
        (Ghost::Mode, 46, Some(method)) => match refs.get(1) {
            Some(&participant) => Claim::Input(ClientInput::Visibility {
                method,
                participant,
            }),
            None => Claim::Dropped,
        },
        (Ghost::Mode, 0, Some(method)) => Claim::Input(ClientInput::ModeRoot { method }),
        (Ghost::IllegalActivity, 1 | 4 | 8, Some(0)) => {
            Claim::Input(ClientInput::IllegalActivity {
                selector: selector as u8,
            })
        }
        _ => Claim::Dropped,
    })
}

/// What one client LOGIC message is to the pursuit lane: an event reached
/// on the live mode is a logic input; anything else is not the lane's.
pub(super) fn logic(
    live: Option<&wire::Live>,
    message: &nfs_world::logic::Message,
) -> Option<Claim> {
    let nfs_world::logic::Message::Reached { event, target, .. } = message else {
        return None;
    };
    (live?.ids.get(&Ghost::Mode) == Some(&target.ghost)).then_some(Claim::Input(
        ClientInput::Logic {
            entity: target.entity,
            event: *event,
        },
    ))
}

impl PlayerListener {
    fn pursuit_hosting(&self) -> Option<std::sync::Arc<pursuit::Hosting>> {
        self.progression
            .as_ref()?
            .pursuit
            .as_ref()
            .map(|h| h.0.clone())
    }
    fn pursuit_cops(&self) -> Vec<u16> {
        self.traffic_population
            .as_ref()
            .map(|p| p.cops())
            .unwrap_or_default()
    }

    /// Claim a client call for the pursuit lane; it is applied at the next
    /// world tick at its arrival time.
    pub(super) fn pursuit_claims_rpc(&mut self, players: &Players, body: BitSpan<'_>) -> bool {
        if self.pursuit.failed || self.pursuit_hosting().is_none() {
            return false;
        }
        let cops = self.pursuit_cops();
        let live = self.pursuit.session.as_ref().map(|(_, live, _)| live);
        match claim(players, &cops, live, body) {
            Some(claim) => {
                if self.pursuit.inputs.len() < 256 {
                    self.pursuit.inputs.push((self.world_ms, claim));
                }
                true
            }
            None => false,
        }
    }

    /// Report a finished pursuit to the story: every pursuit objective its
    /// result completes (`Content::pursuit_objectives`, contracts compiled
    /// at start) is completed through the account worker, like an elapsed
    /// delay. Only a participant this connection owns is reported.
    ///
    /// NOT MODELLED: the busted withdrawal from the bank
    /// (`pursuitscoring_busted`, never observed on the wire), the result's
    /// REP and the authored feedback messages (escaped, busted, too short).
    fn report_pursuit(&mut self, finished: Option<(u16, pursuit::PursuitResult)>) {
        let Some((pursued, result)) = finished else {
            return;
        };
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return;
        };
        let Some(player_index) =
            self.players
                .runtime_index(HOST_SELECTOR as u8, self.persona, pursued)
        else {
            return;
        };
        let objectives = match progression.pursuit_objectives(&result, loaded) {
            Ok(objectives) => objectives,
            Err(error) => {
                tracing::warn!(?error, "pursuit result not reported");
                return;
            }
        };
        for objective in objectives {
            tracing::info!(objective, pursued, "pursuit result completes an objective");
            self.story_pending
                .push_back(crate::net::items::story::Request {
                    participant: pursued,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action: crate::net::items::story::Action::Complete { objective },
                });
        }
    }

    /// A client LOGIC event reached on the live pursuit's mode (the
    /// surrender request, research note section 11.2): the session's
    /// `ClientInput::Logic`.
    pub(super) fn pursuit_claims_logic(
        &self,
        message: &nfs_world::logic::Message,
    ) -> Option<Claim> {
        if self.pursuit.failed {
            return None;
        }
        logic(
            self.pursuit.session.as_ref().map(|(_, live, _)| live),
            message,
        )
    }

    /// Queue the logic events claimed in a pass for the next world tick.
    pub(super) fn pursuit_logic(&mut self, claims: Vec<Claim>) {
        for claim in claims {
            if self.pursuit.inputs.len() < 256 {
                self.pursuit.inputs.push((self.world_ms, claim));
            }
        }
    }

    /// The cops a live pursuit keeps from the traffic's distance
    /// retirement: the ones its ghosts reference ([`Lane::held`]).
    pub(super) fn pursuit_held_cops(&self) -> BTreeSet<u16> {
        self.pursuit.held()
    }

    /// Delete a live pursuit's ghosts at once, with no outcome, when the
    /// player leaves the world (the traffic retires every car, its cops
    /// too). NOT MODELLED: how the official host ends a pursuit on a garage
    /// entry or a map travel is untraced (research note section 7); no
    /// result is reported.
    pub(super) fn abandon_pursuit(&mut self) -> Result<(), replication::Error> {
        let Some((_, live, pursued)) = self.pursuit.session.clone() else {
            return Ok(());
        };
        // Every cop retires in the same tick: no goal to give back.
        self.delete_pursuit_ghosts(live, pursued, &[])?;
        tracing::info!(pursued, "pursuit abandoned: the player left the world");
        self.pursuit.session = None;
        self.pursuit.referenced.clear();
        self.pursuit.chasers.clear();
        self.pursuit.inputs.clear();
        Ok(())
    }

    /// Delete the ghosts of a pursuit in one transaction, giving each of
    /// `resumed` (cops the session still has) the wander pair
    /// ([`PoliceGoals::Resume`]) in the same transaction.
    fn delete_pursuit_ghosts(
        &mut self,
        mut live: wire::Live,
        pursued: u16,
        resumed: &[u16],
    ) -> Result<(), replication::Error> {
        let Some(hosting) = self.pursuit_hosting() else {
            return Ok(());
        };
        let mut players = self.players.clone();
        let mut out = wire::Out::default();
        let cops = self.pursuit_cops();
        for ghost in [
            Ghost::IllegalActivity,
            Ghost::RoadblockCollision,
            Ghost::BustedSequence,
            Ghost::Mode,
        ] {
            hosting.wire.apply(
                &mut players,
                &mut live,
                &wire::Context {
                    pursued,
                    cops: &cops,
                    others: &[],
                    seconds: self.world_ms as f64 / 1000.,
                },
                &pursuit::session::Carrier::Delete(ghost),
                &mut out,
            )?;
        }
        let population = self.traffic_population.as_ref();
        for &cop in resumed {
            let Some(key) = population.and_then(|p| p.cop_key(cop)) else {
                continue;
            };
            let changes = players.set_ai_police_goals(
                HOST_SELECTOR as u8,
                self.persona,
                key,
                PoliceGoals::Resume,
            )?;
            out.records.extend(changes.records);
            out.deleted.extend(changes.deleted);
        }
        let entries = traffic::ai_entries(out.records, &[], out.calls, out.deleted)?;
        self.players = players;
        self.queue_entries(entries);
        Ok(())
    }

    /// Stop hosting pursuits after a fault: the live pursuit's ghosts are
    /// deleted on the client, with no outcome, so that its cops are no
    /// longer held, and its chasers take the wander pair. INFERRED: the
    /// official post-pursuit list ([`PoliceGoals::Resume`]); a fault has no
    /// official counterpart. If even the deletion fails, the pursuit stays
    /// recorded and its referenced cops and chasers stay as they were: the
    /// state refuses to remove a participant a ghost still references.
    pub(in crate::net) fn disable_pursuit(&mut self) {
        let Some((session, live, pursued)) = self.pursuit.disable() else {
            self.pursuit.chasers.clear();
            return;
        };
        let chasers: Vec<u16> = self
            .pursuit
            .chasers
            .iter()
            .filter(|&(_, &goals)| goals != PoliceGoals::Resume)
            .map(|(&cop, _)| cop)
            .collect();
        match self.delete_pursuit_ghosts(live.clone(), pursued, &chasers) {
            Ok(()) => {
                self.pursuit.referenced.clear();
                self.pursuit.chasers.clear();
            }
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "disabled pursuit's ghosts not deleted; its cops stay held"
                );
                self.pursuit.session = Some((session, live, pursued));
            }
        }
    }

    pub(in crate::net) fn advance_pursuit(
        &mut self,
        now_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(hosting) = self.pursuit_hosting() else {
            return Ok(());
        };
        if self.pursuit.failed || self.outbound.sections.len() >= MAX_PENDING {
            return Ok(());
        }
        let seconds = |ms: u64| ms as f64 / 1000.;
        let mut lane = self.pursuit.clone();
        let inputs = std::mem::take(&mut lane.inputs);
        let mut players = self.players.clone();
        let cops = self.pursuit_cops();
        let mut out = wire::Out::default();
        let mut finished = None;
        let carriers;
        match &mut lane.session {
            None => {
                // The traffic advanced first in this tick: a cop it retired
                // (distance, or every cop at a garage entry) is gone here.
                let participants: Vec<u16> = players.player_participants().collect();
                let Some((cop, pursued)) = starting_sighting(&inputs, &cops, &participants) else {
                    self.pursuit = lane;
                    return Ok(());
                };
                let range =
                    pursuit::free_roam_range(&hosting.rules, 0).ok_or(replication::Error::Shape)?;
                let (session, created) = Session::start(Start {
                    rules: hosting.rules.clone(),
                    timings: hosting.timings.clone(),
                    now: seconds(now_ms),
                    pursued,
                    cop,
                    chase_flag: false,
                    range,
                    remembered: &[],
                    active: None,
                })
                .map_err(|_| replication::Error::Shape)?;
                tracing::info!(cop, pursued, "pursuit created on a cop sighting");
                carriers = created;
                lane.session = Some((session, wire::Live::default(), pursued));
            }
            Some((session, _, pursued)) => {
                let client: Vec<(f64, ClientInput)> = inputs
                    .iter()
                    .filter_map(|&(at, claim)| match claim {
                        Claim::Input(input) => Some((seconds(at.min(now_ms)), input)),
                        _ => None,
                    })
                    .collect();
                let frame = session
                    .frame(seconds(now_ms), &client)
                    .map_err(|_| replication::Error::Shape)?;
                for (n, taken) in frame.inputs.iter().enumerate() {
                    if let Err(refused) = taken {
                        tracing::info!(?refused, input = ?client[n].1, "pursuit input refused");
                    }
                }
                let mut all = frame.carriers;
                let mut result = frame.result;
                // A seeing cop the session no longer has (retired by a path
                // the hold does not cover, or reported after it went) is
                // removed from the host's seeing set (module docs).
                let gone: Vec<u16> = session
                    .host()
                    .seeing()
                    .iter()
                    .copied()
                    .filter(|cop| !cops.contains(cop))
                    .collect();
                for cop in gone {
                    if session.finished() {
                        break;
                    }
                    let removed = session
                        .remove_cop(seconds(now_ms), cop)
                        .map_err(|_| replication::Error::Shape)?;
                    tracing::info!(cop, "seeing cop removed: the session no longer has it");
                    all.extend(removed.carriers);
                    result = result.or(removed.result);
                }
                if let Some(result) = &result {
                    tracing::info!(?result, "pursuit finished");
                    finished = Some((*pursued, *result));
                }
                if let Some(at) = session.ignored_prompt_due(&hosting.timings, seconds(now_ms)) {
                    let frame = session
                        .decide(seconds(now_ms), |p, now| {
                            p.activate(now, nfs_content::pursuit::Activation::IgnoredSurrender)
                        })
                        .map_err(|_| replication::Error::Shape)?;
                    tracing::info!(at, "pursuit activated: surrender prompt ignored");
                    all.extend(frame.carriers);
                }
                carriers = all;
            }
        }
        if let Some((session, live, pursued)) = &mut lane.session {
            let others: Vec<u16> = players
                .player_participants()
                .filter(|p| !cops.contains(p))
                .collect();
            let steps = goal_steps(*pursued, &carriers);
            let population = self.traffic_population.as_ref();
            for (n, (at, carrier)) in carriers.iter().enumerate() {
                hosting.wire.apply(
                    &mut players,
                    live,
                    &wire::Context {
                        pursued: *pursued,
                        cops: &cops,
                        others: &others,
                        seconds: *at,
                    },
                    carrier,
                    &mut out,
                )?;
                match carrier {
                    Carrier::Create(Ghost::IllegalActivity) => {
                        lane.referenced.extend(cops.iter().copied());
                    }
                    Carrier::CreateMode(mode) => {
                        lane.referenced.insert(mode.cop);
                    }
                    Carrier::CopMap(map) => lane
                        .referenced
                        .extend(map.iter().copied().filter(|p| cops.contains(p))),
                    _ => {}
                }
                for &(_, who, goals) in steps.iter().filter(|(at, ..)| *at == n) {
                    let targets: Vec<u16> = match who {
                        Chasers::Join(cop) => vec![cop],
                        Chasers::All => lane.chasers.keys().copied().collect(),
                        Chasers::Halted => lane
                            .chasers
                            .iter()
                            .filter(|&(_, &g)| g == PoliceGoals::Halted)
                            .map(|(&cop, _)| cop)
                            .collect(),
                    };
                    for cop in targets {
                        let Some(key) = population.and_then(|p| p.cop_key(cop)) else {
                            lane.chasers.remove(&cop);
                            continue;
                        };
                        let changes = players.set_ai_police_goals(
                            HOST_SELECTOR as u8,
                            self.persona,
                            key,
                            goals,
                        )?;
                        out.records.extend(changes.records);
                        out.deleted.extend(changes.deleted);
                        lane.chasers.insert(cop, goals);
                    }
                }
            }
            if session.finished() {
                tracing::info!("pursuit ghosts deleted");
                lane.session = None;
                lane.referenced.clear();
                lane.chasers.clear();
            }
        }
        if out.records.is_empty() && out.calls.is_empty() && out.deleted.is_empty() {
            self.pursuit = lane;
            self.report_pursuit(finished);
            return Ok(());
        }
        let entries = traffic::ai_entries(out.records, &[], out.calls, out.deleted)?;
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            return Ok(());
        }
        self.players = players;
        self.pursuit = lane;
        self.queue_entries(entries);
        self.report_pursuit(finished);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
