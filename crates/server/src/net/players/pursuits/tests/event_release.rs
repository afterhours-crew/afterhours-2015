// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A racer whose event ends while its pursuit is live is released in the
//! world tick of the pursuit's end row: the row that deletes the racer's
//! `illegalactivityplb` also creates its `participantincooldownlogic` and
//! deletes the event's `participantingamemodelogic`.
//!
//! Proposal: `specs/proposals/event-pursuit-instance-game-mode.md`
//! PUR-REL-001 (not approved). OBSERVED, official mro-easy row 158855
//! (3053.381 s: creates cooldown 7434, deletes presence 6767 and plb 7309,
//! time trial 020 won 12.1 s earlier) and outlaw-medium-long rows 11200,
//! 25508, 43117, 100311, 130656 and 147551. The event's own frames, with a
//! test hold for the pursuit, are `events::tests::release`. Here the
//! pursuit is real (`trigger`, `unseen`) and the race is constructed
//! (`solo_race_with_finish`); the times are CONSTRUCTED.

use super::*;
use crate::net::players::events::tests::{
    leave_mode, outro_completed, outro_ready, race_view, solo_race_with_finish,
};

fn alive(listener: &PlayerListener) -> BTreeSet<u16> {
    (0..=u16::MAX)
        .filter(|&g| listener.players.objects().get(g).is_some())
        .collect()
}

fn live_plb(listener: &PlayerListener) -> Option<u16> {
    listener
        .pursuit
        .session
        .as_ref()
        .and_then(|(_, live, _)| live.ids.get(&Ghost::IllegalActivity).copied())
}

fn cooldowns(listener: &PlayerListener) -> BTreeSet<u16> {
    listener.event_state.cooldown_ghosts().collect()
}

