// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Phone messages on the gameplay scene's two message managers. At session
//! start each manager restores its stored messages (method 0, in message
//! order, with the saved read flag) and then reports itself initiated (method 1;
//! official
//! E1026 36.220 s, a fresh account: s106 m1, s107 m1; E912: the restores,
//! then m1). A message the account gains is committed first and then
//! announced (method 2, toast and inbox; E1026 906.624 s). The client's
//! messageRead (method 3) applies the reported read flag and gets no answer.
//! Each manager has its own table, and each restores before its initiation
//! (E912 32.336 s: s106 restores, s106 m1, s107 restore, s107 m1).
mod assembly;
pub mod chapters;

pub use assembly::{POWER_INVITATIONS, RESULT_INVITATIONS, installed, unlock_senders};

use crate::event_logic;
use nfs_content::messages::{Catalog, LicensedMessage, Managers};
use nfs_world::{
    game_mode::Arguments,
    participants::HostRpc,
    replication::{Error, state::World},
};

/// The mission-chapter senders after the intro, joined from the chapter
/// files ([`chapters`]). Observed E1026 career start:
/// storage 1,307.8 s, speed (low REP) 1,367.9 s, hot rods 1,427.7 s and
/// speed lists 1,487.7 s after the intro completed (~1,247.8 s); E912 and
/// E1026 flow 9 restore all four.
pub const CHAPTER_SELECTION: nfs_content::messages::chapters::Selection<'static> =
    nfs_content::messages::chapters::Selection {
        gated: &GATED_MESSAGES,
        thresholds: &THRESHOLDS,
        counts: &COUNTS,
        // crew01 restrictor #52: highrep (#92, And(style01 Obj01 Drift
        // Contest Completed, Obj01 Drift trial IsActive)) and invite01_01
        // (#91, delayedobjectiveisactive, 5 s). Official Manu Easy: only flat
        // 223 (highrep), 840 s after StyleFMV01's completion, read 1,032.942 s.
        restricted: &RESTRICTED,
        // crew01 Obj02 fork #9 (below, at or above): Int #47 counts Obj01
        // drift-trial wins (position 1) against the interface default 1.
        counters: &COUNTERS,
    };
const GATED_MESSAGES: [&str; chapters::count!(gated_messages)] =
    chapters::join!(gated_messages, "");
const THRESHOLDS: [[&str; 2]; chapters::count!(thresholds)] = chapters::join!(thresholds, [""; 2]);
const COUNTS: [&str; chapters::count!(counts)] = chapters::join!(counts, "");
const RESTRICTED: [[&str; 2]; chapters::count!(restricted)] = chapters::join!(restricted, [""; 2]);
const COUNTERS: [[&str; 2]; chapters::count!(counters)] = chapters::join!(counters, [""; 2]);
/// Authored server world-time delay objectives of the story chapters: build01
/// (480 s to the Amy invitation, its two 10 s timers, the 120 s `Obj05
/// Delay` after the drift contest and the 120 s `FMV Delay` after the Obj05
/// sprint), the four chapter delays of 60/120/180/240 s, all activated when
/// the intro completes, and style01's 900 s `FMV01 Delay`, which starts on
/// the same chapter enable and activates `StyleFMV01` (Manu's invitation;
/// E1026 flow 9 935.394 s = 35.394 s world start + 900 s), and crew01's
/// 840 s `Obj01 Delay` (#66/Delay #35), activated by `StyleFMV01`'s
/// completion through `progression` (style01 -42575915 -> crew01 -69246615;
/// official Manu Easy: flat 223 at 963.094 s = completion 122.981 s +
/// 840.1 s), whose objective's invitation the session sends from
/// restrictor #52 (`CHAPTER_SELECTION.restricted`). crew01's later timers
/// stay held: see [`HELD_STORY_DELAYS`].
///
/// The outlaw chapters (#409, research note "Pursuit specification -
/// 2026-12-03" section 5; durations read from the installation): outlaw01
/// `Obj01 Delay` (5 s, activates `1000 fines`, which has no invitation),
/// `Obj02 Delay` and `Obj03 Delay` (60 s each; official 537.192 s and
/// 1,053.083 s, each with its chase objective's direct invitation,
/// [`ACTIVE_INVITATIONS`]); outlaw02 `Obj01 Delay` (120 s after
/// `OutlawFMV01`; Manu 578.785 s), `Obj02 Delay` (60 s after the roadblock
/// escape; activates the TT020_nar time trial, whose invitation
/// `outlaw_02_obj02_msg_invite_01` the session sends through the
/// constant-NotRecommended fork, MRO 2,822.779 s), `Obj05 Delay` (60 s
/// after the time trial; MRO 3,101.280 s) and `FMV Delay` (30 s; long
/// 503.393 s). Each activated objective's invitation is one the session
/// sends.
///
/// Each chapter's entries are in its file under [`chapters`]; this is their
/// join, one row per chapter that runs a delay.
pub const STORY_DELAYS: [(&str, &[u64]); chapters::count_chapters!(delays)] =
    chapters::join_chapters!(delays);
