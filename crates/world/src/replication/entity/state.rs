// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Body, Initial, Kind, Profile, Update,
    creation::{Content, Creation, Prefix},
};
use crate::replication::Error;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State {
    prefix: Prefix,
    profile: Profile,
    initial: Vec<Initial>,
    /// The last set update of each `RpcSet64` field, by serializer index.
    sets: std::collections::BTreeMap<usize, Option<crate::replication::sublevel::Set64>>,
    sequence_references: std::collections::BTreeMap<usize, super::VehicleSequenceUpdate>,
    pursuit_updates: std::collections::BTreeMap<usize, Update>,
}
impl State {
    pub fn new(
        creation: Creation,
        content: &Content,
        known: impl Fn(u16) -> bool,
    ) -> Result<Self, Error> {
        creation.encode(content)?;
        let initial = creation.body.initial.ok_or(Error::Shape)?;
        let prefix = creation.prefix;
        let valid = |id: u16| id == 0 || known(id);
        if !valid(prefix.blueprint)
            || prefix
                .parent
                .as_ref()
                .and_then(|p| p.reference)
                .is_some_and(|id| !valid(id))
            || prefix.owner.is_some_and(|id| !valid(id))
            || initial.iter().any(|value| match value {
                Initial::Root { reference, .. }
                | Initial::RpcReference { reference, .. }
                | Initial::RpcGhostReference { reference, .. } => !valid(*reference),
                Initial::RpcOptionalReference { reference, .. } => {
                    reference.is_some_and(|id| !valid(id))
                }
                Initial::RpcOptionalReferenceI32 { value, .. } => {
                    value.is_some_and(|(id, _)| !valid(id))
                }
                Initial::RpcReferences { references, .. } => {
                    references.iter().any(|id| !valid(*id))
                }
                Initial::SequenceRoot {
                    manager,
                    participants,
                    ..
                }
                | Initial::VehicleSequenceRoot {
                    manager,
                    participants,
                    ..
                } => !valid(*manager) || participants.iter().any(|id| !valid(*id)),
                Initial::GameModeRoot(root) => {
                    root.bindings.iter().any(|(id, _)| !valid(*id))
                        || root
                            .participants
                            .iter()
                            .chain(&root.others)
                            .any(|id| !valid(*id))
                }
                Initial::CountdownState { references, .. }
                | Initial::WaypointsState { references, .. } => {
                    references.iter().any(|id| !valid(*id))
                }
                Initial::WaypointList { waypoints, .. } => {
                    waypoints.iter().any(|(id, _)| !valid(*id))
                }
                _ => false,
            })
        {
            return Err(Error::UnknownObject);
        }
        let profile = content.profile(prefix.asset)?.clone();
        let mut result = Self {
            prefix,
            profile,
            initial,
            sets: Default::default(),
            sequence_references: Default::default(),
            pursuit_updates: Default::default(),
        };
        result.apply(creation.body.updates)?;
        result.validate_sequence_references(known)?;
        Ok(result)
    }

    /// Check retained references after a tentative update, before the owner
    /// publishes it. Removed goals are checked through the same snapshot path.
    pub(crate) fn validate_sequence_references(
        &self,
        known: impl Fn(u16) -> bool,
    ) -> Result<(), Error> {
        if self
            .sequence_references
            .values()
            .flat_map(super::VehicleSequenceUpdate::references)
            .any(|id| id != 0 && !known(id))
        {
            return Err(Error::UnknownObject);
        }
        Ok(())
    }

    pub fn apply(&mut self, updates: Vec<Option<Update>>) -> Result<(), Error> {
        if updates.len() != self.profile.kinds().len() {
            return Err(Error::Shape);
        }
        Body {
            initial: None,
            updates: updates.clone(),
        }
        .encode(&self.profile)?;
        let mut initial = self.initial.clone();
        let mut sets = self.sets.clone();
        let mut sequence_references = self.sequence_references.clone();
        let mut pursuit_updates = self.pursuit_updates.clone();
        for (index, (value, update)) in initial.iter_mut().zip(updates).enumerate() {
            match (value, update) {
                (Initial::VehicleSequenceRoot { .. }, Some(Update::VehicleSequence(next))) => {
                    sequence_references.entry(index).or_default().merge(next);
                }
                (Initial::RpcSet64(_), Some(Update::Set64(next))) => {
                    sets.insert(index, next);
                }
                (Initial::BoolProperty(value), Some(Update::BoolProperty(Some(next)))) => {
                    *value = Some(next)
                }
                (Initial::I32Property(value), Some(Update::I32Property(Some(next)))) => {
                    *value = Some(next)
                }
                (Initial::FloatProperty(value), Some(Update::FloatProperty(Some(next)))) => {
                    *value = Some(next)
                }
                (
                    Initial::RpcGhostReference { reference, .. },
                    Some(Update::GhostReference(Some(next))),
                ) => *reference = next,
                (
                    Initial::RpcBoolUpdate(_)
                    | Initial::RpcChaseUpdate(_)
                    | Initial::RpcCopFineTracker { .. }
                    | Initial::RpcCopMapUpdate(_)
                    | Initial::RpcTargetVisibilityUpdate(_)
                    | Initial::RpcPursuitResult { .. },
                    Some(next),
                ) => {
                    pursuit_updates.insert(index, next);
                }
                _ => (),
            }
        }
        self.initial = initial;
        self.sets = sets;
        self.sequence_references = sequence_references;
        self.pursuit_updates = pursuit_updates;
        Ok(())
    }

