// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The racer's release (cooldown logic and the event's
//! `participantingamemodelogic`) when its event ends while a pursuit of it
//! is live, on the synthetic sprint, one 50 ms tick at a time.
//!
//! Proposal: `specs/proposals/event-pursuit-instance-game-mode.md`
//! PUR-REL-001, PUR-REL-003 and PUR-REL-004 (not approved; no scenario
//! cites them yet). OBSERVED, two official recordings, seven pursued rows
//! (mro-easy 158855; outlaw-medium-long 11200, 25508, 43117, 100311,
//! 130656, 147551) and 24 + 11 controls. The pursuit is a test hold here
//! (`State::pursued`) and its end row is what the pursuit pass does with a
//! held release ([`end_row`], [`State::release_held`] in one entry); the
//! real end row in the world loop is `pursuits::tests::event_release`. All times are CONSTRUCTED, after
//! `a_win_runs_the_official_order_and_pays_once`: the outro ends at 8,100,
//! the client leaves at 8,400 and the pursuit's end row is at 15,600.
use super::*;
use std::collections::BTreeMap;

const T_P0: u64 = 5_000;
const T_OUTRO_DONE: u64 = 8_100;
const T_LEAVE: u64 = 8_400;
const T_END: u64 = 15_600;
const T_LAST: u64 = 26_000;

/// One tick's output: creations, deletions, game-mode calls, the outro
/// end's Speedwall sections and the queued story results.
#[derive(Clone, Debug, Default, PartialEq)]
struct Frame {
    created: Vec<u16>,
    deleted: Vec<u16>,
    calls: Vec<(u16, u16, u32, Option<u16>)>,
    speedwall: usize,
    story: usize,
    awards: usize,
}

/// The event pass at `now`, then this tick's output taken from the queues.
/// A Speedwall section is counted and handed over with its frame (the
/// session's part is `speedwall_progress_precedes_the_mode_deletion`).
fn tick(h: &mut Harness, now: u64, inputs: Vec<Input>) -> Frame {
    h.listener.world_ms = now;
    h.listener.event_state.inputs.extend(inputs);
    h.listener
        .advance_events(now)
        .unwrap_or_else(|error| panic!("advance_events at {now}: {error:?}"));
    let marked: Vec<_> = h
        .listener
        .outbound
        .sections
        .stamps()
        .into_iter()
        .filter(|s| h.listener.speedwall_sections.contains_key(s))
        .collect();
    for stamp in &marked {
        h.listener.speedwall_sections.remove(stamp);
    }
    let delivered = Delivered {
        sections: h.listener.outbound.sections.drain(..).collect(),
        rpcs: h.listener.outbound.rpcs.drain(..).collect(),
        entries: h.listener.outbound.entries.drain(..).collect(),
    };
    Frame {
        created: delivered
            .sections
            .iter()
            .chain(delivered.entries.iter().map(|e| &e.0))
            .flat_map(|s| s.records.iter().filter(|r| r.initial.is_some()))
            .map(|r| r.id)
            .collect(),
        deleted: delivered.deleted(),
        calls: delivered.calls(),
        speedwall: marked.len(),
        story: h.listener.story_pending.len(),
        awards: h.listener.scoring_state.pending_awards.len(),
    }
}

/// The pursuit pass's end row for the racer: a held release goes in its
/// entry (`net::players::pursuits`); without one nothing changes.
fn end_row(h: &mut Harness, now: u64) {
    let catalog = h.listener.events.clone().unwrap();
    let mut players = h.listener.players.clone();
    if let Some((record, gone)) = h
        .listener
        .event_state
        .release_held(&catalog, &mut players, h.participant, now)
        .unwrap()
    {
        h.listener.players = players;
        h.listener
            .outbound
            .push_entry((packed(vec![record], gone), Vec::new()));
    }
}

