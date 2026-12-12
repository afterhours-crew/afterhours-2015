// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Native garage composite ownership. Sequence completion and the later story
//! acknowledgement are distinct gates; neither one directly mutates storage.
use crate::sequence_content::authored::{Authored, Instances};
use nfs_content::{
    assets::AssetIndex,
    prologue::{composite, sequences},
};
use nfs_world::{
    logic::Message,
    replication::{Error, Initial, Record, entity, entity::creation::Asset, players::Players},
    sequences::{Completed, Owner, Stop},
};

mod prepared;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "prepared::Source", into = "prepared::Source")]
pub struct Content {
    pub data: composite::Composite,
    sequence: Authored,
    parent: Asset,
    fallback_seconds: f64,
}
impl Content {
    #[cfg(test)]
    pub(crate) fn for_test(data: composite::Composite, sequence: Authored, parent: Asset) -> Self {
        Self {
            data,
            sequence,
            parent,
            fallback_seconds: 300.,
        }
    }
    pub fn prepare(
        index: &mut AssetIndex,
        parent: Asset,
        capability: &str,
    ) -> Result<Self, nfs_content::Error> {
        Self::prepare_in(index, parent, capability, composite::Root::Intro)
    }
    /// A composite mission of `capability` under the participant-logic root
    /// `owner`, whose ghost asset is `parent` (the prologue: the intro root;
    /// build01: the main progression root, E1288 research round 4).
    pub fn prepare_in(
        index: &mut AssetIndex,
        parent: Asset,
        capability: &str,
        owner: composite::Root,
    ) -> Result<Self, nfs_content::Error> {
        let data = composite::extract_in(index, capability, owner)?;
        let signals = sequences::direct_stop_signals(index, &data.sequence.blueprint)?;
        if signals.is_empty() {
            return Err(nfs_content::Error::Content(
                "composite stop signal missing".into(),
            ));
        }
        let fallback_seconds = sequences::timing::extract(index, &data.sequence.blueprint)?
            .filter(|s| s.is_finite() && *s > 0. && *s <= 600.)
            .ok_or_else(|| nfs_content::Error::Content("composite fallback timer".into()))?;
        let sequence = Authored::new(
            sequences::extract_referenced(
                index,
                &data.sequence.blueprint,
                &data.sequence.reference,
            )?,
            parent,
            signals,
        )
        .map_err(|e| nfs_content::Error::Content(format!("composite sequence: {e:?}")))?;
        Ok(Self {
            data,
            sequence,
            parent,
            fallback_seconds,
        })
    }
    /// Whether `ghost` is a root entity of the participant-logic asset the
    /// completion signal addresses.
    pub fn is_parent(&self, players: &Players, ghost: u16) -> bool {
        matches!(players.objects().get(ghost).map(|o| &o.initial),
            Some(Initial::Entity { prefix, fields }) if prefix.asset == self.parent
                && matches!(fields.first(), Some(entity::Initial::Root { .. })))
    }
}
#[derive(Clone, Debug)]
pub struct Active {
    definition: composite::Composite,
    owner: Owner,
    parent: u16,
    parent_asset: Asset,
    sequence: Instances,
    seconds: f64,
    deadline: Option<f64>,
    finished: bool,
    queued: bool,
    completion_seen: bool,
}
impl Active {
    pub fn owner(&self) -> Owner {
        self.owner
    }
    pub fn ghost(&self) -> u16 {
        self.sequence
            .ghost(self.owner.participant)
            .expect("started composite")
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    pub fn start(
        content: &Content,
        players: &mut Players,
        owner: Owner,
        seconds: f64,
    ) -> Result<(Self, Record), Error> {
        if !seconds.is_finite() || seconds < 0. || !(seconds + content.fallback_seconds).is_finite()
        {
            return Err(Error::Shape);
        }
        let parents = players.objects().iter().filter_map(|(id, o)| match &o.initial {
            Initial::Entity { prefix, fields } if prefix.asset == content.parent && matches!(fields.first(), Some(entity::Initial::Root { reference, .. }) if *reference == owner.participant) => Some(id),
            _ => None,
        }).collect::<Vec<_>>();
        let [parent] = parents.as_slice() else {
            return Err(Error::UnknownObject);
        };
        let mut sequence = Instances::default();
        let record = sequence
            .start(&content.sequence, players, owner)?
            .ok_or(Error::Shape)?;
        Ok((
            Self {
                definition: content.data.clone(),
                owner,
                parent: *parent,
                parent_asset: content.parent,
                sequence,
                seconds,
                deadline: Some(seconds + content.fallback_seconds),
                finished: false,
                queued: false,
                completion_seen: false,
            },
            record,
        ))
    }
    /// Whether this composite was started from `content` (its chapter's
    /// definition, kept from the start through completion).
    pub fn is_of(&self, content: &Content) -> bool {
        self.definition == content.data
    }
    fn validate(&self, content: &Content) -> Result<(), Error> {
        if self.definition != content.data {
            return Err(Error::Shape);
        }
        Ok(())
    }
    pub fn signal(
        &mut self,
        content: &Content,
        players: &Players,
        message: &Message,
    ) -> Result<Option<Stop>, Error> {
        self.validate(content)?;
        let stop = self
            .sequence
            .signal(&content.sequence, players, self.owner, message)?;
        if stop.is_some() {
            self.deadline = None;
        }
        Ok(stop)
    }
    pub fn advance(
        &mut self,
        content: &Content,
        players: &Players,
        seconds: f64,
    ) -> Result<Option<Stop>, Error> {
        self.validate(content)?;
        if !seconds.is_finite() || seconds < self.seconds {
            return Err(Error::Shape);
        }
        let stop = if self.deadline.is_some_and(|d| seconds >= d) {
            let stop = self.sequence.stop(&content.sequence, players, self.owner)?;
            self.deadline = None;
            stop
        } else {
            None
        };
        self.seconds = seconds;
        Ok(stop)
    }
    pub fn completed(
        &mut self,
        players: &mut Players,
        call: Completed,
    ) -> Result<Option<u16>, Error> {
        let deleted = self.sequence.complete(players, self.owner, call)?;
        if deleted.is_some() {
            self.finished = true;
            self.deadline = None;
        }
        Ok(deleted)
    }
    /// Claim only the exact owned capability signal after native sequence ACK.
    /// Stage this owner with the durable request and its bounded output queue.
    pub fn completion(
        &mut self,
        players: &Players,
        message: &Message,
    ) -> Result<Option<u64>, Error> {
        if !self.observe_completion(players, message)? {
            return Ok(None);
        }
        Ok(self.pending_completion())
    }
    /// Keep a valid signal across ordering differences within a received frame;
    /// native sequence completion still gates the durable claim.
    pub fn observe_completion(
        &mut self,
        players: &Players,
        message: &Message,
    ) -> Result<bool, Error> {
        let Message::Reached {
            target,
            event,
            player,
        } = message
        else {
            return Ok(false);
        };
        let signal = self.definition.completion;
        if target.ghost != self.parent
            || target.entity != signal.entity
            || *event != signal.event
            || players.local_slot(
                self.owner.connection,
                self.owner.persona,
                self.owner.participant,
            ) != Some(*player)
        {
            return Ok(false);
        }
        if !players.owns_participant(
            self.owner.connection,
            self.owner.persona,
            self.owner.participant,
        ) {
            return Err(Error::UnknownObject);
        }
        if !matches!(players.objects().get(self.parent).map(|o| &o.initial),
            Some(Initial::Entity { prefix, fields }) if prefix.asset == self.parent_asset
                && matches!(fields.first(), Some(entity::Initial::Root { reference, .. }) if *reference == self.owner.participant))
        {
            return Err(Error::UnknownObject);
        }
        self.completion_seen = true;
        Ok(true)
    }
    pub fn pending_completion(&mut self) -> Option<u64> {
        if !self.finished || self.queued || !self.completion_seen {
            return None;
        }
        self.queued = true;
        Some(self.definition.objective)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nfs_world::{logic::EntityRef, scoring::event_sync::Binding};
    fn fixture() -> (Players, Content, Owner, Owner) {
        let (players, sequence, a, b) = crate::sequence_content::authored::tests::fixture();
        let data = composite::Composite {
            objective: 17,
            sequence: nfs_content::prologue::movies::Sequence {
                blueprint: "test".into(),
                reference: nfs_content::scoring::events::Identity {
                    asset: "test".into(),
                    index: 1,
                    instances: vec![],
                },
                state: (7, 2),
            },
            completion: Binding {
                entity: 9,
                event: 71,
                node: 0,
            },
            enabled: None,
        };
        (
            players,
            Content {
                data,
                sequence,
                parent: Asset {
                    bundle: 4,
                    type_id: 8,
                    local_index: 0,
                },
                fallback_seconds: 300.,
            },
            a,
            b,
        )
    }
    fn signal(ghost: u16, entity: u32, event: u32, player: u8) -> Message {
        Message::Reached {
            event,
            target: EntityRef { ghost, entity },
            player,
        }
    }
    #[test]
    fn native_stop_ack_then_owned_story_signal_are_distinct_retry_safe_gates() {
        let (mut players, content, owner, other) = fixture();
        let (mut active, record) = Active::start(&content, &mut players, owner, 10.).unwrap();
        let completion = signal(active.parent, 9, 71, 0);
        assert_eq!(active.completion(&players, &completion).unwrap(), None);
        let ack = Completed {
            sequence: record.id,
            participant: owner.participant,
        };
        assert!(active.completed(&mut players, ack).is_err());
        assert!(
            active
                .signal(&content, &players, &signal(record.id, 1, 37, 1))
                .unwrap()
                .is_none()
        );
        assert!(
            active
                .signal(&content, &players, &signal(record.id, 1, 37, 0))
                .unwrap()
                .is_some()
        );
        assert!(
            active
                .signal(&content, &players, &signal(record.id, 1, 37, 0))
                .unwrap()
                .is_none()
        );
        assert!(
            active
                .completed(
                    &mut players,
                    Completed {
                        participant: other.participant,
                        ..ack
                    }
                )
                .is_err()
        );
        assert_eq!(
            active.completed(&mut players, ack).unwrap(),
            Some(record.id)
        );
        assert_eq!(active.completed(&mut players, ack).unwrap(), None);
        assert!(active.finished());
        assert!(active.advance(&content, &players, 400.).unwrap().is_none());
        assert_eq!(
            active
                .completion(&players, &signal(active.parent, 9, 71, 1))
                .unwrap(),
            None
        );
        assert_eq!(
            active
                .completion(&players, &signal(active.parent, 9, 72, 0))
                .unwrap(),
            None
        );
        assert_eq!(active.completion(&players, &completion).unwrap(), Some(17));
        assert_eq!(active.completion(&players, &completion).unwrap(), None);
    }
    // Spec: STY-GVD-002 (partly: the fallback without a reported end)
    #[test]
    fn fallback_only_stops_and_still_requires_native_ack_and_story_signal() {
        let (mut players, content, owner, _) = fixture();
        let (mut active, _) = Active::start(&content, &mut players, owner, 10.).unwrap();
        assert!(
            active
                .advance(&content, &players, 309.999)
                .unwrap()
                .is_none()
        );
        assert!(active.advance(&content, &players, 309.).is_err());
        assert!(active.advance(&content, &players, f64::NAN).is_err());
        assert!(active.advance(&content, &players, 310.).unwrap().is_some());
        assert!(!active.finished());
        assert!(active.advance(&content, &players, 311.).unwrap().is_none());
        assert_eq!(
            active
                .completion(&players, &signal(active.parent, 9, 71, 0))
                .unwrap(),
            None
        );
    }
    /// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without
    /// it): build01's garage composite prepares as the server prepares it at
    /// start, with the FMV invitation that enables it (E1288 research round
    /// 4, build01 composite; story-save 5.7.4/5.7.5 lifted).
    #[test]
    fn installed_build01_garage_composite_prepares_with_its_invitation() {
        let Some(dir) = nfs_content::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &nfs_content::Options::default()).unwrap();
        let parent = Asset {
            bundle: 4,
            type_id: 8,
            local_index: 0,
        };
        let content = Content::prepare_in(
            &mut index,
            parent,
            crate::messages::OUT_DRIVING_COMPOSITE,
            composite::Root::Main,
        )
        .unwrap();
        assert_eq!(content.data.objective, 2_487_719_897_360_022_866);
        assert_eq!(
            (
                content.data.completion.entity,
                content.data.completion.event
            ),
            (64, 21_758_796)
        );
        assert!(content.fallback_seconds > 0. && content.fallback_seconds <= 600.);
        // Its `Enabled` is build01 #6 syncedand (main ghost field 150; the
        // content crate's installed synced-bool test pins the index).
        let enabled = content.data.enabled.as_ref().unwrap();
        assert_eq!(
            (enabled.asset.as_str(), enabled.index),
            ("gameplay/syncedand", 1)
        );
        assert_eq!(
            enabled.instances.last(),
            Some(&("gameplay/progression/missionchapters/build01".to_owned(), 6))
        );
        // The prepared content round-trips through its validated form.
        let json = serde_json::to_string(&content).unwrap();
        let back: Content = serde_json::from_str(&json).unwrap();
        assert_eq!(back.data, content.data);
        let senders = index
            .out_driving_messages(
                &crate::messages::OUT_DRIVING
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            )
            .unwrap();
        // build01's invitation, then build02's (#409 round 37), then
        // build03's (lane dualrace).
        assert_eq!(senders.len(), 3);
        assert_eq!(senders[0].objective, content.data.objective);
        assert_ne!(senders[1].objective, content.data.objective);
        assert_ne!(senders[2].objective, content.data.objective);
        let messages = crate::messages::Content::prepare(&mut index)
            .unwrap()
            .with_out_driving(senders)
            .unwrap();
        // The startup attachment (cli.rs): the installation's prepared
        // progression content (format 2), its messages with the out-driving
        // sender, then the composite, gated on main ghost field 150.
        let bytes = nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap();
        let progression =
            crate::progression::Content::from_json(&serde_json::from_slice(&bytes).unwrap())
                .unwrap()
                .with_messages(messages)
                .with_garage_composite(content)
                .unwrap();
        assert_eq!(progression.garage_composites.len(), 1);
        assert_eq!(progression.garage_composites[0].1, 150);
        // A fresh account: every modelled gate's inputs are answerable from
        // the installed messages (no field falls back to unavailable), and
        // every gate is closed.
        let (_, _, snapshot) = crate::progression::tests::local();
        let loaded = crate::progression::synced_bools::tests::tables()
            .view(&snapshot)
            .unwrap();
        let values = progression.synced_bools(&loaded).unwrap();
        assert!(values.unavailable.is_empty(), "{:?}", values.unavailable);
        // The 108 `gameplay/syncedand` gates and, since builder revision 50,
        // the 18 race-leg Bools (nine pairs reading a saved integer).
        assert_eq!(values.values.len(), 108 + 18);
        assert!(values.values.values().all(|value| !value));
    }
    /// Both installed chapter-end garage composites attach to one startup
    /// content, each with its own invitation, `Enabled` field, completion
    /// and native end (#409 round 37: installed `garage-bindings.log`;
    /// OBSERVED official Amy Medium flows 9 and 21: the client's end
    /// reports entity 1 / event 17944838 on `build02statedemo...` and
    /// entity 1 / event 6772889 on `build03statedemo...`; completion
    /// entities 64 and 71, event 21758796). Two registrations used to keep
    /// only build02's field 169 (`garage-dual-registration.log`).
    // Spec: STY-GVD-001 (partly: both installed chapters attach with their own field, completion and end)
    // Spec: STY-GVD-002 (partly: the installed end each chapter's sequence stops on)
    #[test]
    pub(crate) fn installed_build01_and_build02_garage_composites_attach_together() {
        let Some(dir) = nfs_content::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &nfs_content::Options::default()).unwrap();
        let parent = Asset {
            bundle: 4,
            type_id: 8,
            local_index: 0,
        };
        let senders = index
            .out_driving_messages(
                &crate::messages::OUT_DRIVING
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            )
            .unwrap();
        let messages = crate::messages::Content::prepare(&mut index)
            .unwrap()
            .with_out_driving(senders)
            .unwrap();
        let bytes = nfs_content::progression::build(&mut index, &"00".repeat(32)).unwrap();
        let mut progression =
            crate::progression::Content::from_json(&serde_json::from_slice(&bytes).unwrap())
                .unwrap()
                .with_messages(messages);
        let mut found = vec![];
        for capability in crate::messages::OUT_DRIVING_COMPOSITES {
            let content =
                Content::prepare_in(&mut index, parent, capability, composite::Root::Main).unwrap();
            let ends = sequences::direct_stop_signals(&mut index, &content.data.sequence.blueprint)
                .unwrap()
                .iter()
                .map(|b| (b.entity, b.event))
                .collect::<Vec<_>>();
            found.push((
                content.data.sequence.blueprint.clone(),
                ends,
                (
                    content.data.completion.entity,
                    content.data.completion.event,
                ),
            ));
            progression = progression.with_garage_composite(content).unwrap();
        }
        assert_eq!(
            found,
            [
                (
                    "cinematics/build02statedemogaragecompositestatesequence".to_owned(),
                    vec![(1, 17_944_838)],
                    (64, 21_758_796)
                ),
                (
                    "cinematics/build03statedemogaragecompositestatesequence".to_owned(),
                    vec![(1, 6_772_889)],
                    (71, 21_758_796)
                ),
                // Build 03's movie (lane dualrace; OBSERVED official flow 21:
                // native end entity 1 event 562631 from Enter +74.277 s,
                // completion entity 79 event 21758796 after leave).
                (
                    "cinematics/build04statedemogaragecompositestatesequence".to_owned(),
                    vec![(1, 562_631)],
                    (79, 21_758_796)
                ),
            ]
        );
        let kept = progression
            .garage_composites
            .iter()
            .map(|c| (c.0.data.objective, c.1))
            .collect::<Vec<_>>();
        assert_eq!(
            kept,
            [
                (2_487_719_897_360_022_866, 150),
                (0x2110_a3db_8e7a_aeae, 169),
                (0x27fe_ee8e_500b_3981, 178)
            ]
        );
    }