/// The story delay objectives the session runs: exactly [`STORY_DELAYS`]
/// (startup, `cli.rs`), never a [`HELD_STORY_DELAYS`] objective.
pub fn runtime_story_delays() -> impl Iterator<Item = (&'static str, &'static [u64])> {
    STORY_DELAYS.into_iter()
}
/// Story delay objectives compiled and checked against the installed game but
/// not run by the session: crew01's three 10 s delays after the 840 s
/// `Obj01 Delay` ([`STORY_DELAYS`]): `Obj02
/// Delay` (#67/#33) after Obj01, `Obj03 Delay` (#61/#34) after Obj02 and
/// `FMV Delay` (#65/#36) after the Obj05 touge, which activates `Crew02FMV`.
/// Each activates an objective whose invitation officially arrives with it
/// (flat 394/556 from fork #9, flat 473 from Obj05's recommended fork, flat
/// 643 from sender #83). Until the session sends those (counter forks, the
/// recommended fork and #83), running
/// these timers would advance crew01 without its invitations and write saves
/// the planned load rule cannot repair, so they stay out of the runtime.
/// speed01's `Obj04 Delay` is listed here too: the generic timers never run
/// it; speed01 fork #9's sender ([`RESULT_FORKS`],
/// `net::players::active_invitations::result_fork`) runs it after a sprint
/// result of the same session recorded its branch.
pub const HELD_STORY_DELAYS: [(&str, &[u64]); chapters::count_chapters!(held_delays)] =
    chapters::join_chapters!(held_delays);
/// Objective timers behind a gate another objective's completion opens
/// (`nfs_content::progression::delays::GatedDelay`): outlaw01 `FMVGate`
/// completes 180 s after it is active with its PropertyGate #19 opened by
/// `StyleFMV01`'s completion (`progression` CompareBool #75 -> outlaw01 event
/// 474495419), and activates `OutlawFMV01`. Official Manu Easy: flat 808
/// `outlaw_01_pho_invitefmv_01` at 303.001 s = completion 122.981 s + 180 s.
pub const GATED_DELAYS: [u64; chapters::count!(gated_delays)] = chapters::join!(gated_delays, 0);
/// Gated reminders (`missionprefabs/reminderswitchgated`) a session can reach
/// from the two-win save: Amy's drift-contest reminder (gate: Obj04 active and
/// one of its three invitations read), her Obj05 reminder and the speed
/// chapter's high-REP reminder (E1026 flow 9 1,557.994 s).
pub const REMINDERS: [&str; chapters::count!(reminders)] = chapters::join!(reminders, "");
/// Unique invitations sent directly by an objective's `IsActive`: Amy's
/// first invitation (build01 Obj01), her Obj05 invitation (sent when the
/// sprint becomes active, 120 s after a top-two drift contest; E1026 flow 9
/// 1,797.795 s = 1,677.601 s + 120.194 s) and Manu's invitation (style01
/// `StyleFMV01`, active once `FMV01 Delay` completes), and the outlaw
/// chapters' (#409): outlaw01's two chase objectives (official
/// outlaw_01_obj02_msg_invite_01 at 537.192 s, with `Obj02 Delay`'s
/// completion) and `OutlawFMV01`, outlaw02's roadblock objective, drift trial
/// and `OutlawFMV02`, and outlaw02's time trial (`EVENT: Obj02 Time trial`,
/// activated by `Obj02 Delay`): a restricted sender behind
/// `messagefork_recommended`, which the server answers as a constant
/// NotRecommended (`nfs_content::messages::active`; official MRO 2,822.779 s,
/// in the activation row; the `autolog_recommended` sibling never sent).
/// Out-driving invitations (`missionprefabs/isoutdrivingmessagesender`):
/// build01's FMV invitation, sent after 30 s of world time while `BuildFMV02`
/// is active and the participant is in the "Alive State" (E1288 story-save
/// 3.5; never seen in an official decode). Reading it enables build01's
/// composite video mission, the only completer of `BuildFMV02`; the server
/// registers the sender only together with that mission.
pub const OUT_DRIVING: [&str; chapters::count!(out_driving)] = chapters::join!(out_driving, "");
/// The capability whose composite video mission the [`OUT_DRIVING`]
/// invitation enables (progression `#17`; E1288 research round 4).
pub const OUT_DRIVING_COMPOSITE: &str = chapters::build01::CHAPTER.name;
/// Every chapter whose garage composite video mission an [`OUT_DRIVING`]
/// invitation enables, in attachment order: build01 (`BuildFMV02`,
/// sequence `build02statedemogaragecompositestatesequence`, `Enabled` field
/// 150) and build02 (sequence `build03statedemogaragecompositestatesequence`,
/// field 169; #409 round 37, installed `garage-bindings.log`, official Amy
/// Medium flow 21 invitation 804 at row 53974, read at 61410) and build03
/// (BuildFMV04, sequence `build04statedemogaragecompositestatesequence`,
/// field 178; official flow 21 invitation 200 at row 115534, read at 117020;
/// lane dualrace).
pub const OUT_DRIVING_COMPOSITES: [&str; 3] = [
    OUT_DRIVING_COMPOSITE,
    chapters::build02::CHAPTER.name,
    chapters::build03::CHAPTER.name,
];
pub const ACTIVE_INVITATIONS: [&str; chapters::count!(invitations)] =
    chapters::join!(invitations, "");
