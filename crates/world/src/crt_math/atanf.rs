// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Port of `atanf`, MSVCR120.dll RVA `0x83880` (body to `0x83abc`). The
//! argument is widened to f64 and reduced against one of four breakpoints;
//! a rational approximation follows. Constants are the DLL's (data at
//! `0x1800b0b90`, `0x1800b0d98`–`0x1800b0db8`, `0x1800b2500`–`0x1800b2530`,
//! `0x1800c2020`, `0x1800c2030`, `0x1800de020`).

const fn d(bits: u64) -> f64 {
    f64::from_bits(bits)
}

const ATAN_HALF: f64 = d(0x3fdd_ac67_0561_bb4f);
const ATAN_ONE: f64 = d(0x3fe9_21fb_5444_2d18);
const ATAN_THREE_HALVES: f64 = d(0x3fef_730b_d281_f69b);
const PI_OVER_2: f64 = d(0x3ff9_21fb_5444_2d18);
const P0: f64 = d(0x3f73_476a_758d_a22a);
const P1: f64 = d(0x3fc8_9e17_3a81_ee7f);
const P2: f64 = d(0x3fd2_fa53_1690_7834);
const Q0: f64 = d(0x3fd3_27e3_df2c_f2aa);
const Q1: f64 = d(0x3ff1_c587_93da_6ea4);
const Q2: f64 = d(0x3fec_777c_a210_53f0);
/// Above this magnitude the result is ±π/2 rounded to f32.
const LARGE: f64 = d(0x43d3_2000_0000_0000);

/// Arc tangent in radians, bit-identical to the client runtime's `atanf`.
/// NaN input returns itself, quieted (the error handler's default).
pub fn atanf(x: f32) -> f32 {
    let wide = f64::from(x);
    let magnitude_bits = wide.to_bits() & 0x7fff_ffff_ffff_ffff;
    let negative = wide.to_bits() >> 63 != 0;
    let a = wide.abs();
    let (lead, v) = if magnitude_bits < 0x3fdc_0000_0000_0000 {
        (0.0, a)
    } else if magnitude_bits < 0x3fe6_0000_0000_0000 {
        (ATAN_HALF, (a * 2.0 - 1.0) / (a + 2.0))
    } else if magnitude_bits < 0x3ff3_0000_0000_0000 {
        (ATAN_ONE, (a - 1.0) / (a + 1.0))
    } else if magnitude_bits < 0x4003_8000_0000_0000 {
        (ATAN_THREE_HALVES, (a - 1.5) / (a * 1.5 + 1.0))
    } else if magnitude_bits > 0x7ff0_0000_0000_0000 {
        return f32::from_bits(x.to_bits() | 0x0040_0000);
    } else if a > LARGE {
        let half_pi = if negative { -PI_OVER_2 } else { PI_OVER_2 };
        return half_pi as f32;
    } else {
        (PI_OVER_2, -1.0 / a)
    };
    let v2 = v * v;
    let numerator = ((v2 * P0 + P1) * v2 + P2) * (v2 * v);
    let denominator = (v2 * Q0 + Q1) * v2 + Q2;
    let result = lead - (numerator / denominator - v);
    (if negative { -result } else { result }) as f32
}
