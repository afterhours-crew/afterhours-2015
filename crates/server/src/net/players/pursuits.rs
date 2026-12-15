// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The session's police pursuit (#409): the client's calls on the Cops
//! sub-level and the pursuit's ghosts are claimed here, passed to a
//! [`Session`] once per world tick, and its carriers go out through
//! [`wire`].
//!
//! The trigger (police-r7, TRACED, research note "Pursuit specification -
//! 2026-12-03" §11.12): each player's participant has a
//! [`Tracker`]. The client's Cops sub-level selector 4 method 0 report
//! `[Cops, cop, pursued]` is the sighting callback: the first cop of a
//! series creates the racer's illegalactivityplb alone, the plb's road
//! query raises the speeding and wrong-way offences, and its Racing poll
//! the Racing offence, on the host's 1/30 s update walks (`scoring::walk_road`,
//! [`PlayerListener::pursuit_racing`], lane-frame §11.48;
//! Hooning by drift on the update walks), and the plb's own RpcBool calls (selectors 1, 4 and 8)
//! are the collision offences, before and during the pursuit: every one
//! goes through the racer's tracker, whose limiter is the client's one
//! limiter per racer and action (TRACED 0x14462ca20, called by
//! onActionDetected on both paths), and only a passed one reaches the
//! pursuit (a plb call in a pursuit as the session's client input, a road
//! query offence as [`Tracked::Fine`]). The plb's offences reach
//! onActionDetected as events of its IllegalActivityInterface, mapped to
//! actions by event id (TRACED: handler 0x14462d090 -> 0x14462d1d6, map
//! built at 0x1446313e0; `pursuit::Pursuit::charge_and_publish`). Which
//! client call fires which of the plb's events is NOT TRACED: selectors 4,
//! 8 and 1 as CopSmash, VehicleCollision and ObjectSmash are the fixtures'
//! correlation (research spec §11.12, §11.15). The plb's near-miss call
//! is selector 2 (police-r10 decision 7, [`plb_action`]), claimed like the
//! others and passed through the racer's limiter as VehicleNearMiss (map
//! entry 328387521 -> 8, TRACED; the selector's mapping INFERRED). A
//! remembered offence that is a pursuit trigger creates the mode, naming
//! `seen[0]`, with the remembered fines as its snapshot (a total above the
//! surrender threshold creates it
//! active, BustingEnabled); the mode joins the plb's ghosts. An emptied
//! seen list deletes a plb no mode named. The heat range is the free-roam
//! one of the outlaw threads the player's committed story has completed
//! ([`crate::pursuit::free_roam_range`] indexed by
//! [`crate::pursuit::completed_outlaw_threads`]: 4 before chapter one, 8 after it,
//! and 15 after chapter three), or inside an
//! event instance with a PursuitHeatInstance its range (TT020: `[5, 7]`,
//! lane-tt020b, `instance_range`). The surrender prompt is TRACED `updatePrompt` on the
//! racer's speed ([`Session::prompt`]). A sighting during the pursuit is
//! the join path ([`Session::join_cop`], TRACED 0x1446357d0): the cop
//! joins the CopMap above heat 1 and a join below the CopLimit owes the
//! CopJoin fine, passed through the racer's limiter. The cops' distances
//! for the ChaseInterface, the fine uplift and the busting meter are the
//! stand-in cops' own poses (the official host's cop simulation is not
//! modelled). NOT MODELLED here: a second racer's pursuit while one lives
//! (its trigger resets its tracker and deletes its plb).
//!
//! Superseded by the trace (kept as the official record, §11.9): the official host often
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
//! participant 108, not the human.) So the recording client's sighting
//! report precedes most creations but not all: 298.892 has none in its
//! flow, and 175.690 has no plb-only stage (a trigger in the series' first
//! report). The official server has no cop vision of its own: it creates a
//! racer's tracker only on a received sighting call, from any connection
//! (TRACED: the handler 0x14462c2e0 has one reference, its registration in
//! the tracker's call table, reads nothing about the sending connection,
//! and the host never sends itself the call; the dedicated host holds no
//! player slot and runs no client realm, INFERRED for EA's own binary). A
//! creation before the recording client's report (MRO plb 5416) came from
//! another connected player's client (INFERRED by elimination), which a
//! one-connection recording does not hold; E1026 plb 1686 (298.892) has not
//! had that check. Sources: cache/scratch/post-prologue/r28/sighting/
//! DECISION.md and r29/DECISION.md, server
//! specs/proposals/pursuit-opening-solo-official.md. This server does the
//! same: sightings come only from client reports, from any player.
//!
//! The cops' goals follow the official lists ([`goal_steps`],
//! [`nfs_world::replication::players::ai::PoliceGoals`]): the creation's
//! cop chases, every chasing cop searches at the cooldown, chases again at
//! a re-spot, stops with the handbrake at a bust and wanders with a
//! targetless LookForLawbreakersGoal after the pursuit; a joining cop
//! chases and a cop the ChaseInterface drops wanders ([`Chasers`]). NOT
//! MODELLED: cops chasing other participants.
//!
//! The held cops ([`Lane::held`]): the traffic keeps the participants of
//! the cops the live ghosts reference (a dropped cop too, until the mode
//! ends) and of the cops the host counts as seeing the racer; a despawn
//! takes only a held cop's car and actor. A
//! seeing cop that is gone anyway (any retirement the hold does not cover)
//! is reported to the host as removed ([`Session::remove_cop`]), so the
//! hidden time can start: without that a retired cop stays seeing for
//! good and the pursuit never cools down. INFERRED: the host's own
//! CopRemoved decision (`pursuit::host`), its despawn rules untraced.
//!
//! The client's LOGIC events reached on the live mode (the surrender
//! request) are the session's logic inputs. A finished pursuit completes the story
//! objectives its result satisfies, an escape credits its REP 3.5 s after
//! the code 3 and a bust or surrender takes its fine from the bank.
//! The active Outlaw objective selects the driver's escape or retry message.
//! `PlayerListener::report_pursuit` queues it for the saved inbox and phone.
//! Of the fines the
//! session leaves to its caller (`pursuit::host`) the world loop supplies
//! the plb road query's Speeding, ExcessiveSpeeding, ObeyingSpeedLimit and
//! WrongWayDriving, the plb's Racing poll, its drift, donut and burnout
//! Hooning (on the host's 1/30 s update walks; lane-tt020 for the donut and
//! burnout chains), the join's CopJoin, the re-spot's Spotted and the
//! RoadblockManager's RoadblockDeploy and RoadblockSmash
//! ([`pursuit::roadblocks`], through the tracker) and the busting meter's
//! ResistedArrest (police-r13 fix, [`pursuit::session::Session::resisted_arrest`]),
//! so a pursuit's total is its remembered fines, its activation top-up, the
//! passed offences of the client's plb calls, the road query, the Hooning,
//! the Racing poll, the joins, the re-spots, the roadblocks, ResistedArrest
//! and the periodic fines.
//!
//! The dispatch manager ([`pursuit::dispatch`], police-r7 trace): every
//! live cop has an entry (S1); a cop's Cops selector 11 request naming a
//! roaming rival's or a running event's AI opponent's vehicle is granted
//! the soft chase `Chase(racer)` +
//! LookForLawbreakers `{0, true}` (S2); a soft-chasing cop that does not
//! face a human racer refuses that racer's triggers but CopSmash and
//! CopTakedown (S3, the tracker's refusing set, set each tick and at the
//! racer's first sighting); a soft chase whose racer's car is gone or more
//! than 800 m from the cop is released to the wander pair (S4); the mode's
//! creation and CopMaps hold their cops, and a ChaseInterface drop or its
//! end releases them (S5). The drop's release is OBSERVED, not traced in
//! the client: the host's selector 46 method 1 names the dropped cop in
//! the drop's row or up to 0.2 s later for each of drag ep4's 10 drops
//! (11 cops: rows 76509, 78254, 78308, 78455, 87847 (two), 92515, 95119,
//! 96415, 110238, 114347,
//! `police-r4-trace/cop-rows/pursuit-tl/pursuit-tl-outlaw-drag.tsv`), and
//! police-r7 saw it for Manu cops 30 and 37; INFERRED: it is the S5
//! removal, taken here in the drop's tick. The same calls in the row where
//! a chasing cop's vehicle goes and its Cops bind is released (`s12 m1`),
//! mode 6328's rows 128233 (cop 1632), 140708 (6275, 2860), 142330 (2859),
//! 144429 (5981) and 145043 (6709), are a ChaseInterface drop followed by
//! S6 in the same update (police-r13, `lane-cops` round): the despawn
//! 0x144618920 skips a cop with holds (TRACED 0x1446189b4), so a cop the
//! mode holds never loses its car to S6, and each of those cars was past
//! the drop radius at its removal (1632 806.7 m past Outer 800; 2860, 2859
//! and 6709 past Excess(4) 425 m, INFERRED from their racer's speed after
//! the last samples at 401.6, 431.5 and 406.6 m; 8146 425.2 m at +775.4, r6
//! `dropfit-events.tsv`). Official 8146 stayed in the mode 426-441 m from
//! the racer at +582-+586 and 416-419 m at +612-+616 with no removal
//! (`grounding/police/poses/drag-ep4.tsv`). Before (police-r12) a held cop
//! lost its car when it crossed 400 m from every human (a CONSTRUCTED
//! vehicle-loss removal): drag ep4's 745, standing in for 8146, departed at
//! +581.5 and the third cooldown came at +710.4 against +823.2.
//! A released cop with no holds 400 m or more from every human is despawned
//! (S6, [`PlayerListener::pursuit_despawnable_cops`]); one the live ghosts
//! name ([`Lane::held`]) departs instead: its car and actor go, its slot is
//! free and its participant stays until no ghost names it
//! (`Population::hold_cops`). The cops come from the traffic population's
//! cop pool (the traced free list of every linked D1-D4 spawn slot with
//! its 400 m view rule and RequiredHeat gate, `traffic_content::population`;
//! no extra cop is spawned for a pursuit). NOT MODELLED: the actor's
//! flag_a write at a grant (officially true at E1026 row 22256; ours are
//! created true). Grants run at the end of the tick, so a trigger
//! in the grant's own tick is not yet refused (one 50 ms tick).
use super::*;
use crate::pursuit::{
    self, UpdatePass,
    session::{Carrier, ClientInput, Ghost, Session, Start, WalkFine},
    tracker::{Event as Tracked, FineClock, Tracker},
    wire,
};
use nfs_content::pursuit::Action;
use nfs_protocol::world::{
    BitSpan,
    rpc::{Envelope, Limits, RouteProfile},
};
use nfs_world::replication::players::ai::PoliceGoals;
use std::collections::{BTreeMap, BTreeSet};

