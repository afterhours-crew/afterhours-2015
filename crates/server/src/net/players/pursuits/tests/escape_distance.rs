// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The escape update's near-cop distance (#409 blocker 1b, lane copdist):
//! the host measures each chasing cop's car against the racer's car every
//! frame (`pursuit::host`, escape step 4, TRACED 0x14466c3e0). These tests
//! drive both cars through the server's own pose sources (the racer's
//! chassis reports through the AI focus, the cop's AI reports through the
//! traffic population's refresh) during a race, across its finish and
//! outro and after the return to free roam, and check that the distance
//! the host uses moves with the cars.
//!
//! Positive controls: a cop that follows 100 m behind keeps the hidden time
//! full (PUR-ESC-010); a cop that follows 400 m behind lets it run down
//! (PUR-ESC-012). The suspect case: the racer drives away from a cop whose
//! client stops reporting it (its last pose stands), so only the racer's
//! pose moves. A racer whose free-roam presentation is suspended (a crash
//! recovery before the world activation presents the driver again, as in
//! #409 round 37 join4) still drives its world car, and the pursuit
//! measures that car. The race and the times are CONSTRUCTED
//! (`solo_race_with_finish`).

use super::*;
use crate::net::players::events::Input;
use crate::net::players::events::tests::{
    leave_mode, outro_completed, outro_ready, race_view, solo_race_with_finish,
};
use nfs_world::replication::vehicle::{SparseVector, Vector};

/// The pursuit's creation (a sighting and a CopSmash).
const CREATED: u64 = 3_500;
/// The allowed time (5.0 s) has run out from here on.
const ALLOWED_OUT: u64 = 8_600;
/// The race's last checkpoint, its finish, the outro's ready and end, and
/// the client's leave of the mode (free roam from then on).
const CHECKPOINT: u64 = 15_000;
const FINISH: u64 = 16_000;
const OUTRO_READY: u64 = 17_000;
const OUTRO_END: u64 = 17_100;
const LEFT: u64 = 17_400;
/// The racer's speed along +x (m/s).
const SPEED: f32 = 30.0;

/// Where the cop's car is reported, if its client reports it at `t`.
#[derive(Clone, Copy)]
enum Cop {
    /// Reported every tick this far behind the racer.
    Behind(f32),
    /// Reported 100 m behind until `t`, then this far behind.
    Then(u64, f32),
    /// Reported 100 m behind until `t`; its client then stops reporting
    /// the car, whose last pose stands.
    SilentFrom(u64),
    /// Reported 100 m behind until `t`, then stopped at that pose and
    /// still reported every tick.
    StopsAt(u64),
}

/// The racer's car: driving along +x, or in a crash and its recovery.
#[derive(Clone, Copy)]
struct Racer {
    /// `(crash, recovered, presented)`: the car crashes at `crash` (standing
    /// still), recovers at `recovered` relocated 400 m ahead of the cop and
    /// drives on, and the world activation presents the driver again at
    /// `presented`.
    crash: Option<(u64, u64, u64)>,
}

struct Run {
    listener: PlayerListener,
    racer: u16,
    car: u16,
    cop: u16,
    cop_at: [f32; 3],
    racer_at: [f32; 3],
}

impl Run {
    fn new() -> (Self, [Input; 2]) {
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
        // The racer drives its world car in free roam, presented, so the
        // pursuit reads it through the AI focus (not a test focus).
        assert!(listener.pursuit.focus.is_none());
        crate::net::players::events::tests::enter_free_roam(&mut listener, racer);
        assert_eq!(
            listener.participants.stage(racer),
            Some(nfs_world::participants::Stage::FreeRoam)
        );
        listener.free_roam_presented.insert(racer);
        let car = listener
            .world_cars
            .iter()
            .find(|(_, (owner, ready))| *owner == racer && *ready)
            .map(|(&car, _)| car)
            .expect("the racer's world car");
        let run = Self {
            listener,
            racer,
            car,
            cop,
            cop_at: [0.; 3],
            racer_at: [0.; 3],
        };
        (run, finish)
    }

    /// The racer's car pose as its client reports it.
    fn report_racer(&mut self, at: [f32; 3], velocity: [f32; 3]) {
        let persona = self.listener.persona;
        let mut physics = self
            .listener
            .players
            .vehicle_physics(HOST_SELECTOR as u8, persona, self.car)
            .unwrap();
        physics.position = Vector::from_position(at, [0.; 3], 7).unwrap();
        physics.velocity = SparseVector::from_vector(velocity, 5).unwrap();
        physics.identity_words[2] = physics.identity_words[2].wrapping_add(1);
        self.listener
            .players
            .set_vehicle_physics(HOST_SELECTOR as u8, persona, self.car, physics)
            .unwrap();
        self.racer_at = at;
    }