    pub fn snapshot(&self) -> Creation {
        let updates = self
            .profile
            .kinds()
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                Some(match kind {
                    Kind::Root
                    | Kind::SequenceRoot
                    | Kind::Rpc
                    | Kind::RpcReference
                    | Kind::RpcFlags
                    | Kind::RpcBool
                    | Kind::RpcReferences
                    | Kind::RpcVariant
                    | Kind::RpcOptionalReference
                    | Kind::RpcOptionalReferenceI32
                    | Kind::GameModeRoot
                    | Kind::CountdownState
                    | Kind::WaypointsState
                    | Kind::DnfTransition
                    | Kind::WaypointList
                    | Kind::RpcGuid => Update::Noop,
                    Kind::RpcSet64 => Update::Set64(self.sets.get(&index).cloned().flatten()),
                    Kind::VehicleSequenceRoot => Update::VehicleSequence(
                        self.sequence_references
                            .get(&index)
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    Kind::RpcGhostReference => Update::GhostReference(None),
                    Kind::BoolProperty => Update::BoolProperty(None),
                    Kind::FloatProperty => Update::FloatProperty(None),
                    Kind::I32Property => Update::I32Property(None),
                    Kind::StringProperty => Update::StringProperty(None),
                    Kind::RpcBoolUpdate => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or(Update::BoolProperty(None)),
                    Kind::RpcChaseUpdate => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or_else(|| Update::Chase(super::ChaseUpdate::default())),
                    Kind::RpcCopFineTracker => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or(Update::CopFineTracker(None)),
                    Kind::RpcCopMapUpdate => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or(Update::CopMap(None)),
                    Kind::RpcTargetVisibilityUpdate => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or_else(|| {
                            Update::TargetVisibility(super::TargetVisibilityUpdate::default())
                        }),
                    Kind::RpcPursuitResult => self
                        .pursuit_updates
                        .get(&index)
                        .cloned()
                        .unwrap_or_else(|| {
                            Update::PursuitResult(super::PursuitResultUpdate::default())
                        }),
                })
            })
            .collect();
        Creation {
            prefix: self.prefix.clone(),
            body: Body {
                initial: Some(self.initial.clone()),
                updates,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Rpc,
        creation::{Asset, Catalog, Parent},
    };
    use super::*;
    use nfs_protocol::world::rpc::Serial;

    fn fixture() -> (Creation, Content) {
        let asset = Asset {
            bundle: 3,
            type_id: 1,
            local_index: 0,
        };
        let profile = Profile::new(&[Kind::Root, Kind::BoolProperty, Kind::I32Property]).unwrap();
        let content = Content::new(
            vec![Catalog::new(3, &[(1, 1)]).unwrap()],
            vec![(asset, profile)],
        )
        .unwrap();
        let creation = Creation {
            prefix: Prefix {
                parent: Some(Parent { reference: Some(2) }),
                blueprint: 3,
                sub_id: 1,
                owner: Some(4),
                asset,
            },
            body: Body {
                initial: Some(vec![
                    Initial::Root {
                        value: 7,
                        rpc: Rpc {
                            selector: 0,
                            serial: Serial::new(2).unwrap(),
                        },
                        reference: 5,
                    },
                    Initial::BoolProperty(Some(false)),
                    Initial::I32Property(None),
                ]),
                updates: vec![
                    Some(Update::Noop),
                    Some(Update::BoolProperty(Some(true))),
                    None,
                ],
            },
        };
        (creation, content)
    }
    #[test]
    fn initial_delta_and_repeats_keep_current_fields_and_isolate_owners() {
        let (creation, content) = fixture();
        let mut first = State::new(creation.clone(), &content, |_| true).unwrap();
        let other = State::new(creation, &content, |_| true).unwrap();
        assert_eq!(
            first.snapshot().body.initial.as_ref().unwrap()[1],
            Initial::BoolProperty(Some(true))
        );
        let delta = vec![
            None,
            Some(Update::BoolProperty(None)),
            Some(Update::I32Property(Some(-8))),
        ];
        first.apply(delta.clone()).unwrap();
        let saved = first.snapshot();
        first.apply(delta).unwrap();
        assert_eq!(first.snapshot(), saved);
        assert_eq!(
            first.snapshot().body.initial.as_ref().unwrap()[2],
            Initial::I32Property(Some(-8))
        );
        assert_eq!(
            other.snapshot().body.initial.as_ref().unwrap()[2],
            Initial::I32Property(None)
        );
        let wire = saved.encode(&content).unwrap();
        assert_eq!(
            Creation::decode(wire.span(), &content).unwrap().creation,
            saved
        );
    }
    #[test]
    fn each_reference_must_resolve_in_current_world() {
        let (creation, content) = fixture();
        for missing in [2, 3, 4, 5] {
            assert_eq!(
                State::new(creation.clone(), &content, |id| id != missing),
                Err(Error::UnknownObject)
            );
        }
    }
    #[test]
    fn late_bad_delta_never_commits_earlier_property() {
        let (creation, content) = fixture();
        let mut state = State::new(creation, &content, |_| true).unwrap();
        let before = state.clone();
        assert_eq!(
            state.apply(vec![
                None,
                Some(Update::BoolProperty(Some(false))),
                Some(Update::Noop)
            ]),
            Err(Error::TypeMismatch)
        );
        assert_eq!(state, before);
        assert_eq!(state.apply(vec![None]), Err(Error::Shape));
        assert_eq!(state, before);
    }
}