/// How a run ends its event and whether a pursuit is live.
#[derive(Clone, Copy, PartialEq)]
enum Run {
    /// Finish, no pursuit (control a, today's no-pursuit frames).
    A,
    /// Finish; the pursuit ends mid-race at 6,600 (control b).
    B,
    /// Finish while pursued; the end row at 15,600.
    P,
    /// The Leave choice at 8,000 while pursued; the end row at 15,600.
    Q,
}

struct Recorded {
    frames: BTreeMap<u64, Frame>,
    presence: u16,
    game_mode: u16,
    /// Every cooldown logic the run created, with its creation tick.
    cooldowns: Vec<(u64, u16)>,
}

/// The synthetic sprint from its start to 26 s, one 50 ms tick at a time,
/// with a committed credit and a Speedwall progress at the finish (the
/// `finished_on_the_wire(true)` setup).
fn record(run: Run) -> Recorded {
    let mut h = started();
    let presence = h.race().scene[0];
    let game_mode = h.race().game_mode;
    let mut frames = BTreeMap::new();
    let mut cooldowns = Vec::new();
    let mut outro = None;
    for now in (3_500..=T_LAST).step_by(50) {
        let mut inputs = Vec::new();
        let pursued = match run {
            Run::A => false,
            // The escape mode lives until the client's leave 250 ms after
            // the end row (`pursuing` holds until the mode's deletion).
            Run::B => (T_P0..6_850).contains(&now),
            Run::P | Run::Q => (T_P0..T_END + 250).contains(&now),
        };
        if pursued {
            h.listener.event_state.pursued.insert(h.participant);
        } else {
            h.listener.event_state.pursued.remove(&h.participant);
        }
        // The pursuit's end row; in the control nothing is held, which must
        // change nothing.
        let end =
            (run == Run::B && now == 6_600) || (matches!(run, Run::P | Run::Q) && now == T_END);
        match (run, now) {
            (Run::Q, 8_000) => {
                let target = h.race().logics[&Logic::Leave];
                inputs.push(logic(LEAVE, target));
            }
            (Run::Q, 8_200) => inputs.push(h.leave()),
            (Run::Q, _) => {}
            (_, 6_000) => inputs.push(h.checkpoint(6, 30.)),
            (_, 7_000) => inputs.push(h.checkpoint(7, 60.)),
            (_, 7_200) => {
                let event = h.content.record_id();
                let batch = h.race().credit_batch.unwrap();
                let race = h
                    .listener
                    .event_state
                    .entries
                    .get_mut(&h.participant)
                    .unwrap()
                    .race
                    .as_mut()
                    .unwrap();
                race.speedwall = Some(nfs_world::speedwall::Progress {
                    score_bits: 0,
                    time_ms_bits: (race.finish.unwrap().race_ms as f32).to_bits(),
                    rep_bits: 9000f32.to_bits(),
                    position: race.finish.unwrap().position as u32,
                    event_id: event,
                    vehicle: b"ID_CAR_TEST".to_vec(),
                });
                h.listener.event_credit_committed(h.participant, batch);
                outro = Some(h.race().sequence.unwrap().1);
            }
            (_, 8_000) => inputs.push(logic(OUTRO_READY, outro.unwrap())),
            (_, T_OUTRO_DONE) => inputs.push(h.completed(outro.unwrap())),
            (_, T_LEAVE) => {
                assert!(h.race().awaiting_leave, "the final states went out");
                inputs.push(h.leave());
            }
            _ => {}
        }
        let known: Vec<u16> = h
            .listener
            .event_state
            .cooldowns
            .iter()
            .map(|(_, g)| *g)
            .collect();
        if end {
            end_row(&mut h, now);
        }
        let frame = tick(&mut h, now, inputs);
        cooldowns.extend(
            h.listener
                .event_state
                .cooldowns
                .iter()
                .map(|(_, g)| *g)
                .filter(|g| !known.contains(g))
                .map(|g| (now, g)),
        );
        frames.insert(now, frame);
    }
    assert!(
        !h.listener.event_state.holds_release(h.participant),
        "nothing stays held"
    );
    Recorded {
        frames,
        presence,
        game_mode,
        cooldowns,
    }
}