/// The Cops sub-level's selector of the client's sighting report.
const SIGHTING_SELECTOR: u16 = 4;
/// The Cops sub-level's selector of the client's soft-chase request
/// (E1026: 13 calls `[Cops, cop, vehicle]`, 7 argument bits).
const SOFT_CHASE_SELECTOR: u16 = 11;
/// Bound on the queued awards an escape adds to (the activity credits' bound).
const MAX_QUEUED_AWARDS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Claim {
    /// Cops sub-level selector 4 method 0 `[Cops, cop, pursued]`.
    Sighting {
        cop: u16,
        pursued: u16,
    },
    Input(ClientInput),
    /// illegalactivityplb RpcBool selectors 1, 4 and 8 method 0 on a
    /// racer's plb before a mode names it: its tracker's offence.
    Plb {
        pursued: u16,
        selector: u8,
    },
    /// Cops sub-level selector 11 method 0 `[Cops, cop, vehicle]`: the
    /// dispatch manager's soft-chase request.
    SoftChase {
        cop: u16,
        vehicle: u16,
    },
    /// A call on a pursuit ghost the session does not model.
    Dropped,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Lane {
    logged_escape: Option<(u16, pursuit::State, u64)>,
    session: Option<(Session, wire::Live, u16)>,
    /// The cops the live ghosts reference: every cop at the creation (the
    /// illegalactivityplb's fields 5 and 6; the mode's `[cop, pursued]`)
    /// and the cops of a later CopMap. Held (their participants kept) until
    /// the pursuit and the racers' plbs are gone, a dropped cop too, with
    /// the seeing cops ([`Self::held`]).
    referenced: BTreeSet<u16>,
    /// The cops on the pursuit's goal lists, with their current list.
    chasers: BTreeMap<u16, PoliceGoals>,
    /// The dispatch manager's cop entries ([`pursuit::dispatch`]).
    dispatch: pursuit::dispatch::Dispatch,
    crashes: pursuit::host::CrashDetector,
    /// The cops the live mode holds in the dispatch manager (S5: added
    /// once, released at a ChaseInterface drop or when the session ends).
    moded: BTreeSet<u16>,
    inputs: Vec<(u64, Claim)>,
    /// Each player's illegal-activity record and its plb before a mode
    /// names it (the plb's ids move to the session at the trigger).
    racers: BTreeMap<u16, Racer>,
    /// The ghosts this lane deleted on any path (the world loop, a garage
    /// entry's abandon, a disable), newest last (bounded): a client call
    /// still in flight may name one ([`PlayerListener::pursuit_claims_rpc`]).
    deleted: std::collections::VecDeque<u16>,
    /// Escape REP grants waiting for their time ([`ESCAPE_REP_DELAY`] after
    /// the code 3): `(due, pursued, rep)`, oldest first (bounded).
    escape_reps: std::collections::VecDeque<(f64, u16, i32)>,
    /// The busted racer's handbrake goal while the busted state holds it
    /// ([`busted_halt`]): `(pursued, goals)`.
    halted: Option<(u16, Vec<u16>)>,
    /// The session's RoadblockManager ([`pursuit::roadblocks`]), from the
    /// first tick with roadblock content.
    roadblocks: Option<pursuit::roadblocks::Manager>,
    /// RECORDED INPUT of a replay ([`pursuit::roadblocks::recorded`]): the
    /// official host's roadblock decisions for the session's pursuits.
    /// `None` on every start of the server itself.
    pub(super) recorded_roadblocks: Option<pursuit::roadblocks::recorded::Replay>,
    /// RECORDED INPUT of a replay ([`pursuit::others`]): the cops other
    /// racers' pursuits hold now, as last given
    /// ([`PlayerListener::set_recorded_other_pursuits`]). `None` on every
    /// start of the server itself: nothing of [`Self::others`] then runs.
    recorded_others: Option<pursuit::others::Input>,
    /// The cops other racers' pursuits hold, as last applied by the tick,
    /// with the tick's own count of what it did.
    others: pursuit::others::Others,
    /// RECORDED INPUT of a replay ([`pursuit::host_motion`]): the traffic
    /// population's count of the samples it took, as last read
    /// ([`PlayerListener::set_recorded_host_motion`]). All zero on every
    /// start of the server itself.
    host_motion: pursuit::host_motion::Tally,
    /// RECORDED INPUT of a replay: the cops whose cars the recording's
    /// host simulates itself now (a sample stands for the car). S6 does
    /// not despawn them. Empty on every start of the server itself.
    host_motion_cops: BTreeSet<u16>,
    /// The last host update walk the racers' plb drift chains ran
    /// ([`Tracker::drift_walk`]).
    walk: Option<u64>,
    /// The IllegalActivityTracker entity in the loaded police scene, plus its
    /// level clock. Racer entries share it and target release leaves it running.
    fine_clock: Option<(u16, FineClock)>,
    /// The requesting mode, scene and patrol serializer. Requests stay queued
    /// until the traffic population commits its registrations and records.
    pub(super) patrols: Vec<(u16, u32, usize)>,
    failed: bool,
    /// When the lane last deleted a finished pursuit's ghosts (its mode):
    /// a creation within [`LATE_START_WITHIN`] of it starts late.
    mode_deleted_at: Option<f64>,
    /// Tests: the racers' poses in place of the world cars' (the hosted
    /// fixture has no world car).
    #[cfg(test)]
    focus: Option<Vec<crate::traffic_content::population::Focus>>,
}

/// Bound on [`Lane::deleted`].
const MAX_DELETED: usize = 256;
/// Bound on [`Lane::escape_reps`] (one per escape; escapes are seconds apart).
const MAX_ESCAPE_REPS: usize = 8;
/// The escape REP's delay after the code 3 (TRACED timing, 18 of 18 official
/// escapes: the lone `s58` grant arrives 3.498-3.799 s after the code 3;
/// E1026 rows 9769 -> 9987 +3.798 and 24604 -> 24793 +3.498, MRO 27991 ->
/// 28201 +3.702, Manu 12601 -> 12788 +3.702; `police-r6-trace/bust-outlaw02/
/// out/rep-rows.txt`). The earliest observed delay, on our 50 ms tick grid:
/// the grant is queued on the first tick at or after the code 3 plus 3.5 s.
/// Which object sends it is not traced; the spread of 0.3 s (one to three
/// host frames) is not modelled.
pub(super) const ESCAPE_REP_DELAY: f64 = 3.5;
/// A pursuit created this soon (seconds) after the lane's previous mode was
/// deleted starts its mode [`LATE_START`] late (proposal
/// `pursuit-chase-starts-late-after-a-recent-pursuit`). OBSERVED, all 13
/// official creations at heat 2 or more (six decodes): the two whose
/// activation charge is not in the creation's snapshot (MRO 2977.884,
/// outlaw-medium 2245.218) were created 3.804 and 4.604 s after the
/// previous mode's deletion; the 11 others 6.703 s or more after it, or
/// with none before. CONSTRUCTED: the midpoint of 4.604 and 6.703. The
/// cause is NOT TRACED.
pub(super) const LATE_START_WITHIN: f64 = 5.65;
/// The late start's delay after the creation: one host packet. OBSERVED:
/// the creation cop's ChaseTargetGoal 0.099 s (MRO row 154834) and
/// 0.097 s (outlaw-medium) after the creation row in those two pursuits;
/// the activation follows on the next HeatEscalation pass.
pub(super) const LATE_START: f64 = 0.1;

/// One racer's tracker and its pre-mode illegalactivityplb.
#[derive(Clone, Debug)]
struct Racer {
    tracker: Tracker,
    plb: wire::Live,
    /// The last road-query tick.
    driven: Option<f64>,
    /// The racer's car's last burnout control state: a report without
    /// wheel data keeps the previous slips
    /// (`nfs_world::scoring::burnout::Controls::from_wire`).
    burnout: Option<nfs_world::scoring::burnout::Controls>,
}

impl Racer {
    fn accepts_fine(&mut self, at: f64, action: Action) -> bool {
        self.tracker
            .offence(at.max(self.tracker.now()), action, 0)
            .iter()
            .any(|e| matches!(e, Tracked::Fine { .. }))
    }
}

/// The plb RpcBool selector's offence (as the session maps it in a
/// pursuit).
fn plb_action(selector: u8) -> Option<Action> {
    match selector {
        1 => Some(Action::ObjectSmash),
        // police-r10 decision 7: selector 2 (`Rpc2` in the plb profile
        // [Root, Rpc1, Rpc2, Rpc3, RpcBool4, ...]) is VehicleNearMiss. The
        // client sends it chunked (a 34-byte message 47 reassembled from
        // Chunk messages), and the decoder's `route` of each official one
        // reads selector 2 (component index 2), method 0 and a 135-bit
        // argument (police-r10 fix0, `plbroute-*.tsv`): drag ep2 row 50370
        // (plb 2373, +169.98, after its outcome, no fine), drag ep4 rows
        // 82784, 97089, 103948, 128120 and 131764 (plb 6315), manu rows
        // 14254, 39548, 49923 and 59162; ten of ten. In drag rows 50370,
        // 103948, 128120 and 131764 the same argument goes in the same row
        // to two more ghosts, selector 7 and selector 5 (drag ep2:
        // drivingstylescoringparticipantlogic 2059 and
        // drivingdataacquisition 2060); rows 82784 and 97089 carry the plb
        // call alone. The plb's
        // RaceVehicleNearMissQueryEntityData (#33) fires #5c8dcef8 to its
        // IllegalActivityInterface.VehicleNearMiss, server-targeted (EBX).
        // Every official near-miss fine follows a selector 2 call by
        // 0.1-0.3 s: manu 2 of 2, drag ep4 5 of 5 (+0.158, +0.130, +0.300,
        // +0.099, +0.129). INFERRED: the host handles it as the other plb
        // events (0x14462d090 -> onActionDetected, action 8). Its argument
        // is not decoded and not needed: only the plb's racer is.
        2 => Some(Action::VehicleNearMiss),
        4 => Some(Action::CopSmash),
        8 => Some(Action::VehicleCollision),
        _ => None,
    }
}

mod diagnostics;

impl Lane {
    /// Whether a pursuit of `participant` is live: from its mode's creation
    /// to the mode's deletion (an event's pursuit instance mode holds the
    /// racer while it is, `events::instance_mode`).
    pub(super) fn pursuing(&self, participant: u16) -> bool {
        self.session
            .as_ref()
            .is_some_and(|(_, _, pursued)| *pursued == participant)
    }
    pub(super) fn holds_racer(&self, participant: u16) -> bool {
        self.session
            .as_ref()
            .is_some_and(|(session, _, racer)| *racer == participant && session.holds_racer())
    }

    /// The cops whose participants a live pursuit keeps
    /// (`Population::hold_cops`): an S6 despawn takes such a cop's car and
    /// actor but leaves its participant until it is no longer held. They
    /// are the ones its ghosts reference and the ones the host counts as
    /// seeing the racer (a cop spawned after the creation that reports
    /// seeing is named by no ghost, but its method 3 or its removal is what
    /// lets the pursuit cool down). Not every session cop.
    ///
    /// A cop the ChaseInterface dropped ([`Session::left`]) stays held: it
    /// is off the CopMap for the rest of the pursuit and no longer seeing,
    /// and its S5 hold is gone, so S6 may despawn it, but the despawn takes
    /// only its car and actor (it departs, `Population::depart`) and its
    /// participant stays until the mode ends, as officially for every
    /// dropped cop (drag ep4, `cops-drag.txt`: 4355 dropped at +71.495,
    /// actor and vehicle deleted at +75.796; 5391 +70.494 and +138.298;
    /// 5386 +74.495 and +140.695; the participants go with the mode, row
    /// 146013 +1368.809). Before police-r12 a CopMap-only cop was released
    /// at its drop, so S6 deleted its participant with its car (police-r11
    /// fix1 DIVERGENCE). A held cop never keeps its car: the hold no longer
    /// stops a despawn (police-r11 fix1), so holding every dropped cop does
    /// not keep the pool's slots taken (review police-r8-0's concern).
    ///
    /// The creation cop departs the same way: drag ep4's creation cop 4046
    /// (the creation's CopMap `[401, 4046]`, the mode's `[cop, pursued]`)
    /// was dropped at +36.993 (row 76498), its LookForLawbreakersGoal, Cops
    /// bind, actor 4054 and vehicle 6059 went at +61.597/+61.697 (rows
    /// 77792/77796) like the CopMap-only cops', and its participant
    /// (created at -375.704, before the vehicle) stayed until the mode's
    /// end, still named by the mode. Ours: S6 despawns it at 400 m, the
    /// traffic deletes its goals, actor and car with the Cops `s12 m1`,
    /// keeps the participant while it is held and frees its pool slot
    /// (`Population::depart`).
    fn held(&self) -> BTreeSet<u16> {
        let session = self.session.as_ref().map(|(s, ..)| s);
        let seeing = session.into_iter().flat_map(|s| s.host().seeing());
        self.referenced.iter().chain(seeing).copied().collect()
    }

    /// Stop taking pursuits: the queued inputs go, and the live pursuit is
    /// handed back for its ghosts' deletion and its chasers' resumption
    /// (its referenced cops and its chasers are kept until that succeeds).
    fn disable(&mut self) -> Option<(Session, wire::Live, u16)> {
        self.failed = true;
        self.inputs.clear();
        self.session.take()
    }

    /// Remember deleted ghost ids ([`Self::deleted`]).
    fn record_deleted(&mut self, ids: &[u16]) {
        for &id in ids {
            if self.deleted.len() >= MAX_DELETED {
                self.deleted.pop_front();
            }
            self.deleted.push_back(id);
        }
    }
}

/// Whose goals one carrier changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Chasers {
    /// The creation's cop, or a cop joining the CopMap, joins the chasers.
    Join(u16),
    /// A cop the ChaseInterface dropped leaves the chasers with the wander
    /// pair. INFERRED from drag ep4's 11 drops (`cops-drag.txt`): six take
    /// the wander pair in the drop's own row (4046 row 76498 +36.993, 5391
    /// row 78247 +70.494, 5386 row 78450 +74.495, 5698 row 92515 +349.095,
    /// 6586 row 95119 +399.598, 5354 row 110238 +696.800), one one frame
    /// later after an emptied list in the drop row (4355 rows 78297/78303,
    /// +71.495/+71.595), and four get an emptied goal list (5426 and 4047
    /// row 87847 +258.498, 4047's vehicle deleted 0.2 s later; 33 row 96409
    /// +424.600, its wander pair 52 s later; 8146 row 114347 +775.400):
    /// what decides the emptied list is NOT TRACED, the wander pair is the
    /// majority's. (E1026 ep3's 1219 at row 24220 took it during the
    /// cooldown, not at a drop.)
    Leave(u16),
    /// A cop the ChaseInterface dropped while another game mode still holds
    /// it leaves the chasers with its orders: the mode's removal lowers its
    /// hold count, and only a count of 0 builds the wander pair (TRACED
    /// 0x144609e30, the dispatch's game-mode remove, slot 1 of the set
    /// listener vtable 0x1422b9590 and reached through it only: `dec dword
    /// [rbx+0x24]; jne` at 0x144609eb4/eb7 skips the build; draft
    /// PUR-DSP-HOLD-003). No capture holds a cop twice at a drop.
    Kept(u16),
    /// Every chaser.
    All,
    /// Every chaser halted at a bust.
    Halted,
    /// Every chaser that took its own list back at the outcome
    /// ([`PoliceGoals::Restore`]): the end row lets it go.
    Restored,
}

fn length([x, y, z]: [f32; 3]) -> f32 {
    (x * x + y * y + z * z).sqrt()
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    length([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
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
/// - the outcome (mode entity 5): at evaded and surrendered every chaser
///   takes the list it had when the pursuit took it
///   ([`PoliceGoals::Restore`]: E1026 row 30173 with the code 2 and row
///   24599, one frame before the code 3, are the wander pair of two cops
///   that were tailing; mro-easy 2970.082 the route pair, 554.949 the lone
///   LookForLawbreakersGoal); busted halts the cop with a handbrake
///   ScriptedInputGoal (MRO 608.949 row 30927, actor 1695);
/// - the closing fine display (result tag 4): release the arresting
///   officer's handbrake. The officer resumes patrol in this update or the
///   next publication (MRO rows 31558/31563, drag row 66253), even if the
///   driver's results sequence is still running;
/// - the end row (the illegalactivityplb's deletion, 3.6 s after an escape
///   and 1.0 s after a surrender): the mode removes its cops from its set
///   and the dispatch's game-mode remove gives a cop whose last hold ends
///   there a NEW wander pair, whatever it held (TRACED 0x144609e30,
///   `r33/cops/TRACE.md`). OBSERVED, 5 of 5 cops still on the recording
///   client then: mro-easy 7068 3012.581 (+3.699 s after its code 3, the
///   end row 3012.482) and 1478 2764.276 (+3.699); E1026 1221 904.594
///   (+3.700; it held a wander pair already), 1229 302.794 (+1.001 after
///   its surrender) and 1733 583.696 (+1.001); here in the end row's
///   update (officially one row later, DIVERGENCE). The timing fits all
///   5; the record's shape fits 4: 1733 took an empty list with `flag_a`
///   true at 583.598 and the pair with `flag_a` absent at 583.696, where
///   ours is one record with `flag_a` true (an open difference, see
///   `Players::set_ai_police_goals`). Only a cop whose hold count reaches
///   0 there takes the pair (draft PUR-DSP-HOLD-003). A cop halted at a
///   bust left the mode at the fine display's close and took its pair
///   there; no second pair is OBSERVED for it (mro-easy 1695: one pair,
///   split as an empty list 620.948 and the pair 621.047, the same open
///   difference).
///
/// INFERRED, from one cop per outcome: that every chaser follows the
/// outcome step. Each of the 9 official outcome lists
/// (`specs/proposals/police-goal-lists-at-a-pursuits-outcome.md`) is the
/// one cop still chasing then: E1026 ep3's evade rests on the creation cop
/// 1119 alone (row 24599); its joining cop 1219 took the wander pair during
/// the cooldown at 469.792 (row 24220), 7.1 s before the code 3. The bust
/// rests on MRO's one cop 1695. The joins and the ChaseInterface's drops
/// add their own steps ([`Chasers::Join`], [`Chasers::Leave`]).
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
                [_] => Some((Chasers::All, PoliceGoals::Restore)),
                _ => None,
            },
            Carrier::ResultTag { tag: 4, .. } => Some((Chasers::Halted, PoliceGoals::Resume)),
            // The end row: the mode lets its cops go (`Session::end_row`,
            // the host's selector 46 method 1 naming each), and a cop whose
            // last hold ends takes the dispatch's wander pair.
            Carrier::Delete(Ghost::IllegalActivity) => {
                Some((Chasers::Restored, PoliceGoals::Resume))
            }
            _ => None,
        };
        steps.extend(step.map(|(who, goals)| (n, who, goals)));
    }
    steps
}

/// The busted racer's goal (EBX `gameplay/cops/gamemodes/
/// bustedgamemodestateprefab`: #2 ControlAiInGameModeState with #3
/// EnableAiOnParticipant `PlayerInclusion_OnlyHuman` and #10
/// ScriptedInputCommand HandBrake 1.0, every other input 0): a
/// ScriptedInputGoal with the handbrake alone, which the Actor's first goal
/// list names with its `flag_a` set (MRO row 30927: goal 3090 `{selector 0,
/// serial 1, handbrake 0x3F800000}`, actor 402 `flag_a true, refs_a
/// [3090]`; drag ep3 row 65648: goal 5259, actor 440). Released with the
/// lock at the end row (`flag_a false, refs_a []`: drag ep3 row 66269 in
/// free roam; MRO row 31569 restored its time trial's goals instead, NOT
/// MODELLED: a bust inside an event).
fn busted_halt() -> nfs_world::replication::Initial {
    nfs_world::replication::Initial::ScriptedInputGoal(
        nfs_world::replication::scripted_input::Initial {
            selector: 0,
            serial: 1,
            allocation_serial: 0,
            throttle: 0,
            steering: 0,
            brake: 0,
            handbrake: 1f32.to_bits(),
            use_nos: false,
        },
    )
}

