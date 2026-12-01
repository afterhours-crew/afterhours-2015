// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Port of the FMA3 body of `powf`, MSVCR120.dll RVA `0x96c85`–`0x97234`
//! (entered from the export at `0x966b0` when the runtime's FMA3 flag at
//! `0x1800e21d8` is set). The result is exp(y·ln|x|) in f64 from a 257-entry
//! logarithm table and a 64-entry exponential table. For x within 1/16 of 1
//! the body computes the logarithm by a series and then continues in the
//! SSE2 exponential at RVA `0x967b1`; [`exp_sse2`] keeps that path.

const fn d(bits: u64) -> f64 {
    f64::from_bits(bits)
}

const LN2: f64 = d(0x3fe6_2e42_fefa_39ef);
const ONE_THIRD: f64 = d(0x3fd5_5555_5555_5555);
const ONE_SIXTH: f64 = d(0x3fc5_5555_5555_5555);
const SIXTY_FOUR_OVER_LN2: f64 = d(0x4057_1547_652b_82fe);
const LN2_OVER_SIXTY_FOUR: f64 = d(0x3f86_2e42_fefa_39ef);
/// Above this y·ln|x| the result overflows to infinity.
const OVERFLOW: f64 = d(0x4056_2e43_0000_0000);
/// At or below this y·ln|x| the result underflows to zero.
const UNDERFLOW: f64 = d(0xc059_d1da_0000_0000);
/// Series coefficients for ln(1 + f), |f| < 1/16, in v = 2f/(f + 2):
/// lane 0 multiplies v³ and lane 1 multiplies v⁷.
const SERIES: [(f64, f64); 2] = [
    (d(0x3f89_9999_99ba_c6d4), d(0x3fb5_5555_5555_54e6)),
    (d(0x3f3c_8034_c85d_fff0), d(0x3f62_4923_07f1_519f)),
];
const SIGN: u32 = 0x8000_0000;

/// x raised to y, bit-identical to the client runtime's `powf` on a
/// processor with FMA3. Domain and range errors return the defaults the
/// runtime passes to its error handler (for example `0x7fc00000` for a
/// negative x with a non-integral y).
pub fn powf(x: f32, y: f32) -> f32 {
    let (xb, yb) = (x.to_bits(), y.to_bits());
    let (ax, ay) = (xb & 0x7fff_ffff, yb & 0x7fff_ffff);
    if ay >= 0x7f80_0000 {
        return y_not_finite(xb, yb, ax, ay);
    }
    if ay <= 0x3f80_0000 {
        if ay == 0 {
            return if ax > 0x7f80_0000 { quiet(xb) } else { 1.0 };
        }
        if yb == 0x3f80_0000 {
            return x;
        }
    }
    if ax >= 0x7f80_0000 {
        return x_not_finite(xb, yb, ay);
    }
    let (xw, yw) = (f64::from(x), f64::from(y));
    let mut sign = 0;
    if (xb as i32) < 0x3f88_0000 {
        if (xb as i32) <= 0 {
            if ax == 0 {
                return zero_x(xb, yb, ay);
            }
            if ay & 0x7f80_0000 <= 0x4b00_0000 {
                match integer(y) {
                    None => return f32::from_bits(0x7fc0_0000),
                    Some(n) if n & 1 != 0 => sign = SIGN,
                    Some(_) => {}
                }
            }
        }
        let f = xw - 1.0;
        if f.abs() < d(0x3fb0_0000_0000_0000) {
            return exp_sse2(yw * log_near_one(f), sign);
        }
    }
    exp_fma(yw * log_fma(xw), sign)
}

/// `cvtss2si` (round to nearest even) followed by `cvtsi2ss` and an
/// equality test; called only for |y| < 2^24.
fn integer(y: f32) -> Option<i32> {
    let n = y.round_ties_even() as i32;
    (n as f32 == y).then_some(n)
}

/// `addss` of a NaN with itself returns it quieted.
fn quiet(bits: u32) -> f32 {
    f32::from_bits(bits | 0x0040_0000)
}