/// Latched result messages (`nfs_content::messages::result_latch`): a
/// unique sender whose `SendMessage` is one Bool that its event's reported
/// result, or one position filter's pass on it, sets true; sent with that
/// result (`net::players::active_invitations::result_latch`). No chapter
/// selects one yet. The installed senders with an official delivery (#409):
/// `style_01_obj02_pho_feedback_01` (Manu Easy 860.487 s),
/// `outlaw_02_obj02_msg_feedback_won_01` (MRO 3,041.280 s),
/// `outlaw_02_obj05_msg_feedback_goodresult_highrep_01` (long 473.395 s)
/// and `crew_01_obj05_pho_invite_retry_01` (MRO 1,334.855 s).
pub const RESULT_MESSAGES: [&str; chapters::count!(result_messages)] =
    chapters::join!(result_messages, "");
/// Won-result feedback restrictors (`nfs_content::messages::won_feedback`)
/// as (chapter, the four member assets, the delay objective the session
/// runs once a member is stored): speed01 restrictor #149 and `FMV01 Delay`
/// (#409, gap 3; official spike-easy 541.929 s, flat 278).
pub const WON_FEEDBACK: [(&str, [&str; 4], u64); chapters::count!(won_feedback)] =
    chapters::join!(won_feedback, ("", [""; 4], 0));
/// Won-or-lost-and-REP forks (`nfs_content::messages::result_fork`) as
/// (chapter, the four members: won below, won at or above, lost below, lost
/// at or above, the delay objective whose completion activates their
/// objective): speed01 fork #9 and `Obj04 Delay` (#409, gap 3; official
/// spike-easy 984.132 s, lost at or above, flat 395 INFERRED from the add's
/// bits). The session sends every member the installed graph selects (a
/// decision was made, d8, round 26): the three others are INSTALLED-ONLY.
pub const RESULT_FORKS: &[(&str, [&str; 4], u64)] = chapters::speed01::RESULT_FORKS;
/// Objectives completed by two separately saved race results
/// (`progression::dual`): Build 03's combined Sprint 037 / Touge 010
/// objective (lane dualrace, DRAFT STY-B3D-001..004).
pub const DUAL_RESULTS: &[u64] = chapters::build03::DUAL_RESULTS;
const RESTORED: u32 = 0;
const INITIATED: u32 = 1;
const ADDED: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub enum Manager {
    Normal,
    Underground,
}
impl Manager {
    pub fn table(self) -> &'static str {
        match self {
            Self::Normal => nfs_services::messages::STATIC,
            Self::Underground => nfs_services::messages::UNDERGROUND,
        }
    }
}

/// A message the intro logic sends after the client's licence report and
/// an intro objective's completion (`nfs_content::messages::LicensedMessage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Licensed {
    pub accept: u32,
    pub objective: u64,
    pub hash: u32,
    pub manager: Manager,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub catalog: Catalog,
    pub managers: Managers,
    pub licensed: Vec<Licensed>,
    /// Strictly compiled direct Active-property invitations.
    pub active: Vec<nfs_content::messages::active::Invitation>,
    pub power: Vec<nfs_content::messages::power::Invitation>,
    pub result: Vec<nfs_content::messages::result::Invitation>,
    pub unlocks: Option<nfs_content::messages::unlocks::Delivery>,
    /// Installed messages a restart does not restore: the client's message
    /// persistence restores only its `MessageCollection` (E1129; the donor
    /// cars' messages are outside it), though the live announcement works.
    pub unrestored: std::collections::BTreeSet<u32>,
    /// Mission-chapter senders after the intro (objective gates, threshold
    /// forks, count gates), each compiled strictly from installed content.
    pub chapters: nfs_content::messages::chapters::Chapters,
    /// Gated reminders, each sent once after its random world-time delay.
    pub reminders: Vec<nfs_content::messages::reminders::Reminder>,
    /// Unique invitations sent after their objective has been active while
    /// the participant drove for the authored span (`isoutdriving`).
    pub out_driving: Vec<nfs_content::messages::out_driving::OutDriving>,
    /// Messages behind a latch a reported event result sets, each sent once
    /// with that result.
    pub result_latches: Vec<nfs_content::messages::result_latch::Latched>,
    /// Won-result feedback restrictors: the member a won result's REP
    /// selects, sent with that result, and the delay each one runs.
    pub won_feedback: Vec<nfs_content::messages::won_feedback::WonFeedback>,
    /// Won-or-lost-and-REP forks: the member a recorded branch and the
    /// total REP select, sent with the completion of the delay each runs.
    pub result_forks: Vec<nfs_content::messages::result_fork::ResultFork>,
}

