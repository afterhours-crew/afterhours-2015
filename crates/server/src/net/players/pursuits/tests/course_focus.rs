// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The pursuit pass's racer focus for tests of other modules (the event
//! tests' race courses, `events::tests::restart_roadblocks`).

use super::*;

/// Give the pursuit pass `racer` at rest at `position`, facing +x, in place
/// of the traffic focus.
pub(in crate::net::players) fn focus_at(
    listener: &mut PlayerListener,
    racer: u16,
    position: [f32; 3],
) {
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: racer,
        position,
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
}