/// RVA `0x96cd6`: ln|x| from the 257-entry tables.
fn log_fma(xw: f64) -> f64 {
    let bits = xw.to_bits();
    let mantissa = bits & 0x000f_ffff_ffff_ffff;
    let index = (mantissa >> 44) + ((mantissa >> 43) & 1);
    let fraction = f64::from_bits(mantissa | 0x3fe0_0000_0000_0000);
    let nearest = f64::from_bits((index | 0x3fe00) << 44);
    let exponent = ((bits & 0x7ff0_0000_0000_0000) >> 52) as i32 - 1023;
    let index = index as usize;
    // Entry j of the DLL's table at 0x1800be3c0 is this quotient, correctly
    // rounded, for all 257 entries.
    let reciprocal = 512.0 / f64::from(256 + index as u32);
    let r = (nearest - fraction) * reciprocal;
    let p = ONE_THIRD.mul_add(r, 0.5).mul_add(r, 1.0);
    let q = r * p;
    (f64::from(exponent) * LN2 + d(LN_ONE_PLUS_J_OVER_256[index])) - q
}

/// RVA `0x96e7d`: ln(1 + f) for |f| < 1/16.
fn log_near_one(f: f64) -> f64 {
    let u = f / (f + 2.0);
    let uf = u * f;
    let v = u + u;
    let v2 = v * v;
    let low = v2 * SERIES[0].0 + SERIES[0].1;
    let high = v2 * SERIES[1].0 + SERIES[1].1;
    let v3 = v * v2;
    let v7 = (v2 * v2) * v3;
    let s = (v3 * low + v7 * high) - uf;
    f + s
}

/// The range checks shared by both exponentials; `None` continues.
fn out_of_range(t: f64, sign: u32) -> Option<f32> {
    if t > OVERFLOW {
        Some(f32::from_bits(0x7f80_0000 | sign))
    } else if t <= UNDERFLOW || t.is_nan() {
        Some(f32::from_bits(sign))
    } else {
        None
    }
}

/// `cvtpd2dq` with the default rounding mode; |t·64/ln 2| < 2^14 here.
fn nearest(value: f64) -> i32 {
    value.round_ties_even() as i32
}

/// Scale `p` by 2^(n >> 6) through the exponent field, then round to f32.
fn finish(p: f64, n: i32, sign: u32) -> f32 {
    let scaled = p.to_bits().wrapping_add((i64::from(n >> 6) as u64) << 52);
    f32::from_bits((f64::from_bits(scaled) as f32).to_bits() | sign)
}

/// RVA `0x96d6c`: e^t with fused multiply-adds.
fn exp_fma(t: f64, sign: u32) -> f32 {
    if let Some(result) = out_of_range(t, sign) {
        return result;
    }
    let n = nearest(t * SIXTY_FOUR_OVER_LN2);
    let r = (-f64::from(n)).mul_add(LN2_OVER_SIXTY_FOUR, t);
    let p = r * ONE_SIXTH.mul_add(r, 0.5).mul_add(r, 1.0);
    let scale = d(TWO_POW_J_OVER_64[(n & 63) as usize]);
    finish(p.mul_add(scale, scale), n, sign)
}

/// RVA `0x967b1`: e^t without fused operations (the SSE2 body's tail).
fn exp_sse2(t: f64, sign: u32) -> f32 {
    if let Some(result) = out_of_range(t, sign) {
        return result;
    }
    let n = nearest(t * SIXTY_FOUR_OVER_LN2);
    let r = t - f64::from(n) * LN2_OVER_SIXTY_FOUR;
    let p = (r * r) * (r * ONE_SIXTH + 0.5) + r;
    let scale = d(TWO_POW_J_OVER_64[(n & 63) as usize]);
    finish(p * scale + scale, n, sign)
}

/// RVA `0x96ef0`: x is ±0.
fn zero_x(xb: u32, yb: u32, ay: u32) -> f32 {
    let magnitude = if (yb as i32) < 0 { 0x7f80_0000 } else { 0 };
    f32::from_bits(odd_sign(yb, ay, xb & SIGN) | magnitude)
}

/// `sign` when y is an odd integer below 2^24 in magnitude, otherwise 0.
fn odd_sign(yb: u32, ay: u32, sign: u32) -> u32 {
    if ay & 0x7f80_0000 > 0x4b00_0000 {
        return 0;
    }
    match integer(f32::from_bits(yb)) {
        Some(n) if n & 1 != 0 => sign,
        _ => 0,
    }
}

/// RVA `0x97020`: y is infinite or NaN.
fn y_not_finite(xb: u32, yb: u32, ax: u32, ay: u32) -> f32 {
    if ay > 0x7f80_0000 {
        return if xb == 0x3f80_0000 { 1.0 } else { quiet(yb) };
    }
    if ax > 0x7f80_0000 {
        return quiet(xb);
    }
    if ax == 0x3f80_0000 {
        // The DLL keeps the sign of x when y is -inf.
        return f32::from_bits(xb & (yb | 0x7fff_ffff));
    }
    let below_one = ax < 0x3f80_0000;
    f32::from_bits(if (yb & SIGN != 0) == below_one {
        0x7f80_0000
    } else {
        0
    })
}

