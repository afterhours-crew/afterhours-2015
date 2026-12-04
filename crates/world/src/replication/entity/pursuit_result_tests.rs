// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use creation::{Asset, Catalog, Content, Creation, Prefix};

fn profile() -> Profile {
    Profile::new(&[Kind::Root, Kind::RpcPursuitResult, Kind::BoolProperty]).unwrap()
}

fn wire(creation: bool, words: Option<[u32; 2]>, tag: Option<u8>) -> BitWriter {
    // Independent construction in paired native callback order, followed by an
    // unrelated property to expose bit-boundary mistakes.
    let mut w = BitWriter::new();
    if creation {
        w.put(1, 16).put(2, 9).put(9, 10).put(0, 13);
        w.put(3, 9).put(9, 10);
        w.put(0x80000001, 32).put(0xffffffff, 32).put(7, 3);
        w.put(1, 1).put(0, 1);
    }
    w.put(0, 1).put(1, 1);
    w.put(u64::from(words.is_some()), 1);
    if let Some(words) = words {
        w.put(u64::from(words[0]), 32).put(u64::from(words[1]), 32);
    }
    w.put(u64::from(tag.is_some()), 1);
    if let Some(tag) = tag {
        w.put(u64::from(tag), 3);
    }
    w.put(1, 1).put(1, 1).put(1, 1);
    w
}

#[test]
fn pursuit_result_exact_initial_and_update_widths_preserve_unknown_values() {
    let profile = profile();
    for creation in [false, true] {
        let wire = wire(creation, Some([0xffffffff, 0x80000000]), Some(6));
        let decoded = Body::decode(wire.span(), &profile, creation).unwrap();
        assert_eq!(decoded.initial_bits, creation.then_some(136));
        assert_eq!(decoded.bits, if creation { 210 } else { 74 });
        assert_eq!(decoded.bits, wire.len());
        assert_eq!(
            decoded.body.updates[1],
            Some(Update::PursuitResult(PursuitResultUpdate {
                words: Some([0xffffffff, 0x80000000]),
                tag: Some(6),
            }))
        );
        assert_eq!(
            decoded.body.updates[2],
            Some(Update::BoolProperty(Some(true)))
        );
        if let Some(initial) = &decoded.body.initial {
            assert_eq!(
                initial[1],
                Initial::RpcPursuitResult {
                    rpc: Rpc {
                        selector: 3,
                        serial: Serial::new(9).unwrap(),
                    },
                    snapshot: PursuitResultSnapshot {
                        words: [0x80000001, 0xffffffff],
                        tag: 7,
                    },
                }
            );
            assert_eq!(initial[1].rpc().unwrap().selector, 3);
        }
        assert_eq!(decoded.body.encode(&profile).unwrap(), wire);
        let mut following = wire.clone();
        following.put(0xabc, 12);
        assert_eq!(
            Body::decode(following.span(), &profile, creation).unwrap(),
            decoded
        );
        for end in 0..wire.len() {
            assert!(Body::decode(wire.span().slice(0, end).unwrap(), &profile, creation).is_err());
        }
    }
}

#[test]
fn pursuit_result_presence_is_independent_and_zero_is_not_absence() {
    let profile = profile();
    for words in [None, Some([0, 0]), Some([u32::MAX, 42])] {
        for tag in [None, Some(0), Some(7)] {
            let wire = wire(false, words, tag);
            let decoded = Body::decode(wire.span(), &profile, false).unwrap();
            assert_eq!(
                decoded.bits,
                7 + usize::from(words.is_some()) * 64 + usize::from(tag.is_some()) * 3
            );
            assert_eq!(
                decoded.body.updates[1],
                Some(Update::PursuitResult(PursuitResultUpdate { words, tag }))
            );
            assert_eq!(decoded.body.encode(&profile).unwrap(), wire);
        }
    }
    let absent = Body {
        initial: None,
        updates: vec![None, None, None],
    };
    let encoded = absent.encode(&profile).unwrap();
    assert_eq!(encoded.len(), 3);
    assert_eq!(
        Body::decode(encoded.span(), &profile, false).unwrap().body,
        absent
    );
}

#[test]
fn pursuit_result_rejects_invalid_tags_and_types_without_mutating_objects() {
    let profile = profile();
    let first_wire = wire(true, Some([1, 2]), Some(3));
    let first = Body::decode(first_wire.span(), &profile, true)
        .unwrap()
        .body;
    let first_before = first.clone();
    let other_wire = wire(true, Some([7, 8]), Some(0));
    let other = Body::decode(other_wire.span(), &profile, true)
        .unwrap()
        .body;
    assert_ne!(first.updates, other.updates);
    for bad_tag in [8, u8::MAX] {
        let mut invalid = other.clone();
        let Initial::RpcPursuitResult { snapshot, .. } = &mut invalid.initial.as_mut().unwrap()[1]
        else {
            panic!()
        };
        snapshot.tag = bad_tag;
        let before = invalid.clone();
        assert_eq!(invalid.encode(&profile), Err(Error::Bound));
        assert_eq!(invalid, before);
        let mut invalid = other.clone();
        invalid.updates[1] = Some(Update::PursuitResult(PursuitResultUpdate {
            words: Some([9, 10]),
            tag: Some(bad_tag),
        }));
        let before = invalid.clone();
        assert_eq!(invalid.encode(&profile), Err(Error::Bound));
        assert_eq!(invalid, before);
    }
    let mut invalid = other.clone();
    invalid.updates[1] = Some(Update::Noop);
    assert_eq!(invalid.encode(&profile), Err(Error::TypeMismatch));
    let wrong_profile = Profile::new(&[Kind::Root, Kind::Rpc, Kind::BoolProperty]).unwrap();
    assert_eq!(other.encode(&wrong_profile), Err(Error::TypeMismatch));
    for end in 0..other_wire.len() {
        assert!(Body::decode(other_wire.span().slice(0, end).unwrap(), &profile, true).is_err());
        assert_eq!(first, first_before);
    }
    assert_eq!(first.encode(&profile).unwrap(), first_wire);
    assert_eq!(other.encode(&profile).unwrap(), other_wire);
}

#[test]
/// The busted sequence's result is owned state (#409): its tag changes (2,
/// then 4, ref-mro 614-621 s) merge into what a snapshot repeats.
fn pursuit_result_state_keeps_the_last_tag_and_words() {
    let asset = Asset {
        bundle: 1,
        type_id: 1,
        local_index: 0,
    };
    let content = Content::new(
        vec![Catalog::new(1, &[(1, 1)]).unwrap()],
        vec![(asset, profile())],
    )
    .unwrap();
    let creation = Creation {
        prefix: Prefix {
            parent: None,
            blueprint: 0,
            sub_id: 0,
            owner: None,
            asset,
        },
        body: Body::decode(wire(true, None, None).span(), &profile(), true)
            .unwrap()
            .body,
    };
    let mut state = state::State::new(creation, &content, |_| true).unwrap();
    let tag = |tag| {
        vec![
            None,
            Some(Update::PursuitResult(PursuitResultUpdate {
                words: None,
                tag: Some(tag),
            })),
            None,
        ]
    };
    state.apply(tag(2)).unwrap();
    state.apply(tag(4)).unwrap();
    assert_eq!(
        state.snapshot().body.updates[1],
        Some(Update::PursuitResult(PursuitResultUpdate {
            words: None,
            tag: Some(4),
        }))
    );
}
