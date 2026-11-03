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
//! `donutsoundlogic`'s sound row (fired on every donut result) needs that
//! logic, which this host does not create.
use super::*;
use crate::collectibles::modes::Modes;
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
/// The frames from the creations to the launcher call (E1285: two).
pub(in crate::net::players) const LAUNCH_DELAY_MS: u64 = 200;
/// From the end frame to the mode's deletion (E1285: 0.10-0.20 s, always
/// after the client's acknowledgement, which comes 18-34 ms after the end).
pub(in crate::net::players) const DELETE_DELAY_MS: u64 = 150;
/// Without an acknowledgement the mode still goes this long after its end
/// (a bound, not an official timing: the official client always answered).
pub(in crate::net::players) const ACK_FALLBACK_MS: u64 = 1_000;
/// From a leave to its spot logics' deletion (E1285: 0.10-0.16 s).
pub(in crate::net::players) const LEAVE_DELAY_MS: u64 = 100;
pub(in crate::net::players) const HUD: &str = "gameplay/collectibles/donuthudlogic";
pub(in crate::net::players) const ADD_TO_SET: &str =
    "gameplay/collectibles/addparticipanttosetlogic";
pub(in crate::net::players) const PARTICIPANT_LOGIC: &str =
    "gameplay/collectibles/donutparticipantlogic";
const DONOR_LOGIC: &str = "gameplay/collectibles/donorcarparticipantlogic";
const CINEMATIC_LOGIC: &str = "gameplay/collectibles/vistaparticipantlogic";
/// From the cinematic mode's creation to the launcher call (E1285: the
/// call lands at the tail of the membership leaves, +0.8 s).
const CINEMATIC_LAUNCH_MS: u64 = 800;
/// From the creation to the mode's end (E1285 16/16: the test sequence's
/// end at +6.0 s, content `testparticipantstatesequence` Delay 6.0).
const CINEMATIC_END_MS: u64 = 6_000;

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