/// RVA `0x96f80`: x is infinite or NaN, y finite, nonzero and not 1.
fn x_not_finite(xb: u32, yb: u32, ay: u32) -> f32 {
    let negative_y = (yb as i32) < 0;
    match xb {
        0x7f80_0000 => f32::from_bits(if negative_y { 0 } else { 0x7f80_0000 }),
        0xff80_0000 => {
            let magnitude = if negative_y { 0 } else { 0x7f80_0000 };
            f32::from_bits(odd_sign(yb, ay, SIGN) | magnitude)
        }
        _ => quiet(xb),
    }
}

/// Entry j is ln(1 + j/256) rounded to the nearest double (DLL data at `0x1800b9670`).
const LN_ONE_PLUS_J_OVER_256: [u64; 257] = [
    0x0000_0000_0000_0000,
    0x3f6f_f00a_a2b1_0bc0,
    0x3f7f_e02a_6b10_6789,
    0x3f87_dc47_5f81_0a77,
    0x3f8f_c0a8_b0fc_03e4,
    0x3f93_cea4_4346_a575,
    0x3f97_b91b_07d5_b11b,
    0x3f9b_9fc0_27af_9198,
    0x3f9f_829b_0e78_3300,
    0x3fa1_b0d9_8923_d980,
    0x3fa3_9e87_b9fe_bd60,
    0x3fa5_8a5b_afc8_e4d5,
    0x3fa7_7458_f632_dcfc,
    0x3fa9_5c83_0ec8_e3eb,
    0x3fab_42dd_7119_71bf,
    0x3fad_276b_8adb_0b52,
    0x3faf_0a30_c011_62a6,
    0x3fb0_7598_3598_e471,
    0x3fb1_6536_eea3_7ae1,
    0x3fb2_53f6_2f0a_1417,
    0x3fb3_41d7_961b_d1d1,
    0x3fb4_2edc_bea6_46f0,
    0x3fb5_1b07_3f06_183f,
    0x3fb6_0658_a937_50c4,
    0x3fb6_f0d2_8ae5_6b4c,
    0x3fb7_da76_6d7b_12cd,
    0x3fb8_c345_d631_9b21,
    0x3fb9_ab42_4620_33ad,
    0x3fba_926d_3a4a_d563,
    0x3fbb_78c8_2bb0_eda1,
    0x3fbc_5e54_8f5b_c743,
    0x3fbd_4313_d66c_b35d,
    0x3fbe_2707_6e2a_f2e6,
    0x3fbf_0a30_c011_62a6,
    0x3fbf_ec91_31db_eabb,
    0x3fc0_6715_12ca_596e,
    0x3fc0_d77e_7cd0_8e59,
    0x3fc1_4785_8467_42ac,
    0x3fc1_b72a_d52f_67a0,
    0x3fc2_266f_190a_5acb,
    0x3fc2_9552_f81f_f523,
    0x3fc3_03d7_18e4_7fd3,
    0x3fc3_71fc_201e_8f74,
    0x3fc3_dfc2_b0ec_c62a,
    0x3fc4_4d2b_6ccb_7d1e,
    0x3fc4_ba36_f39a_55e5,
    0x3fc5_26e5_e3a1_b438,
    0x3fc5_9338_d998_2086,
    0x3fc5_ff30_70a7_93d4,
    0x3fc6_6acd_4272_ad51,
    0x3fc6_d60f_e719_d21d,
    0x3fc7_40f8_f540_37a5,
    0x3fc7_ab89_0210_d909,
    0x3fc8_15c0_a143_57eb,
    0x3fc8_7fa0_6520_c911,
    0x3fc8_e928_de88_6d41,
    0x3fc9_525a_9cf4_56b4,
    0x3fc9_bb36_2e7d_fb83,
    0x3fca_23bc_1fe2_b563,
    0x3fca_8bec_fc88_2f19,
    0x3fca_f3c9_4e80_bff3,
    0x3fcb_5b51_9e8f_b5a4,
    0x3fcb_c286_742d_8cd6,
    0x3fcc_2968_558c_18c1,
    0x3fcc_8ff7_c79a_9a22,
    0x3fcc_f635_4e09_c5dc,
    0x3fcd_5c21_6b4f_bb91,
    0x3fcd_c1bc_a0ab_ec7d,
    0x3fce_2707_6e2a_f2e6,
    0x3fce_8c02_52aa_5a60,
    0x3fce_f0ad_cbdc_5936,
    0x3fcf_550a_564b_7b37,
    0x3fcf_b918_6d5e_3e2b,
    0x3fd0_0e6c_45ad_501d,
    0x3fd0_4025_94b4_d041,
    0x3fd0_71b8_5fcd_590d,
    0x3fd0_a324_e273_90e3,
    0x3fd0_d46b_579a_b74b,
    0x3fd1_058b_f9ae_4ad5,
    0x3fd1_3687_0293_a8b0,
    0x3fd1_675c_abab_a60e,
    0x3fd1_980d_2dd4_236f,
    0x3fd1_c898_c169_99fb,
    0x3fd1_f8ff_9e48_a2f3,
    0x3fd2_2941_fbcf_7966,
    0x3fd2_5960_10df_763a,
    0x3fd2_895a_13de_86a3,
    0x3fd2_b930_3ab8_9d25,
    0x3fd2_e8e2_bae1_1d31,
    0x3fd3_1871_c954_4185,
    0x3fd3_47dd_9a98_7d55,
    0x3fd3_7726_62bf_d85b,
    0x3fd3_a64c_5569_45ea,
    0x3fd3_d54f_a5c1_f710,
    0x3fd4_0430_8686_a7e4,
    0x3fd4_32ef_2a04_e814,
    0x3fd4_618b_c21c_5ec2,
    0x3fd4_9006_8040_09d1,
    0x3fd4_be5f_9577_78a1,
    0x3fd4_ec97_3260_026a,
    0x3fd5_1aad_872d_f82d,
    0x3fd5_48a2_c3ad_d263,
    0x3fd5_7677_1745_5a6c,
    0x3fd5_a42a_b0f4_cfe2,
    0x3fd5_d1bd_bf58_09ca,
    0x3fd5_ff30_70a7_93d4,
    0x3fd6_2c82_f2b9_c795,
    0x3fd6_59b5_7303_e1f3,
    0x3fd6_86c8_1e9b_14af,
    0x3fd6_b3bb_2235_943e,
    0x3fd6_e08e_aa2b_a1e4,
    0x3fd7_0d42_e278_9236,
    0x3fd7_39d7_f6bb_d007,
    0x3fd7_664e_1239_dbcf,
    0x3fd7_92a5_5fdd_47a2,
    0x3fd7_bede_0a37_afc0,
    0x3fd7_eaf8_3b82_afc3,
    0x3fd8_16f4_1da0_d496,
    0x3fd8_42d1_da1e_8b17,
    0x3fd8_6e91_9a33_0ba0,
    0x3fd8_9a33_86c1_425b,
    0x3fd8_c5b7_c858_b48b,
    0x3fd8_f11e_8736_62c7,
    0x3fd9_1c67_eb45_a83e,
    0x3fd9_4794_1c21_16fb,
    0x3fd9_72a3_4113_5158,
    0x3fd9_9d95_8117_e08b,
    0x3fd9_c86b_02dc_0863,
    0x3fd9_f323_ecbf_984c,
    0x3fda_1dc0_64d5_b995,
    0x3fda_4840_90e5_bb0a,
    0x3fda_72a4_966b_d9ea,
    0x3fda_9cec_9a9a_084a,
    0x3fda_c718_c258_b0e4,
    0x3fda_f129_3247_786b,
    0x3fdb_1b1e_0ebd_fc5b,
    0x3fdb_44f7_7bcc_8f63,
    0x3fdb_6eb5_9d3c_f35e,
    0x3fdb_9858_9693_10fb,
    0x3fdb_c1e0_8b0d_ad0a,
    0x3fdb_eb4d_9da7_1b7c,
    0x3fdc_149f_f115_f027,
    0x3fdc_3dd7_a7cd_ad4d,
    0x3fdc_66f4_e3ff_6ff8,
    0x3fdc_8ff7_c79a_9a22,
    0x3fdc_b8e0_744d_7aca,
    0x3fdc_e1af_0b85_f3eb,
    0x3fdd_0a63_ae72_1e64,
    0x3fdd_32fe_7e00_ebd5,
    0x3fdd_5b7f_9ae2_c684,
    0x3fdd_83e7_258a_2f3e,
    0x3fdd_ac35_3e2c_5954,
    0x3fdd_d46a_04c1_c4a1,
    0x3fdd_fc85_9906_d5b5,
    0x3fde_2488_1a7c_6c26,
    0x3fde_4c71_a868_7704,
    0x3fde_7442_61d6_8788,
    0x3fde_9bfa_6598_61f5,
    0x3fde_c399_d246_8cc0,
    0x3fde_eb20_c640_ddf4,
    0x3fdf_128f_5faf_06ed,
    0x3fdf_39e5_bc81_1e5c,
    0x3fdf_6123_fa70_28ac,
    0x3fdf_884a_36fe_9ec2,
    0x3fdf_af58_8f78_f31f,
    0x3fdf_d64f_20f6_1572,
    0x3fdf_fd2e_0857_f498,
    0x3fe0_11fa_b125_ff8a,
    0x3fe0_2552_a5a5_d0ff,
    0x3fe0_389e_efce_633b,
    0x3fe0_4bdf_9da9_26d2,
    0x3fe0_5f14_bd26_459c,
    0x3fe0_723e_5c1c_df40,
    0x3fe0_855c_884b_450e,
    0x3fe0_986f_4f57_3521,
    0x3fe0_ab76_bece_14d2,
    0x3fe0_be72_e425_2a83,
    0x3fe0_d163_ccb9_d6b8,
    0x3fe0_e449_85d1_cc8c,
    0x3fe0_f724_1c9b_497d,
    0x3fe1_09f3_9e2d_4c97,
    0x3fe1_1cb8_1787_ccf8,
    0x3fe1_2f71_9593_efbc,
    0x3fe1_4220_2524_3d45,
    0x3fe1_54c3_d2f4_d5ea,
    0x3fe1_675c_abab_a60e,
    0x3fe1_79ea_bbd8_99a1,
    0x3fe1_8c6e_0ff5_cf06,
    0x3fe1_9ee6_b467_c96f,
    0x3fe1_b154_b57d_a29f,
    0x3fe1_c3b8_1f71_3c25,
    0x3fe1_d610_fe67_7003,
    0x3fe1_e85f_5e70_40d0,
    0x3fe1_faa3_4b87_094c,
    0x3fe2_0cdc_d192_ab6e,
    0x3fe2_1f0b_fc65_beec,
    0x3fe2_3130_d7be_bf43,
    0x3fe2_434b_6f48_3934,
    0x3fe2_555b_ce98_f7cb,
    0x3fe2_6762_0134_30e0,
    0x3fe2_795e_1289_b11b,
    0x3fe2_8b50_0df6_0783,
    0x3fe2_9d37_fec2_b08b,
    0x3fe2_af15_f026_40ad,
    0x3fe2_c0e9_ed44_8e8c,
    0x3fe2_d2b4_012e_dc9e,
    0x3fe2_e474_36e4_0268,
    0x3fe2_f62a_9950_9546,
    0x3fe3_07d7_334f_10be,
    0x3fe3_197a_0fa7_fe6a,
    0x3fe3_2b13_3912_1d71,
    0x3fe3_3ca2_ba32_8995,
    0x3fe3_4e28_9d9c_e1d3,
    0x3fe3_5fa4_edd3_6ea0,
    0x3fe3_7117_b547_47b6,
    0x3fe3_8280_fe58_797f,
    0x3fe3_93e0_d356_2a1a,
    0x3fe3_a537_3e7e_bdfa,
    0x3fe3_b684_49ff_fc23,
    0x3fe3_c7c7_fff7_3206,
    0x3fe3_d902_6a71_56fb,
    0x3fe3_ea33_936b_2f5c,
    0x3fe3_fb5b_84d1_6f42,
    0x3fe4_0c7a_4880_dce9,
    0x3fe4_1d8f_e846_72ae,
    0x3fe4_2e9c_6ddf_80bf,
    0x3fe4_3f9f_e2f9_ce67,
    0x3fe4_509a_5133_bb0a,
    0x3fe4_618b_c21c_5ec2,
    0x3fe4_7274_3f33_aaad,
    0x3fe4_8353_d1ea_88df,
    0x3fe4_942a_83a2_fc07,
    0x3fe4_a4f8_5db0_3ebb,
    0x3fe4_b5bd_6956_e274,
    0x3fe4_c679_afcc_ee3a,
    0x3fe4_d72d_3a39_fd00,
    0x3fe4_e7d8_11b7_5bb1,
    0x3fe4_f87a_3f50_26e9,
    0x3fe5_0913_cc01_686b,
    0x3fe5_19a4_c0ba_3446,
    0x3fe5_2a2d_265b_c5ab,
    0x3fe5_3aad_05b9_9b7d,
    0x3fe5_4b24_6799_9498,
    0x3fe5_5b93_54b4_0bcd,
    0x3fe5_6bf9_d5b3_f399,
    0x3fe5_7c57_f336_f191,
    0x3fe5_8cad_b5cd_7989,
    0x3fe5_9cfb_25fa_e87e,
    0x3fe5_ad40_4c35_9f2d,
    0x3fe5_bd7d_30e7_1c73,
    0x3fe5_cdb1_dc6c_1765,
    0x3fe5_ddde_5714_9923,
    0x3fe5_ee02_a924_1675,
    0x3fe5_fe1e_dad1_8919,
    0x3fe6_0e32_f447_88d9,
    0x3fe6_1e3e_fda4_6467,
    0x3fe6_2e42_fefa_39ef,
];

