// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A narrative location's video mission inside the participant's free-roam
//! lifecycle (`gameplay/progression/narrativelocationtriggerblueprint`).
//! Official Manu Easy, both Diner cycles: the accept frame leaves Alive
//! (`s1 m1` on the participant state machine, 113.982 s r5578, 380.800 s
//! r18892) before the world deactivation; the frame that leaves OutroState
//! enters Alive again (`s56 m1`, `s1 m0`, 125.181 s r6131, 461.183 s
//! r22785) before the world activation. The intro, video and outro states
//! between them belong to the caller's movie owner (`crate::fmv`).
use super::{intro::Bindings, *};

impl Lifecycle {
    fn narrative_alive(&self) -> Option<Bindings> {
        self.intro
    }
    /// The owner validated an accepted narrative prompt whose mission is
    /// enabled: leave Alive; the intro state follows from the movie owner.
    /// Only a participant driving in free roam can accept.
    pub fn narrative_movie_begin(&mut self, participant: u16, intro: Endpoint) -> Outcome {
        let Some(i) = self.narrative_alive() else {
            return Outcome::Unsupported;
        };
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::FreeRoam) => {
                *stage = Stage::NarrativeMovie;
                self.membership.path(participant, &[i.alive, intro]);
                Outcome::Advanced(vec![Notification {
                    endpoint: i.alive,
                    participant,
                    call: Call::Leave,
                }])
            }
            Some(Stage::NarrativeMovie) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
    /// Only the owned outro completion releases the participant to Alive.
    pub fn narrative_movie_complete(&mut self, participant: u16, outro: Endpoint) -> Outcome {
        let Some(i) = self.narrative_alive() else {
            return Outcome::Unsupported;
        };
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::NarrativeMovie) => {
                *stage = Stage::FreeRoam;
                self.membership.path(participant, &[outro, i.alive]);
                Outcome::Advanced(vec![Notification {
                    endpoint: i.alive,
                    participant,
                    call: Call::Enter,
                }])
            }
            Some(Stage::FreeRoam) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
    /// Participants whose narrative video mission holds them.
    pub fn in_narrative_movie(&self, participant: u16) -> bool {
        self.stages.get(&participant) == Some(&Stage::NarrativeMovie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_protocol::world::rpc::Serial;

    fn endpoint(selector: u16) -> Endpoint {
        Endpoint {
            scene: 4,
            selector,
            serial: Serial::new(12).unwrap(),
        }
    }
    fn ready() -> Lifecycle {
        let mut model = super::super::tests::ready();
        model.intro = Some(Bindings {
            parameters: endpoint(3),
            spawning: endpoint(2),
            teleport: endpoint(76),
            check_player: endpoint(82),
            render_wait: endpoint(77),
            render_ready: endpoint(80),
            opening: endpoint(78),
            alive: endpoint(1),
            pending_items: endpoint(93),
            relocating: endpoint(84),
        });
        model.stages.insert(8, Stage::FreeRoam);
        model.stages.insert(9, Stage::Customization);
        model
    }
    fn calls(outcome: Outcome) -> Vec<(u16, u32)> {
        let Outcome::Advanced(chain) = outcome else {
            panic!("{outcome:?}");
        };
        chain
            .into_iter()
            .map(|n| (n.endpoint.selector, n.call.method()))
            .collect()
    }

    #[test]
    fn a_narrative_movie_leaves_and_reenters_alive_around_its_states() {
        let mut model = ready();
        // Manu 113.982 s: s1 m1 (Alive leave) in the accept frame.
        assert_eq!(
            calls(model.narrative_movie_begin(8, endpoint(54))),
            [(1, 1)]
        );
        assert!(model.in_narrative_movie(8));
        assert_eq!(model.stage(8), Some(Stage::NarrativeMovie));
        assert!(!model.in_free_roam().contains(&8));
        assert_eq!(
            model.narrative_movie_begin(8, endpoint(54)),
            Outcome::Repeated
        );
        // Manu 125.181 s: s56 m1 then s1 m0 (Alive enter).
        assert_eq!(
            calls(model.narrative_movie_complete(8, endpoint(56))),
            [(1, 0)]
        );
        assert_eq!(model.stage(8), Some(Stage::FreeRoam));
        assert!(model.in_free_roam().contains(&8));
        assert_eq!(
            model.narrative_movie_complete(8, endpoint(56)),
            Outcome::Repeated
        );
    }

    #[test]
    fn only_a_free_roaming_participant_accepts_and_only_its_movie_releases() {
        let mut model = ready();
        assert_eq!(
            model.narrative_movie_begin(9, endpoint(54)),
            Outcome::Unsupported
        );
        assert_eq!(
            model.narrative_movie_complete(8, endpoint(56)),
            Outcome::Repeated
        );
        assert_eq!(
            model.narrative_movie_complete(9, endpoint(56)),
            Outcome::Unsupported
        );
        assert_eq!(
            model.narrative_movie_begin(7, endpoint(54)),
            Outcome::Unsupported
        );
        let mut unbound = ready();
        unbound.intro = None;
        assert_eq!(
            unbound.narrative_movie_begin(8, endpoint(54)),
            Outcome::Unsupported
        );
        assert_eq!(unbound.stage(8), Some(Stage::FreeRoam));
    }
}