/// A racer finishes its event with a pursuit of it live (triggered at
/// 3.5 s; the outro ends at 8.1 s and the client leaves the mode at 8.4 s),
/// then escapes. Nothing of the release goes before the end row; in the
/// world-loop tick whose pursuit pass deletes the plb, that end row also
/// creates the cooldown and deletes the presence logic, in one queued item
/// (one host frame, as official mro-easy row 158855).
// Proposal: event-pursuit-instance-game-mode.md PUR-REL-001
#[test]
fn the_world_loop_releases_a_pursued_finisher_in_the_tick_of_the_plb_deletion() {
    use crate::traffic_content::population::tests::{add_cop_scenes, fill};

    let (mut listener, racer, finish) = solo_race_with_finish();
    let (police, content, ..) = hosted(0);
    add_cop_scenes(&mut listener.players);
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    let mut traffic = police.traffic_population.unwrap();
    let cop = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        listener.persona,
        1,
    )[0]
    .participant;
    listener.progression = police.progression;
    listener.pursuit.fine_clock = Some((scene, police.pursuit.fine_clock.unwrap().1));
    listener.traffic_population = Some(traffic);
    let (_, presence, _, _) = race_view(&listener, racer).unwrap();
    let presence = presence.expect("the event's presence logic");
    let [checkpoint, line] = finish;
    let (mut checkpoint, mut line) = (Some(checkpoint), Some(line));
    trigger(&mut listener, 3_500, cop, racer);
    let mut code3 = None;
    for t in (3_500..=120_000).step_by(50) {
        let input = match t {
            6_000 => checkpoint.take(),
            7_000 => line.take(),
            8_000 => Some(outro_ready(&listener, racer)),
            8_100 => Some(outro_completed(&listener, racer)),
            8_400 => {
                assert!(race_view(&listener, racer).unwrap().3, "the final states");
                Some(leave_mode(&listener, racer))
            }
            _ => None,
        };
        if t == 29_500 {
            unseen(&mut listener, t, cop);
        }
        listener.event_state.inputs.extend(input);
        listener.advance_events(t).unwrap();
        listener.advance_pursuit(t).unwrap();
        listener.outbound.sections.clear();
        listener.outbound.entries.clear();
        listener.outbound.rpcs.clear();
        if t == 8_100 {
            assert!(
                listener.event_state.holds_release(racer),
                "the outro's end holds the release for the live pursuit"
            );
        }
        if t >= 8_100 {
            assert!(cooldowns(&listener).is_empty(), "no cooldown at {t}");
            assert!(
                listener.players.objects().get(presence).is_some(),
                "presence kept at {t}"
            );
        }
        if let Some((s, ..)) = &listener.pursuit.session
            && s.pursuit().result().is_some()
        {
            assert_eq!(
                s.pursuit().result().unwrap().outcome,
                crate::pursuit::Outcome::Evaded
            );
            code3 = Some(t);
            break;
        }
    }
    let code3 = code3.expect("the racer escapes");
    assert!(
        race_view(&listener, racer).is_none(),
        "the mode left at 8.4 s"
    );
    let plb = live_plb(&listener).expect("the pursuit's plb lives until its end row");

    // From the code 3 on, the world loop itself, one tick at a time.
    listener.world_tick = Some(code3);
    let (mut host, mut clock) = crate::net::players::test_wire::session_with_world(&listener);
    let mut timing = crate::net::loop_timing::Timing::new(
        std::time::Duration::from_millis(50),
        std::time::Instant::now(),
    );
    let mut released = None;
    for t in (code3 + 50..=code3 + 6_000).step_by(50) {
        let before = alive(&listener);
        assert!(
            crate::net::world_ticks(&mut listener, &mut host, &mut timing, t, 1).is_ok(),
            "the world loop's tick runs"
        );
        assert_eq!(listener.world_tick, Some(t), "exactly one tick ran");
        clock += 50;
        host.poll(clock);
        let after = alive(&listener);
        if !after.contains(&plb) {
            assert!(before.contains(&plb));
            let created: Vec<u16> = cooldowns(&listener)
                .into_iter()
                .filter(|g| !before.contains(g))
                .collect();
            assert_eq!(created.len(), 1, "one cooldown in the end row's tick");
            assert!(after.contains(&created[0]));
            assert!(
                !after.contains(&presence),
                "the presence logic goes in the end row's tick"
            );
            assert!(!listener.event_state.holds_release(racer));
            // All three in this tick's own output, still in the listener.
            let queued: BTreeSet<u16> = listener
                .outbound
                .sections
                .iter()
                .chain(listener.outbound.entries.iter().map(|(s, _)| s))
                .flat_map(|s| s.deleted.iter().copied())
                .collect();
            assert!(queued.contains(&plb) && queued.contains(&presence));
            assert!(
                listener
                    .outbound
                    .sections
                    .iter()
                    .chain(listener.outbound.entries.iter().map(|(s, _)| s))
                    .any(|s| s
                        .records
                        .iter()
                        .any(|r| r.id == created[0] && r.initial.is_some())),
                "the cooldown's creation in the tick's output"
            );
            // Each queued section or entry is one host frame: the three
            // changes share one (the official one-row form).
            let rows: Vec<&Section> = listener
                .outbound
                .sections
                .iter()
                .chain(listener.outbound.entries.iter().map(|(s, _)| s))
                .filter(|s| {
                    s.deleted.contains(&plb)
                        || s.deleted.contains(&presence)
                        || s.records.iter().any(|r| r.id == created[0])
                })
                .collect();
            assert_eq!(rows.len(), 1, "one host frame for the release: {rows:?}");
            assert!(
                rows[0].deleted.contains(&plb)
                    && rows[0].deleted.contains(&presence)
                    && rows[0]
                        .records
                        .iter()
                        .any(|r| r.id == created[0] && r.initial.is_some()),
                "the cooldown, the presence and the plb in that frame"
            );
            // The presence logic is the event's ghost: a late client call
            // on it is not the pursuit lane's to drop.
            assert!(listener.pursuit.deleted.contains(&plb));
            assert!(!listener.pursuit.deleted.contains(&presence));
            released = Some(t);
            break;
        }
        assert!(after.contains(&presence), "presence kept at {t}");
        assert!(cooldowns(&listener).is_empty(), "no cooldown at {t}");
    }
    let released = released.expect("the end row deletes the plb");
    assert!(released > code3 + 3_000, "the end row follows the code 3");
}