/// Entry j is 2^(j/64) rounded to the nearest double (DLL data at `0x1800bcd00`).
const TWO_POW_J_OVER_64: [u64; 64] = [
    0x3ff0_0000_0000_0000,
    0x3ff0_2c9a_3e77_8061,
    0x3ff0_59b0_d315_8574,
    0x3ff0_8745_1875_9bc8,
    0x3ff0_b558_6cf9_890f,
    0x3ff0_e3ec_32d3_d1a2,
    0x3ff1_1301_d012_5b51,
    0x3ff1_429a_aea9_2de0,
    0x3ff1_72b8_3c7d_517b,
    0x3ff1_a35b_eb6f_cb75,
    0x3ff1_d487_3168_b9aa,
    0x3ff2_063b_8862_8cd6,
    0x3ff2_387a_6e75_6238,
    0x3ff2_6b45_65e2_7cdd,
    0x3ff2_9e9d_f51f_dee1,
    0x3ff2_d285_a6e4_030b,
    0x3ff3_06fe_0a31_b715,
    0x3ff3_3c08_b264_16ff,
    0x3ff3_71a7_373a_a9cb,
    0x3ff3_a7db_34e5_9ff7,
    0x3ff3_dea6_4c12_3422,
    0x3ff4_160a_21f7_2e2a,
    0x3ff4_4e08_6061_892d,
    0x3ff4_86a2_b5c1_3cd0,
    0x3ff4_bfda_d536_2a27,
    0x3ff4_f9b2_769d_2ca7,
    0x3ff5_342b_569d_4f82,
    0x3ff5_6f47_36b5_27da,
    0x3ff5_ab07_dd48_5429,
    0x3ff5_e76f_15ad_2148,
    0x3ff6_247e_b03a_5585,
    0x3ff6_6238_8255_2225,
    0x3ff6_a09e_667f_3bcd,
    0x3ff6_dfb2_3c65_1a2f,
    0x3ff7_1f75_e8ec_5f74,
    0x3ff7_5feb_5642_67c9,
    0x3ff7_a114_73eb_0187,
    0x3ff7_e2f3_36cf_4e62,
    0x3ff8_2589_994c_ce13,
    0x3ff8_68d9_9b44_92ed,
    0x3ff8_ace5_422a_a0db,
    0x3ff8_f1ae_9915_7736,
    0x3ff9_3737_b0cd_c5e5,
    0x3ff9_7d82_9fde_4e50,
    0x3ff9_c491_82a3_f090,
    0x3ffa_0c66_7b5d_e565,
    0x3ffa_5503_b23e_255d,
    0x3ffa_9e6b_5579_fdbf,
    0x3ffa_e89f_995a_d3ad,
    0x3ffb_33a2_b84f_15fb,
    0x3ffb_7f76_f2fb_5e47,
    0x3ffb_cc1e_904b_c1d2,
    0x3ffc_199b_dd85_529c,
    0x3ffc_67f1_2e57_d14b,
    0x3ffc_b720_dcef_9069,
    0x3ffd_072d_4a07_897c,
    0x3ffd_5818_dcfb_a487,
    0x3ffd_a9e6_03db_3285,
    0x3ffd_fc97_337b_9b5f,
    0x3ffe_502e_e78b_3ff6,
    0x3ffe_a4af_a2a4_90da,
    0x3ffe_fa1b_ee61_5a27,
    0x3fff_5076_5b6e_4540,
    0x3fff_a7c1_819e_90d8,
];
