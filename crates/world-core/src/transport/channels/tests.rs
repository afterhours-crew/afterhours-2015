// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

fn part(channel: u8, bytes: usize) -> Part {
    Part {
        channel,
        bytes: vec![0xa5; bytes],
    }
}

#[test]
fn selection_preserves_unknown_parts_in_order_without_copying() {
    let parts = [part(1, 19), part(0, 12), part(1, 3), part(7, 0)];
    let selected = channel_zero(&parts).unwrap();
    assert!(std::ptr::eq(
        selected.body.as_ptr(),
        parts[1].bytes.as_ptr()
    ));
    let opaque: Vec<_> = selected.opaque_parts().collect();
    assert_eq!(opaque, [&parts[0], &parts[2], &parts[3]]);
    for (actual, index) in opaque.iter().zip([0, 2, 3]) {
        assert!(std::ptr::eq(*actual, &parts[index]));
    }
}

#[test]
fn ambiguous_missing_and_unbounded_inputs_are_rejected() {
    for (parts, expected) in [
        (vec![], ChannelZeroError::Missing),
        (vec![part(1, 4)], ChannelZeroError::Missing),
        (vec![part(0, 12), part(0, 12)], ChannelZeroError::Multiple),
        (vec![part(0, 12), part(0, 8)], ChannelZeroError::Multiple),
        (vec![part(0, 12); MAX_PARTS + 1], ChannelZeroError::Bounds),
        (
            vec![part(0, 12), part(MAX_CHANNEL + 1, 3)],
            ChannelZeroError::Bounds,
        ),
        (vec![part(0, MAX_PART_BYTES + 1)], ChannelZeroError::Bounds),
        (
            vec![part(0, 12), part(1, MAX_DATAGRAM)],
            ChannelZeroError::Bounds,
        ),
    ] {
        assert_eq!(channel_zero(&parts).err(), Some(expected));
    }
}
