// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The ordinary participant presentation the official host keeps driving
//! through the prologue (career start, E1183). Fade control (capture 1)
//! switches ViewWorld and BlackScreen at the intro's state boundaries and the
//! first drive shows the free-roam HUD. Each rule follows the startup or movie
//! notification it accompanies in the official stream; without the fade
//! logic (no garage logic configured) nothing is added.
use super::*;
use crate::garage_logic::{GarageLogic, Which};
use nfs_world::participants::{Call, Notification};

const VIEW_WORLD: u32 = 0;
const HIDE_WORLD: u32 = 1;
const BLACK: u32 = 2;
const UNBLACK: u32 = 3;

pub(in crate::net::players) struct Context<'a> {
    pub logic: Option<&'a GarageLogic>,
    pub ghosts: &'a BTreeMap<u16, BTreeMap<u16, u16>>,
    pub players: &'a Players,
    pub participants: &'a Lifecycle,
    pub content: Option<&'a crate::prologue::Content>,
}

impl Context<'_> {
    fn movie_playing(&self, endpoint: nfs_world::participants::Endpoint) -> bool {
        let Some(content) = self.content else {
            return false;
        };
        [&content.manu_movie, &content.diner_movie]
            .into_iter()
            .flatten()
            .any(|movie| {
                self.players
                    .objects()
                    .scene_endpoint(movie.data.state.0, movie.data.state.1)
                    == Some((endpoint.scene, endpoint.selector))
            })
    }
    fn fade(&self, participant: u16, events: &[u32]) -> Result<Vec<HostRpc>, replication::Error> {
        let (Some(logic), Some(ghosts)) = (self.logic, self.ghosts.get(&participant)) else {
            return Ok(Vec::new());
        };
        Ok(logic
            .fade(self.players, ghosts, events)?
            .into_iter()
            .map(HostRpc::Event)
            .collect())
    }
    /// The transfer presentation logic's two entity bursts (career start
    /// 39419, 563121, 749427 and 891523 ms, one per teleport or in-place
    /// start). The recovery batch carries the same authored events on the
    /// same logic (capture 21 in installed content); nothing while the intro
    /// has not created that logic.
    fn transfer(&self, participant: u16) -> Result<Vec<HostRpc>, replication::Error> {
        let (Some(logic), Some(ghosts)) = (self.logic, self.ghosts.get(&participant)) else {
            return Ok(Vec::new());
        };
        let transfer: BTreeSet<u16> = logic
            .batch(Which::InWorldTeleport)
            .entities
            .iter()
            .map(|d| d.capture_id)
            .collect();
        Ok(logic
            .present_events(Which::Recovered, self.players, ghosts)?
            .into_iter()
            .filter(|fire| {
                ghosts.iter().any(|(capture, &ghost)| {
                    ghost == fire.target.ghost && transfer.contains(capture)
                })
            })
            .map(HostRpc::Event)
            .collect())
    }
    /// The free-roam HUD while its first-drive logic exists, then ViewWorld.
    fn driving(&self, participant: u16) -> Result<Vec<HostRpc>, replication::Error> {
        let (Some(logic), Some(ghosts)) = (self.logic, self.ghosts.get(&participant)) else {
            return Ok(Vec::new());
        };
        // Only a drive is presented: the relocation's brief Alive carries no
        // drive logic and the official host shows nothing there (747325 ms).
        if !logic
            .arrived_captures()
            .iter()
            .all(|c| ghosts.contains_key(c))
        {
            return Ok(Vec::new());
        }
        let mut events = logic.present_events(Which::FreeRoam, self.players, ghosts)?;
        let fade = logic.fade_capture().and_then(|c| ghosts.get(&c)).copied();
        if !events
            .iter()
            .any(|f| f.event() == VIEW_WORLD && Some(f.target.ghost) == fade)
        {
            events.extend(logic.fade(self.players, ghosts, &[VIEW_WORLD])?);
        }
        Ok(events.into_iter().map(HostRpc::Event).collect())
    }
}

