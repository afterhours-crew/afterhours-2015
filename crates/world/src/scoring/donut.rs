// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Server `RaceVehicleDonutQuery` (NFS16 `92aa6ff4…`, traced 2026-11-03).
//! Entity vtable `022f9ba0`, constructor `04730280`, per-car update
//! `047381f0`, manager update `047363f0` (registered at interval one; each
//! update advances by `interval / 30` s).
//!
//! The constructor copies `DonutScaleThreshold`, `TimeInDonutThreshold`,
//! `MinLinearVelocity` and `MaxLinearVelocity` and binds two outputs with
//! initial value zero: an integer donut count (`0x7c256dfc`, name not
//! recovered) and `TimeInDonut` (`0xc26afb33`). Each update reads the forward
//! speed from the car's linear velocity and pose, the yaw rate from its angular
//! velocity, and the driver's steering, throttle, brake and handbrake. A
//! "donut scale" integrates `1.2 * dt * sign(yaw) * steering * direction *
//! min(throttle, 1 - handbrake)`, floored at zero and capped at
//! `min(throttle, 1 - handbrake) * (1 - speed share)`, where the speed share is
//! the forward speed in mph across the authored window, clamped to 0..1. While
//! the scale exceeds the threshold, `TimeInDonut` accumulates; beyond the time
//! threshold, the absolute yaw accumulates, and every full turn increments the
//! count and fires `OnDonutCompleted`.
use super::{Error, finite};
use crate::replication::vehicle::PhysicsControls;

/// `OnDonutCompleted` (hash of the name).
pub const ON_DONUT_COMPLETED: u32 = 0x79b8_a6ed;
/// `TimeInDonut`: seconds the scale has stayed above its threshold.
pub const TIME_IN_DONUT: u32 = 0xc26a_fb33;
/// Completed donuts; the field name is not recovered.
pub const COUNT: u32 = 0x7c25_6dfc;

/// Native constants, by their f32 bits.
const MPS_TO_MPH: u32 = 0x400f_2a06;
const RATE: u32 = 0x3f99_999a;
const YAW_DEADBAND: u32 = 0x3c23_d70a;
const EPSILON: u32 = 0x3586_37bd;
const TURN: u32 = 0x40c9_0fdb;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Configuration {
    pub min_linear_velocity: f32,
    pub max_linear_velocity: f32,
    pub donut_scale_threshold: f32,
    pub time_in_donut_threshold: f32,
    pub allow_donuts_in_reverse: bool,
}
impl Configuration {
    pub fn validate(self) -> Result<(), Error> {
        for value in [
            self.min_linear_velocity,
            self.max_linear_velocity,
            self.donut_scale_threshold,
            self.time_in_donut_threshold,
        ] {
            if finite(value)? < 0.0 {
                return Err(Error::InvalidGraph);
            }
        }
        if self.max_linear_velocity <= self.min_linear_velocity {
            return Err(Error::InvalidGraph);
        }
        Ok(())
    }
}

/// The driver's inputs as the physics controller holds them: controller
/// offsets `+0x08` (steering), `+0x24` (throttle), `+0x2c` (brake) and
/// `+0x34` (handbrake). The state copy `041c8b70` moves them to network state
/// `+0x44..+0x50`, which the chassis writer `04185200` sends as control values
/// 7 (6-bit signed), 8 and 9 (4-bit signed) and 10 (1-bit unsigned).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: f32,
}
impl Controls {
    pub fn from_wire(wire: &PhysicsControls) -> Result<Self, Error> {
        fn signed(value: u16, bits: u32) -> Result<f32, Error> {
            if u32::from(value) >= 1 << bits {
                return Err(Error::ConversionRange);
            }
            let sign = 1 << (bits - 1);
            let magnitude = f32::from(value & (sign - 1)) / f32::from(sign - 1);
            Ok(if value & sign == 0 {
                magnitude
            } else {
                -magnitude
            })
        }
        if wire.values[10] > 1 {
            return Err(Error::ConversionRange);
        }
        Ok(Self {
            steering: signed(wire.values[7], 6)?,
            throttle: signed(wire.values[8], 4)?,
            brake: signed(wire.values[9], 4)?,
            handbrake: f32::from(wire.values[10]),
        })
    }
    fn validate(self) -> Result<(), Error> {
        for value in [self.steering, self.throttle, self.brake, self.handbrake] {
            finite(value)?;
        }
        Ok(())
    }
}

