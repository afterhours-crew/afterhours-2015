// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Donut spots' replicated game mode (official E1285, world-h2 decode,
//! 13 launches over 7 spots; `crate::collectibles::modes` builds the
//! records and calls):
//! - launch: in the frame after the participant's volume entry the host
//!   creates the spot's `donuthudlogic` (collected flag and family count so
//!   far), `addparticipanttosetlogic`, the `donutgamemode` with the
//!   participant in state A and the mode's `donutparticipantlogic`; two
//!   frames later the launcher learns the mode (method 4);
//! - end (completion, a collected spot's revisit or a leave): state A
//!   method 1, [credit: the collected Bool and the family counter], state B
//!   method 0, root methods 1 and 7; a credited completion fires the
//!   collectibles tutorial's donut row while it is unseen, updates the HUD to
//!   (true, count) and creates the message logic; the participant logic goes
//!   in that frame (on a leave also the HUD and add-to-set logics), the mode
//!   0.10-0.20 s later, after the client's acknowledgement (method 0 on the
//!   root, `[mode, participant]`, 18-34 ms after the end frame);
//! - a leave after the end deletes the HUD and add-to-set logics 0.10-0.16 s
//!   after the client's leave report.
//!
//! `donutsoundlogic` fires for every successful donut result, including a
//! revisit; its free-roam lifecycle is owned by the collectible listener.
use super::*;
use crate::collectibles::modes::Modes;
use crate::net::players::outbound::Stamp;
use nfs_content::collectibles::Family;
use nfs_world::participants::HostRpc;

/// The collectibles tutorial's logic and its donut row (installed
/// `tutoriallogic_collectibles`: the donuts category's result reporter,
/// through a `ScoreResultFilter` score == 1, into the prompt sender's
/// `NetworkedClient` event 3 on entity 1; E1285 2517.329 s).
pub(in crate::net::players) const TUTORIAL: &str = "gameplay/tutorial/tutoriallogic_collectibles";
const TUTORIAL_EVENT: [(Family, u32); 4] = [
    (Family::Donut, 3),
    (Family::DonorCar, 4),
    (Family::Vista, 5),
    (Family::Urbex, 7),
];
const TUTORIAL_ENTITY: u32 = 1;
/// From the sent creation datagram to the launcher call (E1285: 198-202 ms
/// after the launch frame). The delay starts when the session took the
/// creation entry (a barrier after it passed), observed one world tick
/// after the flush that sent it (`OBSERVED_AFTER_MS`); a creation that
/// waited behind other output no longer shortens it (ours: 100 ms, q70031).
pub(in crate::net::players) const LAUNCH_DELAY_MS: u64 = 200;
/// A passed barrier is observed on the tick after the flush whose frame
/// carried the output (the world loop's replication interval).
const OBSERVED_AFTER_MS: u64 = nfs_world::session::REPLICATION_INTERVAL_MS;
/// From the end frame to the mode's deletion (E1285: 0.10-0.20 s, always
/// after the client's acknowledgement, which comes 18-34 ms after the end).
pub(in crate::net::players) const DELETE_DELAY_MS: u64 = 150;
/// Without an acknowledgement the mode still goes this long after its end
/// (a bound, not an official timing: the official client always answered).
pub(in crate::net::players) const ACK_FALLBACK_MS: u64 = 1_000;
/// From the client's sequence answer to the cinematic's end frame (E1285
/// 16/16: the end 0.17-0.20 s after the stop, the answer 15-29 ms after it).
const SEQUENCE_END_DELAY_MS: u64 = 150;
/// The official cinematic stop fires the test sequence's rows 2 and 6 in one
/// fire on its entity 1 (E1285, 16/16: `Fire { events: [2, 6] }`).
const SEQUENCE_STOP_EVENTS: [u32; 2] = [2, 6];
/// From a leave to its spot logics' deletion (E1285: 0.10-0.16 s).
pub(in crate::net::players) const LEAVE_DELAY_MS: u64 = 100;
pub(in crate::net::players) const HUD: &str = "gameplay/collectibles/donuthudlogic";
pub(in crate::net::players) const ADD_TO_SET: &str =
    "gameplay/collectibles/addparticipanttosetlogic";
pub(in crate::net::players) const PARTICIPANT_LOGIC: &str =
    "gameplay/collectibles/donutparticipantlogic";
const DONOR_LOGIC: &str = "gameplay/collectibles/donorcarparticipantlogic";
const CINEMATIC_LOGIC: &str = "gameplay/collectibles/vistaparticipantlogic";
/// From the creation to the mode's end (E1285 16/16: the test sequence's
/// end at +6.0 s, content `testparticipantstatesequence` Delay 6.0).
const CINEMATIC_END_MS: u64 = 6_000;
/// Resource bound when a client never acknowledges the stopped sequence.
const SEQUENCE_ACK_FALLBACK_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) enum Phase {
    /// The mode holds the participant; its donut query runs.
    Running,
    /// A credited completion waits for its commit (the end frame rides it).
    Crediting,
    /// The end frame went out; the mode goes at `delete_at`.
    Ended,
}

/// One participant's donut game mode on one spot.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::net::players) struct Run {
    /// The live game mode; None once deleted.
    pub game_mode: Option<u16>,
    pub hud: Option<u16>,
    pub add_to_set: Option<u16>,
    pub logic: Option<u16>,
    /// The launcher call's due time, until sent.
    pub launch_at: Option<u64>,
    /// A barrier after the launch creations; the launcher's delay starts
    /// once it passed (`LAUNCH_DELAY_MS`).
    pub launch_after: Option<Stamp>,
    pub phase: Phase,
    pub delete_at: Option<u64>,
    /// The participant's leave was seen at this time.
    pub left_at: Option<u64>,
    /// A cinematic mode's end, until it is sent; a cinematic runs on while
    /// the participant is outside the spot's volume.
    pub end_at: Option<u64>,
    /// The client acknowledged the mode (its end, or a donor mode's
    /// creation).
    pub acked: bool,
    /// Fixed controls on the participant's Actor until the cinematic mode
    /// is acknowledged and deleted.
    pub goals: Vec<u16>,
    pub sequence: Option<u16>,
    pub sequence_stopped: Option<u64>,
    /// When the client answered the stopped sequence (world ms).
    pub sequence_acked: Option<u64>,
    pub in_mode: Option<u16>,
}