    /// A new client report of the cop's car (the population's refresh
    /// takes it once, `Population::refresh_motions`).
    fn report_cop(&mut self, at: [f32; 3]) {
        let persona = self.listener.persona;
        let key = self
            .listener
            .traffic_population
            .as_ref()
            .unwrap()
            .cop_key(self.cop)
            .unwrap();
        let mut physics = self
            .listener
            .players
            .ai_vehicle_physics(HOST_SELECTOR as u8, persona, key)
            .unwrap();
        physics.position = Vector::from_position(at, [0.; 3], 7).unwrap();
        physics.velocity = SparseVector::from_vector([SPEED, 0., 0.], 5).unwrap();
        physics.identity_words[2] = physics.identity_words[2].wrapping_add(1);
        self.listener
            .players
            .set_ai_vehicle_physics(HOST_SELECTOR as u8, persona, key, physics)
            .unwrap();
        self.cop_at = at;
    }

    /// The cop's car as the pursuit reads it.
    fn cop_pose(&self) -> [f32; 3] {
        self.listener
            .traffic_population
            .as_ref()
            .unwrap()
            .cop_motions()
            .into_iter()
            .find(|(cop, ..)| *cop == self.cop)
            .map(|(_, at, _)| at)
            .expect("the cop keeps its car")
    }

    fn session(&self) -> &Session {
        session(&self.listener)
    }

    /// Drive the race, its finish and outro and free roam to `until`;
    /// returns the time of the first tick in cooldown and the hidden time
    /// after each tick.
    fn drive(mut self, finish: [Input; 2], cop: Cop, racer: Racer, until: u64) -> Outcome {
        let [checkpoint, line] = finish;
        let (mut checkpoint, mut line) = (Some(checkpoint), Some(line));
        let mut cooldown = None;
        let mut hidden = Vec::new();
        let mut far = None;
        // The racer's x: driving from 0 at the creation, standing in a
        // crash, relocated 400 m ahead of the cop at the recovery.
        let mut x = 0.0f32;
        let mut last = CREATED;
        for t in (CREATED..=until).step_by(50) {
            let dt = (t - last) as f32 / 1000.0;
            last = t;
            let (crashing, relocate) = match racer.crash {
                Some((crash, recovered, _)) if (crash..recovered).contains(&t) => (true, false),
                Some((_, recovered, _)) if t == recovered => (false, true),
                _ => (false, false),
            };
            if let Some((crash, recovered, presented)) = racer.crash {
                let participants = &mut self.listener.participants;
                if t == crash {
                    participants.crashed(self.racer).unwrap();
                    // The activation pass retires the presentation while
                    // the car crashes (`advance_world_activation`).
                    self.listener.free_roam_presented.remove(&self.racer);
                }
                if t == recovered {
                    participants.recovered(self.racer).unwrap();
                }
                if t == presented {
                    self.listener.free_roam_presented.insert(self.racer);
                }
            }
            if relocate {
                x = self.cop_at[0] + 400.0;
            } else if !crashing {
                x += SPEED * dt;
            }
            let velocity = if crashing { [0.; 3] } else { [SPEED, 0., 0.] };
            self.report_racer([x, 0., 0.], velocity);
            match cop {
                Cop::Behind(d) => self.report_cop([x - d, 0., 0.]),
                Cop::Then(from, d) => {
                    self.report_cop([x - if t < from { 100.0 } else { d }, 0., 0.]);
                }
                Cop::SilentFrom(from) if t < from => self.report_cop([x - 100.0, 0., 0.]),
                Cop::SilentFrom(_) => {}
                Cop::StopsAt(from) if t < from => self.report_cop([x - 100.0, 0., 0.]),
                Cop::StopsAt(_) => {
                    let at = self.cop_at;
                    self.report_cop(at);
                }
            }
            let input = match t {
                CHECKPOINT => checkpoint.take(),
                FINISH => line.take(),
                OUTRO_READY => Some(outro_ready(&self.listener, self.racer)),
                OUTRO_END => Some(outro_completed(&self.listener, self.racer)),
                LEFT => {
                    // The race finished and its outro ended: the final
                    // states went out and the client leaves the mode.
                    assert!(race_view(&self.listener, self.racer).unwrap().3);
                    Some(leave_mode(&self.listener, self.racer))
                }
                _ => None,
            };
            if t == CREATED {
                trigger(&mut self.listener, t, self.cop, self.racer);
            }
            if t == CREATED + 50 {
                // The cop reports seeing the racer (TargetVisibility
                // method 2) and keeps seeing it.
                self.listener.pursuit.inputs.push((
                    t,
                    Claim::Input(ClientInput::Visibility {
                        method: 2,
                        participant: self.cop,
                    }),
                ));
            }
            self.listener.event_state.inputs.extend(input);
            self.listener.advance_events(t).unwrap();
            self.listener.advance_pursuit(t).unwrap();
            self.listener.outbound.sections.clear();
            self.listener.outbound.entries.clear();
            self.listener.outbound.rpcs.clear();
            // The distance the cars are apart (the pursuit's own inputs).
            let cop_at = self.cop_pose();
            let d = distance(cop_at, self.racer_at);
            if d >= 250.0 && far.is_none() && t >= ALLOWED_OUT {
                far = Some(t);
            }
            if t > CREATED {
                assert!(
                    self.session().host().seeing().contains(&self.cop),
                    "the cop sees the racer at {t}"
                );
                hidden.push((t, self.session().host().hidden()));
            }
            if cooldown.is_none() && self.session().state() == crate::pursuit::State::Cooldown {
                cooldown = Some(t);
                break;
            }
        }
        Outcome {
            cooldown,
            hidden,
            far,
            left: race_view(&self.listener, self.racer).is_none(),
        }
    }
}

