// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Port of the FMA3 body of `cosf`, MSVCR120.dll RVA `0x88d20`–`0x88f3e`
//! (entered from the export at `0x88a40` when the runtime's FMA3 flag at
//! `0x1800e21d8` is set), with its large-argument reduction at RVA `0xa1680`.
//! Each `mul_add` is one `vfmadd`/`vfnmadd` instruction; every other
//! operation is a plain IEEE double operation in the DLL's order.

const fn d(bits: u64) -> f64 {
    f64::from_bits(bits)
}

const PI_OVER_4: u64 = 0x3fe9_21fb_5444_2d18;
const TWO_OVER_PI: f64 = d(0x3fe4_5f30_6dc9_c883);
const PI_OVER_2_HEAD: f64 = d(0x3ff9_21fb_5440_0000);
const PI_OVER_2_HEAD_TAIL: f64 = d(0x3dd0_b461_1a62_6331);
/// From here the inline two-term reduction gives way to [`reduce_large`].
const MEDIUM_LIMIT: u64 = 0x41e9_21fb_6000_0000;
const COS: [f64; 4] = [
    d(0x3fa5_5555_5555_5555),
    d(0xbf56_c16c_16c1_6c16),
    d(0x3efa_01a0_1a01_a019),
    d(0xbe92_7e4f_b778_9f5c),
];
const SIN: [f64; 4] = [
    d(0xbfc5_5555_5555_5555),
    d(0x3f81_1111_1111_1111),
    d(0xbf2a_01a0_1a01_a01a),
    d(0x3ec7_1de3_a556_c734),
];

/// Cosine of radians, bit-identical to the client runtime's `cosf` on a
/// processor with FMA3. Infinite input returns `0xffc00000`; NaN input
/// returns itself, quieted (the error helper at RVA `0xa18fc`).
pub fn cosf(x: f32) -> f32 {
    let bits = x.to_bits();
    if bits & 0x7f80_0000 == 0x7f80_0000 {
        return f32::from_bits(if bits & 0x007f_ffff == 0 {
            0xffc0_0000
        } else {
            bits | 0x0040_0000
        });
    }
    let a = f64::from(x).abs();
    let magnitude = a.to_bits();
    if magnitude <= PI_OVER_4 {
        if magnitude < 0x3f20_0000_0000_0000 {
            return (1.0 + d(0x0010_0000_0000_0000)) as f32;
        }
        if magnitude < 0x3f80_0000_0000_0000 {
            return (-(a * 0.5)).mul_add(a, 1.0) as f32;
        }
        return cos_polynomial(a) as f32;
    }
    let (r, region) = if magnitude < MEDIUM_LIMIT {
        let n = truncate(TWO_OVER_PI.mul_add(a, 0.5));
        let nf = f64::from(n);
        let head = (-nf).mul_add(PI_OVER_2_HEAD, a);
        (head - nf * PI_OVER_2_HEAD_TAIL, n as u64 & 3)
    } else {
        reduce_large(a)
    };
    let value = if region & 1 != 0 {
        let t = r * r;
        let p = t
            .mul_add(SIN[3], SIN[2])
            .mul_add(t, SIN[1])
            .mul_add(t, SIN[0]);
        p.mul_add(r * t, r)
    } else {
        cos_polynomial(r)
    };
    let sign = ((region + 1) >> 1) << 63;
    f64::from_bits(value.to_bits() ^ sign) as f32
}

/// `cvttsd2si` to a 32-bit register: out-of-range input gives `i32::MIN`.
fn truncate(value: f64) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

fn cos_polynomial(r: f64) -> f64 {
    let t = r * r;
    let lead = 1.0 - t * 0.5;
    let p = t
        .mul_add(COS[3], COS[2])
        .mul_add(t, COS[1])
        .mul_add(t, COS[0]);
    p.mul_add(t * t, lead)
}

/// The binary expansion of 1/(2π): word k holds bits 32k..32k+31 of the
/// integer whose top bit is the first set bit of the fraction (DLL data at
/// `0x1800c0650`, read as little-endian words). The highest 1198 of its 1202
/// bits equal 1/(2π); the f32 range reads bytes 119 to 154 only.
const INV_TWO_PI_WORDS: [u32; 40] = [
    0xc11b_f1e0,
    0x7421_580c,
    0x7ec4_7e35,
    0x4ba9_afed,
    0xe7de_294a,
    0xc5ec_f41c,
    0xeb1f_af97,
    0xa8b5_d49e,
    0xfd9a_797f,
    0x26dd_3d18,
    0xfb3c_9f2c,
    0xb47d_b4d9,
    0x462d_6829,
    0x603f_bcbc,
    0x5fff_7816,
    0xa0ec_7fe2,
    0x7e2e_f7e4,
    0xe7d2_7211,
    0x58e6_0d4c,
    0xf904_e647,
    0xc09a_d17d,
    0x1213_a671,
    0xd7d4_baed,
    0x9cfb_a208,
    0xac72_c4a6,
    0x4873_f877,
    0xbba8_2746,
    0x4b80_1924,
    0xb8e9_0937,
    0x1586_dc91,
    0x8eaf_7aef,
    0x4107_f945,
    0x5664_f10e,
    0x7703_6d8a,
    0x5f47_d4d3,
    0x54a7_f09d,
    0x0db9_3910,
    0x0002_8be6,
    0x0000_0000,
    0x0000_0000,
];