/// One owned measurement: the pose's up and forward rows, the latest linear
/// and angular velocity, and the driver's controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub controls: Controls,
}

/// Native vector dot: the products are summed as `(y + x) + z`.
fn dot(a: [f32; 3], b: [f32; 3]) -> Result<f32, Error> {
    let x = finite(a[0] * b[0])?;
    let y = finite(a[1] * b[1])?;
    let z = finite(a[2] * b[2])?;
    finite(finite(y + x)? + z)
}

/// What one update publishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub time_in_donut: f32,
    /// The new count when a full turn completed.
    pub completed: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Node {
    scale: f32,
    time_in_donut: f32,
    /// Accumulated absolute yaw, radians.
    turned: f32,
    count: i32,
}
impl Node {
    /// Advance by `elapsed` seconds (the manager's `interval / 30`).
    pub fn step(
        &mut self,
        configuration: Configuration,
        sample: Sample,
        elapsed: f32,
    ) -> Result<Step, Error> {
        configuration.validate()?;
        sample.controls.validate()?;
        if finite(elapsed)? < 0.0 {
            return Err(Error::Bound);
        }
        let mut forward = dot(sample.velocity, sample.forward)?;
        let mut throttle = sample.controls.throttle;
        let mut direction = 1.0f32;
        if configuration.allow_donuts_in_reverse {
            direction = if forward < 0.0 { -1.0 } else { 1.0 };
            if forward == 0.0 {
                direction = 0.0;
            }
            forward = forward.abs();
            // Inputs are validated finite, so the native unordered cases
            // cannot occur.
            if throttle < f32::from_bits(EPSILON) {
                throttle = sample.controls.brake;
            }
        }
        let mph = finite(forward * f32::from_bits(MPS_TO_MPH))?;
        let share = finite(
            (mph - configuration.min_linear_velocity)
                / (configuration.max_linear_velocity - configuration.min_linear_velocity),
        )?
        .clamp(0.0, 1.0);
        let yaw = dot(sample.angular_velocity, sample.up)?;
        let turn = if yaw.abs() > f32::from_bits(YAW_DEADBAND) {
            let sign = if yaw < 0.0 { -1.0 } else { 1.0 };
            sign * sample.controls.steering * direction
        } else {
            yaw.abs()
        };
        let limit = 1.0 - sample.controls.handbrake;
        let drive = if throttle >= limit { limit } else { throttle };
        let change = finite(turn * elapsed * drive * f32::from_bits(RATE))?;
        let ceiling = drive * (1.0 - share);
        let mut scale = change + self.scale;
        if scale < 0.0 {
            scale = 0.0;
        }
        if ceiling < scale {
            scale = ceiling;
        }
        self.scale = finite(scale)?;
        self.time_in_donut = if self.scale > configuration.donut_scale_threshold {
            finite(elapsed + self.time_in_donut)?
        } else {
            0.0
        };
        if self.time_in_donut - configuration.time_in_donut_threshold > f32::from_bits(EPSILON) {
            self.turned = finite((yaw * elapsed).abs() + self.turned)?;
        } else {
            self.turned = 0.0;
        }
        let mut completed = None;
        let full = f32::from_bits(TURN);
        if self.turned >= full {
            self.turned %= full;
            self.count = self.count.checked_add(1).ok_or(Error::Bound)?;
            completed = Some(self.count);
        }
        Ok(Step {
            time_in_donut: self.time_in_donut,
            completed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROUTE: Configuration = Configuration {
        min_linear_velocity: 5.0,
        max_linear_velocity: 35.0,
        donut_scale_threshold: 0.5,
        time_in_donut_threshold: 0.0,
        allow_donuts_in_reverse: true,
    };
    const DT: f32 = 1.0 / 30.0;
    /// Car frame equal to the world frame: forward +z, up +y.
    fn sample(forward_mps: f32, yaw: f32, controls: Controls) -> Sample {
        Sample {
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, forward_mps],
            angular_velocity: [0.0, yaw, 0.0],
            controls,
        }
    }
    fn controls(steering: f32, throttle: f32) -> Controls {
        Controls {
            steering,
            throttle,
            brake: 0.0,
            handbrake: 0.0,
        }
    }
    #[test]
    fn steering_into_the_yaw_builds_the_scale_and_time_in_donut() {
        let mut node = Node::default();
        // 10 mph forward (4.47 m/s): share 1/6, ceiling 5/6.
        let s = sample(4.4704, 2.0, controls(1.0, 1.0));
        // 1.2 per second: the 0.5 threshold is passed on the 13th update.
        for i in 1..=12 {
            let step = node.step(ROUTE, s, DT).unwrap();
            assert_eq!(step.time_in_donut, 0.0, "update {i}");
        }
        let step = node.step(ROUTE, s, DT).unwrap();
        assert!((step.time_in_donut - DT).abs() < 1e-7);
        assert!(node.scale > 0.5 && node.scale < 0.53);
        // The scale saturates at the ceiling.
        for _ in 0..60 {
            node.step(ROUTE, s, DT).unwrap();
        }
        assert!((node.scale - 5.0 / 6.0).abs() < 1e-3);
    }
    #[test]
    fn counter_steering_fast_driving_and_handbrake_keep_it_at_zero() {
        // Counter-steering (steering against the yaw) drives the scale down.
        let mut node = Node::default();
        for _ in 0..60 {
            let step = node
                .step(ROUTE, sample(4.4704, 2.0, controls(-1.0, 1.0)), DT)
                .unwrap();
            assert_eq!(step.time_in_donut, 0.0);
        }
        assert_eq!(node.scale, 0.0);
        // Above the speed window the ceiling is zero.
        for _ in 0..60 {
            node.step(ROUTE, sample(20.0, 2.0, controls(1.0, 1.0)), DT)
                .unwrap();
        }
        assert_eq!(node.scale, 0.0);
        // A pulled handbrake caps the drive at zero.
        let handbrake = Controls {
            handbrake: 1.0,
            ..controls(1.0, 1.0)
        };
        for _ in 0..60 {
            node.step(ROUTE, sample(4.4704, 2.0, handbrake), DT)
                .unwrap();
        }
        assert_eq!(node.scale, 0.0);
    }
    #[test]
    fn reverse_uses_the_brake_and_flips_the_direction_when_allowed() {
        let reversing = Controls {
            steering: -1.0,
            throttle: 0.0,
            brake: 1.0,
            handbrake: 0.0,
        };
        let mut node = Node::default();
        for _ in 0..20 {
            node.step(ROUTE, sample(-4.4704, 2.0, reversing), DT)
                .unwrap();
        }
        assert!(node.scale > 0.5);
        let forward_only = Configuration {
            allow_donuts_in_reverse: false,
            ..ROUTE
        };
        let mut node = Node::default();
        for _ in 0..20 {
            node.step(forward_only, sample(-4.4704, 2.0, reversing), DT)
                .unwrap();
        }
        assert_eq!(node.scale, 0.0);
    }
    #[test]
    fn full_turns_count_once_each_and_a_small_yaw_rate_only_creeps() {
        let mut node = Node::default();
        let s = sample(4.4704, 3.0, controls(1.0, 1.0));
        let mut counts = Vec::new();
        for _ in 0..200 {
            if let Some(count) = node.step(ROUTE, s, DT).unwrap().completed {
                counts.push(count);
            }
        }
        // 13 updates to the threshold, then 0.1 rad per update: a turn per 63.
        assert_eq!(counts, vec![1, 2]);
        // Inside the dead band the yaw magnitude itself feeds the scale.
        let mut node = Node::default();
        node.step(ROUTE, sample(4.4704, 0.005, controls(0.0, 1.0)), DT)
            .unwrap();
        assert!((node.scale - 0.005 * DT * 1.2).abs() < 1e-9);
    }
    #[test]
    fn a_query_vehicle_takes_the_pose_from_the_earlier_state_and_the_rest_from_the_latest() {
        use crate::replication::vehicle::chassis::{Controls as Chassis, Motion};
        use crate::scoring::interpreter::Vehicle;
        let motion = |quaternion: [f32; 4], position: [f32; 3], velocity: [f32; 3]| Motion {
            identity: 1,
            revision: 1,
            position,
            quaternion,
            velocity,
            angular_velocity: [0.0, 1.5, 0.0],
        };
        let mut controls = Chassis::new(0).unwrap();
        controls.axes = [-1.0, 1.0, 0.0];
        controls.factor2 = 1.0;
        // Latest: facing +z, moving +x; earlier pose: turned a quarter about y.
        let latest = motion([0.0, 0.0, 0.0, 1.0], [10.0, 0.0, 0.0], [4.0, 0.0, 0.0])
            .encode([0.0; 3], &controls)
            .unwrap();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let earlier = motion([0.0, half, 0.0, half], [9.0, 0.0, 0.0], [0.0, 0.0, 9.0])
            .encode([0.0; 3], &controls)
            .unwrap();
        let mut vehicle = Vehicle::from_physics(3, &latest).unwrap();
        assert_eq!(
            vehicle.driver,
            Some(Controls {
                steering: -1.0,
                throttle: 1.0,
                brake: 0.0,
                handbrake: 1.0,
            })
        );
        let velocity = vehicle.velocity;
        assert!((vehicle.transform[2][2] - 1.0).abs() < 1e-3);
        vehicle.set_pose(&earlier).unwrap();
        // The pose (rows and translation) is the earlier one; motion stays.
        assert!(vehicle.transform[2][2].abs() < 1e-2);
        assert!(vehicle.transform[2][0].abs() > 0.99);
        assert!((vehicle.transform[3][0] - 9.0).abs() < 1e-2);
        assert_eq!(vehicle.velocity, velocity);
        assert!((vehicle.angular_velocity[1] - 1.5).abs() < 1e-2);
    }

    #[test]
    fn controls_decode_from_the_chassis_values_and_inputs_are_validated() {
        let mut wire = PhysicsControls {
            value3: 0,
            value6: 0,
            optional6: None,
            flag: false,
            values: [0; 11],
            flags: [false; 4],
            wheel_pairs: None,
        };
        // Steering -31/31, throttle 7/7, brake 3/7, handbrake on.
        wire.values[7] = 0b11_1111;
        wire.values[8] = 0b0111;
        wire.values[9] = 0b0011;
        wire.values[10] = 1;
        let c = Controls::from_wire(&wire).unwrap();
        assert_eq!(c.steering, -1.0);
        assert_eq!(c.throttle, 1.0);
        assert!((c.brake - 3.0 / 7.0).abs() < 1e-7);
        assert_eq!(c.handbrake, 1.0);
        wire.values[10] = 2;
        assert!(Controls::from_wire(&wire).is_err());
        let mut node = Node::default();
        assert!(
            node.step(ROUTE, sample(4.0, 1.0, controls(1.0, 1.0)), -1.0)
                .is_err()
        );
        assert!(
            node.step(ROUTE, sample(f32::NAN, 1.0, controls(1.0, 1.0)), DT)
                .is_err()
        );
        assert!(
            Configuration {
                max_linear_velocity: 5.0,
                ..ROUTE
            }
            .validate()
            .is_err()
        );
    }
}