/// `calls` with the official presentation events placed beside the intro
/// notifications they accompany. Calls for other participants are unchanged.
pub(in crate::net::players) fn present(
    ctx: &Context<'_>,
    calls: Vec<HostRpc>,
    deferred: &mut Vec<HostRpc>,
) -> Result<Vec<HostRpc>, replication::Error> {
    present_with_driving_tail(ctx, calls, &BTreeSet::new(), deferred)
}

/// A newly constructed first drive publishes its HUD only after the complete
/// handoff, including mode callbacks and initial opponents. Ordinary Alive
/// transitions keep their existing presentation placement.
pub(super) fn present_with_driving_tail(
    ctx: &Context<'_>,
    calls: Vec<HostRpc>,
    driving_tail: &BTreeSet<u16>,
    deferred: &mut Vec<HostRpc>,
) -> Result<Vec<HostRpc>, replication::Error> {
    let (Some(intro), Some(lifecycle)) = (
        ctx.participants.intro_bindings(),
        ctx.participants.lifecycle_bindings(),
    ) else {
        return Ok(calls);
    };
    if ctx.logic.is_none() {
        return Ok(calls);
    }
    let mut out = Vec::with_capacity(calls.len());
    for (index, call) in calls.iter().enumerate() {
        // The final return's HideWorld follows Leave Alive. The return batch
        // can construct that fire before the membership notification; keep
        // its semantic dependency instead of inheriting that vector order.
        if let HostRpc::Event(fire) = *call
            && fire.event() == HIDE_WORLD
            && calls.iter().any(|c| matches!(c, HostRpc::Participant(n)
                if n.endpoint == intro.alive && n.call == Call::Leave
                    && ctx.participants.intro_chapter(n.participant) == Some(Chapter::ReturnDrive)
                    && ctx.logic.and_then(GarageLogic::fade_capture)
                        .and_then(|capture| ctx.ghosts.get(&n.participant)?.get(&capture)) == Some(&fire.target.ghost)))
        {
            deferred.push(*call);
            continue;
        }
        let HostRpc::Participant(Notification {
            endpoint,
            participant,
            call: kind,
        }) = *call
        else {
            out.push(*call);
            continue;
        };
        if ctx.participants.intro_chapter(participant).is_none() {
            out.push(*call);
            continue;
        }
        let enter = matches!(kind, Call::Enter);
        let leave = matches!(kind, Call::Leave);
        let (before, after) = if endpoint == intro.render_wait && leave {
            // Career start 48920, 571921, 756022 ms: rendering ends the black.
            (ctx.fade(participant, &[UNBLACK])?, Vec::new())
        } else if endpoint == intro.alive && enter {
            // 125717 ms (with the first-drive HUD), 574121, 758326, 891523 ms.
            (
                Vec::new(),
                if driving_tail.contains(&participant) {
                    Vec::new()
                } else if ctx.participants.intro_chapter(participant) == Some(Chapter::SecondRace) {
                    deferred.extend(ctx.driving(participant)?);
                    Vec::new()
                } else {
                    ctx.driving(participant)?
                },
            )
        } else if endpoint == intro.relocating && leave {
            // 749427 ms: ViewWorld, then hide the world for the next teleport,
            // then the transfer logic's two bursts.
            deferred.extend(ctx.fade(participant, &[VIEW_WORLD, HIDE_WORLD, BLACK])?);
            deferred.extend(ctx.transfer(participant)?);
            (Vec::new(), Vec::new())
        } else if endpoint == intro.teleport
            && enter
            && ctx.participants.intro_chapter(participant) == Some(Chapter::FirstDrive)
        {
            // Spawn creates a dormant fade controller. Its first Black is
            // caused by teleport membership and follows that publication.
            deferred.extend(ctx.fade(participant, &[BLACK])?);
            (Vec::new(), Vec::new())
        } else if endpoint == lifecycle.initial_teleport && enter {
            // 563121 ms: the first transfer's logic fires after its teleport
            // command; the final composite exit has no transfer logic left.
            (Vec::new(), ctx.transfer(participant)?)
        } else if ctx.movie_playing(endpoint) && enter {
            // 652722, 826725 ms.
            deferred.extend(ctx.fade(participant, &[HIDE_WORLD, BLACK])?);
            (Vec::new(), Vec::new())
        } else if ctx.movie_playing(endpoint) && leave {
            // 747127, 889025 ms.
            (Vec::new(), ctx.fade(participant, &[UNBLACK])?)
        } else if endpoint == lifecycle.loading_garage && enter {
            // 298818, 1127627 ms.
            (Vec::new(), ctx.fade(participant, &[BLACK, UNBLACK, BLACK])?)
        } else if endpoint == lifecycle.loading_garage && leave {
            // 306219, 1135026 ms: the garage appears.
            (Vec::new(), ctx.fade(participant, &[UNBLACK, VIEW_WORLD])?)
        } else if endpoint == lifecycle.composite && leave {
            // 562123 ms toward the first race; 1247625 ms into customization.
            // Both exits pass through a transient state (s85 Enter, Leave)
            // before the next stage's Enter, so the batch decides by whether
            // customization is entered in it (E1255: the first Enter chose
            // the race fades and left the garage black).
            let customization = calls[index + 1..].iter().any(|c| {
                matches!(c, HostRpc::Participant(n)
                    if n.participant == participant
                        && n.call == Call::Enter
                        && n.endpoint == lifecycle.customization)
            });
            if customization {
                (
                    ctx.fade(participant, &[HIDE_WORLD, VIEW_WORLD])?,
                    Vec::new(),
                )
            } else {
                (
                    ctx.fade(participant, &[HIDE_WORLD, BLACK, UNBLACK, BLACK])?,
                    Vec::new(),
                )
            }
        } else {
            (Vec::new(), Vec::new())
        };
        out.extend(before);
        out.push(*call);
        out.extend(after);
    }
    for &participant in driving_tail {
        if ctx.participants.intro_chapter(participant) == Some(Chapter::SecondRace) {
            deferred.extend(ctx.driving(participant)?);
        } else {
            out.extend(ctx.driving(participant)?);
        }
        // The return drive starts in place after its Enter alive: the
        // recreated transfer logic fires with the HUD (891523 ms).
        if ctx.participants.intro_chapter(participant) == Some(Chapter::ReturnDrive) {
            out.extend(ctx.transfer(participant)?);
        }
    }
    Ok(out)
}