struct Outcome {
    cooldown: Option<u64>,
    hidden: Vec<(u64, f32)>,
    /// The first tick (after the allowed time) at which the cars were at
    /// least 250 m apart.
    far: Option<u64>,
    /// The racer has left the race's mode (free roam).
    left: bool,
}

impl Outcome {
    /// The cooldown came the hidden time (4.0 s) after the cars were 250 m
    /// apart: the hidden time is full in the last tick before and runs
    /// down from the first walk after it.
    fn cooldown_after_far(&self) {
        let far = self.far.expect("the cars got 250 m apart");
        let cooldown = self.cooldown.expect("the racer escaped into cooldown");
        assert!(
            (far - 50 + 3_950..=far + 4_100).contains(&cooldown),
            "cooldown at {cooldown}, the cars 250 m apart at {far}"
        );
        // Full until the cars were apart.
        for &(t, hidden) in &self.hidden {
            if t < far {
                assert_eq!(hidden, 4.0, "hidden time at {t}");
            }
        }
    }
}

/// A cop that follows 100 m behind keeps the hidden time full through the
/// race, its finish and outro and free roam.
// Spec: PUR-ESC-010
#[test]
fn a_cop_following_within_250_m_keeps_the_hidden_time_full_across_the_finish() {
    let (run, finish) = Run::new();
    let out = run.drive(finish, Cop::Behind(100.0), Racer { crash: None }, 26_000);
    assert_eq!(out.cooldown, None);
    assert!(out.left, "the race finished and the racer is in free roam");
    assert!(out.far.is_none());
    assert!(out.hidden.iter().all(|&(_, h)| h == 4.0));
    assert!(out.hidden.last().unwrap().0 >= 26_000);
}

/// A cop that falls back to 400 m behind, still seeing the racer, lets the
/// hidden time run down: during the race, at the finish, in free roam.
// Spec: PUR-ESC-012
#[test]
fn a_seeing_cop_400_m_behind_lets_the_hidden_time_run_down_on_either_side_of_the_finish() {
    for from in [10_000, FINISH, 19_000] {
        let (run, finish) = Run::new();
        let out = run.drive(
            finish,
            Cop::Then(from, 400.0),
            Racer { crash: None },
            30_000,
        );
        assert_eq!(out.far, Some(from), "apart from {from}");
        out.cooldown_after_far();
    }
}

/// The suspect case: the cop's client stops reporting its car (its last
/// pose 100 m behind the racer stands) and the racer drives on at 30 m/s.
/// The distance grows with the racer's reports alone: the cars are 250 m
/// apart 5 s later and the cooldown follows the hidden time after that,
/// during the race, across the finish and the outro, and in free roam.
// Spec: PUR-ESC-012
#[test]
fn a_cop_pose_that_stops_updating_does_not_freeze_the_distance_while_the_racer_drives_away() {
    for from in [10_000, 14_000, FINISH, 19_000] {
        let (run, finish) = Run::new();
        let out = run.drive(finish, Cop::SilentFrom(from), Racer { crash: None }, 34_000);
        let far = out.far.expect("apart");
        assert!(
            (from + 4_950..=from + 5_050).contains(&far),
            "250 m apart at {far} after the cop's last report at {from}"
        );
        out.cooldown_after_far();
    }
}

/// The same with the cop's client still reporting a cop that has stopped.
// Spec: PUR-ESC-012
#[test]
fn a_stopped_cop_does_not_hold_a_racer_who_drives_away_on_either_side_of_the_finish() {
    for from in [10_000, FINISH, 19_000] {
        let (run, finish) = Run::new();
        let out = run.drive(finish, Cop::StopsAt(from), Racer { crash: None }, 34_000);
        let far = out.far.expect("apart");
        assert!((from + 4_950..=from + 5_050).contains(&far), "{far} {from}");
        out.cooldown_after_far();
    }
}

/// A crash recovery before the world activation presents the driver again
/// (#409 round 37 join4: a full pass ran in between). The racer is
/// relocated 400 m ahead of a stopped cop that still sees it and drives on;
/// the pursuit measures the car it drives, so the hidden time runs down
/// from the recovery, not from the presentation 6 s later.
// Spec: PUR-ESC-012
#[test]
fn a_racer_awaiting_its_free_roam_presentation_is_measured_by_the_car_it_drives() {
    let (run, finish) = Run::new();
    let (crash, recovered, presented) = (19_000, 20_000, 26_000);
    let out = run.drive(
        finish,
        Cop::StopsAt(crash),
        Racer {
            crash: Some((crash, recovered, presented)),
        },
        34_000,
    );
    assert!(out.left);
    assert_eq!(out.far, Some(recovered));
    out.cooldown_after_far();
    assert!(out.cooldown.unwrap() < presented);
}