fn ticks_creating(r: &Recorded, ghost: u16) -> Vec<u64> {
    r.frames
        .iter()
        .filter(|(_, f)| f.created.contains(&ghost))
        .map(|(t, _)| *t)
        .collect()
}

fn ticks_deleting(r: &Recorded, ghost: u16) -> Vec<u64> {
    r.frames
        .iter()
        .filter(|(_, f)| f.deleted.contains(&ghost))
        .map(|(t, _)| *t)
        .collect()
}

/// A finish while pursued: the result, its Speedwall and the leave keep
/// their frames; the cooldown's creation and the presence logic's deletion
/// wait for the pursuit's end row and go together in its frame.
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001
#[test]
fn a_finish_while_pursued_releases_the_racer_in_the_pursuits_end_frame() {
    let p = record(Run::P);
    assert_eq!(
        p.cooldowns.len(),
        1,
        "exactly one cooldown: {:?}",
        p.cooldowns
    );
    let (created_at, cooldown) = p.cooldowns[0];
    assert_eq!(created_at, T_END, "the cooldown at the pursuit's end row");
    assert_eq!(ticks_creating(&p, cooldown), [T_END]);
    assert_eq!(
        ticks_deleting(&p, p.presence),
        [T_END],
        "the presence logic goes once, with the cooldown"
    );
    let outro_end = &p.frames[&T_OUTRO_DONE];
    assert_eq!(
        outro_end.speedwall, 1,
        "the Speedwall stays at the outro end"
    );
    assert!(!outro_end.created.contains(&cooldown));
    assert!(!outro_end.deleted.contains(&p.presence));
    let left = &p.frames[&T_LEAVE];
    assert!(left.deleted.contains(&p.game_mode), "the mode at the leave");
    assert!(!left.deleted.contains(&p.presence));
    for (t, frame) in p.frames.range(T_OUTRO_DONE..T_END) {
        assert!(
            !frame.deleted.contains(&p.presence) && frame.created.iter().all(|g| *g != cooldown),
            "nothing of the release before the end row, at {t}"
        );
    }
    assert_eq!(
        ticks_deleting(&p, cooldown),
        [T_END + COOLDOWN_MS],
        "the cooldown's own lifetime"
    );
}

/// A quit while pursued: the choice frame and the leave keep their
/// deletions without the cooldown and the presence logic, which go at the
/// pursuit's end row; no award.
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001 (the quit form)
#[test]
fn a_quit_while_pursued_releases_the_racer_in_the_pursuits_end_frame() {
    let q = record(Run::Q);
    let choice = &q.frames[&8_000];
    assert!(choice.created.is_empty(), "no cooldown at the choice");
    assert!(!choice.deleted.contains(&q.presence));
    assert!(
        !choice.deleted.is_empty(),
        "the choice's own deletions stay: {choice:?}"
    );
    let left = &q.frames[&8_200];
    assert!(
        left.deleted.contains(&q.game_mode),
        "EVT-QUIT-001: the mode at the leave"
    );
    assert!(!left.deleted.contains(&q.presence));
    assert_eq!(q.cooldowns.len(), 1);
    assert_eq!(q.cooldowns[0].0, T_END);
    assert_eq!(ticks_deleting(&q, q.presence), [T_END]);
    assert!(
        q.frames.values().all(|f| f.awards == 0),
        "no finish award (EVT-QUIT-001)"
    );
}