impl Run {
    fn new(game_mode: u16, logic: u16, phase: Phase) -> Self {
        Self {
            game_mode: Some(game_mode),
            hud: None,
            add_to_set: None,
            logic: Some(logic),
            launch_at: None,
            launch_after: None,
            phase,
            delete_at: None,
            left_at: None,
            end_at: None,
            acked: false,
            goals: vec![],
            sequence: None,
            sequence_stopped: None,
            sequence_acked: None,
            in_mode: None,
        }
    }
}

/// One end frame: calls (fires included) in their official order, the HUD
/// update and message logic, and the deleted logic ghosts.
#[derive(Debug, Default)]
pub(in crate::net::players) struct EndFrame {
    pub before: Vec<HostRpc>,
    pub after: Vec<HostRpc>,
    pub records: Vec<replication::Record>,
    pub deleted: Vec<u16>,
}

/// What `donor_hud` did with a donor car's HUD values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) enum Hud {
    /// Queued as a section.
    Sent,
    /// The section queue is full; a later pass sends them.
    Deferred,
    /// No live HUD (or not a donor car): nothing to update.
    None,
}

/// An acknowledgement fallback a spot-mode pass took (reported only when
/// the pass is committed).
#[derive(Debug)]
enum Fallback {
    /// The stopped sequence was never answered.
    Sequence {
        participant: u16,
        key: u32,
        game_mode: Option<u16>,
        sequence: u16,
        waited_ms: u64,
    },
    /// The ended mode was never acknowledged.
    Mode {
        participant: u16,
        key: u32,
        game_mode: u16,
        waited_ms: u64,
    },
}

impl Fallback {
    fn report(&self) {
        match *self {
            Self::Sequence {
                participant,
                key,
                game_mode,
                sequence,
                waited_ms,
            } => tracing::warn!(
                producer = "collectible cinematic end",
                reason = "sequence answer missing",
                fallback = "sequence acknowledgement",
                participant,
                key,
                game_mode = ?game_mode,
                sequence,
                waited_ms,
                "collectible sequence not answered; cinematic ended after the fallback"
            ),
            Self::Mode {
                participant,
                key,
                game_mode,
                waited_ms,
            } => tracing::warn!(
                producer = "collectible game mode",
                reason = "acknowledgement missing",
                fallback = "mode acknowledgement",
                participant,
                key,
                game_mode,
                waited_ms,
                "collectible game mode not acknowledged; deleted after the fallback"
            ),
        }
    }
}

/// Output of one pass in production order: an entry, or calls that follow
/// every entry before them as ordinary notifications (`follow_entries`).
pub(in crate::net::players) enum Out {
    Entry((Section, Vec<HostRpc>)),
    Calls(Vec<HostRpc>),
}

/// One frame's section with the leading calls the session admits in that
/// frame (at most fifteen, none naming an object the section creates: the
/// client applies a datagram's messages before its ghosts, so a call to an
/// object created in the same datagram is lost; addendum 1, client
/// 0x143a832e0), and the rest as ordinary notifications. A spot mode's
/// membership calls (126 leaves or rejoins on the official wire) then drain
/// fifteen per frame on their own, and a later section (the mode's
/// deletion, the spot's HUD) no longer waits behind call-only entries
/// (E1285: both go out while the rejoins still drain). When a later call
/// names an object the section deletes, everything stays entries.
pub(in crate::net::players) fn frame_output(
    section: Section,
    calls: Vec<HostRpc>,
) -> Result<Vec<Out>, replication::Error> {
    let created: BTreeSet<u16> = section
        .records
        .iter()
        .filter(|r| r.initial.is_some())
        .map(|r| r.id)
        .collect();
    let lead = calls
        .iter()
        .position(|call| call.objects().iter().any(|id| created.contains(id)))
        .unwrap_or(calls.len());
    let mut leading = &calls[..lead];
    if !entry_admitted(&section, &[]) {
        return Err(replication::Error::Bound);
    }
    let chunk = fitting_calls(&section, &mut leading);
    let rest: Vec<HostRpc> = calls[chunk.len()..].to_vec();
    if rest
        .iter()
        .any(|call| call.objects().iter().any(|id| section.deleted.contains(id)))
    {
        return Ok(admitted_entries(section, calls)?
            .into_iter()
            .map(Out::Entry)
            .collect());
    }
    let mut out = vec![Out::Entry((section, chunk))];
    if !rest.is_empty() {
        out.push(Out::Calls(rest));
    }
    Ok(out)
}

