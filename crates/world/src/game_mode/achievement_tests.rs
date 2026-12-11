// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Proposal: specs/proposals/rep-level-achievement-calls.md.
use super::*;

fn award(flat: u16, flag: bool) -> Call {
    Call {
        target: 186,
        selector: 81,
        serial: Serial::new(48).unwrap(),
        method: 0,
        reference: Some(125),
        arguments: Arguments::Achievement {
            bundle: 1,
            flat,
            flag,
        },
    }
}

/// The official call (mro-easy 385.642 s, gameplay s81 m0 with the player
/// reference): mode 2, bundle 1, flat 6, flag 0; 26 argument bits, then
/// three alignment bits (a29).
#[test]
fn achievement_award_encodes_the_asset_reference_then_the_flag() {
    for (flat, flag) in [(6u16, false), (44, false), (4095, true)] {
        let body = award(flat, flag).encode().unwrap();
        let bytes = body.bytes();
        let span = nfs_protocol::world::BitSpan::new(bytes, 0, bytes.len() * 8).unwrap();
        // Two envelope words, the count, two 13-bit references, the length.
        let payload = 64 + 8 + 26 + 9;
        assert_eq!(span.read_u32(64, 8).unwrap(), 2);
        assert_eq!(span.read_u32(72, 13).unwrap(), 186);
        assert_eq!(span.read_u32(85, 13).unwrap(), 125);
        // 77 payload bits round up to 10 bytes: 3 alignment bits.
        assert_eq!(span.read_u32(payload - 9, 9).unwrap(), 10);
        assert_eq!(span.read_u32(payload, 9).unwrap(), 81);
        assert_eq!(span.read_u32(payload + 19, 32).unwrap(), 0);
        let args = payload + 9 + 10 + 32;
        assert_eq!(span.read_u32(args, 2).unwrap(), 2);
        assert_eq!(span.read_u32(args + 2, 11).unwrap(), 1);
        assert_eq!(span.read_u32(args + 13, 12).unwrap(), u32::from(flat));
        assert_eq!(span.read_u32(args + 25, 1).unwrap(), u32::from(flag));
        assert_eq!(span.read_u32(args + 26, 3).unwrap(), 0);
    }
}

#[test]
fn achievement_award_needs_method_zero_the_player_and_bounded_identities() {
    let call = award(6, false);
    for bad in [
        Call { method: 1, ..call },
        Call {
            reference: None,
            ..call
        },
    ] {
        assert_eq!(bad.encode(), Err(Error::Shape));
    }
    for (bundle, flat) in [(0, 6), (2048, 6), (1, 4096)] {
        let bad = Call {
            arguments: Arguments::Achievement {
                bundle,
                flat,
                flag: false,
            },
            ..call
        };
        assert_eq!(bad.encode(), Err(Error::Bound));
    }
}
