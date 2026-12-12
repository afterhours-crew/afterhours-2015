// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A chapter's garage composite video (`gameplay/progression/
//! compositevideomission`) on an ordinary garage load (E1288 research
//! round 4, build01 composite). The mission's StateReporter reports
//! `ParticipantEnteredState` (`0x864a8f04`, emitted by the native reporter
//! callbacks `0x144669880` / `0x14444f560`) of the garage channel's
//! BeginGarageState; while the mission is `Enabled` that selects its
//! sequence (`StateSequenceSelector`, `OverrideSequenceQueue`). The mission
//! has no once-only latch, so every BeginGarageState Enter while enabled
//! selects again. A selected load holds Composite State for the sequence
//! (career intro instance: Composite enter 1,135,226 ms, held 112.4 s, left
//! after the host stop and client acknowledgement) instead of passing it in
//! one frame (E1026, two unselected loads).
use super::*;

impl Lifecycle {
    /// The owner's committed-state gate for `participant` (build01: the
    /// FMV invitation read and `BuildFMV02` active). Read at the next
    /// BeginGarageState Enter; a load already selected keeps its selection.
    /// `true` is the owner's first chapter ([`Self::set_composite_chapter`]).
    pub fn set_composite_enabled(&mut self, participant: u16, enabled: bool) {
        self.set_composite_chapter(participant, enabled.then_some(0));
    }
    /// The owner's committed-state gate for `participant` with the index of
    /// the chapter whose composite is enabled (build01 field 150, build02
    /// field 169 of the installed build; #409 round 37). Read at the next
    /// BeginGarageState Enter; a load already selected keeps its chapter.
    pub fn set_composite_chapter(&mut self, participant: u16, chapter: Option<usize>) {
        match chapter {
            Some(chapter) => {
                self.composite_enabled.insert(participant, chapter);
            }
            None => {
                self.composite_enabled.remove(&participant);
            }
        }
    }
    /// At an ordinary BeginGarageState Enter the enabled chapter's composite
    /// is selected exactly when one is enabled; any other garage load
    /// selects nothing.
    pub(super) fn select_composite(&mut self, participant: u16, ordinary: bool) {
        match self.composite_enabled.get(&participant) {
            Some(&chapter) if ordinary => {
                self.composite_selected.insert(participant, chapter);
            }
            _ => {
                self.composite_selected.remove(&participant);
            }
        }
    }
    /// Whether the participant's current garage load selected the composite.
    pub fn composite_selected(&self, participant: u16) -> bool {
        self.composite_selected.contains_key(&participant)
    }
    /// The chapter index the participant's current garage load selected at
    /// its BeginGarageState Enter, kept until the composite completes.
    pub fn selected_composite(&self, participant: u16) -> Option<usize> {
        self.composite_selected.get(&participant).copied()
    }
    /// The owner completed the garage waiting sequence of a selected load and
    /// starts the composite sequence on `composite` (Composite State): leave
    /// LoadingGarage, enter Composite State and hold it.
    pub fn garage_composite_ready(&mut self, participant: u16, composite: Endpoint) -> Outcome {
        let Some(b) = self.bindings else {
            return Outcome::Unsupported;
        };
        if composite != b.composite {
            return Outcome::Unsupported;
        }
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::LoadingGarage)
                if self.composite_selected.contains_key(&participant) =>
            {
                let entry = self.entries.get(&participant).copied().unwrap_or_default();
                if entry.pending_videos != 0 || entry.pending_item_updates {
                    *stage = Stage::EntryBlocked;
                    return Outcome::Unsupported;
                }
                *stage = Stage::GarageComposite;
                self.membership
                    .path(participant, &[b.loading_garage, b.composite]);
                Outcome::Advanced(
                    [(b.loading_garage, Call::Leave), (b.composite, Call::Enter)]
                        .into_iter()
                        .map(|(endpoint, call)| Notification {
                            endpoint,
                            participant,
                            call,
                        })
                        .collect(),
                )
            }
            Some(Stage::GarageComposite) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
    /// The owner validated the native completion of the composite sequence:
    /// leave Composite State, pass the initial teleport and enter
    /// customization, as an unselected load does in one frame.
    pub fn garage_composite_complete(&mut self, participant: u16) -> Outcome {
        let Some(b) = self.bindings else {
            return Outcome::Unsupported;
        };
        match self.stages.get_mut(&participant) {
            Some(stage @ Stage::GarageComposite) => {
                *stage = Stage::Customization;
                self.composite_selected.remove(&participant);
                self.membership.path(
                    participant,
                    &[b.composite, b.initial_teleport, b.customization],
                );
                Outcome::Advanced(
                    [
                        (b.composite, Call::Leave),
                        (b.initial_teleport, Call::Enter),
                        (b.initial_teleport, Call::Leave),
                        (b.customization, Call::Enter),
                    ]
                    .into_iter()
                    .map(|(endpoint, call)| Notification {
                        endpoint,
                        participant,
                        call,
                    })
                    .collect(),
                )
            }
            Some(Stage::Customization) => Outcome::Repeated,
            _ => Outcome::Unsupported,
        }
    }
}
