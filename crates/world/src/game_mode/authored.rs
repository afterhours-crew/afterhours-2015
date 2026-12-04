// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shared game-mode construction. Content owns layout and initial-state choice;
//! the session supplies live bindings, participant identity and clock values.
use crate::replication::{
    Error,
    entity::{
        Body, GameModeRoot, Initial, Kind, Profile, Rpc, Update,
        creation::{Asset, Creation, Prefix},
    },
    sublevel::Set64,
};
use nfs_protocol::world::rpc::Serial;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Blueprint {
    asset: Asset,
    embedded_bus: u32,
    bus_count: u16,
    profile: Profile,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// Game time, game-mode manager and participant manager, in that order.
    pub bindings: [(u16, u16); 3],
    pub participant: u16,
    pub start_seconds: f64,
    pub age_seconds: f32,
    pub laps: u8,
    pub waypoints: Vec<(u16, u16)>,
    /// States containing this participant when the creation is published.
    pub members: BTreeSet<usize>,
    /// Authored values of property and query fields by serializer, where a
    /// mode has them (the drag mode's synced start delays and its first
    /// sorter query, official E1285 #1792). Unlisted fields carry the empty
    /// form: no value, a false RPC Boolean, no query result.
    pub values: std::collections::BTreeMap<usize, Initial>,
}