/// A pursuit that ends mid-race releases nothing: every frame is the
/// unpursued finish's (control b, 11 official pursuits).
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-003
#[test]
fn a_pursuit_ending_mid_race_keeps_the_finish_frames() {
    let a = record(Run::A);
    let b = record(Run::B);
    assert_eq!(a.cooldowns.len(), 1);
    assert_eq!(
        a.cooldowns[0].0, T_OUTRO_DONE,
        "today's cooldown at the outro end"
    );
    assert_eq!(
        ticks_deleting(&a, a.presence),
        [T_LEAVE],
        "today's presence at the leave"
    );
    assert_eq!(b.frames, a.frames, "the mid-race end changes no frame");
    assert_eq!(b.cooldowns, a.cooldowns);
}

/// The result, the Speedwall, the state calls, the story result and the
/// leave go at the same frames pursued or not; only the cooldown and the
/// presence logic move.
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-004
#[test]
fn the_result_and_the_speedwall_do_not_wait_for_the_pursuit() {
    let a = record(Run::A);
    let p = record(Run::P);
    assert_eq!(a.presence, p.presence);
    assert_eq!(a.frames[&T_OUTRO_DONE].speedwall, 1);
    assert_eq!(
        a.frames.values().map(|f| f.speedwall).sum::<usize>(),
        1,
        "one Speedwall"
    );
    let moved: Vec<u16> = a
        .cooldowns
        .iter()
        .chain(&p.cooldowns)
        .map(|(_, g)| *g)
        .chain([a.presence])
        .collect();
    let strip = |r: &Recorded| -> BTreeMap<u64, Frame> {
        r.frames
            .iter()
            .map(|(t, f)| {
                let mut f = f.clone();
                f.created.retain(|g| !moved.contains(g));
                f.deleted.retain(|g| !moved.contains(g));
                (*t, f)
            })
            .collect()
    };
    let (a_frames, p_frames) = (strip(&a), strip(&p));
    for (t, frame) in &a_frames {
        assert_eq!(&p_frames[t], frame, "the frame at {t} ms");
    }
}

/// A quit while pursued: the Leave choice at 5,000 and the client's leave
/// at 5,200 hold the release. Returns the presence logic.
fn held_after_quit(h: &mut Harness) -> u16 {
    let presence = h.race().scene[0];
    h.listener.event_state.pursued.insert(h.participant);
    let target = h.race().logics[&Logic::Leave];
    tick(h, 5_000, vec![logic(LEAVE, target)]);
    tick(h, 5_100, vec![]);
    let leave = h.leave();
    tick(h, 5_200, vec![leave]);
    assert!(h.listener.event_state.holds_release(h.participant));
    assert!(h.world().get(presence).is_some());
    presence
}

/// A held release whose pursuit is gone without its end row passed on
/// (the lane disabled, the mode deleted first) goes in the next full event
/// pass with its cooldown. CONSTRUCTED, local policy: the presence logic
/// never outlives its pursuit.
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001 (local fallback, not a scenario row)
#[test]
fn a_held_release_whose_pursuit_is_gone_goes_in_the_next_full_pass() {
    let mut h = started();
    let presence = held_after_quit(&mut h);
    let still = tick(&mut h, 5_300, vec![]);
    assert!(!still.deleted.contains(&presence), "held while pursued");
    h.listener.event_state.pursued.remove(&h.participant);
    let before: Vec<u16> = h.listener.event_state.cooldown_ghosts().collect();
    let released = tick(&mut h, 5_350, vec![]);
    assert!(released.deleted.contains(&presence));
    let created: Vec<u16> = h
        .listener
        .event_state
        .cooldown_ghosts()
        .filter(|g| !before.contains(g))
        .collect();
    assert_eq!(created.len(), 1);
    assert!(released.created.contains(&created[0]));
    assert!(!h.listener.event_state.holds_release(h.participant));
}

