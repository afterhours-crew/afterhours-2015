// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Regression tests for the server call sites that use `nfs_world::crt_math`.
//! Each drives the call site with an input on which the platform maths
//! library of an Apple-silicon macOS build differs from the client runtime
//! (MSVCR120.dll, SHA-256 `753ac30c…2632a6`, run under Rosetta 2 with its
//! FMA3 flag set); putting the platform function back makes the test fail on
//! that host.
use nfs_server::{activities::facing, map_feed::heading};

#[test]
fn facing_compares_against_the_client_runtime_cosine() {
    // 49°·π/180 is 0x3f5aef22; its cosine is 0x3f27f37b in the DLL and
    // 0x3f27f37c in macOS libm. Forward (1, e, 0) normalizes to an x of
    // exactly 0x3f27f37b, so the forward is inside the cone only with the
    // client's cosine.
    let reference = [1., 0., 0.];
    let forward = [1., f32::from_bits(0x3f93_3f47), 0.];
    assert!(facing(reference, forward, 49.));
    // 74°: DLL 0x3e8d2054, macOS 0x3e8d2055, the same class of edge.
    assert!(facing(
        reference,
        [1., f32::from_bits(0x405f_31d1), 0.],
        74.
    ));
    // Related: a narrower cone excludes the same forward on every host.
    assert!(!facing(reference, forward, 48.));
}

#[test]
fn map_heading_uses_the_client_runtime_arctangent() {
    // atan2(x, 1) = atanf(x): for x = 0x39b89ba6 the DLL gives 0x39b89ba5
    // and macOS libm 0x39b89ba6. The heading is that angle in degrees.
    let dll_atan = f32::from_bits(0x39b8_9ba5);
    let h = heading([f32::from_bits(0x39b8_9ba6), 0., -1.]).unwrap();
    assert_eq!(h.to_bits(), dll_atan.to_degrees().to_bits());
    assert_eq!(h.to_bits(), 0x3ca5_4509);
    // The same class: x = 0x3a46dcee, DLL atanf 0x3a46dceb.
    let h = heading([f32::from_bits(0x3a46_dcee), 0., -1.]).unwrap();
    assert_eq!(h.to_bits(), 0x3d32_0809);
    // Related: a left turn of the same size wraps to just under 360.
    let h = heading([-f32::from_bits(0x39b8_9ba6), 0., -1.]).unwrap();
    assert_eq!(h, (-dll_atan.to_degrees()).rem_euclid(360.));
}