fn family_count(
    content: &crate::collectibles::Content,
    family: Family,
    collected: &BTreeSet<u32>,
) -> i32 {
    content
        .spots()
        .iter()
        .filter(|s| s.family == family && collected.contains(&s.key))
        .count() as i32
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
            entries.push(EndFrame {
                records,
                ..EndFrame::default()
            });
        }
        // Launcher calls and mode deletions that are due.
        let mut calls = vec![];
        let mut gone = vec![];
        let due: Vec<(u16, u32)> = runs
            .iter()
            .filter(|(_, r)| r.end_at.is_some_and(|at| world_ms >= at))
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            let Some(run) = runs.get_mut(&id) else {
                continue;
            };
            let frame = self.cinematic_end(modes, &mut players, run, id)?;
            run.end_at = None;
            run.phase = Phase::Ended;
            run.delete_at = Some(world_ms + DELETE_DELAY_MS);
            entries.push(frame);
        }
        for (&(_, key), run) in runs.iter_mut() {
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
            }
        }
        if !calls.is_empty() || !gone.is_empty() {
            entries.push(EndFrame {
                before: calls,
                deleted: gone,
                ..EndFrame::default()
            });
        }
        runs.retain(|_, r| r.game_mode.is_some() || r.hud.is_some() || r.add_to_set.is_some());
        if entries.len() > MAX_PENDING.saturating_sub(self.pending_entries.len()) {
            return Ok(());
        }
        self.players = players;
        self.collectibles.runs = runs;
        self.queue_entries(entries.into_iter().map(|f| {
            let calls = f.before.into_iter().chain(f.after).collect();
            (section_of(f.records, f.deleted), calls)
        }));
        Ok(())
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
        let family = content.spot(key).map_or(Family::Donut, |s| s.family);
        let done = collected.contains(&key);
        let count = family_count(content, family, collected);
        let values = move |_: usize, f: &nfs_content::events::Field| match f.kind {
            replication::entity::Kind::BoolProperty => Some(crate::event_logic::Value::Bool(done)),
            replication::entity::Kind::I32Property => Some(crate::event_logic::Value::Int(count)),
            _ => None,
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
        let run = Run {
            game_mode: Some(gm),
            hud: Some(records[0].id),
            add_to_set: Some(records[1].id),
            logic: Some(records[3].id),
            launch_at: Some(self.world_ms + LAUNCH_DELAY_MS),
            phase: Phase::Running,
            delete_at: None,
            left_at: None,
            end_at: None,
            acked: false,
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
                    event,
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
                let count = family_count(content, family, collected);
                if let Some(record) = hud_update(players, hud, &kinds, true, count)? {
                    frame.records.push(record);
                }
            }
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

    /// A donor car's accepted prompt (E1285, 8/8): in the next frame the
    /// host creates `donorcargamemode` with the participant in its initial
    /// state, the mode's `donorcarparticipantlogic` and the spot's message
    /// logic; the mode ends with the commit's frame (`credited_spot`).
    /// `Ok(false)` without the spot's mode (the completion then needs none).
    pub(in crate::net::players) fn donor_launch(
        &mut self,
        content: &crate::collectibles::Content,
        participant: u16,
        key: u32,
    ) -> Result<bool, replication::Error> {
        let modes = content.modes();
        let Some(logic) = modes.logic_index(key, DONOR_LOGIC) else {
            return Ok(false);
        };
        if self.collectibles.runs.contains_key(&(participant, key))
            || self.collectibles.runs.len() >= crate::collectibles::MAX_TRACKED
            || self.pending_entries.len() >= MAX_PENDING
        {
            return Ok(false);
        }
        let mut players = self.players.clone();
        let start = self.event_seconds(self.world_ms).unwrap_or_default();
        let gm = modes.game_mode(key, players.objects(), participant, start)?;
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
        let message = content.spawn(
            &mut players,
            key,
            crate::collectibles::Logic::Message,
            participant,
        )?;
        let message_ghost = message.as_ref().map(|r| r.id);
        records.extend(message);
        self.players = players;
        self.collectibles.runs.insert(
            (participant, key),
            Run {
                game_mode: Some(gm),
                hud: None,
                add_to_set: None,
                logic: Some(records[1].id),
                launch_at: None,
                phase: Phase::Crediting,
                delete_at: None,
                left_at: None,
                end_at: None,
                acked: false,
            },
        );
        if let Some(ghost) = message_ghost {
            self.message_logic_created(participant, key, ghost);
        }
        self.queue_entries([(section_of(records, vec![]), vec![])]);
        Ok(true)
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
            || self.pending_entries.len() >= MAX_PENDING
        {
            return Ok(false);
        }
        let mut players = self.players.clone();
        let start = self.event_seconds(self.world_ms).unwrap_or_default();
        let gm = modes.game_mode_holding(key, players.objects(), participant, start, members)?;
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
        self.players = players;
        self.collectibles.runs.insert(
            (participant, key),
            Run {
                game_mode: Some(gm),
                hud: None,
                add_to_set: None,
                logic: Some(records[1].id),
                launch_at: Some(self.world_ms + CINEMATIC_LAUNCH_MS),
                phase: Phase::Running,
                delete_at: None,
                left_at: None,
                end_at: Some(self.world_ms + CINEMATIC_END_MS),
                acked: false,
            },
        );
        self.queue_entries([(section_of(records, vec![]), vec![])]);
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
        if self.pending_entries.len() >= MAX_PENDING {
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
            // E1285: the launcher learns the mode in the frame that deletes
            // it and its logic, before the collected notification.
            let mut frame = EndFrame::default();
            // The mode and its logic go in the next pass, after these
            // calls: the session sends a frame's sections before its calls,
            // and the launcher call names the mode.
            if let Some(gm) = run.game_mode {
                frame
                    .before
                    .push(HostRpc::GameMode(content.modes().launcher_call(
                        id.1,
                        players.objects(),
                        gm,
                    )?));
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
        run.delete_at = Some(if donor {
            self.world_ms
        } else {
            self.world_ms + DELETE_DELAY_MS
        });
        Ok(Some((id, run, frame)))
    }

    /// Adopt a credited run's state after its commit.
    pub(in crate::net::players) fn spot_credited(&mut self, id: (u16, u32), run: Run) {
        self.collectibles.runs.insert(id, run);
    }

    /// A client call on a live spot game mode: its acknowledgement (method 0
    /// on the root, `[mode, participant]`). Consumed; `Some` names the run.
    pub(in crate::net::players) fn spot_mode_input(
        &self,
        players: &Players,
        body: nfs_protocol::world::BitSpan<'_>,
    ) -> Option<(u16, u32)> {
        use nfs_protocol::world::rpc::{Envelope, Limits};
        let Ok(envelope) = Envelope::decode(
            body,
            Limits {
                max_input_bits: 8192,
                max_references: 255,
                max_payload_bytes: 256,
            },
        ) else {
            return None;
        };
        let references = envelope.references();
        let &target = references.first()?;
        self.collectibles
            .runs
            .iter()
            .find(|&(&(participant, _), run)| {
                run.game_mode == Some(target)
                    && references.last() == Some(&participant)
                    && players.owns_participant(HOST_SELECTOR as u8, self.persona, participant)
            })
            .map(|(&id, _)| id)
    }

    /// Apply the acknowledgements the receive loop consumed.
    pub(in crate::net::players) fn spot_modes_acked(&mut self, acked: Vec<(u16, u32)>) {
        for id in acked {
            if let Some(run) = self.collectibles.runs.get_mut(&id) {
                run.acked = true;
            }
        }
    }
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

fn section_of(records: Vec<replication::Record>, deleted: Vec<u16>) -> Section {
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