/// A failed event state and a departure from free roam delete a held
/// presence logic (CONSTRUCTED, local policy).
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001 (local fallback, not a scenario row)
#[test]
fn a_held_presence_goes_with_a_failed_event_state_or_free_roam() {
    let mut h = started();
    let presence = held_after_quit(&mut h);
    // With no event entry left for the racer the failed state's own
    // teardown still deletes it.
    h.listener.event_state.entries.remove(&h.participant);
    assert!(h.listener.disable_events());
    let torn = tick(&mut h, 5_300, vec![]);
    assert!(torn.deleted.contains(&presence));
    assert!(!h.listener.event_state.holds_release(h.participant));

    let mut h = started();
    let presence = held_after_quit(&mut h);
    let mut state = h.listener.event_state.clone();
    let mut players = h.listener.players.clone();
    let mut suspended = h.listener.event_suspended.clone();
    let mut out = Out::default();
    h.listener
        .event_part(
            h.listener.events.as_deref().unwrap(),
            &mut players,
            &mut state,
            &mut suspended,
            h.participant,
            &mut out,
        )
        .unwrap();
    assert!(out.deleted.contains(&presence));
    assert!(players.objects().get(presence).is_none());
    assert!(!state.holds_release(h.participant));
}

/// A second hold of the same racer deletes the earlier hold's presence
/// logic (CONSTRUCTED, local policy: one held release per racer).
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001 (local fallback, not a scenario row)
#[test]
fn a_second_hold_deletes_the_earlier_presence() {
    let h = started();
    let presence = h.race().scene[0];
    let mut players = h.listener.players.clone();
    let mut held = BTreeMap::new();
    let mut out = Out::default();
    let event_id = h.content.record_id();
    hold_release(
        &mut players,
        &mut held,
        h.participant,
        Held {
            event_id,
            presence: vec![presence],
        },
        &mut out,
    )
    .unwrap();
    assert!(out.deleted.is_empty());
    hold_release(
        &mut players,
        &mut held,
        h.participant,
        Held {
            event_id,
            presence: Vec::new(),
        },
        &mut out,
    )
    .unwrap();
    assert_eq!(out.deleted, [presence]);
    assert!(players.objects().get(presence).is_none());
    assert!(held[&h.participant].presence.is_empty());
}

/// Only a live pursuit holds the release, and never a drag's: no official
/// pursued drag finish was recorded, so a drag keeps its outro-end frame.
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001 (drags excluded, not a scenario row)
#[test]
fn a_drag_and_an_unpursued_racer_keep_their_release_frames() {
    use event_logic::Family;
    assert!(release_waits(Family::TimeTrial, true));
    assert!(release_waits(Family::Sprint, true));
    assert!(!release_waits(Family::TimeTrial, false));
    assert!(!release_waits(Family::Drag, true));
}

/// The racer's event as the world-loop test reads it: the outro sequence,
/// the event's presence logic, the game mode and whether the final states
/// went out.
pub(in crate::net::players) fn race_view(
    listener: &PlayerListener,
    participant: u16,
) -> Option<(Option<u16>, Option<u16>, u16, bool)> {
    let race = listener
        .event_state
        .entries
        .get(&participant)?
        .race
        .as_ref()?;
    Some((
        race.sequence.map(|(_, ghost, _)| ghost),
        race.scene.first().copied(),
        race.game_mode,
        race.awaiting_leave,
    ))
}

/// The client's ready event on the racer's outro.
pub(in crate::net::players) fn outro_ready(listener: &PlayerListener, participant: u16) -> Input {
    let (outro, ..) = race_view(listener, participant).unwrap();
    logic(OUTRO_READY, outro.unwrap())
}

/// The client's completion of the racer's outro.
pub(in crate::net::players) fn outro_completed(
    listener: &PlayerListener,
    participant: u16,
) -> Input {
    let (outro, ..) = race_view(listener, participant).unwrap();
    rpc(&[outro.unwrap(), participant], 0, 1, &[(0, 7)])
}

/// The client's leave of the racer's game mode.
pub(in crate::net::players) fn leave_mode(listener: &PlayerListener, participant: u16) -> Input {
    let (_, _, game_mode, _) = race_view(listener, participant).unwrap();
    rpc(&[game_mode, participant], 0, 0, &[(0, 7)])
}