/// How long a prologue gate has held a step that has work: the start of the
/// current wait and whether it was reported.
///
/// The prologue's movie step and its presentation release still wait for
/// every queue to be empty. They are not converted to listener barriers as
/// the race path was (E1282): they also wait for the session's own queues,
/// which a barrier in the listener's output order does not express; the
/// prologue runs before any other participant's output exists for this
/// listener; and its order is a live-validated path of its own. A starved
/// prologue is made visible instead: one WARN per wait longer than
/// [`LONG_WAIT_MS`](crate::net::players::outbound::LONG_WAIT_MS), the
/// threshold of the held-notification report.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::net::players) struct Hold {
    since_ms: Option<u64>,
    reported: bool,
    /// Waits reported so far, for the log sampling.
    pub(in crate::net::players) reports: usize,
}

impl Hold {
    /// Record one evaluation of the gate at `now_ms`. Returns the time held
    /// the first time the current wait exceeds the threshold.
    pub(in crate::net::players) fn observe(&mut self, holding: bool, now_ms: u64) -> Option<u64> {
        if !holding {
            self.since_ms = None;
            self.reported = false;
            return None;
        }
        let since = *self.since_ms.get_or_insert(now_ms);
        let waited_ms = now_ms.saturating_sub(since);
        if self.reported || waited_ms <= crate::net::players::outbound::LONG_WAIT_MS {
            return None;
        }
        self.reported = true;
        self.reports = self.reports.saturating_add(1);
        super::super::refusal::logged(self.reports).then_some(waited_ms)
    }
}

