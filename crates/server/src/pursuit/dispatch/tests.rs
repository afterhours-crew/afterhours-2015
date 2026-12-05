// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

/// E1026 cop 1115: its first selector 11 (vehicle 2134 of racer 2100) is
/// granted, its second while soft-chasing is not; another cop asking for
/// the same racer is refused, a non-racer vehicle never granted.
#[test]
fn a_soft_chase_is_granted_once_per_racer_to_a_patrolling_cop() {
    let mut d = Dispatch::default();
    d.add(1115);
    d.add(1214);
    assert_eq!(d.request(1115, None), None);
    assert_eq!(d.request(1115, Some(2100)), Some(Goals::SoftChase(2100)));
    assert_eq!(
        d.entry(1115),
        Some(Entry {
            state: State::Soft,
            holds: 1,
            target: Some(2100)
        })
    );
    assert!(d.soft(1115));
    assert_eq!(d.request(1115, Some(2101)), None);
    assert_eq!(d.request(1214, Some(2100)), None);
    assert_eq!(d.request(1214, Some(2101)), Some(Goals::SoftChase(2101)));
    assert_eq!(d.request(999, Some(2102)), None);
}

/// S4: the target gone or beyond 800 m releases; 800 m itself keeps.
#[test]
fn a_soft_chase_is_released_when_its_target_is_gone_or_beyond_800_m() {
    let mut d = Dispatch::default();
    for cop in [1, 2, 3] {
        d.add(cop);
        d.request(cop, Some(100 + cop));
    }
    let cops = |_: u16| Some([0., 50., 0.]);
    let targets = |r: u16| match r {
        101 => Some([800., 0., 0.]),
        102 => Some([600., 0., 600.]),
        _ => None,
    };
    assert_eq!(d.release(cops, targets), [2, 3]);
    assert!(d.soft(1));
    let released = d.entry(2).unwrap();
    assert_eq!(
        (released.state, released.holds, released.target),
        (State::Released, 0, None)
    );
}

/// S5 and S6: the mode's add ends a soft chase and holds the cop; its
/// removal frees it; a free released cop despawns at 400 m from every
/// human (Manu cop 24 at 414 m) and not nearer, a patrolling cop never.
#[test]
fn a_mode_holds_its_cops_and_a_free_released_cop_despawns_at_400_m() {
    let mut d = Dispatch::default();
    d.add(1);
    d.add(2);
    d.request(1, Some(50));
    assert!(d.mode_add(1));
    assert_eq!(
        d.entry(1),
        Some(Entry {
            state: State::Released,
            holds: 1,
            target: None
        })
    );
    let far = [[414., 0., 0.]];
    assert!(!d.despawnable(1, [0.; 3], &far));
    assert!(d.mode_remove(1));
    assert!(!d.mode_remove(1));
    assert!(d.despawnable(1, [0.; 3], &far));
    assert!(!d.despawnable(1, [0.; 3], &[[399., 0., 0.], [900., 0., 0.]]));
    assert!(!d.despawnable(1, [0.; 3], &[]));
    assert!(!d.despawnable(2, [0.; 3], &far));
}

/// S3: startPursuit's facing test.
#[test]
fn facing_is_a_positive_projection_on_the_cop_forward_axis() {
    assert!(facing([0., 0., 10.], [0.; 3], [0., 0., 1.]));
    assert!(!facing([0., 0., -10.], [0.; 3], [0., 0., 1.]));
    assert!(!facing([10., 0., 0.], [0.; 3], [0., 0., 1.]));
}
