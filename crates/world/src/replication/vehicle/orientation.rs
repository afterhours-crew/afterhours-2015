// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Error, Quaternion25};

pub fn spawn_vector(forward: [f32; 3], speed: Option<f32>) -> Result<[Option<u32>; 3], Error> {
    if forward.iter().any(|v| !v.is_finite()) || speed.is_some_and(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    let squares = forward.map(|v| v * v);
    let length = ((squares[1] + squares[0]) + squares[2]).sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(Error::Shape);
    }
    let reciprocal = 1.0 / length;
    let values = forward.map(|v| {
        let normalized = v * reciprocal;
        speed.map_or(normalized, |speed| normalized * speed)
    });
    if values.iter().any(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    Ok(values.map(|v| (v != 0.0).then(|| v.to_bits())))
}

/// Inverse of `quaternion_from_basis`: the right, up and forward axes of a
/// unit quaternion (x, y, z, w), as column vectors of its rotation.
pub fn basis_from_quaternion(q: [f32; 4]) -> Result<[[f32; 3]; 3], Error> {
    if q.iter().any(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    let [x, y, z, w] = q;
    let length = ((x * x + y * y) + (z * z + w * w)).sqrt();
    if !length.is_finite() || (length - 1.0).abs() > 1.0 / 256.0 {
        return Err(Error::Shape);
    }
    let basis = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    if basis.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    Ok(basis)
}

pub fn quaternion_from_basis(basis: [[f32; 3]; 3]) -> Result<[f32; 4], Error> {
    if basis.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    let [a, b, c] = basis;
    let determinant = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]))
        + a[2] * (b[0] * c[1] - b[1] * c[0]);
    if !determinant.is_finite() || determinant <= 0.0 {
        return Err(Error::Shape);
    }
    let mut q = [0.0; 4];
    let trace = (basis[0][0] + basis[1][1]) + basis[2][2];
    if trace > 0.0 {
        q[3] = (trace + 1.0).sqrt() * 0.5;
        let scale = 1.0 / (q[3] * 4.0);
        for (i, j, k) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
            q[i] = (basis[j][k] - basis[k][j]) * scale;
        }
    } else {
        let mut i = usize::from(basis[1][1] > basis[0][0]);
        if basis[2][2] > basis[i][i] {
            i = 2;
        }
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        q[i] = ((basis[i][i] - (basis[k][k] + basis[j][j])) + 1.0).sqrt() * 0.5;
        let scale = 1.0 / (q[i] * 4.0);
        q[3] = (basis[j][k] - basis[k][j]) * scale;
        q[j] = (basis[i][j] + basis[j][i]) * scale;
        q[k] = (basis[i][k] + basis[k][i]) * scale;
    }
    if q.iter().any(|v| !v.is_finite()) {
        return Err(Error::Shape);
    }
    Ok(q)
}

impl Quaternion25 {
    pub fn from_basis(basis: [[f32; 3]; 3]) -> Result<Self, Error> {
        Self::from_quaternion(quaternion_from_basis(basis)?)
    }
}

/// The orientation a host keyframed body reaches in one step towards
/// `to` from `from` (unit quaternions, x y z w): the rotation between them as
/// an angular velocity, integrated to first order and normalized,
/// `normalize(from + 0.5 * theta * (axis, 0) * from)`. The host's drift
/// angle field matches this pose, not the reported one, on 3096 of 3105 E914
/// rows (2026-11-03); the reported pose is reached only for small rotations.
pub fn keyframe_step(from: [f32; 4], to: [f32; 4]) -> [f32; 4] {
    let mul = |a: [f32; 4], b: [f32; 4]| {
        let [ax, ay, az, aw] = a;
        let [bx, by, bz, bw] = b;
        [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ]
    };
    // The world-frame rotation from `from` to `to`, on the shorter path.
    let mut delta = mul(to, [-from[0], -from[1], -from[2], from[3]]);
    if delta[3] < 0.0 {
        delta = delta.map(|v| -v);
    }
    let sine = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    if sine.is_nan() || sine <= f32::EPSILON {
        return from;
    }
    let angle = 2.0 * crate::crt_math::atan2f(sine, delta[3]);
    let half = angle / 2.0 / sine;
    let increment = mul(
        [delta[0] * half, delta[1] * half, delta[2] * half, 0.0],
        from,
    );
    let stepped = [0, 1, 2, 3].map(|i| from[i] + increment[i]);
    let length = stepped.iter().map(|v| v * v).sum::<f32>().sqrt();
    stepped.map(|v| v / length)
}

#[cfg(test)]
mod tests {
    use super::*;
    const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn common_spawn_and_explicit_speed_are_distinct() {
        let direction = [3.0, -0.0, 4.0];
        assert_eq!(
            spawn_vector(direction, None).unwrap(),
            [Some(0.6f32.to_bits()), None, Some(0.8f32.to_bits())]
        );
        assert_eq!(spawn_vector(direction, Some(0.0)).unwrap(), [None; 3]);
        assert_eq!(
            spawn_vector(direction, Some(-5.0)).unwrap(),
            [Some((-3.0f32).to_bits()), None, Some((-4.0f32).to_bits())]
        );
        assert_eq!(direction, [3.0, -0.0, 4.0]);
    }