impl Blueprint {
    pub fn new(
        asset: Asset,
        embedded_bus: u32,
        bus_count: u16,
        fields: &[Kind],
    ) -> Result<Self, Error> {
        let profile = Profile::new(fields)?;
        if embedded_bus == 0
            || bus_count == 0
            || fields[0] != Kind::GameModeRoot
            || fields[1..].iter().any(|k| {
                !matches!(
                    k,
                    Kind::Rpc
                        | Kind::RpcReference
                        | Kind::RpcReferences
                        | Kind::CountdownState
                        | Kind::WaypointsState
                        | Kind::DnfTransition
                        | Kind::WaypointList
                        | Kind::RpcGuid
                        | Kind::RpcSet64
                        | Kind::RpcEventOutroPlayers
                        | Kind::FloatProperty
                        | Kind::BoolProperty
                        | Kind::RpcBool
                        | Kind::RpcOptionalReferenceI32
                )
            })
        {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            asset,
            embedded_bus,
            bus_count,
            profile,
        })
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn creation(
        &self,
        instance: Instance,
        mut channel: impl FnMut(usize) -> Result<(u16, u16), Error>,
    ) -> Result<Creation, Error> {
        let valid = |(id, selector): (u16, u16)| id != 0 && id <= 8191 && selector <= 511;
        if !valid((instance.participant, 0))
            || instance.bindings.iter().any(|&e| !valid(e))
            || instance.waypoints.iter().any(|&e| !valid(e))
            || instance
                .members
                .iter()
                .any(|&i| self.profile.kinds().get(i) != Some(&Kind::RpcReferences))
            || instance.waypoints.len() > 255
            || !(1..=15).contains(&instance.laps)
            || !instance.start_seconds.is_finite()
            || instance.start_seconds < 0.
            || !instance.age_seconds.is_finite()
            || instance.age_seconds < 0.
        {
            return Err(Error::Bound);
        }
        let mut initial = Vec::with_capacity(self.profile.kinds().len());
        let mut updates = Vec::with_capacity(self.profile.kinds().len());
        // RPC selectors number the RPC-bearing fields only: a property field
        // takes none (official E1285 drag mode: c171 is selector 168 after
        // two synced floats and a synced Boolean).
        let mut selector = 0u16;
        for (index, kind) in self.profile.kinds().iter().enumerate() {
            let rpc = Rpc {
                selector,
                serial: Serial::new(1).expect("fresh lifetime"),
            };
            if !matches!(kind, Kind::FloatProperty | Kind::BoolProperty) {
                selector += 1;
            }
            let field = match kind {
                Kind::GameModeRoot => Initial::GameModeRoot(Box::new(GameModeRoot {
                    value: self.bus_count,
                    rpc,
                    start: instance.start_seconds.to_bits(),
                    age: instance.age_seconds.to_bits(),
                    bindings: instance.bindings,
                    participants: vec![instance.participant],
                    others: vec![],
                    flag: false,
                })),
                Kind::Rpc => Initial::Rpc(rpc),
                Kind::RpcReference => {
                    let (reference, target_selector) = channel(index)?;
                    if !valid((reference, target_selector)) {
                        return Err(Error::Bound);
                    }
                    Initial::RpcReference {
                        rpc,
                        reference,
                        target_selector,
                    }
                }
                Kind::RpcReferences => Initial::RpcReferences {
                    rpc,
                    references: if instance.members.contains(&index) {
                        vec![instance.participant]
                    } else {
                        vec![]
                    },
                },
                Kind::CountdownState => Initial::CountdownState {
                    rpc,
                    references: vec![],
                    start: None,
                },
                Kind::WaypointsState => Initial::WaypointsState {
                    rpc,
                    references: vec![],
                    words: [0; 3],
                },
                Kind::DnfTransition => Initial::DnfTransition {
                    rpc,
                    values: vec![],
                },
                Kind::WaypointList => Initial::WaypointList {
                    rpc,
                    laps: instance.laps,
                    waypoints: instance.waypoints.clone(),
                },
                Kind::RpcGuid => Initial::RpcGuid { rpc, guid: None },
                Kind::RpcSet64 => Initial::RpcSet64(rpc),
                Kind::RpcEventOutroPlayers => Initial::RpcEventOutroPlayers(rpc),
                Kind::FloatProperty => match instance.values.get(&index) {
                    Some(v @ Initial::FloatProperty(_)) => v.clone(),
                    None => Initial::FloatProperty(None),
                    Some(_) => return Err(Error::TypeMismatch),
                },
                Kind::BoolProperty => match instance.values.get(&index) {
                    Some(v @ Initial::BoolProperty(_)) => v.clone(),
                    None => Initial::BoolProperty(None),
                    Some(_) => return Err(Error::TypeMismatch),
                },
                Kind::RpcBool => match instance.values.get(&index) {
                    Some(Initial::RpcBool { value, .. }) => Initial::RpcBool { rpc, value: *value },
                    None => Initial::RpcBool { rpc, value: false },
                    Some(_) => return Err(Error::TypeMismatch),
                },
                Kind::RpcOptionalReferenceI32 => match instance.values.get(&index) {
                    Some(Initial::RpcOptionalReferenceI32 { value, .. }) => {
                        if value.is_some_and(|(id, _)| !valid((id, 0))) {
                            return Err(Error::Bound);
                        }
                        Initial::RpcOptionalReferenceI32 { rpc, value: *value }
                    }
                    None => Initial::RpcOptionalReferenceI32 { rpc, value: None },
                    Some(_) => return Err(Error::TypeMismatch),
                },
                _ => return Err(Error::Unsupported),
            };
            initial.push(field);
            // Both carry the empty form at creation, bits `1 0`, as every official
            // single-human event does (E1288). No full outro form is produced here.
            updates.push(Some(match kind {
                Kind::RpcSet64 => Update::Set64(Some(Set64 { entries: None })),
                Kind::RpcEventOutroPlayers => Update::EventOutroPlayers(Some(None)),
                Kind::FloatProperty => Update::FloatProperty(None),
                Kind::BoolProperty => Update::BoolProperty(None),
                _ => Update::Noop,
            }));
        }
        Ok(Creation {
            prefix: Prefix {
                parent: None,
                blueprint: instance.bindings[1].0,
                sub_id: self.embedded_bus,
                owner: None,
                asset: self.asset,
            },
            body: Body {
                initial: Some(initial),
                updates,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn blueprint() -> Blueprint {
        Blueprint::new(
            Asset {
                bundle: 2,
                type_id: 6,
                local_index: 1,
            },
            3,
            2,
            &[
                Kind::GameModeRoot,
                Kind::RpcReferences,
                Kind::RpcReference,
                Kind::RpcReferences,
                Kind::WaypointList,
                Kind::RpcSet64,
            ],
        )
        .unwrap()
    }
    fn instance() -> Instance {
        Instance {
            bindings: [(30, 6), (30, 5), (30, 0)],
            participant: 42,
            start_seconds: 123.25,
            age_seconds: 0.125,
            laps: 1,
            waypoints: vec![(35, 20)],
            members: BTreeSet::from([3]),
            values: Default::default(),
        }
    }
    /// The drag mode (official E1285 #1792): property fields take no RPC
    /// selector, so the RPCs after its synced floats and Boolean keep the
    /// RPC-bearing count (c171 is selector 168); its authored values and
    /// the empty forms survive the wire.
    #[test]
    fn property_and_query_fields_keep_rpc_selectors_and_values() {
        let b = Blueprint::new(
            Asset {
                bundle: 2,
                type_id: 6,
                local_index: 1,
            },
            3,
            2,
            &[
                Kind::GameModeRoot,
                Kind::FloatProperty,
                Kind::FloatProperty,
                Kind::BoolProperty,
                Kind::RpcBool,
                Kind::RpcOptionalReferenceI32,
                Kind::RpcOptionalReferenceI32,
                Kind::RpcReferences,
            ],
        )
        .unwrap();
        let rpc = |selector| Rpc {
            selector,
            serial: Serial::new(1).unwrap(),
        };
        let c = b
            .creation(
                Instance {
                    values: std::collections::BTreeMap::from([
                        (1, Initial::FloatProperty(Some(4f32.to_bits()))),
                        (
                            5,
                            Initial::RpcOptionalReferenceI32 {
                                rpc: rpc(0),
                                value: Some((42, 0)),
                            },
                        ),
                    ]),
                    members: BTreeSet::from([7]),
                    ..instance()
                },
                |_| unreachable!(),
            )
            .unwrap();
        let first = c.body.initial.as_ref().unwrap();
        assert_eq!(
            first[1..],
            [
                Initial::FloatProperty(Some(4f32.to_bits())),
                Initial::FloatProperty(None),
                Initial::BoolProperty(None),
                Initial::RpcBool {
                    rpc: rpc(1),
                    value: false
                },
                Initial::RpcOptionalReferenceI32 {
                    rpc: rpc(2),
                    value: Some((42, 0))
                },
                Initial::RpcOptionalReferenceI32 {
                    rpc: rpc(3),
                    value: None
                },
                Initial::RpcReferences {
                    rpc: rpc(4),
                    references: vec![42]
                },
            ]
        );
        let bits = c.body.encode(b.profile()).unwrap();
        assert_eq!(
            Body::decode(bits.span(), b.profile(), true).unwrap().body,
            c.body
        );
        // A value of another kind is refused.
        assert_eq!(
            b.creation(
                Instance {
                    values: std::collections::BTreeMap::from([(3, Initial::FloatProperty(None))]),
                    members: BTreeSet::from([7]),
                    ..instance()
                },
                |_| unreachable!(),
            )
            .unwrap_err(),
            Error::TypeMismatch
        );
    }
    #[test]
    fn authored_initial_state_and_live_context_survive_wire_encoding() {
        let b = blueprint();
        for participant in [42, 99] {
            let c = b
                .creation(
                    Instance {
                        participant,
                        ..instance()
                    },
                    |i| {
                        assert_eq!(i, 2);
                        Ok((participant + 1, 17))
                    },
                )
                .unwrap();
            let first = c.body.initial.as_ref().unwrap();
            assert!(
                matches!(&first[1], Initial::RpcReferences { references, .. } if references.is_empty())
            );
            assert!(
                matches!(&first[3], Initial::RpcReferences { references, .. } if references == &[participant])
            );
            let bits = c.body.encode(b.profile()).unwrap();
            assert_eq!(
                Body::decode(bits.span(), b.profile(), true).unwrap().body,
                c.body
            );
        }
    }
    /// The outro provider was decoded with the set layout before E1288. Its new
    /// kind must leave local play's creation bit-identical: the same RPC identity
    /// and the empty form `1 0`, also through the owned state's snapshot.
    #[test]
    fn game_mode_creation_bits_are_unchanged() {
        use crate::replication::entity::{
            creation::{Catalog, Content},
            state::State,
        };
        let set = blueprint();
        let mut kinds = set.profile().kinds().to_vec();
        *kinds.last_mut().unwrap() = Kind::RpcEventOutroPlayers;
        let outro = Blueprint::new(set.asset, set.embedded_bus, set.bus_count, &kinds).unwrap();
        let channel = |_| Ok((43, 17));
        let before = set.creation(instance(), channel).unwrap();
        let after = outro.creation(instance(), channel).unwrap();
        assert_eq!(
            after.body.updates[5],
            Some(Update::EventOutroPlayers(Some(None)))
        );
        let bits = after.body.encode(outro.profile()).unwrap();
        assert_eq!(bits, before.body.encode(set.profile()).unwrap());
        assert_eq!(after.prefix, before.prefix);
        let content = Content::new(
            vec![Catalog::new(2, &[(6, 2)]).unwrap()],
            vec![(outro.asset, outro.profile().clone())],
        )
        .unwrap();
        let snapshot = State::new(after.clone(), &content, |_| true)
            .unwrap()
            .snapshot();
        assert_eq!(snapshot, after);
        assert_eq!(snapshot.body.encode(outro.profile()).unwrap(), bits);
    }
    #[test]
    fn invalid_context_and_binding_fail_without_a_partial_creation() {
        let b = blueprint();
        for value in [f64::NAN, f64::INFINITY, -1.] {
            assert_eq!(
                b.creation(
                    Instance {
                        start_seconds: value,
                        ..instance()
                    },
                    |_| Ok((1, 0))
                ),
                Err(Error::Bound)
            );
        }
        assert_eq!(
            b.creation(instance(), |_| Err(Error::UnknownObject)),
            Err(Error::UnknownObject)
        );
        for endpoint in [(0, 0), (8192, 0), (1, 512)] {
            assert_eq!(b.creation(instance(), |_| Ok(endpoint)), Err(Error::Bound));
            assert_eq!(
                b.creation(
                    Instance {
                        bindings: [endpoint; 3],
                        ..instance()
                    },
                    |_| Ok((1, 0))
                ),
                Err(Error::Bound)
            );
        }
        assert_eq!(
            b.creation(
                Instance {
                    members: BTreeSet::from([2]),
                    ..instance()
                },
                |_| Ok((1, 0))
            ),
            Err(Error::Bound)
        );
        assert!(
            Blueprint::new(
                b.asset,
                1,
                1,
                &[Kind::GameModeRoot, Kind::RpcReferences, Kind::Root]
            )
            .is_err()
        );
    }
}