impl PlayerListener {
    /// Launch, advance and retire the donut spots' game modes for the
    /// owned participants `inside` donut spot volumes.
    pub(in crate::net::players) fn advance_spot_modes(
        &mut self,
        content: &crate::collectibles::Content,
        collected: &BTreeSet<u32>,
        inside: &[(u16, Site)],
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        let modes = content.modes();
        if modes.is_empty() {
            return Ok(());
        }
        let mut entries = vec![];
        let mut players = self.players.clone();
        let mut runs = self.collectibles.runs.clone();
        let mut cooldowns = self.collectibles.cooldowns.clone();
        let mut sounds = self.collectibles.sounds.clone();
        let mut volumes = self.world_volumes.clone();
        let mut mode_notified = self.collectibles.mode_notified.clone();
        let retired: Vec<_> = cooldowns
            .iter()
            .filter(|(participant, (_, due))| {
                world_ms >= *due
                    || self.event_suspended.contains(participant)
                    || runs.iter().any(|(&(p, _), run)| {
                        p == **participant && run.phase == Phase::Running && run.end_at.is_some()
                    })
            })
            .map(|(&p, &(ghost, _))| (p, ghost))
            .collect();
        let mut deleted = vec![];
        for (participant, ghost) in retired {
            cooldowns.remove(&participant);
            if players.objects().get(ghost).is_some() {
                deleted.push(ghost);
            }
        }
        if !deleted.is_empty() {
            players.remove_entities(&deleted)?;
            entries.push(EndFrame {
                deleted,
                ..EndFrame::default()
            });
        }
        // Leaves: a running mode ends without credit; logics of an ended run
        // go a moment after the leave.
        for (&(participant, key), run) in runs.iter_mut() {
            let Some(spot) = content.spot(key) else {
                continue;
            };
            let still = inside.contains(&(participant, spot.volume))
                && players.objects().get(participant).is_some();
            if still || run.end_at.is_some() || spot.family != Family::Donut {
                continue;
            }
            match run.phase {
                Phase::Running => {
                    let frame = self.end_frame(
                        modes,
                        &mut players,
                        run,
                        (participant, key),
                        content,
                        collected,
                        End::Leave,
                    )?;
                    entries.push(frame);
                    run.phase = Phase::Ended;
                    run.delete_at = Some(world_ms + DELETE_DELAY_MS);
                    run.left_at = Some(world_ms);
                }
                Phase::Crediting => {}
                Phase::Ended => {
                    let left = *run.left_at.get_or_insert(world_ms);
                    if world_ms >= left + LEAVE_DELAY_MS {
                        let deleted: Vec<u16> = [run.hud.take(), run.add_to_set.take()]
                            .into_iter()
                            .flatten()
                            .filter(|g| players.objects().get(*g).is_some())
                            .collect();
                        if !deleted.is_empty() {
                            players.remove_entities(&deleted)?;
                            entries.push(EndFrame {
                                deleted,
                                ..EndFrame::default()
                            });
                        }
                    }
                }
            }
        }
        // Launches.
        let mut launched = vec![];
        for &(participant, site) in inside {
            let Some(spot) = content.spot_at_volume(site) else {
                continue;
            };
            if spot.family != Family::Donut
                || runs.contains_key(&(participant, spot.key))
                || modes.mode(spot.key).is_none()
                || runs.len() >= crate::collectibles::MAX_TRACKED
            {
                continue;
            }
            let (run, records) = self.launch(
                modes,
                &mut players,
                spot.key,
                participant,
                content,
                collected,
            )?;
            runs.insert((participant, spot.key), run);
            launched.push((participant, spot.key));
            entries.push(EndFrame {
                records,
                ..EndFrame::default()
            });
        }
        // Launcher delays start once the launch creations were taken.
        for run in runs.values_mut() {
            if run.launch_at.is_none()
                && run
                    .launch_after
                    .is_some_and(|barrier| self.outbound.passed(barrier))
            {
                run.launch_after = None;
                run.launch_at = Some(world_ms + LAUNCH_DELAY_MS.saturating_sub(OBSERVED_AFTER_MS));
            }
        }
        // Launcher calls and mode deletions that are due.
        let mut calls = vec![];
        let mut gone = vec![];
        let mut changed = vec![];
        // Reported once the pass is committed: a pass that does not fit is
        // discarded and repeated, and must not log or count it again.
        let mut fallbacks: Vec<Fallback> = vec![];
        let mut split = vec![];
        let due: Vec<(u16, u32)> = runs
            .iter()
            .filter(|(_, r)| r.end_at.is_some_and(|at| world_ms >= at))
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            let Some(run) = runs.get_mut(&id) else {
                continue;
            };
            if let Some(ghost) = run.sequence {
                let Some(stopped) = run.sequence_stopped else {
                    let Some(replication::Initial::Entity { fields, .. }) =
                        players.objects().get(ghost).map(|o| &o.initial)
                    else {
                        return Err(replication::Error::UnknownObject);
                    };
                    let rpc = fields
                        .first()
                        .and_then(replication::entity::Initial::rpc)
                        .ok_or(replication::Error::TypeMismatch)?;
                    // One fire with both rows after the stop (E1285 16/16).
                    let calls = vec![
                        HostRpc::SequenceStop(nfs_world::sequences::Stop {
                            sequence: ghost,
                            serial: rpc.serial,
                        }),
                        HostRpc::Event(nfs_world::logic::Fire {
                            events: nfs_world::logic::Events::new(&SEQUENCE_STOP_EVENTS)
                                .map_err(|_| replication::Error::Bound)?,
                            player: None,
                            target: nfs_world::logic::EntityRef { ghost, entity: 1 },
                        }),
                    ];
                    entries.push(EndFrame {
                        before: calls,
                        ..EndFrame::default()
                    });
                    run.sequence_stopped = Some(world_ms);
                    continue;
                };
                match run.sequence_acked {
                    Some(at) if world_ms < at + SEQUENCE_END_DELAY_MS => continue,
                    Some(_) => {}
                    None if world_ms < stopped + SEQUENCE_ACK_FALLBACK_MS => continue,
                    None => fallbacks.push(Fallback::Sequence {
                        participant: id.0,
                        key: id.1,
                        game_mode: run.game_mode,
                        sequence: ghost,
                        waited_ms: world_ms.saturating_sub(stopped),
                    }),
                }
            }
            let mut frame = self.cinematic_end(modes, &mut players, run, id)?;
            if let Some(record) = content.spawn_presence(
                &mut players,
                crate::collectibles::Presence::Cooldown,
                id.0,
            )? {
                cooldowns.insert(id.0, (record.id, world_ms.saturating_add(10_000)));
                frame.records.push(record);
            }
            run.end_at = None;
            run.phase = Phase::Ended;
            run.delete_at = Some(world_ms + DELETE_DELAY_MS);
            if !sounds.contains_key(&id.0)
                && let Some(record) = content.spawn_sound(&mut players, id.0)?
            {
                sounds.insert(id.0, record.id);
                frame.records.push(record);
            }
            let mut candidate = self.collectibles.clone();
            candidate.runs = runs.clone();
            candidate.mode_notified = mode_notified;
            frame.after.extend(self.stage_cinematic_membership(
                content,
                &players,
                &mut candidate,
                &mut volumes,
                id.0,
            )?);
            mode_notified = candidate.mode_notified;
            split.push(entries.len());
            entries.push(frame);
        }
        for (&(participant, key), run) in runs.iter_mut() {
            if let (Some(at), Some(gm)) = (run.launch_at, run.game_mode)
                && world_ms >= at
            {
                calls.push(HostRpc::GameMode(modes.launcher_call(
                    key,
                    players.objects(),
                    gm,
                )?));
                run.launch_at = None;
            }
            if let (Some(at), Some(gm)) = (run.delete_at, run.game_mode)
                && world_ms >= at
                && (run.acked || world_ms >= at + ACK_FALLBACK_MS)
            {
                if !run.acked {
                    fallbacks.push(Fallback::Mode {
                        participant,
                        key,
                        game_mode: gm,
                        waited_ms: world_ms.saturating_sub(at.saturating_sub(DELETE_DELAY_MS)),
                    });
                }
                if !run.goals.is_empty() {
                    changed.push(players.release_controlled_goals(
                        HOST_SELECTOR as u8,
                        self.persona,
                        participant,
                        &run.goals,
                    )?);
                    gone.append(&mut run.goals);
                }
                // A donor car's logic goes with its mode.
                let deleted: Vec<u16> = run
                    .logic
                    .take()
                    .into_iter()
                    .chain([gm])
                    .filter(|g| players.objects().get(*g).is_some())
                    .collect();
                players.remove_entities(&deleted)?;
                gone.extend(deleted);
                run.game_mode = None;
                run.delete_at = None;
                run.launch_at = None;
                run.launch_after = None;
            }
        }
        // The deletion is a section of its own: it waits only for calls
        // naming what it deletes, so it leaves while a cinematic's rejoins
        // still drain (E1285: 0.08-0.18 s after the acknowledgement). A
        // launcher call naming a deleted mode rides the deletion's entry (an
        // entry's calls run before its deletions).
        let named: BTreeSet<u16> = calls.iter().flat_map(|c| c.objects()).collect();
        if gone.iter().any(|g| named.contains(g)) {
            entries.push(EndFrame {
                before: std::mem::take(&mut calls),
                records: changed,
                deleted: gone,
                ..EndFrame::default()
            });
        } else {
            if !gone.is_empty() || !changed.is_empty() {
                entries.push(EndFrame {
                    records: changed,
                    deleted: gone,
                    ..EndFrame::default()
                });
            }
            if !calls.is_empty() {
                entries.push(EndFrame {
                    before: calls,
                    ..EndFrame::default()
                });
            }
        }
        runs.retain(|_, r| r.game_mode.is_some() || r.hud.is_some() || r.add_to_set.is_some());
        let mut out = vec![];
        for (index, frame) in entries.into_iter().enumerate() {
            let section = section_of(frame.records, frame.deleted);
            let calls: Vec<HostRpc> = frame.before.into_iter().chain(frame.after).collect();
            if split.contains(&index) {
                out.extend(frame_output(section, calls)?);
            } else {
                out.extend(
                    admitted_entries(section, calls)?
                        .into_iter()
                        .map(Out::Entry),
                );
            }
        }
        if !self.output_fits(&out) {
            return Ok(());
        }
        self.players = players;
        self.collectibles.runs = runs;
        self.collectibles.cooldowns = cooldowns;
        self.collectibles.sounds = sounds;
        self.collectibles.mode_notified = mode_notified;
        self.collectibles.fallbacks = self
            .collectibles
            .fallbacks
            .saturating_add(fallbacks.len() as u64);
        for fallback in &fallbacks {
            fallback.report();
        }
        self.world_volumes = volumes;
        self.activity_inside
            .retain(|(p, site), _| self.world_volumes.member(*p, *site));
        self.queue_collectible_output(out);
        let barrier = self.outbound.barrier();
        for id in launched {
            if let Some(run) = self.collectibles.runs.get_mut(&id) {
                run.launch_after = Some(barrier);
            }
        }
        Ok(())
    }

    /// Whether the listener's queues hold this output.
    pub(in crate::net::players) fn output_fits(&self, out: &[Out]) -> bool {
        let entries = out.iter().filter(|o| matches!(o, Out::Entry(_))).count();
        let calls: usize = out
            .iter()
            .map(|o| match o {
                Out::Calls(calls) => calls.len(),
                Out::Entry(_) => 0,
            })
            .sum();
        entries <= MAX_PENDING.saturating_sub(self.outbound.entries.len())
            && calls <= nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len())
    }

    /// Queue output in its production order; calls follow every entry
    /// queued before them. Takes the lane's barrier (`State::output`).
    #[track_caller]
    pub(in crate::net::players) fn queue_collectible_output(&mut self, out: Vec<Out>) {
        if out.is_empty() {
            return;
        }
        for item in out {
            match item {
                Out::Entry(entry) => self.queue_entries([entry]),
                Out::Calls(calls) => {
                    self.outbound.follow_entries();
                    self.outbound.extend_rpcs(calls);
                }
            }
        }
        self.collectibles.output = Some(self.outbound.barrier());
    }

    /// The launch creations of `key` for `participant`, in the official
    /// order: HUD, add-to-set, game mode, participant logic.
    fn launch(
        &self,
        modes: &Modes,
        players: &mut Players,
        key: u32,
        participant: u16,
        content: &crate::collectibles::Content,
        collected: &BTreeSet<u32>,
    ) -> Result<(Run, Vec<replication::Record>), replication::Error> {
        let index = |name| {
            modes
                .logic_index(key, name)
                .ok_or(replication::Error::Unsupported)
        };
        let (hud, add, logic) = (index(HUD)?, index(ADD_TO_SET)?, index(PARTICIPANT_LOGIC)?);
        let hud_values = content.hud_values(key, collected);
        let values = move |_: usize, f: &nfs_content::events::Field| {
            crate::collectibles::hud_value(hud_values, f.kind)
        };
        let start = self.event_seconds(self.world_ms).unwrap_or_default();
        let world = players.objects();
        let creations = vec![
            modes.logic(key, hud, world, participant, None, &values)?,
            modes.logic(key, add, world, participant, None, &|_, _| None)?,
            modes.game_mode(key, world, participant, start)?,
        ];
        let mut records = players.spawn_entities(creations, modes.creation_content()?)?;
        let gm = records[2].id;
        let pl = modes.logic(
            key,
            logic,
            players.objects(),
            participant,
            Some(gm),
            &|_, _| None,
        )?;
        records.extend(players.spawn_entities(vec![pl], modes.creation_content()?)?);
        // The launcher delay starts once these creations were taken
        // (`launch_after`, set when they are queued).
        let run = Run {
            hud: Some(records[0].id),
            add_to_set: Some(records[1].id),
            ..Run::new(gm, records[3].id, Phase::Running)
        };
        Ok((run, records))
    }

    /// The end frame of a run (see the module docs). `End::Credit` also
    /// takes the collected notification and counter calls (`credit`).
    #[allow(clippy::too_many_arguments)]
    pub(in crate::net::players) fn end_frame(
        &self,
        modes: &Modes,
        players: &mut Players,
        run: &mut Run,
        (participant, key): (u16, u32),
        content: &crate::collectibles::Content,
        collected: &BTreeSet<u32>,
        end: End,
    ) -> Result<EndFrame, replication::Error> {
        let mut frame = EndFrame::default();
        let Some(gm) = run.game_mode else {
            return Ok(frame);
        };
        let (a, b) = modes.states(key).ok_or(replication::Error::Unsupported)?;
        let b = b.ok_or(replication::Error::Unsupported)?;
        let world = players.objects();
        frame.before.push(HostRpc::GameMode(modes.mode_call(
            key,
            world,
            gm,
            a,
            1,
            Some(participant),
        )?));
        frame.after.push(HostRpc::GameMode(modes.mode_call(
            key,
            world,
            gm,
            b,
            0,
            Some(participant),
        )?));
        for method in [1, 7] {
            frame.after.push(HostRpc::GameMode(
                modes.mode_call(key, world, gm, 0, method, None)?,
            ));
        }
        let family = content.spot(key).map_or(Family::Donut, |s| s.family);
        if end == End::Credit {
            if let (Some(tutorials), Some(session)) = (
                self.progression.as_ref().and_then(|p| p.tutorials.as_ref()),
                self.tutorials.get(&participant),
            ) && let Some(ghost) = session.live_ghost(&tutorials.0, TUTORIAL)
                && let Some(&(_, event)) = TUTORIAL_EVENT.iter().find(|(f, _)| *f == family)
            {
                frame.after.push(HostRpc::Event(nfs_world::logic::Fire {
                    events: nfs_world::logic::Events::one(event),
                    player: None,
                    target: nfs_world::logic::EntityRef {
                        ghost,
                        entity: TUTORIAL_ENTITY,
                    },
                }));
            }
            if let (Some(hud), Some(layout)) = (
                run.hud,
                modes
                    .logic_index(key, HUD)
                    .and_then(|i| modes.layout(key, i)),
            ) {
                let kinds: Vec<_> = layout.fields.iter().map(|f| f.kind).collect();
                let count = content.family_count(family, collected);
                if let Some(record) = hud_update(players, hud, &kinds, true, count)? {
                    frame.records.push(record);
                }
            }
        }
        if family == Family::Donut
            && end != End::Leave
            && let Some(&ghost) = self.collectibles.sounds.get(&participant)
            && players.objects().get(ghost).is_some()
        {
            frame.after.push(HostRpc::Event(nfs_world::logic::Fire {
                events: nfs_world::logic::Events::one(0),
                player: None,
                target: nfs_world::logic::EntityRef { ghost, entity: 1 },
            }));
        }
        let mut deleted = vec![];
        deleted.extend(run.logic.take());
        if end == End::Leave {
            deleted.extend(run.hud.take());
            deleted.extend(run.add_to_set.take());
        }
        deleted.retain(|g| players.objects().get(*g).is_some());
        players.remove_entities(&deleted)?;
        frame.deleted = deleted;
        Ok(frame)
    }

    /// A donor car's accepted prompt (E1285, 8/8): in the next frame
    /// (113-114 ms after the accept) the host creates `donorcargamemode` (its
    /// root without participants and its flag set, the participant in
    /// selector 1: `Modes::donor_game_mode`), the mode's
    /// `donorcarparticipantlogic` and the spot's message logic, and updates
    /// the spot's live HUD to (collected, family count + 1) in that frame
    /// (8/8; no update without a live HUD, as for a fast car). The mode ends
    /// with the commit's frame (`credited_spot`). `Ok(false)` without the
    /// spot's mode (the completion then needs none).
    pub(in crate::net::players) fn donor_launch(
        &mut self,
        content: &crate::collectibles::Content,
        participant: u16,
        key: u32,
        collected: &BTreeSet<u32>,
    ) -> Result<bool, replication::Error> {
        let modes = content.modes();
        let Some(logic) = modes.logic_index(key, DONOR_LOGIC) else {
            return Ok(false);
        };
        if self.collectibles.runs.contains_key(&(participant, key))
            || self.collectibles.runs.len() >= crate::collectibles::MAX_TRACKED
            || self.outbound.entries.len() >= MAX_PENDING
        {
            return Ok(false);
        }
        let mut players = self.players.clone();
        let start = self.event_seconds(self.world_ms).unwrap_or_default();
        let gm = modes.donor_game_mode(key, players.objects(), participant, start)?;
        let mut records = players.spawn_entities(vec![gm], modes.creation_content()?)?;
        let gm = records[0].id;
        let pl = modes.logic(
            key,
            logic,
            players.objects(),
            participant,
            Some(gm),
            &|_, _| None,
        )?;
        records.extend(players.spawn_entities(vec![pl], modes.creation_content()?)?);
        let logic_ghost = records[1].id;
        let message = content.spawn(
            &mut players,
            key,
            crate::collectibles::Logic::Message,
            participant,
            collected,
        )?;
        let message_ghost = message.as_ref().map(|r| r.id);
        records.extend(message);
        let family = content.spot(key).map_or(Family::DonorCar, |s| s.family);
        let count = content.family_count(family, collected).saturating_add(1);
        records.extend(self.spot_hud_update(
            content,
            &mut players,
            (participant, key),
            true,
            count,
        )?);
        self.players = players;
        self.collectibles.runs.insert(
            (participant, key),
            Run::new(gm, logic_ghost, Phase::Crediting),
        );
        // This frame carries the HUD's values; an older deferred one is moot.
        self.collectibles.huds.remove(&(participant, key));
        if let Some(ghost) = message_ghost {
            self.message_logic_created(participant, key, ghost);
        }
        self.queue_collectible_output(vec![Out::Entry((section_of(records, vec![]), vec![]))]);
        Ok(true)
    }

    /// An update of the participant's live HUD logic on `key` to
    /// (`collected`, `count`); `None` without a live HUD.
    fn spot_hud_update(
        &self,
        content: &crate::collectibles::Content,
        players: &mut Players,
        (participant, key): (u16, u32),
        collected: bool,
        count: i32,
    ) -> Result<Option<replication::Record>, replication::Error> {
        let (Some(&ghost), Some(layout)) = (
            self.collectibles
                .logics
                .get(&(participant, key, crate::collectibles::Logic::Hud)),
            content.spot(key).and_then(|s| s.logics.hud.as_ref()),
        ) else {
            return Ok(None);
        };
        let kinds: Vec<_> = layout.layout.fields.iter().map(|f| f.kind).collect();
        hud_update(players, ghost, &kinds, collected, count)
    }

    /// A donor car's commit failed: its live HUD returns to the committed
    /// (not collected, family count). Local policy; E1285 shows no failed
    /// commit.
    pub(in crate::net::players) fn collectible_commit_failed(
        &mut self,
        participant: u16,
        key: u32,
    ) -> Result<(), replication::Error> {
        let (Some(content), Some(loaded)) = (
            self.progression
                .as_ref()
                .and_then(|p| p.collectibles.clone()),
            self.persistent.clone(),
        ) else {
            return Ok(());
        };
        if content
            .spot(key)
            .is_none_or(|spot| spot.family != Family::DonorCar)
        {
            return Ok(());
        }
        let collected = stored(&loaded)?;
        if self.donor_hud(&content, (participant, key), false, &collected, true)? == Hud::Sent {
            tracing::warn!(
                producer = "collectible donor commit",
                reason = "commit failed",
                participant,
                key,
                "donor car HUD returned to its committed values"
            );
        }
        Ok(())
    }

    /// Update the participant's live HUD on donor car `key` to the accepted
    /// values (collected, family count with the spot) or to the committed
    /// ones (`accepted` false). While the section queue is full the values
    /// wait for a later pass (`State::huds`, applied by
    /// `advance_collectibles`); `first` logs that deferral once.
    pub(in crate::net::players) fn donor_hud(
        &mut self,
        content: &crate::collectibles::Content,
        (participant, key): (u16, u32),
        accepted: bool,
        collected: &BTreeSet<u32>,
        first: bool,
    ) -> Result<Hud, replication::Error> {
        let Some(spot) = content
            .spot(key)
            .filter(|spot| spot.family == Family::DonorCar)
        else {
            self.collectibles.huds.remove(&(participant, key));
            return Ok(Hud::None);
        };
        let count = content.family_count(spot.family, collected);
        let held = collected.contains(&key);
        let (flag, count) = if accepted {
            (true, if held { count } else { count.saturating_add(1) })
        } else {
            (held, count)
        };
        if self.outbound.sections.len() >= MAX_PENDING {
            let waiting = self.collectibles.huds.contains_key(&(participant, key));
            if !waiting && self.collectibles.huds.len() >= crate::collectibles::MAX_TRACKED {
                tracing::warn!(
                    producer = "collectible donor hud",
                    reason = "section queue and deferred updates full",
                    participant,
                    key,
                    accepted,
                    "donor car HUD update dropped"
                );
                return Err(replication::Error::Bound);
            }
            if first {
                tracing::warn!(
                    producer = "collectible donor hud",
                    reason = "section queue full",
                    participant,
                    key,
                    accepted,
                    "donor car HUD update deferred to a later pass"
                );
            }
            self.collectibles.huds.insert((participant, key), accepted);
            return Ok(Hud::Deferred);
        }
        let mut players = self.players.clone();
        let record =
            self.spot_hud_update(content, &mut players, (participant, key), flag, count)?;
        self.collectibles.huds.remove(&(participant, key));
        let Some(record) = record else {
            return Ok(Hud::None);
        };
        self.players = players;
        self.outbound.push_section(section_of(vec![record], vec![]));
        Ok(Hud::Sent)
    }

    /// A vista or urbex spot's accepted prompt (E1285, 16/16): in the next
    /// frame the host creates the cinematic game mode (the participant in
    /// its sequence-spawner and participant states) and the mode's
    /// `vistaparticipantlogic`; the launcher learns the mode after the
    /// membership leaves (+0.8 s); the result (collected notification,
    /// counter, message logic) follows the vista logic's 2 s delay through
    /// `advance_cinematics`; at the test sequence's end (+6.0 s) the vista
    /// logic goes and the mode ends (sequence-spawner state leave, final
    /// state join, root method 1), and the mode goes 0.15 s later.
    /// `Ok(false)` without the spot's mode.
    pub(in crate::net::players) fn cinematic_launch(
        &mut self,
        content: &crate::collectibles::Content,
        participant: u16,
        key: u32,
    ) -> Result<bool, replication::Error> {
        let modes = content.modes();
        let (Some(logic), Some((members, _, _))) = (
            modes.logic_index(key, CINEMATIC_LOGIC),
            modes.cinematic_states(key),
        ) else {
            return Ok(false);
        };
        if self.collectibles.runs.contains_key(&(participant, key))
            || self.collectibles.runs.len() >= crate::collectibles::MAX_TRACKED
            || self.outbound.entries.len() >= MAX_PENDING
        {
            return Ok(false);
        }
        let mut players = self.players.clone();
        let start = self.event_seconds(self.world_ms).unwrap_or_default();
        let goals = modes.held_goals(key, &members)?;
        let gm = modes.game_mode_holding(key, players.objects(), participant, start, members)?;
        let mut records = players.spawn_entities(vec![gm], modes.creation_content()?)?;
        let gm = records[0].id;
        let in_mode = content.spawn_presence(
            &mut players,
            crate::collectibles::Presence::InMode,
            participant,
        )?;
        let in_mode_id = in_mode.as_ref().map(|record| record.id);
        records.extend(in_mode);
        let pl = modes.logic(
            key,
            logic,
            players.objects(),
            participant,
            Some(gm),
            &|_, _| None,
        )?;
        let participant_logic = players.spawn_entities(vec![pl], modes.creation_content()?)?;
        let participant_logic_id = participant_logic[0].id;
        records.extend(participant_logic);
        let sequence = if let Some(creation) =
            modes.sequence_creation(key, players.objects(), participant, gm)?
        {
            let mut created = players.spawn_entities(vec![creation], modes.creation_content()?)?;
            let ghost = created[0].id;
            records.append(&mut created);
            Some(ghost)
        } else {
            None
        };
        let mut goal_ids = vec![];
        if !goals.is_empty() {
            let held = players.start_controlled_goals(
                HOST_SELECTOR as u8,
                self.persona,
                participant,
                goals,
            )?;
            goal_ids.extend(
                held[..held.len().saturating_sub(1)]
                    .iter()
                    .map(|record| record.id),
            );
            records.extend(held);
        }
        let mut candidate = self.collectibles.clone();
        candidate.runs.insert(
            (participant, key),
            Run {
                end_at: Some(self.world_ms + CINEMATIC_END_MS),
                goals: goal_ids,
                sequence,
                in_mode: in_mode_id,
                ..Run::new(gm, participant_logic_id, Phase::Running)
            },
        );
        let mut deleted = vec![];
        if let Some(sound) = candidate.sounds.remove(&participant)
            && players.objects().get(sound).is_some()
        {
            deleted.push(sound);
        }
        if let Some((cooldown, _)) = candidate.cooldowns.remove(&participant)
            && players.objects().get(cooldown).is_some()
        {
            deleted.push(cooldown);
        }
        // The participant's gate notification logics go here too (below,
        // once the cinematic's leaves are staged), before the spot logics.
        let gates_at = deleted.len();
        // The spot's speed check and HUD go in the creation frame (E1285,
        // vista/urbex creations checked: deleted with the mode's creation;
        // the spot-logic pass skips the participant until the mode is gone).
        for logic in [
            crate::collectibles::Logic::SpeedCheck,
            crate::collectibles::Logic::Hud,
        ] {
            if let Some(ghost) = candidate.logics.remove(&(participant, key, logic))
                && players.objects().get(ghost).is_some()
            {
                deleted.push(ghost);
            }
        }
        players.remove_entities(&deleted)?;
        let mut volumes = self.world_volumes.clone();
        let mut calls = self.stage_cinematic_membership(
            content,
            &players,
            &mut candidate,
            &mut volumes,
            participant,
        )?;
        // The participant's live gate notification logics
        // (`activitynotificationplb`) whose gate the cinematic leaves go in
        // the creation frame (E1285 vista 1: deleted with the mode's
        // creation, before the speed check and HUD), not one frame later in
        // the activities lane's pass. Only those the activities lane would
        // delete anyway (the gate volume no longer holds the participant).
        let gates: Vec<((u16, u32, usize), u16)> = self
            .progression
            .as_ref()
            .and_then(|p| p.activities.as_deref())
            .map(|activities| {
                self.activity_runs.replication().left_gate_notifications(
                    activities,
                    participant,
                    &|site| volumes.member(participant, site),
                )
            })
            .unwrap_or_default();
        let gate_ghosts: Vec<u16> = gates
            .iter()
            .map(|&(_, ghost)| ghost)
            .filter(|&ghost| players.objects().get(ghost).is_some())
            .collect();
        players.remove_entities(&gate_ghosts)?;
        deleted.splice(gates_at..gates_at, gate_ghosts);
        // The offer withdrawal comes directly after the leave of the spot's
        // own volume (E1285: vista 1, 2, 3, 6 and urbex 1), not after the
        // launcher; the offer pass then has nothing left to withdraw.
        if candidate.offered.remove(&(participant, key))
            && let Some(spot) = content.spot(key)
            && let Some(withdrawal) = content.offer_call(players.objects(), spot, false)?
        {
            let own = players
                .objects()
                .scene_endpoint(spot.volume.scene_key, spot.volume.serializer);
            let at = calls
                .iter()
                .position(|call| {
                    matches!(call, HostRpc::GameMode(c)
                        if Some((c.target, c.selector)) == own
                            && c.method == 1
                            && c.reference == Some(participant))
                })
                .map_or(calls.len(), |index| index + 1);
            calls.insert(at, withdrawal);
        }
        calls.push(HostRpc::GameMode(modes.launcher_call(
            key,
            players.objects(),
            gm,
        )?));
        // The creation frame carries the leading calls (E1285: the event
        // gates and the first leaves, fifteen per datagram); the launcher,
        // naming the new mode, follows in a later frame.
        let out = frame_output(section_of(records, deleted), calls)?;
        if !self.output_fits(&out) {
            return Ok(false);
        }
        self.players = players;
        self.collectibles = candidate;
        self.world_volumes = volumes;
        self.activity_inside
            .retain(|(p, site), _| self.world_volumes.member(*p, *site));
        let forgotten: Vec<(u16, u32, usize)> = gates.into_iter().map(|(at, _)| at).collect();
        self.activity_runs
            .replication_mut()
            .forget_scene_logics(&forgotten);
        self.queue_collectible_output(out);
        Ok(true)
    }

    /// The cinematic's end frame: the vista logic goes; the sequence-spawner
    /// state's leave and the final state's join, then the root's method 1.
    fn cinematic_end(
        &self,
        modes: &Modes,
        players: &mut Players,
        run: &mut Run,
        (participant, key): (u16, u32),
    ) -> Result<EndFrame, replication::Error> {
        let mut frame = EndFrame::default();
        let (Some(gm), Some((_, spawner, last))) = (run.game_mode, modes.cinematic_states(key))
        else {
            return Ok(frame);
        };
        let world = players.objects();
        for (index, method, reference) in [
            (spawner, 1, Some(participant)),
            (last, 0, Some(participant)),
            (0, 1, None),
        ] {
            frame.after.push(HostRpc::GameMode(
                modes.mode_call(key, world, gm, index, method, reference)?,
            ));
        }
        let deleted: Vec<u16> = run
            .logic
            .take()
            .into_iter()
            .chain(run.sequence.take())
            .chain(run.in_mode.take())
            .filter(|g| players.objects().get(*g).is_some())
            .collect();
        players.remove_entities(&deleted)?;
        frame.deleted = deleted;
        Ok(frame)
    }

    /// A collected spot's revisit completed: its end frame now, no credit.
    pub(in crate::net::players) fn revisit_end(
        &mut self,
        content: &crate::collectibles::Content,
        collected: &BTreeSet<u32>,
        participant: u16,
        key: u32,
        world_ms: u64,
    ) -> Result<(), replication::Error> {
        let Some(mut run) = self.collectibles.runs.get(&(participant, key)).cloned() else {
            return Ok(());
        };
        if self.outbound.entries.len() >= MAX_PENDING {
            return Ok(());
        }
        let mut players = self.players.clone();
        let frame = self.end_frame(
            content.modes(),
            &mut players,
            &mut run,
            (participant, key),
            content,
            collected,
            End::Revisit,
        )?;
        run.phase = Phase::Ended;
        run.delete_at = Some(world_ms + DELETE_DELAY_MS);
        self.players = players;
        self.collectibles.runs.insert((participant, key), run);
        let calls = frame.before.into_iter().chain(frame.after).collect();
        self.queue_entries([(section_of(frame.records, frame.deleted), calls)]);
        Ok(())
    }

    /// The crediting run whose spot the commit `after` collected, with its
    /// end frame built on `players` (the frame's calls go around the
    /// commit's collected notification and counter).
    pub(in crate::net::players) fn credited_spot(
        &self,
        players: &mut Players,
        after: &crate::persistent::Loaded,
    ) -> Result<Option<Credited>, replication::Error> {
        let Some(content) = self
            .progression
            .as_ref()
            .and_then(|p| p.collectibles.clone())
        else {
            return Ok(None);
        };
        let collected = stored(after)?;
        let Some((&id, run)) =
            self.collectibles.runs.iter().find(|&(&(_, key), run)| {
                run.phase == Phase::Crediting && collected.contains(&key)
            })
        else {
            return Ok(None);
        };
        let mut run = run.clone();
        let donor = content
            .spot(id.1)
            .is_some_and(|s| s.family == Family::DonorCar);
        let frame = if donor {
            // E1285 (8/8): the launcher learns the mode in the datagram that
            // deletes it and its logic, before the collected notification.
            // The commit queues them as one entry: the session runs an
            // entry's calls before its deletions, so the launcher still
            // names a live mode here, and the client gets both in one
            // datagram (it applies the messages before the ghost section).
            let mut frame = EndFrame::default();
            if let Some(gm) = run.game_mode.take() {
                frame
                    .before
                    .push(HostRpc::GameMode(content.modes().launcher_call(
                        id.1,
                        players.objects(),
                        gm,
                    )?));
                frame.deleted = run
                    .logic
                    .take()
                    .into_iter()
                    .chain([gm])
                    .filter(|g| players.objects().get(*g).is_some())
                    .collect();
                players.remove_entities(&frame.deleted)?;
            }
            frame
        } else {
            self.end_frame(
                content.modes(),
                players,
                &mut run,
                id,
                &content,
                &collected,
                End::Credit,
            )?
        };
        run.phase = Phase::Ended;
        run.delete_at = (!donor).then_some(self.world_ms + DELETE_DELAY_MS);
        Ok(Some((id, run, frame)))
    }

    /// Adopt a credited run's state after its commit; a run with nothing
    /// left live (a donor car's) is done.
    pub(in crate::net::players) fn spot_credited(&mut self, id: (u16, u32), run: Run) {
        if run.game_mode.is_none() && run.hud.is_none() && run.add_to_set.is_none() {
            self.collectibles.runs.remove(&id);
        } else {
            self.collectibles.runs.insert(id, run);
        }
    }

    /// A client call on a live spot game mode: its acknowledgement (method 0
    /// on the root, `[mode, participant]`). Consumed; `Some` names the run.
    pub(in crate::net::players) fn spot_mode_input(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Option<Acknowledgement> {
        if let Ok(completed) = nfs_world::sequences::Completed::decode(body) {
            return self
                .collectibles
                .runs
                .iter()
                .find(|&(&(participant, _), run)| {
                    run.sequence == Some(completed.sequence)
                        && run.sequence_stopped.is_some()
                        && participant == completed.participant
                        && players.owns_participant(HOST_SELECTOR as u8, self.persona, participant)
                })
                .map(|(&id, _)| Acknowledgement::Sequence(id));
        }
        let leave = nfs_world::game_mode::Leave::decode(body).ok()??;
        self.collectibles
            .runs
            .iter()
            .find(|&(&(participant, _), run)| {
                run.game_mode == Some(leave.game_mode)
                    && participant == leave.participant
                    && players.owns_participant(HOST_SELECTOR as u8, self.persona, participant)
            })
            .map(|(&id, _)| Acknowledgement::Mode(id))
    }

    /// Apply the acknowledgements the receive loop consumed.
    pub(in crate::net::players) fn spot_modes_acked(&mut self, acked: Vec<Acknowledgement>) {
        for ack in acked {
            match ack {
                Acknowledgement::Mode(id) => {
                    if let Some(run) = self.collectibles.runs.get_mut(&id) {
                        run.acked = true;
                    }
                }
                Acknowledgement::Sequence(id) => {
                    if let Some(run) = self.collectibles.runs.get_mut(&id) {
                        run.sequence_acked.get_or_insert(self.world_ms);
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) enum Acknowledgement {
    Mode((u16, u32)),
    Sequence((u16, u32)),
}

/// A credited run: its (participant, spot key), its state after the end
/// frame, and the frame.
pub(in crate::net::players) type Credited = ((u16, u32), Run, EndFrame);

/// How a run ends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::net::players) enum End {
    /// A completion that collects the spot (the commit's frame).
    Credit,
    /// A completion on a collected spot.
    Revisit,
    /// The participant left the spot first.
    Leave,
}

/// The HUD's collected flag and family count (its Bool and I32 fields).
fn hud_update(
    players: &mut Players,
    ghost: u16,
    kinds: &[replication::entity::Kind],
    collected: bool,
    count: i32,
) -> Result<Option<replication::Record>, replication::Error> {
    use replication::entity::{Kind, Update as EntityUpdate};
    let Some(object) = players.objects().get(ghost) else {
        return Ok(None);
    };
    let replication::Update::Entity { binding, .. } = &object.current else {
        return Err(replication::Error::TypeMismatch);
    };
    let binding = binding.clone();
    let fields = kinds
        .iter()
        .map(|k| match k {
            Kind::BoolProperty => Some(EntityUpdate::BoolProperty(Some(collected))),
            Kind::I32Property => Some(EntityUpdate::I32Property(Some(count))),
            _ => None,
        })
        .collect();
    players.change(ghost, replication::Update::Entity { binding, fields })
}

pub(super) fn section_of(records: Vec<replication::Record>, deleted: Vec<u16>) -> Section {
    Section {
        float_bits: None,
        flag: false,
        deleted,
        setup: (!records.is_empty()).then_some(Setup::Packed {
            tag: None,
            width: None,
            axes: [None; 3],
        }),
        records,
    }
}