    #[test]
    fn matrix_conversion_handles_identity_and_all_largest_diagonal_branches() {
        assert_eq!(
            quaternion_from_basis(IDENTITY).unwrap(),
            [0.0, 0.0, 0.0, 1.0]
        );
        for axis in 0..3 {
            let mut basis = IDENTITY;
            for (i, row) in basis.iter_mut().enumerate() {
                if i != axis {
                    row[i] = -1.0;
                }
            }
            let mut expected = [0.0; 4];
            expected[axis] = 1.0;
            assert_eq!(quaternion_from_basis(basis).unwrap(), expected);
            let packed = Quaternion25::from_basis(basis).unwrap();
            assert_eq!(packed.axes[axis].mantissa, Some(0));
        }
    }

    #[test]
    fn matrix_conversion_preserves_rotation_sign_and_does_not_remove_scale() {
        let a = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let b = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        let qa = quaternion_from_basis(a).unwrap();
        let qb = quaternion_from_basis(b).unwrap();
        assert!(qa[1] > 0.0 && qb[1] < 0.0);
        assert_eq!(qa[1], -qb[1]);
        assert_eq!(qa[3], qb[3]);
        let scaled = IDENTITY.map(|axis| axis.map(|v| v * 2.0));
        assert_ne!(
            quaternion_from_basis(scaled).unwrap(),
            quaternion_from_basis(IDENTITY).unwrap()
        );
    }

    #[test]
    fn invalid_or_degenerate_pose_is_rejected() {
        for value in [f32::NAN, f32::INFINITY] {
            assert!(spawn_vector([value, 0.0, 1.0], None).is_err());
            let mut basis = IDENTITY;
            basis[0][0] = value;
            assert!(quaternion_from_basis(basis).is_err());
        }
        assert!(spawn_vector([f32::MAX, 0.0, 0.0], None).is_err());
        assert!(quaternion_from_basis(IDENTITY.map(|axis| axis.map(|v| v * f32::MAX))).is_err());
        assert!(spawn_vector([0.0; 3], None).is_err());
        assert!(spawn_vector([1.0, 0.0, 0.0], Some(f32::NAN)).is_err());
        assert!(quaternion_from_basis([[0.0; 3]; 3]).is_err());
        let mut reflected = IDENTITY;
        reflected[0][0] = -1.0;
        assert!(quaternion_from_basis(reflected).is_err());
    }
}

#[cfg(test)]
mod decode_tests {
    use super::*;
    #[test]
    fn basis_from_quaternion_inverts_quaternion_from_basis() {
        for q in [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.70710677, 0.0, 0.70710677],
            [0.5, -0.5, 0.5, 0.5],
            [-0.1, 0.2, -0.3, (1.0f32 - 0.14).sqrt()],
        ] {
            let basis = basis_from_quaternion(q).unwrap();
            let back = quaternion_from_basis(basis).unwrap();
            let sign = if back[3].is_sign_negative() != q[3].is_sign_negative() {
                -1.0
            } else {
                1.0
            };
            for (a, b) in q.iter().zip(back) {
                assert!((a - b * sign).abs() < 1e-5, "{q:?} vs {back:?}");
            }
        }
        assert_eq!(
            basis_from_quaternion([0.0, 0.0, 0.0, 1.0]).unwrap(),
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        );
        assert!(basis_from_quaternion([1.0, 1.0, 0.0, 0.0]).is_err());
        assert!(basis_from_quaternion([f32::NAN, 0.0, 0.0, 1.0]).is_err());
    }
}

#[cfg(test)]
mod keyframe_tests {
    use super::*;

    fn yaw(angle: f32) -> [f32; 4] {
        [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()]
    }

    #[test]
    fn a_keyframe_step_integrates_the_rotation_to_first_order() {
        // A 0.2 rad yaw from rest: normalize(1, 0.1 along y) is a yaw of
        // 2 atan(0.1), short of the target.
        let q = keyframe_step(yaw(0.0), yaw(0.2));
        let reached = 2.0 * q[1].atan2(q[3]);
        assert!((reached - 2.0 * 0.1f32.atan()).abs() < 1e-6, "{reached}");
        assert!((reached - 0.2).abs() > 1e-4);
        // From an arbitrary start the step is relative to it (world frame).
        let q = keyframe_step(yaw(1.0), yaw(1.3));
        let reached = 2.0 * q[1].atan2(q[3]);
        assert!(
            (reached - (1.0 + 2.0 * 0.15f32.atan())).abs() < 1e-5,
            "{reached}"
        );
        // No rotation, or the opposite sign of the same rotation: the target.
        assert_eq!(keyframe_step(yaw(0.5), yaw(0.5)), yaw(0.5));
        let flipped = yaw(0.5).map(|v| -v);
        let q = keyframe_step(yaw(0.5), flipped);
        assert!((2.0 * q[1].atan2(q[3]) - 0.5).abs() < 1e-6);
        // Unit length.
        let q = keyframe_step([0.1, -0.2, 0.3, 0.927_362], yaw(-0.4));
        assert!((q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-6);
    }
}
