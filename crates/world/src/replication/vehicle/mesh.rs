// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{
    Error, MAX_MESHES, Mesh, MeshCustomization, MeshExtra, MeshKind, MeshValue, Update, parts,
};
use crate::items::{Catalog, Collection, DefinitionClass, Guid, MAX_DEFINITIONS};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Variant {
    pub guid: Option<Guid>,
    pub bundle: Option<String>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Component {
    pub kind: MeshKind,
    pub variants: Vec<Variant>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Ignore,
    Part {
        guids: Vec<Guid>,
        rim: Option<[f32; 3]>,
    },
    Tire {
        rear: bool,
        alternatives: Vec<Vec<Guid>>,
    },
    Light {
        guids: Vec<Guid>,
        rear: bool,
        extent: f32,
    },
    Spoiler {
        guids: Vec<Guid>,
        extent: f32,
        selector: i32,
    },
    Unsupported,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Definitions {
    classes: Catalog,
    inputs: BTreeMap<Guid, Input>,
}
impl Definitions {
    pub fn new(
        classes: Catalog,
        entries: impl IntoIterator<Item = (Guid, Input)>,
    ) -> Result<Self, Error> {
        let mut inputs = BTreeMap::new();
        for (guid, input) in entries {
            if inputs.len() >= MAX_DEFINITIONS {
                return Err(Error::Bound);
            }
            let class = classes.class(&guid).map_err(|_| Error::UnknownObject)?;
            match &input {
                Input::Part { guids, rim } => {
                    if guids.len() > 256 {
                        return Err(Error::Bound);
                    }
                    if let Some(r) = rim {
                        if class != DefinitionClass::RimsItemData {
                            return Err(Error::TypeMismatch);
                        }
                        rim_value(*r)?;
                    }
                }
                Input::Tire { alternatives, .. } => {
                    if class != DefinitionClass::TiresItemData {
                        return Err(Error::TypeMismatch);
                    }
                    if alternatives.len() > 256 || alternatives.iter().any(|v| v.len() > 256) {
                        return Err(Error::Bound);
                    }
                }
                Input::Light { guids, extent, .. } | Input::Spoiler { guids, extent, .. } => {
                    let expected = if matches!(input, Input::Light { .. }) {
                        DefinitionClass::LightsItemData
                    } else {
                        DefinitionClass::SpoilerItemData
                    };
                    if class != expected {
                        return Err(Error::TypeMismatch);
                    }
                    if guids.len() > 256 || !extent.is_finite() {
                        return Err(Error::Bound);
                    }
                }
                Input::Ignore | Input::Unsupported => (),
            }
            if inputs.insert(guid, input).is_some() {
                return Err(Error::DuplicateObject);
            }
        }
        Ok(Self { classes, inputs })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State(MeshCustomization);
impl State {
    pub fn from_vehicle(
        collection: &Collection,
        definitions: &Definitions,
        vehicle: u64,
        components: &[Component],
        tire_indices: [usize; 2],
        mut resolve: impl FnMut(&str) -> Option<u16>,
    ) -> Result<Self, Error> {
        validate_components(components)?;
        if tire_indices.into_iter().any(|v| v >= 256) {
            return Err(Error::Bound);
        }
        let mut meshes: Vec<_> = components
            .iter()
            .map(|c| Mesh {
                index: -1,
                extra: match c.kind.extra {
                    MeshExtra::None => MeshValue::None,
                    MeshExtra::Rim => MeshValue::Rim {
                        first: 0,
                        middle: 0,
                        last: 0,
                    },
                    MeshExtra::Light => MeshValue::Light(1f32.to_bits()),
                    MeshExtra::Spoiler => spoiler_value(1., 0),
                },
            })
            .collect();
        let mut bundles = vec![None; components.len()];
        for (item, _) in parts::installed(collection, &definitions.classes, vehicle)? {
            let input = definitions
                .inputs
                .get(&item.definition)
                .ok_or(Error::UnknownObject)?;
            let (mut guids, rim) = match input {
                Input::Ignore => continue,
                Input::Unsupported => return Err(Error::Unsupported),
                Input::Part { guids, rim } => (guids.clone(), *rim),
                Input::Light { guids, .. } | Input::Spoiler { guids, .. } => (guids.clone(), None),
                Input::Tire { rear, alternatives } => {
                    let Some(guids) = alternatives.get(tire_indices[usize::from(*rear)]) else {
                        continue;
                    };
                    (guids.clone(), None)
                }
            };
            for (i, c) in components.iter().enumerate() {
                let found = c.variants.iter().enumerate().find_map(|(index, v)| {
                    let at = guids.iter().position(|g| Some(*g) == v.guid)?;
                    Some((index, at, v))
                });
                if let Some((index, at, v)) = found {
                    guids.remove(at);
                    meshes[i].index = index as i16;
                    bundles[i] = v.bundle.as_deref();
                    if c.kind.extra == MeshExtra::Rim
                        && let Some(rim) = rim
                    {
                        meshes[i].extra = rim_value(rim)?;
                    }
                    match (c.kind.extra, input) {
                        (
                            MeshExtra::Light,
                            Input::Light {
                                rear: false,
                                extent,
                                ..
                            },
                        ) => {
                            meshes[i].extra = MeshValue::Light(extent.to_bits());
                        }
                        (MeshExtra::Light, Input::Light { rear: true, .. }) => (),
                        (
                            MeshExtra::Spoiler,
                            Input::Spoiler {
                                extent, selector, ..
                            },
                        ) => {
                            meshes[i].extra = spoiler_value(*extent, *selector);
                        }
                        // Legacy definitions without the animation inputs must
                        // not silently substitute defaults for a selected part.
                        (MeshExtra::Light | MeshExtra::Spoiler, _) => {
                            return Err(Error::Unsupported);
                        }
                        _ => (),
                    }
                }
            }
        }
        let mut assets = Vec::new();
        for bundle in bundles.into_iter().flatten() {
            let id = resolve(bundle)
                .filter(|v| *v != 0)
                .ok_or(Error::UnknownObject)?;
            if !assets.contains(&id) {
                assets.push(id);
            }
        }
        Ok(Self(MeshCustomization { meshes, assets }))
    }
    /// Every slot that no installed part selected (index -1) takes its first
    /// variant, and that variant's bundle joins the assets. A police car's
    /// items name only its wheels, while its body meshes (doors, lights,
    /// bumpers) are the model's single fixed variants: the official host
    /// selects variant 0 in every slot of every police car it creates
    /// (OBSERVED: 253 of 253 Crown Victoria and Charger creations in the
    /// outlaw-drag, outlaw-medium-long and outlaw-medium-short decodes; proposal
    /// `police-car-body-meshes.md`). A slot with no variant stays unselected.
    pub fn select_first_variants(
        &mut self,
        components: &[Component],
        mut resolve: impl FnMut(&str) -> Option<u16>,
    ) -> Result<(), Error> {
        validate_components(components)?;
        if components.len() != self.0.meshes.len() {
            return Err(Error::Shape);
        }
        for (mesh, component) in self.0.meshes.iter_mut().zip(components) {
            let Some(first) = component.variants.first() else {
                continue;
            };
            if mesh.index != -1 {
                continue;
            }
            mesh.index = 0;
            if let Some(bundle) = first.bundle.as_deref() {
                let id = resolve(bundle)
                    .filter(|v| *v != 0)
                    .ok_or(Error::UnknownObject)?;
                if !self.0.assets.contains(&id) {
                    self.0.assets.push(id);
                }
            }
        }
        Ok(())
    }
    pub fn update(&self, changed: bool) -> Update {
        Update::Mesh(changed.then(|| self.0.clone()))
    }
}
fn spoiler_value(extent: f32, selector: i32) -> MeshValue {
    // Native normalized16 writer clamps and rounds in f32; the integer writer
    // preserves only the low eight selector bits (including negative IDs).
    MeshValue::Spoiler {
        normalized: (extent.clamp(0., 1.) * 65535. + 0.5) as u16,
        selector: selector as u8,
    }
}
fn validate_components(components: &[Component]) -> Result<(), Error> {
    if components.is_empty() || components.len() > MAX_MESHES {
        return Err(Error::Bound);
    }
    for c in components {
        if !(1..=16).contains(&c.kind.index_bits)
            || c.variants.len() > 256
            || c.variants.len() > (1usize << (c.kind.index_bits - 1))
        {
            return Err(Error::Bound);
        }
        for v in &c.variants {
            if v.bundle
                .as_ref()
                .is_some_and(|s| s.is_empty() || s.len() > 512 || !s.is_ascii() || s.contains('\0'))
            {
                return Err(Error::Bound);
            }
        }
    }
    Ok(())
}
fn rim_value(values: [f32; 3]) -> Result<MeshValue, Error> {
    let values = [values[0], values[1] * 0.5, values[2]];
    let mut q = [0i32; 3];
    for (out, v) in q.iter_mut().zip(values) {
        let scaled = v * 1000.;
        if !scaled.is_finite() || !(-2147483648.0..2147483648.0).contains(&scaled) {
            return Err(Error::Bound);
        }
        *out = scaled as i32;
    }
    let signed = |v: i32| ((v << 23) >> 23) as i16;
    Ok(MeshValue::Rim {
        first: signed(q[0]),
        middle: (q[1] & 511) as u16,
        last: signed(q[2]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{Derived, Item, Layout, OWNED};
    fn guid(n: u8) -> Guid {
        [n; 16]
    }
    fn fixture() -> (Collection, Definitions) {
        let classes = [
            DefinitionClass::RaceVehicleItemData,
            DefinitionClass::RimsItemData,
            DefinitionClass::TiresItemData,
            DefinitionClass::FendersItemData,
        ];
        let catalog = Catalog::new(
            classes
                .iter()
                .enumerate()
                .map(|(i, c)| (guid(i as u8 + 1), *c)),
        )
        .unwrap();
        let mut items = BTreeMap::new();
        for (i, c) in classes.iter().enumerate() {
            let id = i as u64 + 1;
            let size = match c.layout() {
                Layout::RaceVehicle => 68,
                Layout::Rims => 52,
                Layout::TireComposition => 4,
                _ => 0,
            };
            items.insert(
                id,
                Item {
                    id,
                    owner: if id == 1 { 0 } else { 1 },
                    definition: guid(id as u8),
                    defaults: vec![],
                    children: vec![],
                    state: OWNED,
                    buy_price: 0,
                    sell_price: 0,
                    derived: Derived::decode(c.layout(), &vec![0; size]).unwrap(),
                },
            );
        }
        items.get_mut(&1).unwrap().children = vec![2, 3, 4];
        let entries = [
            (guid(1), Input::Ignore),
            (
                guid(2),
                Input::Part {
                    guids: vec![guid(12), guid(11)],
                    rim: Some([0.02, 0.46, -0.03]),
                },
            ),
            (
                guid(3),
                Input::Tire {
                    rear: false,
                    alternatives: vec![vec![guid(20)], vec![guid(21)]],
                },
            ),
            (
                guid(4),
                Input::Part {
                    guids: vec![],
                    rim: None,
                },
            ),
        ];
        (
            Collection {
                roots: vec![1],
                items,
            },
            Definitions::new(catalog, entries).unwrap(),
        )
    }
    fn component(extra: MeshExtra, variants: &[(u8, Option<&str>)]) -> Component {
        Component {
            kind: MeshKind {
                index_bits: 3,
                extra,
            },
            variants: variants
                .iter()
                .map(|(g, b)| Variant {
                    guid: Some(guid(*g)),
                    bundle: b.map(str::to_owned),
                })
                .collect(),
        }
    }
    fn value(state: State) -> MeshCustomization {
        state.0
    }
    #[test]
    fn variants_precede_input_order_and_matching_consumes_only_one_guid() {
        let (c, d) = fixture();
        let components = [
            component(MeshExtra::Rim, &[(11, Some("b")), (12, Some("a"))]),
            component(MeshExtra::None, &[(11, None), (12, Some("a"))]),
            component(MeshExtra::None, &[(12, None)]),
        ];
        let s = value(
            State::from_vehicle(&c, &d, 1, &components, [0, 0], |n| {
                Some(if n == "b" { 9 } else { 7 })
            })
            .unwrap(),
        );
        assert_eq!(
            s.meshes.iter().map(|m| m.index).collect::<Vec<_>>(),
            [0, 1, -1]
        );
        assert_eq!(s.assets, [9, 7]);
        assert_eq!(
            s.meshes[0].extra,
            MeshValue::Rim {
                first: 20,
                middle: 230,
                last: -30
            }
        );
    }
    #[test]
    fn effective_tire_selection_and_last_installed_override_are_owned() {
        let (mut c, mut d) = fixture();
        let components = [component(
            MeshExtra::None,
            &[(20, None), (21, Some("a")), (11, None)],
        )];
        let run = |c: &Collection, d: &Definitions, tires| {
            value(State::from_vehicle(c, d, 1, &components, tires, |_| Some(71)).unwrap())
        };
        assert_eq!(run(&c, &d, [1, 0]).meshes[0].index, 1);
        assert_eq!(run(&c, &d, [0, 0]).meshes[0].index, 0);
        d.inputs.insert(
            guid(4),
            Input::Part {
                guids: vec![guid(11)],
                rim: None,
            },
        );
        assert_eq!(run(&c, &d, [1, 0]).meshes[0].index, 2);
        c.items.get_mut(&1).unwrap().children = vec![4, 2, 3];
        assert_eq!(run(&c, &d, [1, 0]).meshes[0].index, 1);
    }
    #[test]
    fn level_references_deduplicate_and_remain_isolated_across_sessions() {
        let (c, d) = fixture();
        let components = [
            component(MeshExtra::None, &[(11, Some("parts"))]),
            component(MeshExtra::None, &[(12, Some("parts"))]),
        ];
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &components, [0, 0], |_| None),
            Err(Error::UnknownObject)
        );
        for id in [7, 91, 7] {
            let state = State::from_vehicle(&c, &d, 1, &components, [0, 0], |_| Some(id)).unwrap();
            assert_eq!(state.0.assets, [id]);
            assert_eq!(state.update(false), Update::Mesh(None));
            assert_eq!(state.update(true), Update::Mesh(Some(state.0.clone())));
        }
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &components, [0, 0], |_| Some(0)),
            Err(Error::UnknownObject)
        );
    }
    // Proposal: police-car-body-meshes.md PUR-CAR-MESH-001
    #[test]
    fn a_police_car_selects_the_first_variant_of_every_slot_its_parts_leave_open() {
        let (c, d) = fixture();
        // Slot 0: the installed rim (variant 1); slots 1 and 2: fixed body
        // meshes no item names (one with its own bundle); slot 3: no variant.
        let components = [
            component(MeshExtra::Rim, &[(40, None), (11, Some("rims"))]),
            component(MeshExtra::None, &[(30, None)]),
            component(MeshExtra::None, &[(31, Some("body")), (32, None)]),
            Component {
                kind: MeshKind {
                    index_bits: 2,
                    extra: MeshExtra::None,
                },
                variants: vec![],
            },
        ];
        let ids = |n: &str| Some(if n == "rims" { 5 } else { 6 });
        let mut state = State::from_vehicle(&c, &d, 1, &components, [0, 0], ids).unwrap();
        assert_eq!(
            state.0.meshes.iter().map(|m| m.index).collect::<Vec<_>>(),
            [1, -1, -1, -1]
        );
        state.select_first_variants(&components, ids).unwrap();
        assert_eq!(
            state.0.meshes.iter().map(|m| m.index).collect::<Vec<_>>(),
            [1, 0, 0, -1]
        );
        assert_eq!(state.0.assets, [5, 6]);
        // The installed rim keeps its selection and its extra.
        assert_eq!(
            state.0.meshes[0].extra,
            MeshValue::Rim {
                first: 20,
                middle: 230,
                last: -30
            }
        );
        let mut unresolved = State::from_vehicle(&c, &d, 1, &components, [0, 0], ids).unwrap();
        assert_eq!(
            unresolved.select_first_variants(&components, |n| (n == "rims").then_some(5)),
            Err(Error::UnknownObject)
        );
        assert_eq!(
            state.select_first_variants(&components[..2], ids),
            Err(Error::Shape)
        );
    }
    #[test]
    fn millimetres_truncate_and_preserve_native_low_nine_bits() {
        assert_eq!(
            rim_value([0.0209, 0.4619, -0.0309]).unwrap(),
            MeshValue::Rim {
                first: 20,
                middle: 230,
                last: -30
            }
        );
        assert_eq!(
            rim_value([0.3, 1.2, -0.3]).unwrap(),
            MeshValue::Rim {
                first: -212,
                middle: 88,
                last: 212
            }
        );
        assert_eq!(rim_value([f32::NAN, 1., 0.]), Err(Error::Bound));
    }
    #[test]
    fn invalid_content_ownership_and_unresolved_light_profiles_fail() {
        let (mut c, mut d) = fixture();
        let mut component = component(MeshExtra::Light, &[(11, None)]);
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &[component.clone()], [0, 0], |_| None),
            Err(Error::Unsupported)
        );
        component.kind.extra = MeshExtra::Spoiler;
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &[component.clone()], [0, 0], |_| None),
            Err(Error::Unsupported)
        );
        component.kind.extra = MeshExtra::None;
        component.kind.index_bits = 0;
        assert_eq!(validate_components(&[component.clone()]), Err(Error::Bound));
        component.kind.index_bits = 1;
        component.variants.push(Variant {
            guid: None,
            bundle: None,
        });
        assert_eq!(validate_components(&[component.clone()]), Err(Error::Bound));
        component.kind.index_bits = 3;
        c.items.get_mut(&2).unwrap().owner = 99;
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &[component.clone()], [0, 0], |_| None),
            Err(Error::Shape)
        );
        c.items.get_mut(&2).unwrap().owner = 1;
        d.inputs.remove(&guid(2));
        assert_eq!(
            State::from_vehicle(&c, &d, 1, &[component], [0, 0], |_| None),
            Err(Error::UnknownObject)
        );
    }

    #[test]
    fn animated_parts_use_selected_items_and_native_defaults_and_quantization() {
        let (mut collection, _) = fixture();
        collection.items.remove(&4);
        collection.items.get_mut(&1).unwrap().children = vec![2, 3];
        collection.items.get_mut(&2).unwrap().derived =
            Derived::decode(Layout::Empty, &[]).unwrap();
        collection.items.get_mut(&3).unwrap().derived =
            Derived::decode(Layout::Spoiler, &[0; 4]).unwrap();
        let classes = Catalog::new([
            (guid(1), DefinitionClass::RaceVehicleItemData),
            (guid(2), DefinitionClass::LightsItemData),
            (guid(3), DefinitionClass::SpoilerItemData),
        ])
        .unwrap();
        let make = |rear, extent, selector| {
            Definitions::new(
                classes.clone(),
                [
                    (guid(1), Input::Ignore),
                    (
                        guid(2),
                        Input::Light {
                            guids: vec![guid(11), guid(12)],
                            rear,
                            extent: 0.375,
                        },
                    ),
                    (
                        guid(3),
                        Input::Spoiler {
                            guids: vec![guid(13)],
                            extent,
                            selector,
                        },
                    ),
                ],
            )
            .unwrap()
        };
        let components = [
            component(MeshExtra::Light, &[(11, None)]),
            component(MeshExtra::Light, &[(12, None)]),
            component(MeshExtra::Spoiler, &[(13, None)]),
            component(MeshExtra::Spoiler, &[(14, None)]),
        ];
        let run = |rear, extent, selector| {
            value(
                State::from_vehicle(
                    &collection,
                    &make(rear, extent, selector),
                    1,
                    &components,
                    [0, 0],
                    |_| None,
                )
                .unwrap(),
            )
        };
        let state = run(false, 0.5, -1);
        assert_eq!(
            state.meshes.iter().map(|m| m.index).collect::<Vec<_>>(),
            [0, 0, 0, -1]
        );
        assert_eq!(state.meshes[0].extra, MeshValue::Light(0.375f32.to_bits()));
        assert_eq!(state.meshes[1].extra, state.meshes[0].extra);
        assert_eq!(
            state.meshes[2].extra,
            MeshValue::Spoiler {
                normalized: 32768,
                selector: 255
            }
        );
        assert_eq!(
            state.meshes[3].extra,
            MeshValue::Spoiler {
                normalized: 65535,
                selector: 0
            }
        );
        assert_eq!(
            run(true, -0.1, 258).meshes[0].extra,
            MeshValue::Light(1f32.to_bits())
        );
        assert_eq!(
            run(false, -0.1, 258).meshes[2].extra,
            MeshValue::Spoiler {
                normalized: 0,
                selector: 2
            }
        );
        assert_eq!(
            run(false, 1.1, 7).meshes[2].extra,
            MeshValue::Spoiler {
                normalized: 65535,
                selector: 7
            }
        );
        assert_eq!(
            Definitions::new(
                classes.clone(),
                [(
                    guid(2),
                    Input::Light {
                        guids: vec![],
                        rear: false,
                        extent: f32::NAN
                    }
                )]
            ),
            Err(Error::Bound)
        );
        assert_eq!(
            Definitions::new(
                classes,
                [(
                    guid(2),
                    Input::Spoiler {
                        guids: vec![],
                        extent: 1.,
                        selector: 0
                    }
                )]
            ),
            Err(Error::TypeMismatch)
        );
    }
}