impl PlayerListener {
    /// Evaluate the held presentation effects only after earlier state output
    /// and teleport commands have left both producer and session queues. This
    /// is a publication dependency, with no elapsed-time substitute. It does
    /// not claim receipt or acceptance by the game. A wait longer than the
    /// held-notification threshold is logged once (see [`Hold`]).
    pub(in crate::net) fn release_intro_presentation(&mut self, host: &nfs_world::session::Host) {
        let session = (
            host.replication_progress().1,
            host.rpc_progress().1,
            host.content_progress().1,
        );
        let closed = !self.outbound.sections.is_empty()
            || !self.outbound.entries.is_empty()
            || !self.outbound.rpcs.is_empty()
            || !self.pending_content.is_empty()
            || !self.pending_teleports.is_empty()
            || session != (0, 0, 0);
        let holding = closed && !self.pending_intro_presentation.is_empty();
        if let Some(waited_ms) = self.presentation_hold.observe(holding, self.world_ms) {
            let (sections, entries, rpcs) = self.outbound.len();
            tracing::warn!(
                producer = "intro presentation",
                reason = "earlier output still queued",
                waited_ms,
                held = self.pending_intro_presentation.len(),
                sections,
                entries,
                rpcs,
                content = self.pending_content.len(),
                teleports = self.pending_teleports.len(),
                session = ?session,
                reported = self.presentation_hold.reports,
                "prologue gate held its step"
            );
        }
        if self.pending_intro_presentation.is_empty() || closed {
            return;
        }
        self.outbound
            .extend_rpcs(self.pending_intro_presentation.drain(..));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::garage_logic::Part;

    fn label(fade: u16, hud: u16, call: &HostRpc) -> String {
        match call {
            HostRpc::Event(f) if f.target.ghost == fade => format!("fade:{}", f.event()),
            HostRpc::Event(f) if f.target.ghost == hud => format!("hud:{}", f.event()),
            HostRpc::Participant(n) => format!("{:?}", n.call),
            other => format!("{other:?}"),
        }
    }

    /// Career start 747725–756224 and 562–572 s: the relocation creates four
    /// transfer logics; the last fires its bursts after the relocating Leave
    /// (or the first transfer's initial-teleport Enter), two go at unblack,
    /// one with the arrival, and the burst logic retires with the next movie.
    #[test]
    fn transfer_logic_follows_the_relocation_and_retires_at_unblack_and_arrival() {
        let (mut listener, participant, _) = super::super::tests::setup();
        let key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
        let json = crate::garage_logic::tests::intro_json()
            .to_string()
            .replace(
                "\"scene_content_key\":101",
                &format!("\"scene_content_key\":{key}"),
            );
        let logic = GarageLogic::from_json(&serde_json::from_str(&json).unwrap()).unwrap();
        let ghosts = listener.logic_ghosts.entry(participant).or_default();
        logic
            .produce_intro_spawn(&mut listener.players, participant, ghosts)
            .unwrap();
        let created = logic
            .produce_present(
                Which::InWorldTeleport,
                &mut listener.players,
                participant,
                ghosts,
                Part::Creations,
            )
            .unwrap();
        assert_eq!(created.records.len(), 4);
        let fade = ghosts[&277];
        let transfer = ghosts[&336];
        let unblack = vec![ghosts[&333], ghosts[&334]];
        let arrival = ghosts[&335];
        listener.logic = Some(std::sync::Arc::new(logic));
        let intro = listener.participants.intro_bindings().unwrap();
        let life = listener.participants.lifecycle_bindings().unwrap();
        let label = |call: &HostRpc| match call {
            HostRpc::Event(f) if f.target.ghost == fade => format!("fade:{}", f.event()),
            HostRpc::Event(f) if f.target.ghost == transfer => {
                format!("xfer:{}:{}", f.target.entity, f.event())
            }
            HostRpc::Participant(n) => format!("{:?}", n.call),
            other => format!("{other:?}"),
        };
        let note = |endpoint, call| {
            HostRpc::Participant(Notification {
                endpoint,
                participant,
                call,
            })
        };
        let run = |listener: &PlayerListener, calls: Vec<HostRpc>| {
            let mut deferred = Vec::new();
            let mut output = present(
                &Context {
                    logic: listener.logic.as_deref(),
                    ghosts: &listener.logic_ghosts,
                    players: &listener.players,
                    participants: &listener.participants,
                    content: listener.prologue.as_deref(),
                },
                calls,
                &mut deferred,
            )
            .unwrap();
            output.extend(deferred);
            output.iter().map(label).collect::<Vec<_>>()
        };
        let bursts = [
            "xfer:1:17",
            "xfer:1:15",
            "xfer:1:13",
            "xfer:1:11",
            "xfer:2:9",
            "xfer:2:7",
            "xfer:2:5",
            "xfer:2:4",
        ];
        let mut expected = vec!["Leave", "fade:0", "fade:1", "fade:2"];
        expected.extend(bursts);
        assert_eq!(
            run(&listener, vec![note(intro.relocating, Call::Leave)]),
            expected
        );
        let mut expected = vec!["Enter"];
        expected.extend(bursts);
        assert_eq!(
            run(&listener, vec![note(life.initial_teleport, Call::Enter)]),
            expected
        );
        // Alive without the return-drive chapter: HUD rules only, no bursts.
        assert!(
            run(&listener, vec![note(intro.alive, Call::Enter)])
                .iter()
                .all(|l| !l.starts_with("xfer"))
        );
        let logic = listener.logic.clone().unwrap();
        let mut players = listener.players.clone();
        let mut staged = listener.logic_ghosts.clone();
        assert!(
            PlayerListener::intro_unblack(
                Some(&logic),
                &mut players,
                &listener.participants,
                &mut staged,
                &[note(intro.alive, Call::Enter)],
            )
            .unwrap()
            .is_none()
        );
        let section = PlayerListener::intro_unblack(
            Some(&logic),
            &mut players,
            &listener.participants,
            &mut staged,
            &[note(intro.render_wait, Call::Leave)],
        )
        .unwrap()
        .expect("unblack retires the holding logics");
        assert_eq!(section.deleted, unblack);
        assert!(section.records.is_empty());
        assert!(players.objects().get(unblack[0]).is_none());
        assert!(players.objects().get(transfer).is_some());
        // Repeated: nothing left to retire.
        assert!(
            PlayerListener::intro_unblack(
                Some(&logic),
                &mut players,
                &listener.participants,
                &mut staged,
                &[note(intro.render_wait, Call::Leave)],
            )
            .unwrap()
            .is_none()
        );
        let out = logic
            .produce_present(
                Which::Arrived,
                &mut players,
                participant,
                staged.get_mut(&participant).unwrap(),
                Part::All,
            )
            .unwrap();
        assert_eq!(out.deleted, vec![arrival]);
        assert!(!out.records.is_empty());
        assert!(players.objects().get(transfer).is_some());
        let out = logic
            .produce_present(
                Which::InWorldTeleport,
                &mut players,
                participant,
                staged.get_mut(&participant).unwrap(),
                Part::Deletions,
            )
            .unwrap();
        assert!(out.deleted.contains(&transfer));
        assert!(players.objects().get(transfer).is_none());
    }

    fn check_intro_presentation(mut check: impl FnMut(&'static str, &[String], &[&str])) {
        let (mut listener, participant, _) = super::super::tests::setup();
        let key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
        let json = crate::garage_logic::tests::intro_json()
            .to_string()
            .replace(
                "\"scene_content_key\":101",
                &format!("\"scene_content_key\":{key}"),
            );
        let logic = GarageLogic::from_json(&serde_json::from_str(&json).unwrap()).unwrap();
        let ghosts = listener.logic_ghosts.entry(participant).or_default();
        logic
            .produce_intro_spawn(&mut listener.players, participant, ghosts)
            .unwrap();
        logic
            .produce_present(
                Which::Arrived,
                &mut listener.players,
                participant,
                ghosts,
                Part::Creations,
            )
            .unwrap();
        let (fade, hud) = (ghosts[&277], ghosts[&330]);
        listener.logic = Some(std::sync::Arc::new(logic));
        let intro = listener.participants.intro_bindings().unwrap();
        let life = listener.participants.lifecycle_bindings().unwrap();
        let transient = nfs_world::participants::Endpoint {
            selector: 85,
            ..life.customization
        };
        let state_changes = |calls: &[HostRpc]| {
            calls
                .iter()
                .filter_map(|call| match call {
                    HostRpc::Participant(note) => Some(*note),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let note = |endpoint, participant, call| {
            HostRpc::Participant(Notification {
                endpoint,
                participant,
                call,
            })
        };
        let run = |listener: &PlayerListener, calls: Vec<HostRpc>| {
            let expected_changes = state_changes(&calls);
            let mut deferred = Vec::new();
            let mut output = present(
                &Context {
                    logic: listener.logic.as_deref(),
                    ghosts: &listener.logic_ghosts,
                    players: &listener.players,
                    participants: &listener.participants,
                    content: listener.prologue.as_deref(),
                },
                calls,
                &mut deferred,
            )
            .unwrap();
            output.extend(deferred);
            assert_eq!(state_changes(&output), expected_changes);
            output
                .iter()
                .map(|c| label(fade, hud, c))
                .collect::<Vec<_>>()
        };
        let cases = [
            (
                "the opening wait for rendering ends",
                vec![(intro.render_wait, Call::Leave)],
                vec!["fade:3", "Leave"],
            ),
            (
                "the driver enters the first drive",
                vec![(intro.alive, Call::Enter)],
                vec!["Enter", "hud:19", "hud:17", "hud:12", "fade:0"],
            ),
            (
                "the driver finishes relocating",
                vec![(intro.relocating, Call::Leave)],
                vec!["Leave", "fade:0", "fade:1", "fade:2"],
            ),
            (
                "the garage starts loading",
                vec![(life.loading_garage, Call::Enter)],
                vec!["Enter", "fade:2", "fade:3", "fade:2"],
            ),
            (
                "the garage finishes loading",
                vec![(life.loading_garage, Call::Leave)],
                vec!["Leave", "fade:3", "fade:0"],
            ),
            (
                "the movie hands the driver directly to a race teleport",
                vec![
                    (life.composite, Call::Leave),
                    (life.initial_teleport, Call::Enter),
                ],
                vec!["fade:1", "fade:2", "fade:3", "fade:2", "Leave", "Enter"],
            ),
            (
                "the movie hands the driver directly to garage customization",
                vec![
                    (life.composite, Call::Leave),
                    (life.customization, Call::Enter),
                ],
                vec!["fade:1", "fade:0", "Leave", "Enter"],
            ),
            // The real batches pass through the transient s85 first (official
            // E1026 562.221 s and 1247.625 s; E1255 showed a black garage when
            // this chose the race fades).
            (
                "the movie passes through an intermediate state before a race teleport",
                vec![
                    (life.composite, Call::Leave),
                    (transient, Call::Enter),
                    (transient, Call::Leave),
                    (life.initial_teleport, Call::Enter),
                ],
                vec![
                    "fade:1", "fade:2", "fade:3", "fade:2", "Leave", "Enter", "Leave", "Enter",
                ],
            ),
            (
                "the movie passes through an intermediate state before garage customization",
                vec![
                    (life.composite, Call::Leave),
                    (transient, Call::Enter),
                    (transient, Call::Leave),
                    (life.customization, Call::Enter),
                ],
                vec!["fade:1", "fade:0", "Leave", "Enter", "Leave", "Enter"],
            ),
            (
                "the driver enters the first-drive teleport",
                vec![(intro.teleport, Call::Enter)],
                vec!["Enter", "fade:2"],
            ),
        ];
        for (transition, calls, expected) in cases {
            let calls = calls
                .into_iter()
                .map(|(endpoint, call)| note(endpoint, participant, call))
                .collect();
            check(transition, &run(&listener, calls), &expected);
        }
        let handoff = vec![
            note(intro.alive, participant, Call::Enter),
            HostRpc::Event(nfs_world::logic::Fire {
                target: nfs_world::logic::EntityRef {
                    ghost: fade,
                    entity: 1,
                },
                events: nfs_world::logic::Events::one(77),
                player: None,
            }),
        ];
        let presented = present_with_driving_tail(
            &Context {
                logic: listener.logic.as_deref(),
                ghosts: &listener.logic_ghosts,
                players: &listener.players,
                participants: &listener.participants,
                content: listener.prologue.as_deref(),
            },
            handoff,
            &BTreeSet::from([participant]),
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(
            presented
                .iter()
                .map(|c| label(fade, hud, c))
                .collect::<Vec<_>>(),
            ["Enter", "fade:77", "hud:19", "hud:17", "hud:12", "fade:0"]
        );
        // Another participant's identical notification is left alone.
        let other = vec![note(intro.alive, participant + 1, Call::Enter)];
        assert_eq!(run(&listener, other), vec!["Enter"]);
        // Without its drive logic an Alive presents nothing: the relocation's
        // brief Alive (official 747325 ms) shows the world only later, from
        // the relocating Leave (749427 ms).
        let ghosts = listener.logic_ghosts.get_mut(&participant).unwrap();
        let logic = listener.logic.clone().unwrap();
        logic
            .produce_present(
                Which::Returning,
                &mut listener.players,
                participant,
                ghosts,
                Part::All,
            )
            .unwrap();
        assert_eq!(
            run(&listener, vec![note(intro.alive, participant, Call::Enter)]),
            vec!["Enter"]
        );
        // Without garage logic nothing is added.
        listener.logic = None;
        assert_eq!(
            run(
                &listener,
                vec![note(life.loading_garage, participant, Call::Enter)]
            ),
            vec!["Enter"]
        );
    }

    #[test]
    fn intro_states_carry_the_official_presentation_events() {
        check_intro_presentation(|_, actual, expected| assert_eq!(actual, expected));
    }

    const HELD: &str = "prologue gate held its step";

    fn fade(event: u32) -> HostRpc {
        HostRpc::Event(nfs_world::logic::Fire {
            target: nfs_world::logic::EntityRef {
                ghost: 40,
                entity: 1,
            },
            events: nfs_world::logic::Events::one(event),
            player: None,
        })
    }

    fn release_at(listener: &mut PlayerListener, host: &nfs_world::session::Host, ms: u64) {
        listener.world_ms = ms;
        listener.release_intro_presentation(host);
    }

    /// A presentation held for at most a second is not reported, and the
    /// release is unchanged: everything held goes once the queues are empty.
    #[test]
    fn a_short_presentation_hold_is_not_reported() {
        let host = crate::net::players::test_wire::session_host();
        let mut listener = PlayerListener::new(101);
        let ((), log) = crate::net::players::test_wire::warnings(|| {
            listener.pending_intro_presentation.push_back(fade(1));
            listener.outbound.push_rpc(fade(0));
            for ms in [0, 500, 1_000] {
                release_at(&mut listener, &host, ms);
            }
            assert_eq!(listener.pending_intro_presentation.len(), 1);
            listener.outbound.rpcs.pop_front();
            release_at(&mut listener, &host, 1_050);
            assert!(listener.pending_intro_presentation.is_empty());
            assert_eq!(
                listener.outbound.rpcs.iter().copied().collect::<Vec<_>>(),
                [fade(1)]
            );
            // Closed with nothing held is no hold.
            for ms in (1_100..=4_000).step_by(100) {
                release_at(&mut listener, &host, ms);
            }
        });
        assert!(!log.contains(HELD), "{log}");
    }

    /// A presentation held for more than a second is reported once per wait,
    /// naming its producer; the gate itself is unchanged.
    #[test]
    fn a_long_presentation_hold_is_reported_once_per_wait() {
        let host = crate::net::players::test_wire::session_host();
        let mut listener = PlayerListener::new(101);
        let ((), log) = crate::net::players::test_wire::warnings(|| {
            listener.pending_intro_presentation.push_back(fade(1));
            listener.outbound.push_section(returning::empty_section());
            for ms in (0..=3_000).step_by(50) {
                release_at(&mut listener, &host, ms);
            }
            assert_eq!(listener.pending_intro_presentation.len(), 1);
            listener.outbound.sections.clear();
            release_at(&mut listener, &host, 3_050);
            assert!(listener.pending_intro_presentation.is_empty());
            // A second wait is reported again.
            listener.pending_intro_presentation.push_back(fade(2));
            for ms in (3_100..=5_000).step_by(50) {
                release_at(&mut listener, &host, ms);
            }
        });
        assert_eq!(log.matches(HELD).count(), 2, "{log}");
        assert!(log.contains("intro presentation"));
        assert!(log.contains("waited_ms=1050"), "{log}");
        assert_eq!(listener.presentation_hold.reports, 2);
    }

    // Executes: PRO-MOV-003
    // Spec: PRO-MOV-003
    #[test]
    fn executes_pro_mov_003() {
        let mut cases = BTreeMap::new();
        check_intro_presentation(|transition, actual, _| {
            assert!(cases.insert(transition, actual.to_vec()).is_none());
        });
        let mut seen = BTreeSet::new();
        crate::feature_steps::run(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../specs/prologue/videos-fades-screens.feature"
            )),
            "PRO-MOV-003",
            || None,
            |actual, kind, step| match kind {
                "Given" => {
                    step == "the driver’s prologue session has its driving HUD and screen-fade controls"
                }
                "When" => {
                    let Some((&name, sent)) = cases.get_key_value(step) else {
                        return false;
                    };
                    assert!(seen.insert(name), "repeated prologue transition: {name}");
                    *actual = Some(sent);
                    true
                }
                "Then" => {
                    let Some(order) = step
                        .strip_prefix("the server sends instructions to ")
                        .and_then(|text| text.strip_suffix(", in that order"))
                    else {
                        return false;
                    };
                    let mut expected = Vec::new();
                    for instruction in order.split(", ") {
                        let messages: &[&str] = match instruction {
                            "announce entry" => &["Enter"],
                            "announce exit" => &["Leave"],
                            "show the world" => &["fade:0"],
                            "hide the world" => &["fade:1"],
                            "set the screen to black" => &["fade:2"],
                            "clear the black screen" => &["fade:3"],
                            "send the three driving HUD instructions" => {
                                &["hud:19", "hud:17", "hud:12"]
                            }
                            _ => return false,
                        };
                        expected.extend_from_slice(messages);
                    }
                    assert_eq!(
                        actual.expect("transition before its instructions"),
                        &expected
                    );
                    true
                }
                _ => false,
            },
        );
        assert_eq!(
            seen.len(),
            cases.len(),
            "a prologue transition is missing from Examples"
        );
    }
}
