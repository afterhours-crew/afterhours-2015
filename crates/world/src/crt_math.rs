// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Single-precision maths with the same result on every build host.
//!
//! The server must not call the platform maths library for values it
//! publishes or compares: `f32::acos`, `cos`, `atan` and `powf` differ in the
//! last bit between C runtimes, so the same input gave different scoring
//! output on Windows and macOS.
//!
//! The game client evaluates these quantities with its C runtime,
//! `MSVCR120.dll` (file version 12.00.40664.0, SHA-256
//! `753ac30c30aae62415cc225e3d057b8b6254afe280696e0a43f1a7c3132632a6`).
//! [`acosf`], [`atanf`], [`cosf`] and [`powf`] are ports of its exports at
//! RVA `0x81dcc`, `0x83880`, `0x88a40` and `0x966b0`. They use only IEEE
//! add, subtract, multiply, divide, square root, fused multiply-add,
//! conversions and integer operations, all of which Rust defines exactly.
//!
//! `cosf` and `powf` choose between an SSE2 body and an FMA3 body at run
//! time. The DLL enables the FMA3 body when the processor reports FMA3 and
//! the operating system enables AVX state; the client never imports
//! `_set_FMA3_enable`. These ports follow the FMA3 body. `acosf` and
//! `atanf` have a single body.
//!
//! Error paths (NaN or out-of-domain input, overflow) call the runtime's
//! error handler with a default result. The ports return that default; the
//! handler itself is not modelled, and the scoring callers reject nonfinite
//! results anyway.
//!
//! Which client code calls each export (RVAs in the runtime code overlay
//! 21387557… of NFS16.exe SHA-256 92aa6ff4…): the Math natives `acos` and
//! `cos` (callbacks at RVA `0x3754af0` and `0x3757d00`) call `acosf` and
//! `cosf`; the interpreter case at RVA `0x375d659` calls `powf` (that it is
//! `MathOpCode_PowF` is inferred from code order); the drift helper (RVA
//! `0x3ab6570`) calls `atanf`.
//!
//! [`atan2f`] and [`hypotf`] are not ports. The client does import MSVCR120
//! `atan2f` (import slot `0x5611c28`, DLL RVA `0x83400`), but no traced
//! server caller models a client `atan2`: the server's map heading and
//! keyframe step are its own geometry. [`atan2f`] is built from [`atanf`] so
//! that it is deterministic too.

mod acosf;
mod atanf;
mod cosf;
mod powf;

pub use acosf::acosf;
pub use atanf::atanf;
pub use cosf::cosf;
pub use powf::powf;

/// Four-quadrant arctangent of `y / x` in radians, deterministic on every
/// platform. Not a port of a client routine: no server caller models a
/// client atan2. Special values follow C `atan2f`; finite results are
/// within a few units in the last place of the exact value.
pub fn atan2f(y: f32, x: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    if y.is_nan() || x.is_nan() {
        return f32::NAN;
    }
    let negative_x = x.is_sign_negative();
    if y == 0.0 {
        let magnitude = if negative_x { PI } else { 0.0 };
        return magnitude.copysign(y);
    }
    if x == 0.0 {
        return FRAC_PI_2.copysign(y);
    }
    if x.is_infinite() {
        let magnitude = match (y.is_infinite(), negative_x) {
            (true, false) => FRAC_PI_4,
            (true, true) => 3.0 * FRAC_PI_4,
            (false, false) => 0.0,
            (false, true) => PI,
        };
        return magnitude.copysign(y);
    }
    if y.is_infinite() {
        return FRAC_PI_2.copysign(y);
    }
    // First-quadrant angle from the smaller ratio, then the quadrant in f64.
    let (ay, ax) = (f64::from(y.abs()), f64::from(x.abs()));
    let first_quadrant = if ay <= ax {
        f64::from(atanf((ay / ax) as f32))
    } else {
        std::f64::consts::FRAC_PI_2 - f64::from(atanf((ax / ay) as f32))
    };
    let angle = if negative_x {
        std::f64::consts::PI - first_quadrant
    } else {
        first_quadrant
    };
    (angle as f32).copysign(y)
}

/// `sqrt(x² + y²)` without the platform `hypotf`: the squares of two f32 are
/// exact in f64, so the only roundings are the sum, the correctly rounded
/// square root and the final conversion.
pub fn hypotf(x: f32, y: f32) -> f32 {
    if x.is_infinite() || y.is_infinite() {
        return f32::INFINITY;
    }
    let (x, y) = (f64::from(x), f64::from(y));
    (x * x + y * y).sqrt() as f32
}

#[cfg(test)]
mod call_sites;
#[cfg(test)]
mod tests;