impl Content {
    pub fn prepare(
        index: &mut nfs_content::assets::AssetIndex,
    ) -> Result<Self, nfs_content::Error> {
        let catalog = index.message_catalog()?;
        let managers = index.message_managers()?;
        let licensed = index
            .licensed_messages()?
            .into_iter()
            .map(|l| Self::licensed_from(&catalog, &managers, l))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            catalog,
            managers,
            licensed,
            active: vec![],
            power: vec![],
            result: vec![],
            unlocks: None,
            unrestored: std::collections::BTreeSet::new(),
            chapters: Default::default(),
            reminders: vec![],
            out_driving: vec![],
            result_latches: vec![],
            won_feedback: vec![],
            result_forks: vec![],
        })
    }
    pub fn with_unrestored(mut self, hashes: std::collections::BTreeSet<u32>) -> Self {
        self.unrestored = hashes;
        self
    }
    pub fn with_unlocks(
        mut self,
        delivery: nfs_content::messages::unlocks::Delivery,
    ) -> Result<Self, nfs_content::Error> {
        let mut hashes: std::collections::BTreeSet<_> = self
            .active
            .iter()
            .map(|m| m.hash)
            .chain(self.power.iter().flat_map(|m| m.hashes()))
            .chain(self.result.iter().flat_map(|m| m.hashes()))
            .collect();
        if self.manager(delivery.dynamic_manager).is_none()
            || !(2..=512).contains(&delivery.dynamic_capacity)
            || delivery.notifications.is_empty()
            || delivery.notifications.len() > 64
        {
            return Err(nfs_content::Error::Content("unlock delivery bounds".into()));
        }
        for n in &delivery.notifications {
            if self.manager(n.manager).is_none()
                || !hashes.insert(n.hash)
                || !self.catalog.by_hash(n.hash).is_some_and(|m| m.persisted)
                || n.delay.is_zero()
                || n.delay > std::time::Duration::from_secs(60)
                || matches!(
                    n.trigger,
                    nfs_content::messages::unlocks::Trigger::Part { .. }
                ) && n.manager != delivery.dynamic_manager
            {
                return Err(nfs_content::Error::Content(
                    "unlock delivery identity".into(),
                ));
            }
        }
        self.unlocks = Some(delivery);
        self.unlock_policy()?;
        Ok(self)
    }

    pub fn unlock_policy(
        &self,
    ) -> Result<Option<nfs_services::messages::unlocks::Policy>, nfs_content::Error> {
        let Some(delivery) = &self.unlocks else {
            return Ok(None);
        };
        use nfs_content::messages::unlocks::Trigger as Input;
        use nfs_services::messages::unlocks::{Policy, Trigger};
        let parts: std::collections::BTreeMap<_, _> = delivery
            .parts
            .iter()
            .map(|p| (p.definition, p.id))
            .collect();
        if parts.len() != delivery.parts.len() {
            return Err(nfs_content::Error::Content(
                "duplicate unlock definition".into(),
            ));
        }
        Policy::new(
            Some(delivery.controller),
            parts,
            delivery
                .notifications
                .iter()
                .map(|n| {
                    (
                        n.hash,
                        match &n.trigger {
                            Input::Categories { mask } => Trigger::Categories { mask: *mask },
                            Input::Part { include, ids } => Trigger::Part {
                                include: *include,
                                ids: ids.clone(),
                            },
                        },
                    )
                })
                .collect(),
        )
        .map(Some)
        .map_err(|_| nfs_content::Error::Content("unlock notification policy".into()))
    }

    pub(crate) fn dynamic_rows(
        &self,
        loaded: &crate::persistent::Loaded,
    ) -> Result<Vec<nfs_services::messages::dynamic::Row>, Error> {
        let table = loaded.tables().get(&crate::persistent::key(
            nfs_services::messages::dynamic::TABLE,
        ));
        let Some(delivery) = &self.unlocks else {
            return if table.is_none_or(|t| t.rows.is_empty()) {
                Ok(vec![])
            } else {
                Err(Error::Unsupported)
            };
        };
        nfs_services::messages::dynamic::rows(table, delivery.dynamic_capacity)
            .map_err(|_| Error::Shape)
    }

    pub(crate) fn dynamic_identities(
        &self,
        loaded: &crate::persistent::Loaded,
    ) -> Result<Vec<nfs_services::messages::dynamic::Identity>, Error> {
        let Some(delivery) = &self.unlocks else {
            self.dynamic_rows(loaded)?;
            return Ok(vec![]);
        };
        nfs_services::messages::dynamic::identities(
            loaded.tables().get(&crate::persistent::key(
                nfs_services::messages::dynamic::TABLE,
            )),
            loaded.owned(nfs_services::messages::dynamic::RECEIPTS),
            delivery.dynamic_capacity,
        )
        .map_err(|_| Error::Shape)
    }

    pub(crate) fn dynamic_message(
        &self,
        world: &World,
        row: &nfs_services::messages::dynamic::Row,
        restored: bool,
    ) -> Result<HostRpc, Error> {
        let delivery = self.unlocks.as_ref().ok_or(Error::Unsupported)?;
        if !delivery.notifications.iter().any(|n| {
            n.hash == row.hash
                && matches!(
                    n.trigger,
                    nfs_content::messages::unlocks::Trigger::Part { .. }
                )
        }) {
            return Err(Error::Unsupported);
        }
        let part =
            nfs_world::messages::CarPartAttachment::decode(&row.data).map_err(|_| Error::Shape)?;
        let message = self.catalog.by_hash(row.hash).ok_or(Error::Unsupported)?;
        let (scene, selector) = self.endpoint(world, delivery.dynamic_manager)?;
        Ok(HostRpc::GameMode(event_logic::call(
            world,
            scene,
            selector,
            if restored { RESTORED } else { ADDED },
            None,
            Arguments::CarPartMessage {
                bundle: self.catalog.bundle,
                flat: message.flat,
                flag: row.read,
                part,
            },
        )?))
    }
    /// Latched result messages of durable, known messages on known
    /// managers, once each; a filtered one compares the finishing position
    /// with one value.
    pub fn with_result_latches(
        mut self,
        latches: Vec<nfs_content::messages::result_latch::Latched>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique = std::collections::BTreeSet::new();
        if latches.len() > 32 {
            return Err(nfs_content::Error::Content("result latch bound".into()));
        }
        for latch in &latches {
            if self.manager(latch.manager).is_none()
                || !self
                    .catalog
                    .by_hash(latch.hash)
                    .is_some_and(|m| m.persisted)
                || !unique.insert((latch.manager, latch.hash))
                || latch.categories.is_empty()
                || latch.categories.len() > 128
                || latch.requirement.as_ref().is_some_and(|r| {
                    r.tag != crate::progression::results::POSITION_TAG || r.any.len() != 1
                })
                || latch.enabled.facts().any(|fact| {
                    matches!(
                        fact,
                        nfs_content::progression::conditions::Fact::MessageRead { manager, .. }
                            if self.manager(manager).is_none()
                    )
                })
            {
                return Err(nfs_content::Error::Content("invalid result latch".into()));
            }
        }
        self.result_latches = latches;
        Ok(self)
    }
    /// Won-result feedback restrictors of durable, known messages on a known
    /// manager, each member once, each won member behind one position
    /// filter, with a bounded delay.
    pub fn with_won_feedback(
        mut self,
        plans: Vec<nfs_content::messages::won_feedback::WonFeedback>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique = std::collections::BTreeSet::new();
        if plans.len() > 16 {
            return Err(nfs_content::Error::Content("won feedback bound".into()));
        }
        for plan in &plans {
            if self.manager(plan.manager).is_none()
                || plan.hashes().iter().any(|&hash| {
                    !self.catalog.by_hash(hash).is_some_and(|m| m.persisted) || !unique.insert(hash)
                })
                || plan.won.iter().any(|won| {
                    won.manager != plan.manager
                        || won.categories.is_empty()
                        || won.requirement.as_ref().is_none_or(|r| {
                            r.tag != crate::progression::results::POSITION_TAG || r.any.len() != 1
                        }) || won.enabled.facts().any(|fact| {
                        matches!(
                            fact,
                            nfs_content::progression::conditions::Fact::MessageRead { manager, .. }
                                if self.manager(manager).is_none()
                        )
                    })
                })
                || plan.delay.objective == 0
                || plan.delay.duration.is_zero()
                || plan.delay.duration > std::time::Duration::from_secs(600)
            {
                return Err(nfs_content::Error::Content("invalid won feedback".into()));
            }
        }
        self.won_feedback = plans;
        Ok(self)
    }
    /// Won-or-lost-and-REP forks of durable, known messages on a known
    /// manager, each member once, each objective and delay once, with a
    /// bounded delay (`nfs_content::messages::result_fork`).
    pub fn with_result_forks(
        mut self,
        forks: Vec<nfs_content::messages::result_fork::ResultFork>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique = std::collections::BTreeSet::new();
        let mut objectives = std::collections::BTreeSet::new();
        if forks.len() > 16 {
            return Err(nfs_content::Error::Content("result fork bound".into()));
        }
        for fork in &forks {
            if self.manager(fork.manager).is_none()
                || fork.lost.manager != fork.manager
                || fork.lost.categories.is_empty()
                || fork.members.iter().any(|&hash| {
                    !self.catalog.by_hash(hash).is_some_and(|m| m.persisted) || !unique.insert(hash)
                })
                || fork.objective == 0
                || fork.delay.objective == 0
                || !objectives.insert(fork.objective)
                || !objectives.insert(fork.delay.objective)
                || fork.delay.duration.is_zero()
                || fork.delay.duration > std::time::Duration::from_secs(600)
            {
                return Err(nfs_content::Error::Content("invalid result fork".into()));
            }
        }
        self.result_forks = forks;
        Ok(self)
    }
    /// Out-driving senders of durable, known messages on known managers, once
    /// each, with a finite authored span.
    pub fn with_out_driving(
        mut self,
        senders: Vec<nfs_content::messages::out_driving::OutDriving>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique = std::collections::BTreeSet::new();
        if senders.len() > 16 {
            return Err(nfs_content::Error::Content("out-driving bound".into()));
        }
        for sender in &senders {
            if self.manager(sender.manager).is_none()
                || !self
                    .catalog
                    .by_hash(sender.hash)
                    .is_some_and(|m| m.persisted)
                || !unique.insert((sender.manager, sender.hash))
                || sender.objective == 0
                || !(sender.seconds.is_finite() && sender.seconds > 0. && sender.seconds <= 600.)
            {
                return Err(nfs_content::Error::Content(
                    "invalid out-driving sender".into(),
                ));
            }
        }
        self.out_driving = senders;
        Ok(self)
    }
    /// Reminders of durable, known messages on known managers, once each.
    pub fn with_reminders(
        mut self,
        reminders: Vec<nfs_content::messages::reminders::Reminder>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique = std::collections::BTreeSet::new();
        if reminders.len() > 64 {
            return Err(nfs_content::Error::Content("reminder bound".into()));
        }
        for reminder in &reminders {
            if self.manager(reminder.manager).is_none()
                || !self
                    .catalog
                    .by_hash(reminder.hash)
                    .is_some_and(|m| m.persisted)
                || !unique.insert((reminder.manager, reminder.hash))
                || !(reminder.min.is_finite()
                    && reminder.max.is_finite()
                    && (0. ..=reminder.max).contains(&reminder.min))
                || reminder.gate.facts().any(|fact| {
                    matches!(
                        fact,
                        nfs_content::progression::conditions::Fact::MessageRead { manager, .. }
                            if self.manager(manager).is_none()
                    )
                })
            {
                return Err(nfs_content::Error::Content("invalid reminder".into()));
            }
        }
        self.reminders = reminders;
        Ok(self)
    }
    pub fn with_active(
        mut self,
        invitations: Vec<nfs_content::messages::active::Invitation>,
    ) -> Result<Self, nfs_content::Error> {
        let mut unique: std::collections::BTreeSet<_> = self
            .power
            .iter()
            .flat_map(|p| p.hashes().map(|h| (p.manager(), h)))
            .chain(
                self.result
                    .iter()
                    .flat_map(|p| p.hashes().map(|h| (p.manager(), h))),
            )
            .collect();
        if invitations.len() > 64 {
            return Err(nfs_content::Error::Content(
                "active invitation bound".into(),
            ));
        }
        for invitation in &invitations {
            if self.manager(invitation.manager).is_none()
                || !self
                    .catalog
                    .by_hash(invitation.hash)
                    .is_some_and(|m| m.persisted)
                || !unique.insert((invitation.manager, invitation.hash))
            {
                return Err(nfs_content::Error::Content(
                    "invalid active invitation".into(),
                ));
            }
        }
        self.active = invitations;
        Ok(self)
    }
    pub fn with_power(
        mut self,
        invitations: Vec<nfs_content::messages::power::Invitation>,
    ) -> Result<Self, nfs_content::Error> {
        let mut objectives: std::collections::BTreeSet<_> =
            self.result.iter().map(|p| p.objective()).collect();
        let mut hashes: std::collections::BTreeSet<_> = self
            .active
            .iter()
            .map(|p| (p.manager, p.hash))
            .chain(
                self.result
                    .iter()
                    .flat_map(|p| p.hashes().map(|h| (p.manager(), h))),
            )
            .collect();
        if invitations.len() > 16 {
            return Err(nfs_content::Error::Content("power invitation bound".into()));
        }
        for p in &invitations {
            if self.manager(p.manager()).is_none()
                || !objectives.insert(p.objective())
                || p.hashes().iter().any(|&h| {
                    !self.catalog.by_hash(h).is_some_and(|m| m.persisted)
                        || !hashes.insert((p.manager(), h))
                })
            {
                return Err(nfs_content::Error::Content(
                    "invalid power invitation".into(),
                ));
            }
        }
        self.power = invitations;
        Ok(self)
    }
    pub fn with_result(
        mut self,
        invitations: Vec<nfs_content::messages::result::Invitation>,
    ) -> Result<Self, nfs_content::Error> {
        let mut objectives: std::collections::BTreeSet<_> =
            self.power.iter().map(|p| p.objective()).collect();
        let mut hashes: std::collections::BTreeSet<_> = self
            .active
            .iter()
            .map(|p| (p.manager, p.hash))
            .chain(
                self.power
                    .iter()
                    .flat_map(|p| p.hashes().map(|h| (p.manager(), h))),
            )
            .collect();
        if invitations.len() > 16 {
            return Err(nfs_content::Error::Content(
                "result invitation bound".into(),
            ));
        }
        for p in &invitations {
            if self.manager(p.manager()).is_none()
                || !objectives.insert(p.objective())
                || p.hashes().iter().any(|&h| {
                    !self.catalog.by_hash(h).is_some_and(|m| m.persisted)
                        || !hashes.insert((p.manager(), h))
                })
            {
                return Err(nfs_content::Error::Content(
                    "invalid result invitation".into(),
                ));
            }
        }
        self.result = invitations;
        Ok(self)
    }
    /// Chapter senders share the hash and objective namespaces of every other
    /// selected invitation; unknown managers and non-durable messages refuse.
    pub fn with_chapters(
        mut self,
        chapters: nfs_content::messages::chapters::Chapters,
    ) -> Result<Self, nfs_content::Error> {
        let invalid = |what: &str| nfs_content::Error::Content(format!("invalid chapter {what}"));
        if chapters.gated.len() > 16
            || chapters.thresholds.len() > 16
            || chapters.counts.len() > 16
            || chapters.restricted.len() > 16
            || chapters.counters.len() > 16
        {
            return Err(invalid("message bound"));
        }
        let mut hashes: std::collections::BTreeSet<_> = self
            .active
            .iter()
            .map(|p| (p.manager, p.hash))
            .chain(
                self.power
                    .iter()
                    .flat_map(|p| p.hashes().map(|h| (p.manager(), h))),
            )
            .chain(
                self.result
                    .iter()
                    .flat_map(|p| p.hashes().map(|h| (p.manager(), h))),
            )
            .chain(
                self.unlocks
                    .iter()
                    .flat_map(|d| d.notifications.iter().map(|n| (n.manager, n.hash))),
            )
            .collect();
        let mut objectives: std::collections::BTreeSet<_> = self
            .power
            .iter()
            .map(|p| p.objective())
            .chain(self.result.iter().map(|p| p.objective()))
            .collect();
        let mut accept = |manager: usize, hash: u32| {
            self.manager(manager).is_some()
                && self.catalog.by_hash(hash).is_some_and(|m| m.persisted)
                && hashes.insert((manager, hash))
        };
        for g in &chapters.gated {
            if !accept(g.manager, g.hash) {
                return Err(invalid("gated message"));
            }
        }
        for t in &chapters.thresholds {
            if !t.hashes().iter().all(|&h| accept(t.manager, h)) {
                return Err(invalid("threshold message"));
            }
        }
        for c in &chapters.counts {
            if !accept(c.manager, c.hash) {
                return Err(invalid("count message"));
            }
        }
        use nfs_content::messages::chapters::Trigger;
        for r in &chapters.restricted {
            // A delayed member waits a bounded world-time span; at least two
            // members make a group.
            if !(2..=8).contains(&r.members.len())
                || !r.hashes().all(|h| accept(r.manager, h))
                || r.members.iter().any(|m| match &m.trigger {
                    Trigger::DelayedActive(after) => {
                        after.is_zero() || *after > std::time::Duration::from_secs(60)
                    }
                    Trigger::Gate(_) => false,
                })
            {
                return Err(invalid("restricted message"));
            }
        }
        for f in &chapters.counters {
            if !f.hashes().iter().all(|&h| accept(f.manager, h))
                || f.counter.objective == 0
                || f.counter.step == 0
                || f.counter.requirement.any.is_empty()
            {
                return Err(invalid("counter message"));
            }
        }
        for objective in chapters
            .thresholds
            .iter()
            .map(|t| t.objective)
            .chain(chapters.counts.iter().map(|c| c.objective))
            .chain(chapters.restricted.iter().map(|r| r.objective))
            .chain(chapters.counters.iter().map(|f| f.objective))
        {
            if objective == 0 || !objectives.insert(objective) {
                return Err(invalid("message objective"));
            }
        }
        self.chapters = chapters;
        Ok(self)
    }
    /// Every member of the restrictor group owned by `objective` on `manager`:
    /// one of them may be stored, never two.
    pub(crate) fn conditional_hashes(&self, objective: u64, manager: Manager) -> Option<Vec<u32>> {
        let mut groups = self
            .power
            .iter()
            .map(|p| (p.objective(), p.manager(), p.hashes().to_vec()))
            .chain(
                self.result
                    .iter()
                    .map(|p| (p.objective(), p.manager(), p.hashes().to_vec())),
            )
            .chain(
                self.chapters
                    .thresholds
                    .iter()
                    .map(|p| (p.objective, p.manager, p.hashes().to_vec())),
            )
            .chain(
                self.chapters
                    .restricted
                    .iter()
                    .map(|p| (p.objective, p.manager, p.hashes().collect())),
            )
            .chain(
                self.chapters
                    .counters
                    .iter()
                    .map(|p| (p.objective, p.manager, p.hashes().to_vec())),
            )
            .chain(
                self.result_forks
                    .iter()
                    .map(|f| (f.objective, f.manager, f.members.to_vec())),
            )
            .filter(|(o, m, _)| *o == objective && self.manager(*m) == Some(manager));
        let (_, _, hashes) = groups.next()?;
        groups.next().is_none().then_some(hashes)
    }
    pub(crate) fn manager(&self, serializer: usize) -> Option<Manager> {
        if serializer == self.managers.normal {
            Some(Manager::Normal)
        } else if serializer == self.managers.underground {
            Some(Manager::Underground)
        } else {
            None
        }
    }
    /// A direct sender has its own unique row. Conditional plans instead
    /// share a restrictor across all their authored alternatives.
    pub(crate) fn delay_invitation_hashes(
        &self,
        progression: &crate::progression::Catalog,
        predecessor: u64,
        objective: u64,
        manager: Manager,
        hash: u32,
    ) -> Option<Vec<u32>> {
        if progression.directly_activated_by(objective, predecessor)
            && self.active.iter().any(|p| {
                p.objective == objective
                    && p.hash == hash
                    && self.manager(p.manager) == Some(manager)
            })
        {
            return Some(vec![hash]);
        }
        self.conditional_hashes(objective, manager)
            .filter(|hashes| hashes.contains(&hash))
    }
    fn licensed_from(
        catalog: &Catalog,
        managers: &Managers,
        message: LicensedMessage,
    ) -> Result<Licensed, nfs_content::Error> {
        let manager = if message.manager == managers.normal {
            Manager::Normal
        } else if message.manager == managers.underground {
            Manager::Underground
        } else {
            return Err(nfs_content::Error::Content(
                "licensed message manager".into(),
            ));
        };
        if catalog.by_hash(message.hash).is_none() {
            return Err(nfs_content::Error::Content(
                "licensed message not installed".into(),
            ));
        }
        Ok(Licensed {
            accept: message.accept,
            objective: message.objective,
            hash: message.hash,
            manager,
        })
    }
    /// The licensed message a client EventSync id releases.
    pub fn licensed(&self, accept: u32) -> Option<Licensed> {
        self.licensed.iter().copied().find(|l| l.accept == accept)
    }
    fn serializer(&self, manager: Manager) -> usize {
        match manager {
            Manager::Normal => self.managers.normal,
            Manager::Underground => self.managers.underground,
        }
    }
    fn endpoint(&self, world: &World, serializer: usize) -> Result<(u16, u16), Error> {
        world
            .scene_endpoint(self.managers.scene_key, serializer)
            .ok_or(Error::UnknownObject)
    }
    fn message(
        &self,
        world: &World,
        manager: Manager,
        method: u32,
        hash: u32,
        read: bool,
    ) -> Result<HostRpc, Error> {
        let message = self.catalog.by_hash(hash).ok_or(Error::Unsupported)?;
        let (scene, selector) = self.endpoint(world, self.serializer(manager))?;
        Ok(HostRpc::GameMode(event_logic::call(
            world,
            scene,
            selector,
            method,
            None,
            Arguments::Message {
                bundle: self.catalog.bundle,
                flat: message.flat,
                flag: read,
            },
        )?))
    }
    /// Each manager's restores for its stored rows (rows whose message is
    /// not installed are skipped), then its initiation; normal first.
    pub fn session_start(
        &self,
        world: &World,
        normal: &[nfs_services::messages::Row],
        underground: &[nfs_services::messages::Row],
        dynamic: &[nfs_services::messages::dynamic::Row],
    ) -> Result<Vec<HostRpc>, Error> {
        let mut out = vec![];
        for (manager, rows) in [
            (Manager::Normal, normal),
            (Manager::Underground, underground),
        ] {
            for row in rows {
                if self.catalog.by_hash(row.hash).is_none() {
                    tracing::warn!(
                        hash = row.hash,
                        ?manager,
                        "stored message is not installed; not restored"
                    );
                    continue;
                }
                if self.unrestored.contains(&row.hash) {
                    continue;
                }
                out.push(self.message(world, manager, RESTORED, row.hash, row.read)?);
            }
            if self
                .unlocks
                .as_ref()
                .is_some_and(|d| d.dynamic_manager == self.serializer(manager))
            {
                for row in dynamic {
                    out.push(self.dynamic_message(world, row, true)?);
                }
            }
            let (scene, selector) = self.endpoint(world, self.serializer(manager))?;
            out.push(HostRpc::GameMode(event_logic::call(
                world,
                scene,
                selector,
                INITIATED,
                None,
                Arguments::None,
            )?));
        }
        Ok(out)
    }
    /// A committed message's announcement on its manager.
    pub fn added(&self, world: &World, manager: Manager, hash: u32) -> Result<HostRpc, Error> {
        self.message(world, manager, ADDED, hash, false)
    }
    /// The message hash, participant, manager and reported read flag:
    /// `Ok(None)` when the RPC is not a messageRead.
    pub fn read(
        &self,
        world: &World,
        body: nfs_protocol::world::BitSpan<'_>,
        owns: impl Fn(u16) -> bool,
    ) -> Result<Option<(u32, u16, Manager, bool)>, Error> {
        let scene = |serializer| world.scene_endpoint(self.managers.scene_key, serializer);
        let (Some(normal), Some(underground)) = (
            scene(self.managers.normal),
            scene(self.managers.underground),
        ) else {
            return Ok(None);
        };
        let Some(read) =
            nfs_world::messages::Read::decode(body, normal.0, &[normal.1, underground.1])?
        else {
            return Ok(None);
        };
        if !owns(read.participant) {
            return Err(Error::UnknownObject);
        }
        let message = self
            .catalog
            .by_flat(read.flat)
            .filter(|_| read.bundle == self.catalog.bundle)
            .ok_or(Error::UnknownObject)?;
        let manager = if read.selector == underground.1 {
            Manager::Underground
        } else {
            Manager::Normal
        };
        Ok(Some((message.hash, read.participant, manager, read.flag)))
    }
}

#[cfg(test)]
mod build02_fmv_delay_tests;
#[cfg(test)]
pub(crate) mod build03_dual_race_tests;
#[cfg(test)]
pub(crate) mod build03_opening_tests;
#[cfg(test)]
mod chapter_list_copy_tests;
#[cfg(test)]
mod crew01_tests;
#[cfg(test)]
mod installed_assembly_tests;
#[cfg(test)]
mod installed_chapter_tests;
#[cfg(test)]
mod outlaw02_tail_tests;
#[cfg(test)]
mod result_fork_tests;
#[cfg(test)]
mod speed01_tests;
#[cfg(test)]
mod style01_tests;
#[cfg(test)]
mod tests;
