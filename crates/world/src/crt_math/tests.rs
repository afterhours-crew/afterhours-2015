// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Expected bit patterns come from the MSVCR120.dll exports themselves,
//! executed as x86-64 code (FMA3 flag set), never from a platform library.
//! Each table holds the special values and a seeded sample; the research
//! record compares the ports with the DLL over every f32 input (acosf, atanf,
//! cosf) and about 95.5 billion powf pairs (22 sweeps of 2^32 pairs with one
//! argument fixed, 1,006,632,680 random pairs and 52,441 special-value
//! pairs), with no difference.
use super::*;

fn check(name: &str, f: fn(f32) -> f32, cases: &[(u32, u32)]) {
    for &(input, expected) in cases {
        let got = f(f32::from_bits(input)).to_bits();
        assert_eq!(
            got, expected,
            "{name}({input:#010x}) = {got:#010x}, DLL {expected:#010x}"
        );
    }
}

/// Includes acos(-1), whose platform result differed on macOS (the scoring
/// Math test), and 0x3982c222, where macOS `acosf` is one unit higher.
const ACOSF: [(u32, u32); 34] = [
    (0x3f80_0000, 0x0000_0000),
    (0xbf80_0000, 0x4049_0fdb),
    (0x0000_0000, 0x3fc9_0fdb),
    (0x8000_0000, 0x3fc9_0fdb),
    (0x3f00_0000, 0x3f86_0a92),
    (0xbf00_0000, 0x4006_0a92),
    (0x3eff_ffff, 0x3f86_0a92),
    (0x0000_0001, 0x3fc9_0fdb),
    (0x327f_ffff, 0x3fc9_0fdb),
    (0x3280_0000, 0x3fc9_0fdb),
    (0x3f7f_ffff, 0x39b5_04f3),
    (0xbf7f_ffff, 0x4049_0a32),
    (0x3f80_0001, 0xffc0_0000),
    (0x7f80_0000, 0xffc0_0000),
    (0xff80_0000, 0xffc0_0000),
    (0x7fc0_0000, 0x7fc0_0000),
    (0x7f80_0001, 0x7fc0_0001),
    (0x3982_c222, 0x3fc9_07ae),
    (0xbe33_4c04, 0x3fdf_9716),
    (0x3da2_519a, 0x3fbe_e807),
    (0x3ea3_4932, 0x3f9f_83c6),
    (0xbb84_0541, 0x3fc9_93e0),
    (0x3e3c_d72d, 0x3fb1_522c),
    (0x3d9d_7e9f, 0x3fbf_3573),
    (0xbf7c_c764, 0x403e_e60b),
    (0x3f2e_45c2, 0x3f52_6f19),
    (0x3f59_e52c, 0x3f0d_7862),
    (0x3f3d_6a9f, 0x3f3c_e48f),
    (0xbec9_a086, 0x3ffc_df32),
    (0xbf26_40ec, 0x4011_c4aa),
    (0x3e93_425a, 0x3fa3_b83d),
    (0xbf26_2a10, 0x4011_bd27),
    (0x3e85_fa91, 0x3fa7_2c36),
    (0x3e0a_5818, 0x3fb7_b743),
];