/// Unaligned little-endian 64-bit read at byte `offset` of the table.
fn table_u64(offset: usize) -> u64 {
    (0..8).fold(0u64, |value, i| {
        let byte = offset + i;
        let word = INV_TWO_PI_WORDS[byte / 4];
        value | u64::from((word >> (8 * (byte % 4))) as u8) << (8 * i)
    })
}

/// Port of RVA `0xa1680`: Payne–Hanek reduction of a positive finite `a` of
/// at least 2^31·π/2 by π/2. Returns the reduced argument and the quadrant.
fn reduce_large(a: f64) -> (f64, u64) {
    let bits = a.to_bits();
    let exponent = (bits >> 52).wrapping_sub(1023);
    let offset = 0x86 - (exponent >> 3) as usize;
    let mantissa = (bits << 12 >> 12) | 1 << 52;
    let product = |word: u64| u128::from(word) * u128::from(mantissa);
    let p0 = product(table_u64(offset));
    let p1 = product(table_u64(offset + 8));
    let p2 = product(table_u64(offset + 16));
    let mut low = p0 as u64;
    let (middle, carry) = (p1 as u64).overflowing_add((p0 >> 64) as u64);
    let mut middle = middle;
    let mut high = ((p1 >> 64) as u64)
        .wrapping_add(u64::from(carry))
        .wrapping_add(p2 as u64);
    let fraction_shift = 0x36 - (exponent & 7);
    let mut region = high >> fraction_shift;
    let round_up = (high >> (fraction_shift - 1)) & 1 != 0;
    let mut sign = 0u64;
    if round_up {
        high = !high;
        middle = !middle;
        low = !low;
        sign = 1 << 63;
    }
    region = (region + u64::from(round_up)) & 3;
    let keep = (exponent & 7) + 10;
    high = high << keep >> keep;
    let mut scale = keep.wrapping_sub(64);
    // `bsr` leaves its destination unchanged for a zero source; the f32
    // range never reaches that case, which needs 64 zero product bits.
    let bsr = |value: u64, previous: u64| {
        if value == 0 {
            previous
        } else {
            u64::from(63 - value.leading_zeros())
        }
    };
    let mut top = bsr(high, scale);
    if high == 0 {
        high = middle;
        middle = low;
        low = 0;
        top = bsr(high, top);
        scale = scale.wrapping_sub(64);
    }
    scale = scale.wrapping_add(top);
    let shift = top.wrapping_sub(52) as i64;
    // Shift counts are taken modulo 64, as by the x86 shift instructions.
    if shift > 0 {
        let s = shift as u32;
        let spill = high;
        high = high.wrapping_shr(s);
        middle = middle.wrapping_shr(s) | spill.wrapping_shl(64 - s);
    } else if shift < 0 {
        let s = shift.unsigned_abs() as u32;
        let spill = middle;
        high = high.wrapping_shl(s) | spill.wrapping_shr(64u32.wrapping_sub(s));
        middle = middle.wrapping_shl(s) | low.wrapping_shr(64u32.wrapping_sub(s));
    }
    scale = scale.wrapping_add(1023);
    let head = f64::from_bits((high & !(1 << 52)) | sign | scale << 52);
    let normalise = 64u64.wrapping_sub(bsr(middle, scale << 52));
    middle = middle.wrapping_shl(normalise as u32) >> 12;
    let tail_scale = scale.wrapping_sub(normalise.wrapping_add(52));
    let tail = f64::from_bits(middle | sign | tail_scale << 52);

    let pi_over_2 = d(0x3ff9_21fb_5444_2d18);
    let split = f64::from_bits(head.to_bits() & 0xffff_ffff_f800_0000);
    let rest = head - split;
    let product = head * pi_over_2;
    let mut error = split * d(0x3ff9_21fb_5000_0000) - product;
    error = rest.mul_add(d(0x3ff9_21fb_5000_0000), error);
    error = split.mul_add(d(0x3e51_10b4_6000_0000), error);
    error = rest.mul_add(d(0x3e51_10b4_6000_0000), error);
    let tail_product = head.mul_add(d(0x3c91_a626_3314_5c06), tail * pi_over_2);
    error += tail_product;
    (product + error, region)
}
