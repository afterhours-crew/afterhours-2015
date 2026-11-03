use super::*;
use crate::graph::tests::{Memory, edge, local, ptr};
use nfs_frostbite::ebx::Fields;

fn vector(v: [f32; 3]) -> Value {
    Value::Struct(Fields(
        ["x", "y", "z"]
            .into_iter()
            .zip(v)
            .map(|(k, v)| (k.into(), Value::Float32(v)))
            .collect(),
    ))
}
fn transform(basis: [[f32; 3]; 3], position: [f32; 3]) -> Value {
    Value::Struct(Fields(vec![
        ("right".into(), vector(basis[0])),
        ("up".into(), vector(basis[1])),
        ("forward".into(), vector(basis[2])),
        ("trans".into(), vector(position)),
    ]))
}
const IDENTITY: [[f32; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

#[test]
fn installed_event_start_boxes_resolve_from_their_own_authored_filters() {
    let Some(dir) = std::env::var_os("AFTERHOURS_GAME_DIR") else {
        eprintln!("skipped: AFTERHOURS_GAME_DIR is not set");
        return;
    };
    let mut index =
        AssetIndex::open(std::path::Path::new(&dir), &crate::Options::default()).unwrap();
    let entries = index.event_availability().unwrap().entries;
    assert!(!entries.is_empty());
    for entry in &entries {
        let bounds = index
            .event_start_bounds(&entry.scene, &entry.id)
            .unwrap_or_else(|e| panic!("{}: {e}", entry.id));
        assert!(bounds.contains(bounds.center.map(|v| v as f32)).unwrap());
    }
    eprintln!("{} installed event start boxes resolved", entries.len());
}
fn fixture() -> (Memory, Site) {
    let mut memory = Memory::default();
    memory.put(
        "a",
        0,
        "Blueprint",
        &[(
            "LinkConnections",
            Value::Array(vec![edge(local(1), VOLUME, local(2), 0)]),
        )],
    );
    memory.put("a", 1, START_VOLUME, &[]);
    memory.put(
        "a",
        2,
        "OBBData",
        &[
            ("Transform", transform(IDENTITY, [1., 2., 3.])),
            ("HalfExtents", vector([2., 3., 4.])),
        ],
    );
    let mut site = Site::root("a");
    site.key.1 = 1;
    (memory, site)
}
#[test]
fn box_includes_faces_and_rejects_outside_and_nonfinite_positions() {
    let (mut memory, site) = fixture();
    let bounds = read(&mut Graph::new(&mut memory), &site).unwrap();
    for p in [[1., 2., 3.], [3., 5., 7.], [-1., -1., -1.]] {
        assert!(bounds.contains(p).unwrap());
    }
    for p in [[3.01, 2., 3.], [1., -1.01, 3.], [1., 2., 7.01]] {
        assert!(!bounds.contains(p).unwrap());
    }
    for p in [[f32::NAN, 0., 0.], [0., f32::INFINITY, 0.]] {
        assert!(bounds.contains(p).is_err());
    }
}
#[test]
fn composed_occurrence_rotates_and_scales_the_linked_box() {
    let (mut memory, mut site) = fixture();
    memory.put("b", 0, "Blueprint", &[]);
    memory.put(
        "b",
        1,
        "SpatialPrefabReferenceObjectData",
        &[
            ("Blueprint", ptr("a", 0)),
            (
                "BlueprintTransform",
                transform([[0., 0., -2.], [0., 3., 0.], [4., 0., 0.]], [10., 20., 30.]),
            ),
        ],
    );
    site.parents.push(Frame {
        bus: ("b".into(), 0),
        reference: ("b".into(), 1),
    });
    let bounds = read(&mut Graph::new(&mut memory), &site).unwrap();
    assert!(bounds.contains([22., 26., 28.]).unwrap());
    assert!(bounds.contains([38., 35., 24.]).unwrap());
    assert!(!bounds.contains([38.01, 26., 28.]).unwrap());
    assert!(!bounds.contains([22., 35.01, 28.]).unwrap());
    assert!(!bounds.contains([22., 26., 23.99]).unwrap());
}
#[test]
fn missing_ambiguous_unknown_or_invalid_shape_never_implies_outside() {
    for variant in 0..9 {
        let (mut memory, site) = fixture();
        match variant {
            0 => memory.put("a", 0, "Blueprint", &[]),
            1 => memory.put(
                "a",
                0,
                "Blueprint",
                &[(
                    "LinkConnections",
                    Value::Array(vec![
                        edge(local(1), VOLUME, local(2), 0),
                        edge(local(1), VOLUME, local(3), 0),
                    ]),
                )],
            ),
            2 => memory.0.get_mut(&("a".into(), 2)).unwrap().class = "SphereData".into(),
            _ => {
                let basis = if variant == 6 { [[0.; 3]; 3] } else { IDENTITY };
                let extent = match variant {
                    3 => 0.,
                    4 => -1.,
                    5 => f32::NAN,
                    _ => 1.,
                };
                let position = match variant {
                    7 => [f32::NAN, 0., 0.],
                    8 => [0., f32::INFINITY, 0.],
                    _ => [0.; 3],
                };
                memory.put(
                    "a",
                    2,
                    "OBBData",
                    &[
                        ("Transform", transform(basis, position)),
                        ("HalfExtents", vector([extent; 3])),
                    ],
                );
            }
        }
        memory.put("a", 3, "OBBData", &[]);
        assert!(
            read(&mut Graph::new(&mut memory), &site).is_err(),
            "variant {variant}"
        );
    }
}