/// Includes the drift-angle range boundaries 0.4375, 0.6875, 1.1875, 2.4375,
/// the ±π/2 cut-off and 0x39b89ba6, where macOS `atanf` is one unit higher.
const ATANF: [(u32, u32); 37] = [
    (0x0000_0000, 0x0000_0000),
    (0x8000_0000, 0x8000_0000),
    (0x0000_0001, 0x0000_0001),
    (0x3f80_0000, 0x3f49_0fdb),
    (0xbf80_0000, 0xbf49_0fdb),
    (0x3edf_ffff, 0x3ed3_2775),
    (0x3ee0_0000, 0x3ed3_2776),
    (0x3f2f_ffff, 0x3f1a_2f80),
    (0x3f30_0000, 0x3f1a_2f81),
    (0x3f97_ffff, 0x3f5e_f387),
    (0x3f98_0000, 0x3f5e_f387),
    (0x401b_ffff, 0x3f97_3ab9),
    (0x401c_0000, 0x3f97_3ab9),
    (0x5e99_0000, 0x3fc9_0fdb),
    (0x5e99_0001, 0x3fc9_0fdb),
    (0x7f7f_ffff, 0x3fc9_0fdb),
    (0x7f80_0000, 0x3fc9_0fdb),
    (0xff80_0000, 0xbfc9_0fdb),
    (0x7fc0_0000, 0x7fc0_0000),
    (0xff80_0001, 0xffc0_0001),
    (0x39b8_9ba6, 0x39b8_9ba5),
    (0xcb45_f286, 0xbfc9_0fda),
    (0x41ee_d1e1, 0x3fc4_c69a),
    (0xc6d4_8e78, 0xbfc9_0ea6),
    (0x3e04_421d, 0x3e03_87b4),
    (0x4de9_1a92, 0x3fc9_0fdb),
    (0xcd1e_56d7, 0xbfc9_0fdb),
    (0x3483_6aba, 0x3483_6aba),
    (0x33bc_945f, 0x33bc_945f),
    (0xc698_a50c, 0xbfc9_0e2d),
    (0x4ec4_99c0, 0x3fc9_0fdb),
    (0xb152_45e3, 0xb152_45e3),
    (0xc4be_563a, 0xbfc8_fa56),
    (0xd110_940b, 0xbfc9_0fdb),
    (0x45e2_6f37, 0x3fc9_0b55),
    (0x4cfa_bb56, 0x3fc9_0fdb),
    (0x4208_fdae, 0x3fc5_5355),
];

/// Includes 2^-13, 2^-7, π/4, the 2^31·π/2 reduction boundary, large
/// arguments and 0x3aa646e2, where macOS `cosf` is one unit higher.
const COSF: [(u32, u32); 43] = [
    (0x0000_0000, 0x3f80_0000),
    (0x8000_0000, 0x3f80_0000),
    (0x0000_0001, 0x3f80_0000),
    (0x3900_0000, 0x3f80_0000),
    (0x38ff_ffff, 0x3f80_0000),
    (0x3c00_0000, 0x3f7f_fe00),
    (0x3bff_ffff, 0x3f7f_fe00),
    (0x3f49_0fdb, 0x3f35_04f3),
    (0x3f49_0fdc, 0x3f35_04f2),
    (0x3fc9_0fdb, 0xb33b_bd2e),
    (0x4049_0fdb, 0xbf80_0000),
    (0x40c9_0fdb, 0x3f80_0000),
    (0x4f49_0fda, 0x3eaa_0353),
    (0x4f49_0fdb, 0x3f6d_e695),
    (0x4f49_0fdc, 0xbecf_e0c4),
    (0x5f00_0000, 0x3c41_551c),
    (0x7f7f_ffff, 0x3f5a_5f96),
    (0xff7f_ffff, 0x3f5a_5f96),
    (0x7f80_0000, 0xffc0_0000),
    (0xff80_0000, 0xffc0_0000),
    (0x7fc0_0000, 0x7fc0_0000),
    (0x7f80_0001, 0x7fc0_0001),
    (0x3aa6_46e2, 0x3f7f_fff2),
    (0x3ee1_dfca, 0x3f67_7d5f),
    (0x3e7f_f87a, 0x3f78_0b1c),
    (0xbf15_e458, 0x3f55_5b7e),
    (0x3e83_ed07, 0x3f77_8c75),
    (0xbf2c_c75b, 0x3f47_dfd0),
    (0x3f07_c332, 0x3f5c_d63f),
    (0xc77c_3b82, 0x3f34_9f4c),
    (0xc77c_e006, 0x3f6f_1da4),
    (0x476a_e587, 0xbf74_6306),
    (0xc75d_a338, 0xbeee_87f0),
    (0x4781_a8a5, 0xbf74_f6b5),
    (0xc647_9ec0, 0xbec7_d76d),
    (0xe8ed_aa44, 0x3f77_0953),
    (0x69fc_c73d, 0x3f6e_a7fa),
    (0x6c47_07a2, 0x3f56_9c7d),
    (0x6a9b_f0ec, 0xbf6d_52d2),
    (0xfb86_e0b1, 0xbf6a_b6a8),
    (0x60a3_0cec, 0x3f7d_4892),
    (0x55a4_fda5, 0x3f56_825e),
    (0xcfb3_36ca, 0xbf2b_381b),
];

