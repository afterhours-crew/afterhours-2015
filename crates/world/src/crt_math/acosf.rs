// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Port of `acosf`, MSVCR120.dll RVA `0x81dcc` (body to `0x82057`). Every
//! operation below is the instruction it replaces, in the same order and
//! precision; constants are the DLL's own (data at `0x1800b0b90`–`0x1800b0cb4`
//! for the preferred base `0x180000000`).

const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);
const PI_OVER_2: f64 = f64::from_bits(0x3ff9_21fb_5444_2d18);
const PI_OVER_2_TAIL: f64 = f64::from_bits(0x3c91_a626_3314_5c07);

/// Arc cosine in radians, bit-identical to the client runtime's `acosf`.
/// Out-of-domain input returns the error handler's default `0xffc00000`;
/// NaN input returns itself, quieted.
pub fn acosf(x: f32) -> f32 {
    let bits = x.to_bits();
    let negative = bits & 0x8000_0000 != 0;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127;
    if bits & 0x7fff_ffff > 0x7f80_0000 {
        return f32::from_bits(bits | 0x0040_0000);
    }
    if exponent < -26 {
        return f32::from_bits(0x3fc9_0fdb);
    }
    if exponent >= 0 {
        return if x == 1.0 {
            0.0
        } else if x == -1.0 {
            f32::from_bits(0x4049_0fdb)
        } else {
            f32::from_bits(0xffc0_0000)
        };
    }
    let y = if negative { -x } else { x };
    let transform = exponent >= -1;
    // |x| >= 0.5: acos via 2·asin(sqrt((1 - |x|)/2)); otherwise r = x².
    let (r, s) = if transform {
        let r = (1.0f32 - y) * 0.5f32;
        (r, r.sqrt())
    } else {
        (y * y, 0.0)
    };
    let mut u = f32::from_bits(0xbc5b_3fe1) - r * f32::from_bits(0x3b81_ce6b);
    u *= r;
    u -= f32::from_bits(0x3d67_8bdd);
    u *= r;
    u += f32::from_bits(0x3e3c_94dc);
    u *= r;
    u /= f32::from_bits(0x3f8d_6fa5) - r * f32::from_bits(0x3f56_1f0d);
    if !transform {
        let xu = f64::from(u * x);
        return (PI_OVER_2 - (f64::from(x) - (PI_OVER_2_TAIL - xu))) as f32;
    }
    if negative {
        let t = (f64::from(u * s) - PI_OVER_2_TAIL) + f64::from(s);
        return (PI - t * 2.0) as f32;
    }
    let s1 = f32::from_bits(s.to_bits() & 0xffff_0000);
    let p = (s * 2.0f32) * u;
    let c = ((r - s1 * s1) / (s1 + s)) * 2.0f32;
    (c + p) + s1 * 2.0f32
}