    /// Installed content (gated on `AFTERHOURS_GAME_DIR`; skipped without
    /// it): each chapter-end garage video's fallback, read from its
    /// installed sequence timing, is 300 s (DRAFT STY-GVD-002: kept only for
    /// a game that never reports the end).
    // Spec: STY-GVD-002 (partly: the installed 300 s fallback)
    #[test]
    pub(crate) fn installed_garage_videos_fall_back_after_300_s() {
        let Some(dir) = nfs_content::installed_fixture::game_dir() else {
            return;
        };
        let mut index =
            AssetIndex::open(std::path::Path::new(&dir), &nfs_content::Options::default()).unwrap();
        let parent = Asset {
            bundle: 4,
            type_id: 8,
            local_index: 0,
        };
        let mut fallbacks = vec![];
        for capability in crate::messages::OUT_DRIVING_COMPOSITES {
            let content =
                Content::prepare_in(&mut index, parent, capability, composite::Root::Main).unwrap();
            fallbacks.push((
                content.data.sequence.blueprint.clone(),
                content.fallback_seconds,
            ));
        }
        assert_eq!(
            fallbacks,
            [
                (
                    "cinematics/build02statedemogaragecompositestatesequence".to_owned(),
                    300.
                ),
                (
                    "cinematics/build03statedemogaragecompositestatesequence".to_owned(),
                    300.
                ),
                (
                    "cinematics/build04statedemogaragecompositestatesequence".to_owned(),
                    300.
                ),
            ]
        );
    }
}