/// Special pairs (signed zeros, infinities, NaN, negative x with integral
/// and non-integral y, the 1 ± 1/16 and 1.0625 boundaries, overflow and
/// underflow), pairs where macOS `powf` differs, and a seeded sample.
const POWF: [(u32, u32, u32); 41] = [
    (0x4000_0000, 0x4040_0000, 0x4100_0000),
    (0x3f80_0000, 0x7fc0_0000, 0x3f80_0000),
    (0x7fc0_0000, 0x0000_0000, 0x7fc0_0000),
    (0x8000_0000, 0xbf80_0000, 0xff80_0000),
    (0x0000_0000, 0xbf80_0000, 0x7f80_0000),
    (0x8000_0000, 0x4040_0000, 0x8000_0000),
    (0xbf80_0000, 0xff80_0000, 0xbf80_0000),
    (0xbf80_0000, 0x7f80_0000, 0x3f80_0000),
    (0x3f00_0000, 0xff80_0000, 0x7f80_0000),
    (0xff80_0000, 0x4040_0000, 0xff80_0000),
    (0xff80_0000, 0xc000_0000, 0x0000_0000),
    (0x7f80_0000, 0xbf00_0000, 0x0000_0000),
    (0xc000_0000, 0x3f00_0000, 0x7fc0_0000),
    (0xc000_0000, 0x4040_0000, 0xc100_0000),
    (0xc000_0000, 0x4b80_0001, 0x7f80_0000),
    (0x4120_0000, 0x42c8_0000, 0x7f80_0000),
    (0x4120_0000, 0xc2c8_0000, 0x0000_0000),
    (0x3f80_0001, 0x4b00_0000, 0x402d_f854),
    (0x3f7f_ffff, 0xcb00_0000, 0x3fd3_094d),
    (0x3f88_0000, 0x4000_0000, 0x3f90_8000),
    (0x3f87_ffff, 0x4000_0000, 0x3f90_7ffe),
    (0x3ed2_6fed, 0x4124_a73a, 0x38de_c4b7),
    (0x4aa2_3052, 0xc0d6_791c, 0x0000_0000),
    (0x4267_526e, 0x417e_d115, 0x6e15_d59f),
    (0x3515_8000, 0x4040_0000, 0x204b_f0c9),
    (0x48e7_c97e, 0xc152_21bb, 0x0000_0000),
    (0x484c_8668, 0xc1e4_8787, 0x0000_0000),
    (0x45ec_74ee, 0xc1a6_80a6, 0x0000_0000),
    (0x36d9_1fc1, 0xc16d_0576, 0x7f80_0000),
    (0x3f38_1cbb, 0xbec1_4720, 0x3f90_f606),
    (0x38af_e06f, 0x4179_b8be, 0x0000_0000),
    (0x3d4b_0728, 0xc192_5666, 0x671c_2820),
    (0x4752_31c6, 0xc152_bb18, 0x0000_0000),
    (0x3c23_32ec, 0x419c_f4aa, 0x0005_d0ff),
    (0x3c67_3020, 0xc1cf_4114, 0x7f80_0000),
    (0x4302_d299, 0x402f_6659, 0x491a_683c),
    (0x42bd_e9e0, 0xc1cd_e228, 0x0000_0000),
    (0x3f80_00ae, 0x43a5_7a4b, 0x3f80_e1b8),
    (0x3f84_1b3e, 0x4328_ed1f, 0x434f_5243),
    (0x3f71_4f07, 0xc224_e972, 0x4136_f19e),
    (0x3f79_7163, 0xc380_bb9f, 0x4447_30a8),
];

#[test]
fn acosf_matches_the_client_runtime() {
    check("acosf", acosf, &ACOSF);
}

#[test]
fn atanf_matches_the_client_runtime() {
    check("atanf", atanf, &ATANF);
}