/// The pursuit tick's entries ([`traffic::ai_entries`]: its record
/// sections, then its calls in entries of at most `CHUNKS_PER_FRAME`, the
/// deletions with the last) with the first calls in the frame of the last
/// record section (police-r15 fix0, CONSTRUCTED): the official host sends a
/// tick's field changes and calls in that tick's frame when its RPC queue
/// lets it (`outbound` module docs, E1026; the calls are in the row of
/// their milestone or end row in 19 of the 36 such official rows of the
/// ten wire fixtures, in a later send in the other 17: the queue's pacing
/// is NOT TRACED). ai_entries' separate call entry put a transition's field
/// changes and its calls a send or more apart every time (TT020 ep4's end
/// row: field 14 `{0, 0}` and its list calls in two frames).
/// Not when that section creates an object a call names (the client applies
/// a frame's calls on receipt, before its stamped records, E922), nor when
/// the call entry deletes an object the section changes (a section's
/// deletions go before its records), nor when the merged entry would not
/// fit one frame as the session measures it (records, deletions and calls
/// together, [`entry_admitted`]): `ai_entries` sizes its record sections
/// without calls, and a frame past `MAX_REPLICATION_FRAME_BITS` closes the
/// world (E1191). The calls then stay whole in their own entry (police-r15
/// fix1).
fn calls_beside_records(
    mut entries: Vec<(Section, Vec<nfs_world::participants::HostRpc>)>,
) -> Vec<(Section, Vec<nfs_world::participants::HostRpc>)> {
    let Some(first_calls) = entries
        .iter()
        .position(|(section, calls)| !calls.is_empty() && section.records.is_empty())
    else {
        return entries;
    };
    if first_calls == 0 {
        return entries;
    }
    let (section, calls) = &entries[first_calls - 1];
    let (next, next_calls) = &entries[first_calls];
    let named: BTreeSet<u16> = next_calls.iter().flat_map(|c| c.objects()).collect();
    let creates = section
        .records
        .iter()
        .any(|r| r.initial.is_some() && named.contains(&r.id));
    let deletes_changed = section.records.iter().any(|r| next.deleted.contains(&r.id));
    if !calls.is_empty() || section.records.is_empty() || creates || deletes_changed {
        return entries;
    }
    let mut merged = section.clone();
    merged.deleted.extend(next.deleted.iter().copied());
    if !entry_admitted(&merged, next_calls) {
        return entries;
    }
    let (_, next_calls) = entries.remove(first_calls);
    entries[first_calls - 1] = (merged, next_calls);
    entries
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
    departed: &[u16],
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
            // A report still in flight when the host retired its cop names
            // a ghost the host no longer has (police-r9 run: a sighting of
            // traffic cop 2328 arrived 12 ms after its Leave was queued).
            // TRACED for the sighting: the callback 0x14462c2e0 returns at
            // once on a null cop (`test rdx, rdx; je 0x14462c4ff`) or a null
            // racer (`test r8, r8; je 0x14462c4f3`), so the report has no
            // effect. INFERRED: the host resolves the deleted ghost's id to
            // a null reference; selector 0 (accepted without effect for a
            // live cop) and 11 (granted only for a cop the dispatch manager
            // holds) take the same no-effect path.
            //
            // A departed cop (its car and actor deleted, its participant
            // held: `Population::depart`) takes the same path: the client's
            // reports on it name a cop with no car (police-r12 run1: drag
            // ep2's `s0 m8` on 2257 at +159.65 s named our 261, which had
            // departed by the vehicle-loss removal 0.26 s before). INFERRED
            // like the retired case; officially 2257 still had its car then.
            return ((players.objects().retired(cop) || departed.contains(&cop))
                && matches!(selector, 0 | SIGHTING_SELECTOR | SOFT_CHASE_SELECTOR))
            .then(|| {
                tracing::info!(
                    cop,
                    selector,
                    method,
                    "late Cops report on a retired or departed cop"
                );
                Claim::Dropped
            });
        }
        if selector == SIGHTING_SELECTOR
            && method == 0
            && let &[_, _, pursued] = refs.as_slice()
            && players.player_participants().any(|p| p == pursued)
        {
            return Some(Claim::Sighting { cop, pursued });
        }
        // Selector 11 method 0 `[Cops, cop, vehicle]`: the dispatch
        // manager's soft-chase request (`pursuit::dispatch` S2).
        if selector == SOFT_CHASE_SELECTOR
            && method == 0
            && let &[_, _, vehicle] = refs.as_slice()
        {
            return Some(Claim::SoftChase { cop, vehicle });
        }
        // The client's other Cops sub-level reports naming one of the
        // session's cops (nine fixtures: selector 0 methods 6, 7 and 8
        // `[Cops, cop]`, and sightings of non-players). NOT MODELLED: no
        // official host answer to them is identified; they are accepted
        // without effect.
        return matches!(selector, 0 | SIGHTING_SELECTOR | SOFT_CHASE_SELECTOR)
            .then_some(Claim::Dropped);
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
        // The client's completion of the busted sequence (MRO row 31560
        // `s0 m1 [3092, 377]`, drag row 66266).
        (Ghost::BustedSequence, 0, Some(1)) => Claim::Input(ClientInput::SequenceCompleted),
        (Ghost::IllegalActivity, 1 | 2 | 4 | 8, Some(0)) => {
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
    /// The racers a cop may soft-chase (`pursuit::dispatch` S2), by their
    /// vehicle: every AI of this connection with a car that is neither a
    /// traffic or cop car, with their participant and their car's reported
    /// position: the roaming rivals, and the AI opponents of a running
    /// event (TRACED S2, police-r7: E1026 cop 1115's grant names vehicle
    /// 2134, race 2115's opponent; commit a83cebfb's `Chase(t2100)`).
    ///
    /// An event's opponent stops being a racer here once its event stops
    /// running (the human left the mode: its grid's members move to the
    /// outro teardown), so S4 releases a soft chase on it in the next tick,
    /// before the event's end removes its participant (the world refuses
    /// that while a cop's ChaseTargetGoal names it; a Restart takes the car
    /// first, which S4 reads as gone). The release's timing at the event's
    /// end is INFERRED: the official host's order is not traced. A roaming
    /// rival can retire with its car (out of every human's 400 m view and
    /// region) before S4 sees it gone, which the world refused for a
    /// soft-chased rival (police-r13 fix run, won-outlaw-01-stage: rival 902
    /// at world 575.3 s disabled the rivals); the rivals now keep a
    /// soft-chased racer ([`Self::soft_chase_targets`], CONSTRUCTED) until
    /// S4 releases it (its car handed back, or 800 m from the cop).
    pub(super) fn ai_racers(&self, players: &Players) -> BTreeMap<u16, (u16, [f32; 3])> {
        let connection = HOST_SELECTOR as u8;
        let traffic = self.traffic_population.as_ref();
        let Ok(all) = players.ai_participants(connection, self.persona) else {
            return BTreeMap::new();
        };
        let running: BTreeSet<u64> = self
            .event_state
            .running_racers()
            .map(|m| m.selection.car_key)
            .collect();
        all.into_iter()
            .filter_map(|p| {
                let (key, vehicle) = p.car?;
                if traffic.is_some_and(|t| t.owns(key))
                    || (key >= crate::event_ai::KEY_START && !running.contains(&key))
                {
                    return None;
                }
                let at = players
                    .ai_vehicle_physics(connection, self.persona, key)
                    .and_then(|physics| physics.decode([0.; 3]))
                    .ok()?
                    .position;
                Some((vehicle, (p.participant, at)))
            })
            .collect()
    }
    /// Where every AI participant's car is (traffic, cops, roaming and event
    /// racers): the vehicles without a player that keep a nearby roadblock
    /// from being rolled ([`pursuit::roadblocks::Manager::frame_among`]).
    pub(super) fn ai_vehicle_positions(&self, players: &Players) -> Vec<[f32; 3]> {
        let connection = HOST_SELECTOR as u8;
        let Ok(all) = players.ai_participants(connection, self.persona) else {
            return Vec::new();
        };
        all.into_iter()
            .filter_map(|p| {
                let (key, _) = p.car?;
                Some(
                    players
                        .ai_vehicle_physics(connection, self.persona, key)
                        .and_then(|physics| physics.decode([0.; 3]))
                        .ok()?
                        .position,
                )
            })
            .collect()
    }
    /// The outlaw threads this connection's player has completed in its
    /// committed story ([`nfs_content::assets::AssetIndex::pursuit_outlaw_finales`]); none
    /// without a save.
    fn completed_outlaw_threads(&self, hosting: &pursuit::Hosting) -> usize {
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return 0;
        };
        let Ok(restored) = progression.catalog.restore(loaded, progression.settings) else {
            tracing::warn!("pursuit heat cap: the story does not restore; no thread counted");
            return 0;
        };
        let main = restored
            .branch(crate::progression::Branch::Main)
            .objectives();
        pursuit::completed_outlaw_threads(&hosting.outlaw_threads, |id| {
            main.get(&id).is_some_and(|o| o.completed)
        })
    }
    /// The pursuit instance of the event whose game mode holds `pursued`
    /// (`nfs_content::pursuit::instance`), None outside one.
    fn pursuit_instance(
        &self,
        pursued: u16,
    ) -> Option<&nfs_content::pursuit::instance::EventInstance> {
        let (_, event) = self.event_state.game_mode_event(pursued)?;
        self.events
            .as_deref()?
            .get(event)?
            .event()
            .pursuit_instance
            .as_ref()
    }
    /// The creation's heat range inside an event instance (lane-tt020b,
    /// research note §11.50): the mode's heat set-up 0x144601af0 asks the
    /// PursuitHeatManager's range getter 0x14462dd20 for the pursued
    /// participant, which returns the entry a PursuitHeatInstance added for
    /// it (0x14462de21-0x14462de69) and the free-roam range otherwise
    /// (§11.46). A PursuitHeatInstance adds the participants of the groups
    /// its start area's launcher hands it (0x144630640, the `+0x30`
    /// interface registered with that launcher under 0x192280e2) and
    /// erases them when the group goes (0x144630c10); here the event's
    /// game mode's participant from the mode's creation to its teardown
    /// (`events::State::game_mode_event`).
    fn instance_range(&self, pursued: u16) -> Option<nfs_content::pursuit::HeatRange> {
        self.pursuit_instance(pursued)?.range
    }
    /// The event instance with patrols that a human of this session is in
    /// (`(game mode, event scene key, instance)`, the traffic population's
    /// `InstancePool`), the first such human's.
    pub(super) fn pursuit_patrol_instance(
        &self,
    ) -> Option<(
        u16,
        u32,
        std::sync::Arc<nfs_content::pursuit::instance::EventInstance>,
    )> {
        let events = self.events.as_deref()?;
        self.players.player_participants().find_map(|p| {
            let (mode, event) = self.event_state.game_mode_event(p)?;
            let event = events.get(event)?.event();
            let instance = event.pursuit_instance.as_ref()?;
            (!instance.patrols.is_empty()).then(|| {
                (
                    mode,
                    event.scene_content_key,
                    std::sync::Arc::new(instance.clone()),
                )
            })
        })
    }
    /// The requester's live event game mode, when the requested patrol belongs to it.
    pub(super) fn instance_patrol(
        &self,
        requester: u16,
        site: nfs_content::events::discovery::Endpoint,
    ) -> Option<u16> {
        let (mode, event) = self.event_state.game_mode_event(requester)?;
        let event = self.events.as_deref()?.get(event)?.event();
        (event.scene_content_key == site.scene_key
            && event
                .pursuit_instance
                .as_ref()?
                .patrols
                .iter()
                .any(|p| p.serializer == site.serializer))
        .then_some(mode)
    }
    /// Queue the request for its original game mode, even if a restart occurs before dispatch.
    pub(super) fn queue_patrol(
        &mut self,
        mode: u16,
        site: nfs_content::events::discovery::Endpoint,
    ) {
        if self.pursuit.patrols.len() >= 16 {
            self.pursuit.patrols.remove(0);
        }
        self.pursuit
            .patrols
            .push((mode, site.scene_key, site.serializer));
    }
    fn pursuit_hosting(&self) -> Option<std::sync::Arc<pursuit::Hosting>> {
        self.progression
            .as_ref()?
            .pursuit
            .as_ref()
            .map(|h| h.0.clone())
    }
    fn pursuit_car(&self, racer: u16) -> Option<u16> {
        self.world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == racer && *ready)
            .map(|(&car, _)| car)
    }

    /// IsCrashed (0x3c230e35): the vehicle query at 0x14469f738 copies
    /// the same native flag (0x1441c86d0) that cooldown reads. Sample the
    /// last physics report received by this simulation update.
    fn pursuit_car_crashed(&self, racer: u16, at_ms: f64) -> bool {
        self.pursuit_car(racer)
            .and_then(|car| self.players.physics_at(car, at_ms))
            .is_some_and(|physics| physics.controls.is_crashed())
    }

    /// Whether the racer counts as racing for its plb's Racing poll
    /// ([`tracker::World::racing`]) this tick: held by a mode with one of
    /// the plb's context-reporter categories (`authoredevent`,
    /// `spontaneousevent`, content) and in its event's racing phase, past
    /// the countdown and before its own finish. The phase bound is
    /// INFERRED: no official pursuit started from a plb during a race intro
    /// (manu plb 1142) or after the finish (manu plb 4319, e1026 plb 2943)
    /// with the cop facing; whether the reporter is false there or
    /// tryStart's exclusion set (escapegamemode channel) refuses is not
    /// traced. The plb's road query reads the racer's car on each update
    /// walk (`scoring::walk_road`, in [`Self::advance_pursuit`]); its
    /// drift, donut and burnout chains run on the same walks
    /// ([`Tracker::drift_walk`], [`Tracker::hooning_walk`]). Without an
    /// installed road network (no scoring content) the racer counts as on
    /// a road going its way (CONSTRUCTED fallback, the police-r7
    /// simplification).
    fn pursuit_racing(&self, hosting: &pursuit::Hosting, pursued: u16) -> bool {
        self.event_state.racing_in_event(pursued)
            && self.event_state.matches_held_mode(
                pursued,
                self.events.as_deref(),
                &hosting.racing,
                false,
            ) == Some(true)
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
        if self.pursuit_hosting().is_none() {
            return false;
        }
        if self.pursuit.failed {
            // Disabled: only a late call on a ghost the disable deleted is
            // still the lane's (dropped without effect).
            return self.late_pursuit_call(players, body).is_some();
        }
        let cops = self.pursuit_cops();
        let departed = self
            .traffic_population
            .as_ref()
            .map(|p| p.departed_cops())
            .unwrap_or_default();
        let live = self.pursuit.session.as_ref().map(|(_, live, _)| live);
        let claimed = claim(players, &cops, &departed, live, body)
            .or_else(|| {
                // A call on a racer's plb before its mode.
                self.pursuit.racers.iter().find_map(|(&pursued, racer)| {
                    Some(
                        match claim(players, &cops, &departed, Some(&racer.plb), body)? {
                            Claim::Input(ClientInput::IllegalActivity { selector }) => {
                                Claim::Plb { pursued, selector }
                            }
                            _ => Claim::Dropped,
                        },
                    )
                })
            })
            .or_else(|| self.late_pursuit_call(players, body));
        match claimed {
            Some(claim) => {
                if self.pursuit.inputs.len() < 256 {
                    self.pursuit
                        .inputs
                        .push((self.received_ms.unwrap_or(self.world_ms), claim));
                }
                true
            }
            None => false,
        }
    }

    /// A late call on a pursuit ghost this lane deleted: the client calls
    /// its plb until the deletion reaches it (drag ep2: an ObjectSmash call
    /// 0.1 s before the end row), so a call already in flight names a ghost
    /// the host no longer has. INFERRED: it is dropped without effect (the
    /// host has no object to apply it to; IDs are never reused).
    fn late_pursuit_call(&self, players: &Players, body: BitSpan<'_>) -> Option<Claim> {
        let target = *route(body)?.0.first()?;
        (self.pursuit.deleted.contains(&target) && players.objects().retired(target)).then(|| {
            tracing::info!(target, "late client call on a deleted pursuit ghost");
            Claim::Dropped
        })
    }

    /// Report a finished pursuit to the story: every pursuit objective its
    /// result completes (`Content::pursuit_objectives`, contracts compiled
    /// at start) is completed through the account worker, like an elapsed
    /// delay. Only a participant this connection owns is reported. An
    /// escape's REP is scheduled ([`Self::credit_pursuit_rep`]) and a bust's
    /// or surrender's fine leaves the bank ([`Self::queue_pursuit_fine`]).
    ///
    /// An authored phone reply goes through the same durable account path as an
    /// event result. A reply paired with completion is announced alongside it.
    pub(super) fn report_pursuit(&mut self, finished: Option<(u16, pursuit::PursuitResult)>) {
        let Some((pursued, result)) = finished else {
            return;
        };
        self.credit_pursuit_rep(pursued, &result);
        self.queue_pursuit_fine(pursued, &result);
        let (Some(progression), Some(loaded)) = (&self.progression, &self.persistent) else {
            return;
        };
        let Some(player_index) =
            self.players
                .runtime_index(HOST_SELECTOR as u8, self.persona, pursued)
        else {
            return;
        };
        let reports = match progression.pursuit_reports(&result, loaded) {
            Ok(reports) => reports,
            Err(error) => {
                tracing::warn!(?error, "pursuit result not reported");
                return;
            }
        };
        use crate::net::items::story::{Action, Request};
        for report in reports {
            let objective = report.objective;
            let mut queue = |action| {
                self.story_pending.push_back(Request {
                    participant: pursued,
                    player_index: u32::from(player_index),
                    progression: progression.clone(),
                    action,
                })
            };
            let mut feedback = report
                .feedback
                .into_iter()
                .filter_map(|(hash, serializer)| {
                    let manager = progression.messages.as_ref()?.manager(serializer);
                    if manager.is_none() {
                        tracing::warn!(
                            objective,
                            hash,
                            serializer,
                            "pursuit reply has no bound phone manager"
                        );
                    }
                    manager.map(|manager| (hash, manager))
                });
            if report.completed {
                tracing::info!(objective, pursued, "pursuit result completes an objective");
                queue(match feedback.next() {
                    Some((hash, manager)) => Action::CompleteWithFeedback {
                        objective,
                        hash,
                        manager,
                    },
                    None => Action::Complete { objective },
                });
            }
            for (hash, manager) in feedback {
                queue(Action::Message { hash, manager });
            }
        }
    }

    /// An escape's REP: the CopFineTracker's Rep output at the end
    /// ([`pursuit::PursuitResult::rep`], TRACED `Rules::escape_rep`) as one
    /// ScoreAward on the Total keeper with no category rows (E1026 ep1:
    /// code 3 at 194.691, then `s58` amount 100 alone at 198.489, row
    /// 9987), through the durable award queue like an activity's REP.
    /// Busted and surrendered pursuits pay none (no REP row follows their
    /// outcomes in E1026, MRO). Scheduled [`ESCAPE_REP_DELAY`] after the
    /// code 3 (TRACED timing, 18 of 18) and queued by
    /// [`Self::release_escape_reps`]; what sends it is not traced.
    fn credit_pursuit_rep(&mut self, pursued: u16, result: &pursuit::PursuitResult) {
        if result.outcome != pursuit::Outcome::Evaded || result.rep <= 0 {
            return;
        }
        if self.pursuit.escape_reps.len() >= MAX_ESCAPE_REPS {
            tracing::warn!(pursued, "escape REP not scheduled; schedule full");
            return;
        }
        let due = result.ended + ESCAPE_REP_DELAY;
        tracing::info!(pursued, rep = result.rep, due, "escape REP scheduled");
        self.pursuit
            .escape_reps
            .push_back((due, pursued, result.rep));
    }

    /// A busted or surrendered pursuit's fine leaves the bank (TRACED content
    /// and wire, `nfs_services::pursuit_fines`): busted `min(Fine, Balance)`
    /// (`pursuitscoring_busted`), surrendered the full Fine
    /// (`pursuitscoring_surrender`; the local bank stops at zero, NOT
    /// MODELLED debt), queued as a durable withdrawal in the award queue's
    /// order with its two updateBalance calls (`present_award`). Escapes
    /// change no bank (18 of 18 official escapes). The words of the busted
    /// sequence (`[balance before, fine]`) are the session's.
    fn queue_pursuit_fine(&mut self, pursued: u16, result: &pursuit::PursuitResult) {
        if !matches!(
            result.outcome,
            pursuit::Outcome::Busted | pursuit::Outcome::Surrendered
        ) || result.total_fine <= 0
        {
            return;
        }
        let fine = u32::try_from(result.total_fine).unwrap_or(u32::MAX);
        let Some(thresholds) = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned()
        else {
            tracing::warn!(
                pursued,
                fine,
                "pursuit fine without reputation thresholds; not taken"
            );
            return;
        };
        if self.scoring_state.pending_awards.len() >= MAX_QUEUED_AWARDS {
            tracing::warn!(pursued, fine, "pursuit fine not queued; awards full");
            return;
        }
        let Ok(ordinal) = self.event_state.next_completion() else {
            tracing::warn!(
                pursued,
                "pursuit fine not queued; completion count exhausted"
            );
            return;
        };
        let batch_id = self.scoring_state.batch_base | (1 << 19) | ordinal;
        tracing::info!(pursued, fine, batch_id, outcome = ?result.outcome, "pursuit fine queued");
        self.scoring_state
            .pending_awards
            .push_back(super::AwardRequest {
                participant: pursued,
                credit: nfs_services::reputation::Scores {
                    total: 0,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                batch_id,
                thresholds,
                player_index: self
                    .players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, pursued)
                    .map(u32::from),
                event: None,
                story: None,
                grants: Vec::new(),
                withdrawal: Some(fine),
            });
    }

    /// Queue every scheduled escape REP whose time has come (in order).
    fn release_escape_reps(&mut self, now: f64) {
        while let Some(&(due, pursued, rep)) = self.pursuit.escape_reps.front() {
            if due > now + 1e-9 {
                break;
            }
            self.pursuit.escape_reps.pop_front();
            self.queue_escape_rep(pursued, rep);
        }
    }

    fn queue_escape_rep(&mut self, pursued: u16, rep: i32) {
        let Some(thresholds) = self
            .logic
            .as_deref()
            .and_then(|l| l.reputation_thresholds())
            .cloned()
        else {
            tracing::warn!(
                pursued,
                "escape REP without reputation thresholds; not credited"
            );
            return;
        };
        if self.scoring_state.pending_awards.len() >= MAX_QUEUED_AWARDS {
            tracing::warn!(pursued, "escape REP not queued; awards full");
            return;
        }
        let Ok(ordinal) = self.event_state.next_completion() else {
            tracing::warn!(pursued, "escape REP not queued; completion count exhausted");
            return;
        };
        let batch_id = self.scoring_state.batch_base | (1 << 19) | ordinal;
        tracing::info!(pursued, rep, batch_id, "escape REP credited to Total");
        self.scoring_state
            .pending_awards
            .push_back(super::AwardRequest {
                participant: pursued,
                credit: nfs_services::reputation::Scores {
                    total: rep,
                    build: 0,
                    crew: 0,
                    outlaw: 0,
                    speed: 0,
                    style: 0,
                },
                batch_id,
                thresholds,
                player_index: self
                    .players
                    .runtime_index(HOST_SELECTOR as u8, self.persona, pursued)
                    .map(u32::from),
                event: None,
                story: None,
                grants: vec![super::scoring::Grant::rep(rep)],
                withdrawal: None,
            });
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
                self.pursuit
                    .inputs
                    .push((self.received_ms.unwrap_or(self.world_ms), claim));
            }
        }
    }

    /// RECORDED INPUT of a replay ([`pursuit::others`]): the cops other
    /// racers' pursuits hold from now on, applied by the next pursuit
    /// tick. Reached only through `net::WorldIo::recorded_other_pursuits`,
    /// which the live socket never answers.
    pub(in crate::net) fn set_recorded_other_pursuits(&mut self, input: pursuit::others::Input) {
        self.pursuit.recorded_others = Some(input);
    }

    /// The pursuit tick's own count of what it did with that input; `None`
    /// when none was ever given.
    pub(in crate::net) fn other_pursuits_tally(&self) -> Option<pursuit::others::Tally> {
        self.pursuit
            .recorded_others
            .as_ref()
            .map(|_| self.pursuit.others.tally())
    }

    /// RECORDED INPUT of a replay ([`pursuit::host_motion`]): where a
    /// recording's host has each police car it simulates itself now. The
    /// traffic population takes each sample as the car's pose, where it
    /// takes a client's report
    /// ([`crate::traffic_content::population::Population::set_recorded_motions`]),
    /// and counts it; the count is returned. With no population no sample
    /// is taken and the count says so. Reached only through
    /// `net::WorldIo::recorded_host_motion`, which the live socket never
    /// answers.
    pub(in crate::net) fn set_recorded_host_motion(
        &mut self,
        samples: &[pursuit::host_motion::Sample],
    ) -> pursuit::host_motion::Tally {
        match self.traffic_population.as_mut() {
            Some(population) => {
                let before = population.recorded_motion_tally();
                population.set_recorded_motions(samples);
                let after = population.recorded_motion_tally();
                if after != before {
                    tracing::info!(?after, "recorded input: host motion of police cars");
                }
                self.pursuit.host_motion = after;
                // The cops whose cars a sample stands for now: S6 skips
                // them ([`Self::pursuit_despawnable_cops`]).
                self.pursuit.host_motion_cops = population.recorded_motion_cops();
            }
            // No population: nothing can take a sample.
            None => {
                self.pursuit.host_motion.not_taken += samples.len();
                self.pursuit.host_motion_cops.clear();
            }
        }
        self.pursuit.host_motion
    }

    /// The cops whose participants a live pursuit keeps: the ones its
    /// ghosts reference and the seeing ones ([`Lane::held`]).
    pub(super) fn pursuit_held_cops(&self) -> BTreeSet<u16> {
        self.pursuit.held()
    }

    /// The live pursuit's cops for the police location map: those on its
    /// CopMap and those its cooldown hid ([`Session::chasing`],
    /// [`Session::hidden_map`]) that are live cops of the traffic, with a
    /// car (a departed cop has none); none without a live pursuit.
    pub(super) fn pursuit_map_cops(&self) -> BTreeSet<u16> {
        let live = self.pursuit_cops();
        self.pursuit
            .session
            .iter()
            .flat_map(|(session, ..)| session.chasing().union(session.hidden_map()))
            .filter(|cop| live.contains(cop))
            .copied()
            .collect()
    }

    /// The cop pool's spawn slots, when the pursuits are hosted.
    pub(super) fn pursuit_cop_slots(
        &self,
    ) -> Option<std::sync::Arc<nfs_content::pursuit::slots::CopSlots>> {
        self.pursuit_hosting().map(|h| h.cop_slots.clone())
    }

    /// The live pursuit's racer position and heat (none without a session
    /// or a focus on the racer), for the spawn slots' RequiredHeat gate.
    pub(super) fn pursuit_heats(
        &self,
        focus: &[crate::traffic_content::population::Focus],
    ) -> Vec<([f32; 3], usize)> {
        let Some((session, _, pursued)) = &self.pursuit.session else {
            return vec![];
        };
        focus
            .iter()
            .filter(|f| f.id == *pursued)
            .map(|f| (f.position, session.pursuit().heat()))
            .collect()
    }

    /// A cop's dispatch entry (state and holds), for the traffic's log.
    pub(super) fn pursuit_cop_entry(&self, cop: u16) -> Option<pursuit::dispatch::Entry> {
        self.pursuit.dispatch.entry(cop)
    }

    /// The racers a cop soft-chases (S2): the rivals keep them while the
    /// chase lasts (`advance_rivals`), since the world refuses to delete a
    /// participant a cop's ChaseTargetGoal names.
    pub(super) fn soft_chase_targets(&self) -> Vec<u16> {
        self.pursuit.dispatch.soft_targets().collect()
    }

    /// Test hook: S1 and S2 for `cop` on `racer` without the goals.
    #[cfg(test)]
    pub(super) fn grant_soft_chase(&mut self, cop: u16, racer: u16) -> bool {
        self.pursuit.dispatch.add(cop);
        self.pursuit.dispatch.request(cop, Some(racer)).is_some()
    }

    /// Test hook: S4 for every soft chase, with each racer's car where
    /// this listener has it (as `advance_pursuit` reads it) and every cop
    /// at `cop_at`. The released cops.
    #[cfg(test)]
    pub(super) fn release_soft_chases(&mut self, cop_at: [f32; 3]) -> Vec<u16> {
        let racers: BTreeMap<u16, [f32; 3]> =
            self.ai_racers(&self.players).values().copied().collect();
        self.pursuit
            .dispatch
            .release(|_| Some(cop_at), |racer| racers.get(&racer).copied())
    }

    /// Test hook: the cop left (its dispatch entry goes).
    #[cfg(test)]
    pub(super) fn drop_dispatch_cop(&mut self, cop: u16) {
        self.pursuit.dispatch.remove(cop);
    }

    /// The live cops the dispatch manager despawns now (S6,
    /// [`pursuit::dispatch::Dispatch::despawnable`]): released, with no
    /// holds, and 400 m or more horizontally from every human. `cops` are
    /// the cops with their positions, `humans` the humans' positions. The
    /// traffic removes them at its next advance
    /// (`Population::set_despawnable`; a held one departs) and the pool
    /// fills their slots.
    ///
    /// A cop the escape mode holds (S5) is never despawned (TRACED: the
    /// despawn 0x144618920 skips a cop with holds, 0x1446189b4); it loses
    /// its car only after the ChaseInterface drops it and the mode's
    /// removal releases its hold (module docs: official 8146 stayed in the
    /// mode 441 m from the racer at drag ep4 +584 s). Before (police-r12)
    /// a CONSTRUCTED vehicle-loss removal took a held cop whose car crossed
    /// 400 m from every human.
    pub(super) fn pursuit_despawnable_cops(
        &mut self,
        cops: &[(u16, [f32; 3])],
        humans: &[[f32; 3]],
    ) -> BTreeSet<u16> {
        let dispatch = &self.pursuit.dispatch;
        // RECORDED INPUT of a replay (`pursuit::others::Input::kept`): a cop
        // the recording's host kept between two other racers' pursuits. Its
        // S6 measured the cop against humans this world does not have;
        // empty on every start of the server itself.
        let others = &self.pursuit.others;
        // RECORDED INPUT of a replay (`pursuit::host_motion`): a cop whose
        // car the recording's host simulates itself now. That host still
        // had the car, so its S6 had not despawned it, and its S6 measured
        // the cop against humans this world does not have (OBSERVED, drag
        // ep4 +344.8 to +350.5 s: car 7185 is 385.9 to 442.9 m from the
        // recorded racer's own client samples and 110 to 121 m from racer
        // 175's car 62; INFERRED: that racer 175 is why the host kept the
        // car, its despawn call is not in the recording). Empty on every
        // start of the server itself.
        let simulated = &self.pursuit.host_motion_cops;
        cops.iter()
            .filter(|&&(cop, _)| !others.keeps(cop) && !simulated.contains(&cop))
            .filter(|&&(cop, at)| dispatch.despawnable(cop, at, humans))
            .map(|&(cop, _)| cop)
            .collect()
    }

    /// Delete a live pursuit's ghosts at once, with no outcome, when the
    /// player leaves the world (the traffic retires every car, its cops
    /// too). NOT MODELLED: how the official host ends a pursuit on a garage
    /// entry or a map travel is untraced (research note section 7); no
    /// result is reported.
    pub(super) fn abandon_pursuit(&mut self) -> Result<(), replication::Error> {
        // The racers' pre-mode plbs reference the cops too: deleted with
        // their trackers (INFERRED like the pursuit's own ending here).
        for (pursued, racer) in std::mem::take(&mut self.pursuit.racers) {
            if !racer.plb.ids.is_empty() {
                self.delete_pursuit_ghosts(racer.plb, pursued, &[])?;
            }
        }
        if let Some((_, live, pursued)) = self.pursuit.session.clone() {
            // Every cop retires in the same tick: no goal to give back.
            self.delete_pursuit_ghosts(live, pursued, &[])?;
            tracing::info!(pursued, "pursuit abandoned: the player left the world");
        }
        self.pursuit.session = None;
        self.pursuit.referenced.clear();
        self.pursuit.moded.clear();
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
            Ghost::Lock,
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
        // A busted racer still halted gets its controls back with the ghosts.
        if let Some((racer, goals)) = self.pursuit.halted.clone() {
            let cleared = players.release_controlled_goals(
                HOST_SELECTOR as u8,
                self.persona,
                racer,
                &goals,
            )?;
            out.records.push(cleared);
            out.deleted.extend(goals);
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
        let deleted = out.deleted.clone();
        let entries = traffic::ai_entries(out.records, &[], out.calls, out.deleted)?;
        self.players = players;
        self.pursuit.halted = None;
        self.pursuit.record_deleted(&deleted);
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
        // The racers' pre-mode plbs first; one that cannot be deleted
        // keeps its tracker and the referenced cops.
        let mut kept = false;
        for (pursued, racer) in std::mem::take(&mut self.pursuit.racers) {
            if racer.plb.ids.is_empty() {
                continue;
            }
            if let Err(error) = self.delete_pursuit_ghosts(racer.plb.clone(), pursued, &[]) {
                tracing::warn!(?error, "disabled plb not deleted; its cops stay held");
                kept = true;
                self.pursuit.racers.insert(pursued, racer);
            }
        }
        let Some((session, live, pursued)) = self.pursuit.disable() else {
            self.pursuit.chasers.clear();
            if !kept {
                self.pursuit.referenced.clear();
                self.pursuit.moded.clear();
            }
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
                if !kept {
                    self.pursuit.referenced.clear();
                    self.pursuit.moded.clear();
                }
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

    pub(super) fn update_roadblock_courses(
        &self,
        manager: &mut pursuit::roadblocks::Manager,
        participants: &[u16],
        positions: &BTreeMap<u16, [f32; 3]>,
        now: f64,
    ) -> Result<Vec<pursuit::roadblocks::Event>, replication::Error> {
        let courses: Vec<_> = participants
            .iter()
            .filter_map(|&p| {
                let (mode, event) = self.event_state.roadblock_course(p)?;
                Some((mode, event, p))
            })
            .collect();
        let ended: Vec<_> = manager
            .routes()
            .filter(|mode| !courses.iter().any(|(held, ..)| held == mode))
            .collect();
        let mut out = Vec::new();
        for mode in ended {
            out.extend(manager.release_route(mode));
        }
        for (mode, event, participant) in courses {
            let Some(event) = self.events.as_deref().and_then(|events| events.get(event)) else {
                continue;
            };
            let (Some(navigation), Some(&car)) = (event.navigation(), positions.get(&participant))
            else {
                continue;
            };
            let course = &event.event().game_mode;
            out.extend(manager.reserve_route(mode, navigation, course, car, now)?);
        }
        Ok(out)
    }

    /// False if queue pressure deferred this tick, leaving the previous ownership in place.
    pub(in crate::net) fn advance_pursuit(
        &mut self,
        now_ms: u64,
    ) -> Result<bool, replication::Error> {
        let Some(hosting) = self.pursuit_hosting() else {
            return Ok(true);
        };
        let seconds = |ms: u64| ms as f64 / 1000.;
        let now = seconds(now_ms);
        // A scheduled escape REP is owed whatever the lane does next.
        self.release_escape_reps(now);
        if self.pursuit.failed {
            return Ok(true);
        }
        if self.outbound.sections.len() >= self.section_admit_limit() {
            return Ok(false);
        }
        let mut lane = self.pursuit.clone();
        let inputs = std::mem::take(&mut lane.inputs);
        let mut players = self.players.clone();
        let cops = self.pursuit_cops();
        let participants: Vec<u16> = players.player_participants().collect();
        let others: Vec<u16> = participants
            .iter()
            .copied()
            .filter(|p| !cops.contains(p))
            .collect();
        // The racers' speeds (m/s) and positions from the traffic focus;
        // none known without one (the prompt then runs on its caps alone,
        // and nothing is chased or busted).
        #[cfg(test)]
        let mut focus = match &self.pursuit.focus {
            Some(focus) => focus.clone(),
            None => self.ai_focus().unwrap_or_default(),
        };
        #[cfg(not(test))]
        let mut focus = self.ai_focus().unwrap_or_default();
        // The pursued racer drives its world car while its free-roam
        // presentation is pending (`pursued_car_focus`): its pursuit
        // measures that car, not the last pose the focus gave.
        if let Some((_, _, pursued)) = &self.pursuit.session
            && !focus.iter().any(|f| f.id == *pursued)
            && let Some(own) = self.pursued_car_focus(*pursued)
        {
            focus.push(own);
        }
        let speeds: BTreeMap<u16, f32> = focus.iter().map(|f| (f.id, length(f.velocity))).collect();
        let positions: BTreeMap<u16, [f32; 3]> = focus.iter().map(|f| (f.id, f.position)).collect();
        // The cops' poses from their latest reports. The traffic advance
        // that used to bring them is held back while the outbound queue is
        // busy; the pursuit's distances must not wait for it.
        if let Some(population) = self.traffic_population.as_mut() {
            population.refresh_motions(&self.players, HOST_SELECTOR as u8, self.persona);
        }
        let cop_motions = self
            .traffic_population
            .as_ref()
            .map(|p| p.cop_motions())
            .unwrap_or_default();
        let cop_ups = self
            .traffic_population
            .as_ref()
            .map(|p| p.cop_ups())
            .unwrap_or_default();
        let balance = self
            .persistent
            .as_ref()
            .map_or(0, |l| i64::from(l.balance().0));
        // Goal changes of cops joining and leaving the chase, after the
        // carrier at the index (`goal_steps`).
        let mut chase_steps: Vec<(usize, Chasers, PoliceGoals)> = Vec::new();
        let mut out = wire::Out::default();
        let mut finished = None;
        let mut carriers: Vec<(f64, Carrier)> = Vec::new();
        // Where the bust row's second batch starts (records, calls, deleted).
        let mut bust_split: Option<(usize, usize, usize)> = None;
        let mut changed_event = None;
        // The presence logics an end row deleted with a held release: event
        // ghosts, not this lane's (`record_deleted`, `late_pursuit_call`).
        let mut released: Vec<u16> = Vec::new();
        // The race courses' roadblock reservations and releases of this pass
        // (`update_roadblock_courses`), queued as notifications.
        let mut course_calls: Vec<nfs_world::participants::HostRpc> = Vec::new();

        // The trackers: sightings, the plb's calls, the road query and the
        // update, in that order (the traffic advanced first in this tick: a
        // cop it retired is gone here and no longer seeing).
        lane.racers
            .retain(|p, r| participants.contains(p) || !r.plb.ids.is_empty());
        for racer in lane.racers.values_mut() {
            racer.tracker.forget(&cops);
        }
        // The dispatch manager (`pursuit::dispatch`): S1 entries for the
        // live cops, S4 releases, and S3's refusing cops per racer.
        let cop_poses: BTreeMap<u16, ([f32; 3], [f32; 3])> = self
            .traffic_population
            .as_ref()
            .map(|p| p.cop_poses())
            .unwrap_or_default()
            .into_iter()
            .map(|(cop, at, forward)| (cop, (at, forward)))
            .collect();
        let ai_racers = self.ai_racers(&players);
        let racer_positions: BTreeMap<u16, [f32; 3]> = ai_racers.values().copied().collect();
        lane.dispatch.retain(&cops);
        for &cop in &cops {
            lane.dispatch.add(cop);
        }
        // The racer each soft chase names, read before S4 clears it: the
        // release line below gives the rule's own operands.
        let tailed: BTreeMap<u16, u16> = cops
            .iter()
            .filter_map(|&cop| {
                let entry = lane.dispatch.entry(cop)?;
                (entry.state == pursuit::dispatch::State::Soft).then_some((cop, entry.target?))
            })
            .collect();
        let mut dispatch_goals: Vec<(u16, PoliceGoals)> = lane
            .dispatch
            .release(
                |cop| cop_poses.get(&cop).map(|p| p.0),
                |racer| racer_positions.get(&racer).copied(),
            )
            .into_iter()
            .map(|cop| (cop, PoliceGoals::Resume))
            .collect();
        for (cop, _) in &dispatch_goals {
            let at = cop_poses.get(cop).map(|p| p.0);
            let racer = tailed.get(cop).copied();
            // `None`: the racer has no car (S4's "gone").
            let racer_at = racer.and_then(|racer| racer_positions.get(&racer).copied());
            let distance = racer_at
                .zip(at)
                .map(|(racer, cop)| pursuit::dispatch::horizontal(racer, cop));
            tracing::info!(
                cop,
                ?at,
                ?racer,
                ?racer_at,
                ?distance,
                now_ms,
                "soft chase released: its racer gone or beyond 800 m"
            );
        }
        // RECORDED INPUT of a replay (`pursuit::others`): the cops other
        // racers' pursuits hold now. Another pursuit's mode holds a cop as
        // this session's does (S5: holds + 1, a soft chase ends) and its
        // end releases the hold; a cop of this session's own pursuit that
        // becomes held leaves its mode on this tick's first mode update
        // (`taken_elsewhere`, `Session::release_cop`). Without the input
        // (every start of the server itself) nothing here runs.
        let mut taken_elsewhere: Vec<u16> = Vec::new();
        if let Some(input) = lane.recorded_others.clone() {
            match lane.others.set(&input, &cops) {
                Ok(change) => {
                    for &cop in &change.taken {
                        lane.dispatch.mode_add(cop);
                        tracing::info!(
                            cop,
                            "recorded input: another racer's pursuit holds the cop"
                        );
                    }
                    for &cop in &change.released {
                        let resumes = lane.dispatch.mode_remove(cop);
                        tracing::info!(
                            cop,
                            resumes,
                            "recorded input: the other racer's pursuit released the cop"
                        );
                        if resumes {
                            dispatch_goals.push((cop, PoliceGoals::Resume));
                        }
                    }
                    taken_elsewhere = change.taken;
                }
                Err(error) => {
                    tracing::warn!(?error, "recorded input: other pursuits' cops refused");
                }
            }
            let elsewhere = lane.others.cops();
            for racer in lane.racers.values_mut() {
                racer.tracker.set_held_elsewhere(elsewhere.clone());
            }
        }
        let refusing = |dispatch: &pursuit::dispatch::Dispatch, pursued: u16| -> BTreeSet<u16> {
            let Some(&racer) = positions.get(&pursued) else {
                return BTreeSet::new();
            };
            cop_poses
                .iter()
                .filter(|&(&cop, &(at, forward))| {
                    dispatch.soft(cop) && !pursuit::dispatch::facing(racer, at, forward)
                })
                .map(|(&cop, _)| cop)
                .collect()
        };
        for (&pursued, racer) in lane.racers.iter_mut() {
            racer
                .tracker
                .set_refusing(refusing(&lane.dispatch, pursued));
        }
        let mut tracked: Vec<(u16, f64, UpdatePass, Tracked)> = Vec::new();
        let mut client: Vec<(f64, ClientInput)> = Vec::new();
        // A live pursuit's inputs of this tick, before its walks: the
        // re-spot's geometry and the lost-sight inputs (`pursuit::host`,
        // TRACED), the surrender prompt's racer speed and the busting
        // meter's cops (`Session::set_walk_inputs`), all from the racer's
        // focus pose and the cops' poses (the stand-in cops' own, not the
        // official host's cop simulation: module docs). `roadblock` is the
        // racer's distance to the nearest blocking roadblock (0x14474b800,
        // the manager's state after its last frame). The same for a
        // pursuit created on a walk of this tick (police-r15 fix1).
        let tick_inputs = |session: &mut Session, pursued: u16| {
            let racer = positions.get(&pursued).copied();
            let distances = racer.map(|racer| {
                cop_motions
                    .iter()
                    .map(|&(cop, at, _)| (cop, distance(at, racer)))
                    .collect::<BTreeMap<_, _>>()
            });
            if let Some(distances) = &distances {
                session.set_spot_geometry(
                    speeds.get(&pursued).copied().unwrap_or(0.0),
                    distances.clone(),
                );
            }
            let mph = speeds
                .get(&pursued)
                .map(|v| v * nfs_world::scoring::road::METRES_PER_SECOND_TO_MPH);
            session.set_walk_inputs(pursuit::session::WalkInputs {
                prompt: Some((mph, hosting.prompt)),
                // Nothing is busted without the racer's pose.
                bust: racer.map(|racer| {
                    let cops = cop_motions
                        .iter()
                        .map(|&(id, at, velocity)| pursuit::bust::Cop {
                            id,
                            distance_squared: crate::traffic_content::population::distance_squared(
                                at, racer,
                            ),
                            speed: length(velocity),
                        })
                        .collect();
                    (speeds.get(&pursued).copied().unwrap_or(0.0), cops, balance)
                }),
            });
            distances
        };
        let roadblock_distance = |roadblocks: Option<&pursuit::roadblocks::Manager>,
                                  pursued: u16| {
            let racer = positions.get(&pursued)?;
            roadblocks?.target_distance(*racer)
        };
        let distances = lane
            .session
            .as_mut()
            .and_then(|(session, _, pursued)| tick_inputs(session, *pursued));
        let mut gone = lane
            .session
            .as_ref()
            .map(|(session, ..)| {
                // A seeing cop the session no longer has (retired by a path
                // the hold does not cover, or reported after it went) is
                // removed from the host's seeing set (module docs), and a cop
                // a cooldown hid that is gone leaves the CopMap the re-spot
                // restores. Any cop of the mode's state lists that is gone
                // leaves them (`Session::remove_cop`: the final list's `14 m1`
                // for a dropped cop, drag ep4 row 77792).
                session
                    .host()
                    .seeing()
                    .union(session.hidden_map())
                    .copied()
                    .chain(session.listed_cops())
                    .collect::<BTreeSet<u16>>()
                    .into_iter()
                    .filter(|cop| !cops.contains(cop))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // A spotter whose participant object the server deleted (a stowed or
        // retired cop's `remove_car`, any other participant deletion) reads
        // null on the official host (weak token, TRACED 0x14462d6f0,
        // proposal PUR-ESC-023), and the client sends no null for it. A
        // departed cop keeps its participant, so it stays named until the
        // client clears it. Object ids are never reused in a world.
        // Reported only where the pass commits (as the visibility reports):
        // a deferred pass discards this lane clone and redoes the clear.
        let mut spotter_cleared = None;
        if let Some((session, ..)) = lane.session.as_mut()
            && let Some(spotter) = session.host().spotter()
            && players.objects().get(spotter).is_none()
            && session.participant_deleted(spotter)
        {
            spotter_cleared = Some(spotter);
        }
        // The live pursuit's walk-driven tick (`Session::tick_walks`): its
        // frames, the client inputs given to it and the fines it decided.
        let mut given = 0;
        // Report decisions only once the outbound changes for this pass commit.
        let mut visibility_reports = Vec::new();
        // The host's update walks due by now (1/30 s, `scoring::walks_after`):
        // the client's inputs of each walk first (the host reads the
        // network before it updates its entities), then every racer's plb
        // queries and tracker collect the fines raised on that walk. The
        // session applies them around the mode update in their native
        // phases (PreSim stopwatch, pursuit mode, PostSim queries). Inputs after
        // the last walk follow it.
        let walks = super::scoring::walks_after(lane.walk, now_ms);
        lane.walk = Some(*walks.end());
        let network = self.scoring.as_deref().and_then(|c| c.road());
        let racing: BTreeMap<u16, bool> = participants
            .iter()
            .map(|&p| (p, self.pursuit_racing(&hosting, p)))
            .collect();
        // The scene detector owns these flags even before a racer has a
        // watching object or a pursuit (0x14462c312..0x14462c320).
        lane.crashes.retain(&cops);
        let below = nfs_world::crt_math::cosf(f32::from_bits(pursuit::host::CRASH_ANGLE));
        let cop_angles: Vec<_> = cop_ups
            .iter()
            .map(|&(cop, up)| (cop, up[1] < below))
            .collect();
        let scene = players.objects().scene(hosting.wire.ghosts.scene_key);
        if lane.fine_clock.map(|(id, _)| id) != scene {
            lane.fine_clock = scene.map(|id| (id, FineClock::default()));
            for racer in lane.racers.values_mut() {
                racer.tracker.reset_fine_clock();
            }
        }
        let mut fine_readings = BTreeMap::new();
        let mut pending = inputs.iter().copied().peekable();
        for step in walks.clone().map(Some).chain([None]) {
            let until = step.map_or(f64::INFINITY, super::scoring::walk_ms);
            while let Some((at, claim)) =
                pending.next_if(|&(at, _)| (at.min(now_ms)) as f64 <= until)
            {
                let at = seconds(at.min(now_ms));
                match claim {
                    Claim::Sighting { cop, pursued }
                        if cops.contains(&cop)
                            && participants.contains(&pursued)
                            && !lane.crashes.crashed(cop) =>
                    {
                        let racer = lane.racers.entry(pursued).or_insert_with(|| {
                            let mut tracker = Tracker::new(hosting.rules.clone(), hosting.road);
                            if let Some(hooning) = hosting.hooning {
                                tracker = tracker.with_hooning(hooning);
                            }
                            tracker.sample_fine_clock(
                                lane.fine_clock.map(|(_, clock)| clock).unwrap_or_default(),
                            );
                            tracker.set_refusing(refusing(&lane.dispatch, pursued));
                            tracker.set_held_elsewhere(lane.others.cops());
                            Racer {
                                tracker,
                                plb: wire::Live::default(),
                                driven: None,
                                burnout: None,
                            }
                        });
                        let at = at.max(racer.tracker.now());
                        let events = racer.tracker.sighting(at, cop);
                        if events.is_empty() && racer.tracker.in_pursuit() && lane.others.holds(cop)
                        {
                            lane.others.count_sighting_not_joined();
                            tracing::info!(
                                cop,
                                pursued,
                                "recorded input: sighting joins nothing, another racer's pursuit holds the cop"
                            );
                        }
                        tracked.extend(
                            events
                                .into_iter()
                                .map(|e| (pursued, at, UpdatePass::PreSim, e)),
                        );
                    }
                    Claim::SoftChase { cop, vehicle } if cops.contains(&cop) => {
                        let racer = ai_racers.get(&vehicle).map(|&(racer, _)| racer);
                        if let Some(pursuit::dispatch::Goals::SoftChase(racer)) =
                            lane.dispatch.request(cop, racer)
                        {
                            tracing::info!(cop, vehicle, racer, "soft chase granted");
                            dispatch_goals.push((cop, PoliceGoals::SoftChase(racer)));
                        }
                    }
                    Claim::Plb { pursued, selector } => {
                        let (Some(action), Some(racer)) =
                            (plb_action(selector), lane.racers.get_mut(&pursued))
                        else {
                            continue;
                        };
                        let at = at.max(racer.tracker.now());
                        let events = racer.tracker.offence(at, action, 0);
                        tracked.extend(
                            events
                                .into_iter()
                                .map(|e| (pursued, at, UpdatePass::PreSim, e)),
                        );
                    }
                    Claim::Input(input) => {
                        // A plb offence during the pursuit passes the racer's
                        // one limiter first (onActionDetected's pursuit path,
                        // TRACED 0x14463020c-0x144630248, reached from the
                        // plb's events through 0x14462d1d6): only a passed one
                        // reaches the session; a refused one changes nothing
                        // but the limiter's refusal (its slot stays). The
                        // near-miss is selector 2 ([`plb_action`]); its action
                        // is the event map's (328387521 -> 8, TRACED
                        // 0x144631b14).
                        let action = match input {
                            ClientInput::IllegalActivity { selector } => plb_action(selector),
                            ClientInput::NearMiss => Some(Action::VehicleNearMiss),
                            _ => None,
                        };
                        let Some(action) = action else {
                            client.push((at, input));
                            continue;
                        };
                        let pursued = lane.session.as_ref().map(|(_, _, p)| *p);
                        let Some(racer) = pursued
                            .and_then(|p| lane.racers.get_mut(&p))
                            .filter(|r| r.tracker.in_pursuit())
                        else {
                            tracing::info!(?input, "pursuit offence without its racer's tracker");
                            continue;
                        };
                        let at = at.max(racer.tracker.now());
                        let passed = racer
                            .tracker
                            .offence(at, action, 0)
                            .iter()
                            .any(|e| matches!(e, Tracked::Fine { .. }));
                        if passed {
                            client.push((at, input));
                        } else {
                            tracing::debug!(
                                ?action,
                                "pursuit offence refused by the racer's limiter"
                            );
                        }
                    }
                    _ => {}
                }
            }
            if let Some(walk) = step {
                lane.crashes.walk(
                    cop_angles.iter().copied(),
                    pursuit::tracker::WALK_SECONDS,
                    hosting.timings.lost_sight.crash_detect_time,
                );
                let at = super::scoring::walk_ms(walk) / 1000.0;
                for (&pursued, racer) in lane.racers.iter_mut() {
                    if racer.tracker.plb() {
                        let car = self.pursuit_car(pursued);
                        // The plb's road query (its StopWatch #35 and the Racing
                        // poll with it) on the walk's measurement: the newest
                        // report's velocity and the keyframed pose a walk behind
                        // (`scoring::walk_road`, TRACED), one walk's f32 1/30 s.
                        // No report of the car by then: nothing runs.
                        let racing = racing.get(&pursued).copied().unwrap_or(false);
                        let world = match network {
                            Some(network) => car.and_then(|car| {
                                let (speed, road) =
                                    super::scoring::walk_road(&players, car, walk, network)?;
                                Some(pursuit::tracker::World {
                                    speed_mps: speed,
                                    road,
                                    racing,
                                })
                            }),
                            // The road query preserves its counts when there is
                            // no candidate lane (0x1446a0c8b, 0x1446a0ccb).
                            // Racing and the wrong-way repeat clock still run.
                            None => {
                                speeds
                                    .get(&pursued)
                                    .map(|&speed_mps| pursuit::tracker::World {
                                        speed_mps,
                                        road: None,
                                        racing,
                                    })
                            }
                        };
                        if let Some(world) = world {
                            racer.tracker.drive_in_passes(
                                at,
                                pursuit::tracker::WALK_SECONDS,
                                &world,
                                |pass, event| {
                                    tracked.push((pursued, at, pass, event));
                                },
                            );
                        }
                        // The plb drift chain (`Tracker::drift_walk`) on the
                        // racer's IsDrifting of the walk; no ready car: the
                        // query keeps its value, the delay runs.
                        let drifting = car.and_then(|car| {
                            super::scoring::walk_drifting(
                                &self.scoring_state,
                                &players,
                                pursued,
                                car,
                                walk,
                            )
                        });
                        let events = racer.tracker.drift_walk(at, drifting);
                        tracked.extend(
                            events
                                .into_iter()
                                .map(|e| (pursued, at, UpdatePass::PostSim, e)),
                        );
                        // The plb's donut and burnout queries on the same walk.
                        let sample = car
                            .map(|car| {
                                super::scoring::walk_hooning(
                                    &players,
                                    car,
                                    walk,
                                    &mut racer.burnout,
                                )
                            })
                            .unwrap_or_default();
                        let events = racer.tracker.hooning_walk(at, sample);
                        tracked.extend(
                            events
                                .into_iter()
                                .map(|e| (pursued, at, UpdatePass::PostSim, e)),
                        );
                    }
                    // The tracker manager's update on the walk (seen list decay,
                    // plb deletion, remembered fines).
                    let events = racer.tracker.update(at);
                    tracked.extend(
                        events
                            .into_iter()
                            .map(|e| (pursued, at, UpdatePass::PreSim, e)),
                    );
                }
            }
            // The live pursuit's mode updates on this walk (or, after the
            // last walk, its clock to `now`): the client inputs read by
            // then and the fines its racer's plb raised by then, each at
            // its time (`Session::tick_walks`; the escape and cooldown
            // updates, the re-spot's Spotted fine, the prompt and the
            // busting meter on the walk, police-r15 fix0). The fines leave
            // the tracked events.
            if let Some((session, live, pursued)) = &mut lane.session {
                let pursued = *pursued;
                let time = step.map_or(now, |w| super::scoring::walk_ms(w) / 1000.0);
                if let Some(walk) = step {
                    session.set_racer_crashed(
                        self.pursuit_car_crashed(pursued, super::scoring::walk_ms(walk)),
                    );
                }
                let mut fines = Vec::new();
                tracked.retain(|(p, t, pass, event)| match *event {
                    Tracked::Fine { action, passed } if *p == pursued => {
                        fines.push(WalkFine {
                            at: *t,
                            action,
                            passed,
                            pass: *pass,
                        });
                        false
                    }
                    _ => true,
                });
                fines.sort_by(|a, b| a.at.total_cmp(&b.at));
                session.set_scene_lost_sight_inputs(
                    &lane.crashes,
                    roadblock_distance(lane.roadblocks.as_ref(), pursued),
                );
                let racers = &mut lane.racers;
                let mut limiter = |at, action| {
                    racers
                        .get_mut(&pursued)
                        .is_some_and(|r| r.accepts_fine(at, action))
                };
                let walk_times: Vec<f64> = step.map(|_| time).into_iter().collect();
                let frame = session
                    .tick_walks_in_passes(time, &walk_times, &client[given..], &fines, &mut limiter)
                    .map_err(|_| replication::Error::Shape)?;
                for (&(at, input), &taken) in client[given..].iter().zip(&frame.inputs) {
                    if let Some(report) =
                        diagnostics::VisibilityReport::from_input(pursued, live, at, input, taken)
                    {
                        visibility_reports.push(report);
                    }
                    if let Err(refused) = taken {
                        tracing::info!(?refused, ?input, "pursuit input refused");
                    }
                }
                for (fine, decided) in fines.iter().zip(&frame.fines) {
                    tracing::info!(at = fine.at, action = ?fine.action, ?decided, "pursuit fine raised on its walk");
                }
                for (at, action, refused) in &frame.refused {
                    tracing::debug!(at, ?action, ?refused, "the mode's own fine refused");
                }
                for (at, carrier) in &frame.carriers {
                    if let Carrier::Logic {
                        ghost: Ghost::Mode,
                        entity: 1,
                        events,
                    } = carrier
                        && matches!(events.as_slice(), [47, 48, 50] | [54, 56, 57])
                    {
                        tracing::info!(at, ?events, "pursuit cooldown or re-spot on its walk");
                    }
                }
                given = client.len();
                carriers.extend(frame.carriers);
                let mut result = frame.result;
                for cop in gone.drain(..) {
                    if session.finished() {
                        break;
                    }
                    let removed = session
                        .remove_cop(time, cop)
                        .map_err(|_| replication::Error::Shape)?;
                    tracing::info!(
                        cop,
                        "seeing or hidden cop removed: the session no longer has it"
                    );
                    carriers.extend(removed.carriers);
                    result = result.or(removed.result);
                }
                // RECORDED INPUT (`pursuit::others`): a cop of this mode
                // that another racer's pursuit took on this tick leaves it
                // as a dropped cop does (S5: the mode's removal releases
                // this mode's hold; the other mode's hold stays, so S6 does
                // not despawn it). CONSTRUCTED: its goals. Officially it
                // chases the other racer, who is no participant here, so
                // it takes the wander pair of a dropped cop. OPEN
                // DIFFERENCE (round 35): the client's remove (0x144609e30,
                // [`Chasers::Kept`]) builds no wander pair while the other
                // pursuit's hold stays, which it always does here; the
                // official orders are the other pursuit's chase, which this
                // server cannot give, so the wander pair stays.
                for cop in taken_elsewhere.drain(..) {
                    if session.finished() {
                        break;
                    }
                    let released = session
                        .release_cop(time, cop)
                        .map_err(|_| replication::Error::Shape)?;
                    let left = released.left.contains(&cop);
                    carriers.extend(released.carriers);
                    result = result.or(released.result);
                    if left {
                        lane.others.count_left_own_pursuit();
                        tracing::info!(
                            cop,
                            "cop left the chase: another racer's pursuit took it (recorded input)"
                        );
                        if lane.moded.remove(&cop) {
                            lane.dispatch.mode_remove(cop);
                        }
                        if let Some(n) = carriers.len().checked_sub(1) {
                            chase_steps.push((n, Chasers::Leave(cop), PoliceGoals::Resume));
                        }
                    }
                }
                // The ChaseInterface is a simulation updater (0x1445f917c,
                // 0x14460e500). Only its walks test the current chase cars.
                if step.is_some()
                    && !session.finished()
                    && let Some(distances) = &distances
                {
                    let frame = session
                        .chase_frame(time, distances)
                        .map_err(|_| replication::Error::Shape)?;
                    carriers.extend(frame.carriers);
                    result = result.or(frame.result);
                    for cop in frame.left {
                        tracing::info!(cop, "cop left the chase (ChaseInterface drop-off)");
                        // S5: the mode removes a dropped cop from its set (the
                        // host's selector 46 method 1 naming it, module docs),
                        // releasing its hold, so S6 may despawn it. A hold
                        // another mode still has keeps its orders
                        // ([`Chasers::Kept`]).
                        let held_elsewhere = lane.moded.remove(&cop) && {
                            lane.dispatch.mode_remove(cop);
                            lane.dispatch.entry(cop).is_some_and(|e| e.holds > 0)
                        };
                        let who = if held_elsewhere {
                            Chasers::Kept(cop)
                        } else {
                            Chasers::Leave(cop)
                        };
                        if let Some(n) = carriers.len().checked_sub(1) {
                            chase_steps.push((n, who, PoliceGoals::Resume));
                        }
                    }
                }
                if let Some(result) = result {
                    tracing::info!(?result, "pursuit finished");
                    finished = Some((pursued, result));
                }
            }
            // The tracker's updater registers in UpdatePass_PostFrame
            // (0x14462e714, group 2). Reports, PreSim and PostSim on this
            // walk use its previous reading; the next receive sees the sum.
            if let Some(walk) = step
                && let Some((_, clock)) = &mut lane.fine_clock
            {
                fine_readings.insert(walk, *clock);
                clock.advance(pursuit::tracker::WALK_SECONDS);
                for racer in lane.racers.values_mut() {
                    racer.tracker.sample_fine_clock(*clock);
                }
            }
        }

        // The RoadblockManager's frame (`pursuit::roadblocks`): the pursued
        // racer's record at the pursuit's heat while the pursuit has no
        // outcome (INFERRED lifetime), every player's car and every AI
        // participant's (they keep a nearby roadblock from being rolled),
        // then its state RPCs on the `D?_Cops` sub-levels and its fines
        // through the racer's limiter (0x1446305c0) into the pursuit.
        if let Some(content) = hosting.roadblocks.clone() {
            let manager = lane
                .roadblocks
                .get_or_insert_with(|| pursuit::roadblocks::Manager::new(content.clone()));
            let live = lane
                .session
                .as_ref()
                .filter(|(session, ..)| !session.finished())
                .map(|(session, _, pursued)| (*pursued, session.pursuit().heat(), session.state()));
            let recorded: Vec<u16> = manager.records().collect();
            for racer in recorded {
                if live.is_none_or(|(p, _, _)| p != racer) {
                    manager.remove_record(racer);
                }
            }
            if let Some((pursued, heat, state)) = live {
                if state == pursuit::State::Cooldown {
                    manager.cooldown(pursued);
                } else if let Some(&at) = positions.get(&pursued) {
                    manager.record(pursued, heat, at);
                }
            }
            let racers: Vec<pursuit::roadblocks::Racer> = focus
                .iter()
                .filter(|f| participants.contains(&f.id))
                .map(|f| pursuit::roadblocks::Racer {
                    id: f.id,
                    position: f.position,
                    forward: f.forward,
                })
                .collect();
            // A race course's reservations and releases belong to the event's
            // start and end, and name only the district's `D?_Cops` scene: they
            // leave as notifications in production order (`course_calls`
            // below), never as an entry of this pass.
            let state_call = |district: usize, serializer: usize, state: u32| {
                let scene = content.districts[district].scene;
                let call = players
                    .objects()
                    .scene_endpoint(scene, serializer)
                    .ok_or(replication::Error::UnknownObject)
                    .and_then(|(ghost, selector)| {
                        crate::event_logic::call(
                            players.objects(),
                            ghost,
                            selector,
                            0,
                            None,
                            nfs_world::game_mode::Arguments::Word(state),
                        )
                    });
                match call {
                    Ok(call) => {
                        tracing::info!(district, serializer, state, "roadblock state");
                        Some(nfs_world::participants::HostRpc::GameMode(call))
                    }
                    Err(error) => {
                        tracing::info!(
                            ?error,
                            district,
                            serializer,
                            state,
                            "roadblock state not sent"
                        );
                        None
                    }
                }
            };
            for event in self.update_roadblock_courses(manager, &participants, &positions, now)? {
                if let pursuit::roadblocks::Event::State {
                    district,
                    serializer,
                    state,
                } = event
                {
                    course_calls.extend(state_call(district, serializer, state));
                }
            }
            let mut roadblock_events = Vec::new();
            // RECORDED INPUT (a replay only, `pursuit::roadblocks::recorded`):
            // a pursuit with the official host's decisions takes each
            // candidate's outcome from them, not from the roll or from this
            // server's own AI cars. Without it, the traced roll.
            let recorded = lane.recorded_roadblocks.as_mut().and_then(|recorded| {
                for left in recorded.follow(live.map(|(pursued, ..)| pursued), now) {
                    tracing::warn!(?left, "recorded roadblock decision not taken");
                }
                for change in recorded.changes(now) {
                    tracing::info!(?change, "recorded roadblock standing");
                    roadblock_events.extend(manager.apply(change));
                }
                recorded.decides().then_some(recorded)
            });
            roadblock_events.extend(match recorded {
                Some(recorded) => {
                    let lead = f64::from(content.settings.update_period) * 0.05;
                    manager.frame_among_with(now, &racers, &[], |_, candidate| {
                        recorded
                            .decide(candidate, lead)
                            .inspect(|(decision, at)| {
                                tracing::info!(
                                    district = decision.district,
                                    serializer = decision.serializer,
                                    recorded = decision.at,
                                    at,
                                    "recorded roadblock decision taken"
                                );
                            })
                            .is_some()
                    })
                }
                None => {
                    let ai_vehicles = self.ai_vehicle_positions(&players);
                    manager.frame_among(now, &racers, &ai_vehicles)
                }
            });
            for event in roadblock_events {
                match event {
                    pursuit::roadblocks::Event::State {
                        district,
                        serializer,
                        state,
                    } => out.calls.extend(state_call(district, serializer, state)),
                    pursuit::roadblocks::Event::Fine { racer, action, .. } => {
                        let Some((session, _, pursued)) = &mut lane.session else {
                            continue;
                        };
                        if *pursued != racer || session.finished() {
                            continue;
                        }
                        let Some(racer_state) = lane.racers.get_mut(pursued) else {
                            continue;
                        };
                        let passed = racer_state.accepts_fine(now, action);
                        tracing::info!(?action, racer, passed, "roadblock fine");
                        if !passed {
                            continue;
                        }
                        match session.passed_fine(now, action, 0, &mut |at, action| {
                            racer_state.accepts_fine(at, action)
                        }) {
                            Ok(fine) => {
                                if let Some(result) = fine.result {
                                    finished = Some((racer, result));
                                }
                                carriers.extend(fine.carriers);
                            }
                            Err(refused) => {
                                tracing::debug!(?refused, ?action, "roadblock fine refused");
                            }
                        }
                    }
                }
            }
        }

        // The trackers' events: the plbs, the trigger and the fines of a
        // live pursuit.
        let walk_times: Vec<f64> = walks
            .clone()
            .map(|w| super::scoring::walk_ms(w) / 1000.0)
            .collect();
        // The siren pulse is a dirty bit. Repeated warnings on one car in
        // the same publication produce one pulse.
        let mut warned = BTreeSet::new();
        for (pursued, raised, pass, event) in tracked {
            let Some(racer) = lane.racers.get_mut(&pursued) else {
                continue;
            };
            let context = wire::Context {
                pursued,
                cops: &cops,
                others: &others,
                seconds: now,
            };
            match event {
                Tracked::PlbCreated => {
                    hosting.wire.apply(
                        &mut players,
                        &mut racer.plb,
                        &context,
                        &Carrier::Create(Ghost::IllegalActivity),
                        &mut out,
                    )?;
                    lane.referenced.extend(cops.iter().copied());
                    // The plb's road query counts its frames from here.
                    // With the racer's speed known in this tick the drive
                    // loop above already ran the creation frame (elapsed
                    // 0) and set this; it matters only when the speed was
                    // unknown in this tick (no world-loop test covers it).
                    racer.driven = Some(now);
                    tracing::info!(pursued, "illegalactivityplb created on a sighting");
                }
                Tracked::PlbDeleted => {
                    hosting.wire.apply(
                        &mut players,
                        &mut racer.plb,
                        &context,
                        &Carrier::Delete(Ghost::IllegalActivity),
                        &mut out,
                    )?;
                    racer.driven = None;
                    tracing::info!(pursued, "illegalactivityplb deleted: no cop sees");
                }
                Tracked::SirenBlip(cop) => {
                    if warned.insert(cop)
                        && let Some(key) = self
                            .traffic_population
                            .as_ref()
                            .and_then(|p| p.cop_key(cop))
                    {
                        out.records.extend(players.ai_siren_blip(
                            HOST_SELECTOR as u8,
                            self.persona,
                            key,
                        ));
                    }
                }
                Tracked::Start {
                    cop,
                    reason,
                    remembered,
                } => {
                    if lane.session.is_some() || !cops.contains(&cop) {
                        // NOT MODELLED: a second pursuit while one lives.
                        racer.tracker.cancel_start(now);
                        hosting.wire.apply(
                            &mut players,
                            &mut racer.plb,
                            &context,
                            &Carrier::Delete(Ghost::IllegalActivity),
                            &mut out,
                        )?;
                        racer.driven = None;
                        tracing::info!(pursued, "trigger dropped: a pursuit lives");
                        continue;
                    }
                    let range = match self.instance_range(pursued) {
                        Some(range) => range,
                        None => pursuit::free_roam_range(
                            &hosting.rules,
                            self.completed_outlaw_threads(&hosting),
                        )
                        .ok_or(replication::Error::Shape)?,
                    };
                    // The mode is created on the walk that raised the
                    // trigger (the plb's query on its walk, or a client
                    // call read on the walk at or after its arrival: the
                    // host reads the network before it updates its
                    // entities), not at the tick's end: its root start
                    // word, from which every timer start counts, is that
                    // walk's host clock (police-r15 fix1, review defect 8;
                    // before, the tick's time, up to a walk late).
                    let created_at = walk_times
                        .iter()
                        .copied()
                        .find(|&w| w >= raised)
                        .unwrap_or(now)
                        .min(now);
                    let (mut session, created) = Session::start(Start {
                        rules: hosting.rules.clone(),
                        timings: hosting.timings.clone(),
                        now: created_at,
                        pursued,
                        cop,
                        chase_flag: false,
                        range,
                        remembered: &remembered,
                        active: None,
                        plb: true,
                    })
                    .map_err(|_| replication::Error::Shape)?;
                    let late = lane
                        .mode_deleted_at
                        .is_some_and(|deleted| created_at - deleted < LATE_START_WITHIN);
                    if late {
                        session.start_late(created_at + LATE_START);
                    }
                    tracing::info!(
                        cop,
                        pursued,
                        ?reason,
                        ?remembered,
                        late,
                        "pursuit created on a trigger"
                    );
                    carriers.extend(created);
                    carriers.push((
                        created_at,
                        Carrier::Started {
                            officer: cop,
                            reason,
                        },
                    ));
                    // Received offences are read before PreSim. Its dispatcher
                    // drains pending registrations (0x1437b22b6) and each
                    // updater takes new members before walking its entities
                    // (HeatEscalation, 0x1446344ac). A PostSim road offence has
                    // already missed both PreSim updates on the creation walk.
                    let mode_walks = walks.clone().filter(|&walk| {
                        let time = super::scoring::walk_ms(walk) / 1000.0;
                        time > created_at || (time == created_at && pass == UpdatePass::PreSim)
                    });
                    tick_inputs(&mut session, pursued);
                    session.set_scene_lost_sight_inputs(
                        &lane.crashes,
                        roadblock_distance(lane.roadblocks.as_ref(), pursued),
                    );
                    // A first publication can contain several simulation
                    // updates. Each observes the racer physics available on it.
                    for step in mode_walks.map(Some).chain([None]) {
                        let reading = step
                            .and_then(|walk| fine_readings.get(&walk).copied())
                            .or_else(|| lane.fine_clock.map(|(_, clock)| clock));
                        if let Some(clock) = reading {
                            racer.tracker.sample_fine_clock(clock);
                        }
                        let mut limiter = |at, action| racer.accepts_fine(at, action);
                        let time = step.map(super::scoring::walk_ms);
                        if let Some(at_ms) = time {
                            session.set_racer_crashed(self.pursuit_car_crashed(pursued, at_ms));
                        }
                        let walk = time.map(|ms| ms / 1000.0);
                        let frame = session
                            .tick_walks(
                                walk.unwrap_or(now),
                                walk.as_slice(),
                                &[],
                                &[],
                                &mut limiter,
                            )
                            .map_err(|_| replication::Error::Shape)?;
                        for (at, action, refused) in &frame.refused {
                            tracing::debug!(at, ?action, ?refused, "the mode's own fine refused");
                        }
                        carriers.extend(frame.carriers);
                        if let Some(result) = frame.result {
                            finished = Some((pursued, result));
                        }
                    }
                    lane.session = Some((session, std::mem::take(&mut racer.plb), pursued));
                }
                Tracked::Fine { action, passed } => {
                    let Some((session, _, p)) = &mut lane.session else {
                        continue;
                    };
                    if *p != pursued || session.finished() {
                        continue;
                    }
                    match session.passed_fine(now, action, passed, &mut |at, action| {
                        racer.accepts_fine(at, action)
                    }) {
                        Ok(frame) => {
                            if let Some(result) = frame.result {
                                finished = Some((pursued, result));
                            }
                            carriers.extend(frame.carriers);
                        }
                        Err(refused) => {
                            tracing::debug!(?refused, ?action, "pursuit fine refused");
                        }
                    }
                }
                // A sighting during the pursuit: the join path (TRACED
                // 0x144636a80 -> 0x1446357d0, `Session::join_cop`). The
                // joined cop chases; a CopJoin due below the CopLimit goes
                // through the racer's one limiter (0x1446305c0 at
                // 0x144635fa6; CopJoin has no FineLimit) and is charged.
                Tracked::Join(cop) => {
                    let Some((session, _, p)) = &mut lane.session else {
                        continue;
                    };
                    if *p != pursued || session.finished() || !cops.contains(&cop) {
                        continue;
                    }
                    let frame = session
                        .join_cop(now, cop)
                        .map_err(|_| replication::Error::Shape)?;
                    if frame
                        .carriers
                        .iter()
                        .any(|(_, c)| matches!(c, Carrier::CopMap(_)))
                    {
                        tracing::info!(cop, pursued, frame.cop_join, "cop joined the chase");
                        carriers.extend(frame.carriers);
                        // A cop joining during a cooldown searches with the
                        // others (Manu row 40989, 0.1 s after the join row
                        // 40983: a SearchFindTarget, SearchGoto and
                        // LookForLawbreakers triple naming the pursued) and
                        // chases from the re-spot on.
                        // Its field 50 is the empty map, which names no
                        // cop, so the mode's add (GameModeRoot method 2,
                        // Manu row 40983) holds it here: S5 and the held
                        // participants, as a CopMap would.
                        let goals = if session.state() == pursuit::State::Cooldown {
                            lane.referenced.insert(cop);
                            if lane.moded.insert(cop) {
                                lane.dispatch.mode_add(cop);
                            }
                            PoliceGoals::Search(pursued)
                        } else {
                            PoliceGoals::Chase(pursued)
                        };
                        if let Some(n) = carriers.len().checked_sub(1) {
                            chase_steps.push((n, Chasers::Join(cop), goals));
                        }
                    } else {
                        carriers.extend(frame.carriers);
                    }
                    if let Some(result) = frame.result {
                        finished = Some((pursued, result));
                    }
                    let passed = frame.cop_join
                        && racer
                            .tracker
                            .offence(now, Action::CopJoin, 0)
                            .iter()
                            .any(|e| matches!(e, Tracked::Fine { .. }));
                    if passed && !session.finished() {
                        match session.passed_fine(now, Action::CopJoin, 0, &mut |at, action| {
                            racer.accepts_fine(at, action)
                        }) {
                            Ok(fine) => {
                                if let Some(result) = fine.result {
                                    finished = Some((pursued, result));
                                }
                                carriers.extend(fine.carriers);
                            }
                            Err(refused) => {
                                tracing::debug!(?refused, "CopJoin fine refused");
                            }
                        }
                    }
                }
            }
        }
        // The CopAudioInterface samples its own mode participants after their
        // additions and removals. Each walk in this send uses the same poses.
        if let Some((session, _, pursued)) = &mut lane.session
            && walks.clone().next().is_some()
            && !session.finished()
            && let Some(&[x, y, z]) = positions.get(pursued)
        {
            let distances = cop_motions.iter().map(|&(cop, at, _)| {
                let (dx, dy, dz) = (at[0] - x, at[1] - y, at[2] - z);
                (cop, dx * dx + dy * dy + dz * dz)
            });
            if let Some(count) = session.far_cops(distances) {
                if let Some(mode) = carriers.iter_mut().find_map(|(_, carrier)| match carrier {
                    Carrier::CreateMode(mode) => Some(mode),
                    _ => None,
                }) {
                    mode.far_cops = count;
                } else {
                    carriers.push((now, Carrier::Gauge(pursuit::session::Gauge::FarCops, count)));
                }
            }
        }
        // The creation snapshot holds every fine charged before the mode's
        // first send (police-r10 decision 3, `session::fold_into_creation`):
        // drag ep4's VehicleCollision in the CopSmash's packet.
        let index = pursuit::session::fold_into_creation(&mut carriers);
        let chase_steps: Vec<_> = chase_steps
            .into_iter()
            .filter_map(|(n, who, goals)| Some((index.get(n).copied().flatten()?, who, goals)))
            .collect();
        if let Some((session, live, pursued)) = &mut lane.session {
            let mut steps = goal_steps(*pursued, &carriers);
            steps.extend(chase_steps);
            steps.sort_by_key(|(n, ..)| *n);
            let population = self.traffic_population.as_ref();
            // Sample each HUD property once even when several 30 Hz
            // simulation updates precede this publication.
            let mut last_gauge = BTreeMap::new();
            for (index, (_, carrier)) in carriers.iter().enumerate() {
                if let Carrier::Gauge(gauge, _) = carrier {
                    last_gauge.insert(*gauge, index);
                }
            }
            for (n, (at, carrier)) in carriers.iter().enumerate() {
                if let Carrier::Gauge(gauge, _) = carrier
                    && last_gauge[gauge] != n
                {
                    continue;
                }
                // The bust row's order (MRO row 30927): the outcome Fire
                // (entity 5 `[1]`) goes before the busted state's creations
                // (the goals, the lock and the result sequence), so they
                // start a second batch of entries ([`traffic::ai_entries`]
                // puts a batch's creations before its calls).
                if matches!(carrier, Carrier::Create(Ghost::Lock)) && bust_split.is_none() {
                    bust_split = Some((out.records.len(), out.calls.len(), out.deleted.len()));
                }
                hosting.wire.apply_at(
                    &mut players,
                    live,
                    &wire::Context {
                        pursued: *pursued,
                        cops: &cops,
                        others: &others,
                        seconds: *at,
                    },
                    carrier,
                    now,
                    &mut out,
                )?;
                match carrier {
                    Carrier::Create(Ghost::IllegalActivity) => {
                        lane.referenced.extend(cops.iter().copied());
                    }
                    // The end row: the racer's tracker leaves the pursuit
                    // (a later sighting starts a new series and plb).
                    Carrier::Delete(Ghost::IllegalActivity) => {
                        if let Some(racer) = lane.racers.get_mut(pursued) {
                            racer.tracker.pursuit_ended(*at);
                            racer.driven = None;
                        }
                        // A release its event held for this pursuit goes in
                        // this end row, beside the plb's deletion: one host
                        // row creates the cooldown and deletes the presence
                        // logic and the plb (`events::Held`, proposal
                        // PUR-REL-001; official mro-easy row 158855).
                        if changed_event
                            .as_ref()
                            .unwrap_or(&self.event_state)
                            .holds_release(*pursued)
                            && let Some(catalog) = self.events.clone()
                        {
                            let mut event = changed_event
                                .take()
                                .unwrap_or_else(|| self.event_state.clone());
                            if let Some((record, gone)) =
                                event.release_held(&catalog, &mut players, *pursued, now_ms)?
                            {
                                out.records.push(record);
                                released.extend(gone.iter().copied());
                                out.deleted.extend(gone);
                            }
                            changed_event = Some(event);
                        }
                    }
                    Carrier::CreateMode(mode) => {
                        lane.referenced.insert(mode.cop);
                        // S5: the escape mode's add ends a soft chase.
                        if lane.moded.insert(mode.cop) {
                            lane.dispatch.mode_add(mode.cop);
                        }
                    }
                    Carrier::CopMap(map) => {
                        for &cop in map.iter().filter(|p| cops.contains(p)) {
                            lane.referenced.insert(cop);
                            if lane.moded.insert(cop) {
                                lane.dispatch.mode_add(cop);
                            }
                        }
                    }
                    // The arrest replaces this driver's race orders. Other racers
                    // keep the same route and shared pacing group.
                    Carrier::Create(Ghost::Lock) => {
                        let mut event = self.event_state.clone();
                        let withdrawn = event
                            .race_driving_orders(*pursued)
                            .map(|orders| orders.arrest_driver(&mut players))
                            .transpose()?
                            .flatten();
                        match players.start_controlled_goals(
                            HOST_SELECTOR as u8,
                            self.persona,
                            *pursued,
                            vec![busted_halt()],
                        ) {
                            Ok(records) => {
                                let (actor, goals) =
                                    records.split_last().ok_or(replication::Error::Shape)?;
                                if let Some(changes) = withdrawn {
                                    // Send only the final assignment to the driver.
                                    out.records.extend(
                                        changes.records.into_iter().filter(|r| r.id != actor.id),
                                    );
                                    out.deleted.extend(changes.deleted);
                                    changed_event = Some(event);
                                }
                                lane.halted =
                                    Some((*pursued, goals.iter().map(|r| r.id).collect()));
                                out.records.extend(records);
                            }
                            Err(error) if withdrawn.is_some() => return Err(error),
                            Err(error) => {
                                tracing::info!(?error, pursued, "busted racer not halted");
                            }
                        }
                    }
                    Carrier::Delete(Ghost::Lock) => {
                        if let Some((racer, goals)) = lane.halted.take() {
                            let cleared = players.release_controlled_goals(
                                HOST_SELECTOR as u8,
                                self.persona,
                                racer,
                                &goals,
                            )?;
                            let mut event = changed_event
                                .take()
                                .unwrap_or_else(|| self.event_state.clone());
                            if let Some(orders) = event.race_driving_orders(racer)
                                && let Some(changes) = orders.release_driver(&mut players)?
                            {
                                // The returned route names the replacement goals. Keep
                                // the change to manual control on that same Actor update.
                                let mut restored = changes.records;
                                let actor = restored
                                    .iter_mut()
                                    .find(|r| r.id == cleared.id)
                                    .ok_or(replication::Error::Shape)?;
                                let replication::Update::Actor(update) = &mut actor.update else {
                                    return Err(replication::Error::TypeMismatch);
                                };
                                update.flag_a = Some(false);
                                out.records.extend(restored);
                                out.deleted.extend(changes.deleted);
                                changed_event = Some(event);
                            } else {
                                out.records.push(cleared);
                            }
                            out.deleted.extend(goals);
                        }
                    }
                    _ => {}
                }
                for &(_, who, goals) in steps.iter().filter(|(at, ..)| *at == n) {
                    let targets: Vec<u16> = match who {
                        Chasers::Join(cop) | Chasers::Leave(cop) | Chasers::Kept(cop) => {
                            vec![cop]
                        }
                        Chasers::All => lane.chasers.keys().copied().collect(),
                        Chasers::Halted => lane
                            .chasers
                            .iter()
                            .filter(|&(_, &g)| g == PoliceGoals::Halted)
                            .map(|(&cop, _)| cop)
                            .collect(),
                        Chasers::Restored => lane
                            .chasers
                            .iter()
                            .filter(|&(_, &g)| g == PoliceGoals::Restore)
                            .map(|(&cop, _)| cop)
                            .collect(),
                    };
                    for cop in targets {
                        // S5: the end row takes the cop out of the mode's
                        // set and lowers its hold count. Only a count of 0
                        // builds the wander pair (TRACED 0x144609e30: `dec
                        // dword [rbx+0x24]; jne` at 0x144609eb4/eb7 skips
                        // the build; draft PUR-DSP-HOLD-003): a cop held
                        // again, or no longer held by this mode, keeps its
                        // orders.
                        if who == Chasers::Restored
                            && !(lane.moded.remove(&cop) && lane.dispatch.mode_remove(cop))
                        {
                            continue;
                        }
                        if matches!(who, Chasers::Kept(_)) {
                            lane.chasers.remove(&cop);
                            continue;
                        }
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
                        if matches!(who, Chasers::Leave(_)) {
                            lane.chasers.remove(&cop);
                        } else {
                            lane.chasers.insert(cop, goals);
                        }
                    }
                }
            }
            // The CopAudioInterface's tick after this send's carriers: the
            // activation's field 12 switches every listed cop's siren on in
            // the activation's own send (drag ep2 row 41887), beside the
            // add and removal switches the session queued
            // (`pursuit::session::Session::audio_tick`).
            session.audio_tick();
            for (cop, on) in session.take_siren_switches() {
                let Some(key) = population.and_then(|p| p.cop_key(cop)) else {
                    continue;
                };
                if let Some(record) =
                    players.set_ai_siren(HOST_SELECTOR as u8, self.persona, key, on)?
                {
                    out.records.push(record);
                }
            }
            if session.finished() {
                tracing::info!("pursuit ghosts deleted");
                // A busted racer's event ends with the mode's deletion
                // (OBSERVED mro-easy 621.348 s, `events::event_busted`).
                let busted =
                    session.pursuit().result().map(|r| r.outcome) == Some(pursuit::Outcome::Busted);
                let pursued = *pursued;
                if busted
                    && changed_event
                        .as_ref()
                        .unwrap_or(&self.event_state)
                        .racing_in_event(pursued)
                {
                    let mut event = changed_event
                        .take()
                        .unwrap_or_else(|| self.event_state.clone());
                    if event.inputs.len() < events::MAX_INPUTS {
                        event.inputs.push_back(events::Input::Busted {
                            participant: pursued,
                        });
                    } else {
                        tracing::warn!(pursued, "event input queue full; bust not passed on");
                    }
                    changed_event = Some(event);
                }
                lane.session = None;
                lane.mode_deleted_at = Some(now);
                lane.chasers.clear();
                // S5: the mode's deletion releases the holds it still has
                // (the end row released its chasers' and gave them the
                // wander pair, `goal_steps`).
                for cop in std::mem::take(&mut lane.moded) {
                    lane.dispatch.mode_remove(cop);
                }
            }
        }
        // The dispatch manager's goal changes (S2 grants, S4 releases),
        // after the pursuit's own; a cop the pursuit holds keeps its list.
        let population = self.traffic_population.as_ref();
        for (cop, goals) in dispatch_goals {
            if lane.chasers.contains_key(&cop) {
                continue;
            }
            let Some(key) = population.and_then(|p| p.cop_key(cop)) else {
                continue;
            };
            let changes =
                players.set_ai_police_goals(HOST_SELECTOR as u8, self.persona, key, goals)?;
            out.records.extend(changes.records);
            out.deleted.extend(changes.deleted);
        }
        if lane.session.is_none() && lane.racers.values().all(|r| r.plb.ids.is_empty()) {
            lane.referenced.clear();
        }
        let own: Vec<u16> = out
            .deleted
            .iter()
            .copied()
            .filter(|id| !released.contains(id))
            .collect();
        lane.record_deleted(&own);
        // Reconcile against the live logic instances, including a Restart
        // created after the pursuit started and an Alive recreated on arrival.
        let event = changed_event.as_ref().unwrap_or(&self.event_state);
        for &p in &participants {
            let pursued = lane.holds_racer(p);
            if let Some(ghost) = event.restart_logic(p) {
                out.records.extend(super::synced_bools::update_choice(
                    &mut players,
                    ghost,
                    pursued,
                )?);
            }
            if let Some(ghost) = self
                .logic
                .as_ref()
                .and_then(|logic| logic.map_travel_logic(self.logic_ghosts.get(&p)?))
            {
                let allowed = self.map_travel_allowed(event, &self.participants, &lane, p);
                out.records.extend(super::synced_bools::update_choice(
                    &mut players,
                    ghost,
                    allowed,
                )?);
            }
        }
        // The pass is taken whole or not at all: without room for the course
        // calls nothing is committed, and the next pass finds the same change.
        if course_calls.len()
            > nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
        {
            return Ok(false);
        }
        if out.records.is_empty() && out.calls.is_empty() && out.deleted.is_empty() {
            log_spotter_cleared(spotter_cleared);
            lane.log_escape(now_ms, visibility_reports);
            self.pursuit = lane;
            self.queue_course_calls(course_calls);
            self.report_pursuit(finished);
            return Ok(true);
        }
        let entries = match bust_split {
            Some((records, calls, deleted)) => {
                let mut out = out;
                let late_records = out.records.split_off(records);
                let late_calls = out.calls.split_off(calls);
                let late_deleted = out.deleted.split_off(deleted);
                let mut entries = calls_beside_records(traffic::ai_entries(
                    out.records,
                    &[],
                    out.calls,
                    out.deleted,
                )?);
                entries.extend(calls_beside_records(traffic::ai_entries(
                    late_records,
                    &[],
                    late_calls,
                    late_deleted,
                )?));
                entries
            }
            None => calls_beside_records(traffic::ai_entries(
                out.records,
                &[],
                out.calls,
                out.deleted,
            )?),
        };
        if entries.len() > MAX_PENDING.saturating_sub(self.outbound.entries.len()) {
            return Ok(false);
        }
        if let Some(event) = changed_event {
            self.event_state = event;
        }
        if let Some((_, _, participant)) = &lane.session
            && lane.holds_racer(*participant)
            && !self.pursuit.holds_racer(*participant)
        {
            self.selected_destinations.discard_street(*participant);
            self.event_state.discard_relocation_choices(*participant);
        }
        self.players = players;
        log_spotter_cleared(spotter_cleared);
        lane.log_escape(now_ms, visibility_reports);
        self.pursuit = lane;
        self.queue_course_calls(course_calls);
        self.queue_entries(entries);
        self.report_pursuit(finished);
        Ok(true)
    }

    /// Queue a race course's roadblock state calls (reservations at the
    /// mode's start, releases at its end) as notifications.
    ///
    /// They name only the district's `D?_Cops` scene and order against no
    /// record of the pursuit pass. As an entry they waited for every earlier
    /// notification and held every later section behind them
    /// (`players::outbound`): at a Restart the exit's volume memberships
    /// (126 calls in won-restart-007, fifteen a frame) kept the old mode's deletion back
    /// for 550 ms after the client's leave (chain trial of 10 December,
    /// won-restart-007 host frame 9305; bound 334 ms). The official host
    /// deletes the mode in the frame after the leave, in the middle of those
    /// memberships, and sends the releases after them (OBSERVED E994 run 02:
    /// leave row 7022 at 137.698 s, deletion row 7025 at 137.782 s,
    /// memberships rows 7021-7066, releases rows 7066-7070 at 138.581 s and
    /// 138.682 s).
    fn queue_course_calls(&mut self, calls: Vec<nfs_world::participants::HostRpc>) {
        self.outbound.extend_rpcs(calls);
    }
}

#[cfg(test)]
pub(super) mod tests;

/// The committed clearance of a spotter whose participant was deleted
/// (PUR-ESC-023), logged once by the pass that commits it.
fn log_spotter_cleared(spotter: Option<u16>) {
    if let Some(spotter) = spotter {
        tracing::info!(
            spotter,
            "pursuit spotter cleared: its participant was deleted"
        );
    }
}