#[test]
fn cosf_matches_the_client_runtime() {
    check("cosf", cosf, &COSF);
}

#[test]
fn powf_matches_the_client_runtime() {
    for &(x, y, expected) in &POWF {
        let got = powf(f32::from_bits(x), f32::from_bits(y)).to_bits();
        assert_eq!(
            got, expected,
            "powf({x:#010x}, {y:#010x}) = {got:#010x}, DLL {expected:#010x}"
        );
    }
}

/// The ports follow the FMA3 bodies; the SSE2 bodies round these inputs
/// differently (their DLL results are in the comments). The two bodies differ
/// on 18,018 of all f32 cosf inputs and on 2 of 268 million sampled powf pairs.
#[test]
fn ports_follow_the_fma3_bodies() {
    // SSE2 body: 0x3f7fffe0.
    assert_eq!(cosf(f32::from_bits(0x3b00_ff02)).to_bits(), 0x3f7f_ffdf);
    // SSE2 body: 0x6e15d59e.
    let p = powf(f32::from_bits(0x4267_526e), f32::from_bits(0x417e_d115));
    assert_eq!(p.to_bits(), 0x6e15_d59f);
    // SSE2 body: 0x204bf0ca.
    let p = powf(f32::from_bits(0x3515_8000), f32::from_bits(0x4040_0000));
    assert_eq!(p.to_bits(), 0x204b_f0c9);
}

#[test]
fn atan2f_is_built_from_atanf_and_keeps_c_special_values() {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    assert_eq!(atan2f(0.0, 1.0).to_bits(), 0);
    assert_eq!(atan2f(-0.0, 1.0).to_bits(), 0x8000_0000);
    assert_eq!(atan2f(0.0, -1.0), PI);
    assert_eq!(atan2f(-0.0, -1.0), -PI);
    assert_eq!(atan2f(1.0, 0.0), FRAC_PI_2);
    assert_eq!(atan2f(-1.0, -0.0), -FRAC_PI_2);
    assert_eq!(atan2f(f32::INFINITY, f32::INFINITY), FRAC_PI_4);
    assert_eq!(atan2f(f32::INFINITY, f32::NEG_INFINITY), 3.0 * FRAC_PI_4);
    assert_eq!(atan2f(1.0, f32::NEG_INFINITY), PI);
    assert!(atan2f(f32::NAN, 1.0).is_nan());
    // One per quadrant, against the f64 identity atan2(y, x) = ±π - atan(|y/x|).
    assert_eq!(atan2f(1.0, 1.0), atanf(1.0));
    assert_eq!(
        atan2f(1.0, -1.0),
        (std::f64::consts::PI - f64::from(atanf(1.0))) as f32
    );
    assert_eq!(
        atan2f(-3.0, -4.0),
        -((std::f64::consts::PI - f64::from(atanf(0.75))) as f32)
    );
    assert_eq!(
        atan2f(4.0, 3.0),
        (std::f64::consts::FRAC_PI_2 - f64::from(atanf(0.75))) as f32
    );
    // Accuracy over a sweep: within 4 units in the last place of the f64 value.
    for i in -200..=200 {
        let (y, x) = ((i as f32 * 0.37).sin(), (i as f32 * 0.37).cos());
        let exact = f64::from(y).atan2(f64::from(x)) as f32;
        let ulps = (atan2f(y, x).to_bits() as i64 - exact.to_bits() as i64).abs();
        assert!(ulps <= 4, "atan2f({y}, {x}): {ulps} ulps");
    }
}

#[test]
fn hypotf_is_the_rounded_f64_root() {
    assert_eq!(hypotf(3.0, 4.0), 5.0);
    assert_eq!(hypotf(-0.0, 0.0), 0.0);
    assert_eq!(hypotf(f32::MAX, f32::MAX), f32::INFINITY);
    assert_eq!(hypotf(f32::INFINITY, f32::NAN), f32::INFINITY);
    let tiny = f64::from(1e-30f32);
    assert_eq!(hypotf(1e-30, 1e-30), (tiny * tiny * 2.0).sqrt() as f32);
}
