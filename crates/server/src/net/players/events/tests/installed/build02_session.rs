// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! build02's already-powerful-car path (DRAFT feature
//! `specs/story/build-02-already-powerful-car.feature`, #409) through the
//! session on the INSTALLED story (`story_session`): `Obj01 Delay` (120 s),
//! the two power comparisons (CompareInt #86 and #88, B = 350 on the car's
//! maximum power), `Obj01b Delay` (10 s) and the latched invitation
//! `build_02_obj01b_pho_invite_caralreadypowerful_01`.
//!
//! OBSERVED, official `Career - Amy - Medium` (telemetry seconds since the
//! first epoch, flow 9): `BuildFMV02` completed at 746 s; three completions
//! at 866 s; flat 906 delivered at 876.246 s (row 41291, selector 106
//! method 2) and read at 900.491 s (row 42502, method 3).
//! CONSTRUCTED: the save (`story_session::Save`) and the car's power (the
//! session's `test_car_power`, in place of an owned car's dyno figures).
use super::story_session::{Save, installed_story, objective_states};
use super::*;
use crate::messages::Manager;
use crate::messages::chapters::build02::{
    OBJ01_DELAY, OBJ01_MSG_1, OBJ01A_UPGRADE, OBJ01B_DELAY, OBJ01B_RACE,
};
use crate::net::items::story::{Action, Invitation};
use nfs_content::progression::conditions::Fact;
use std::time::Duration;

/// The installed invitation `Obj01b Circuit Race`'s activation sends: its
/// hash, checked by name and flat 906 (official flow 9 row 41291).
fn invitation(story: &crate::progression::Content) -> u32 {
    let messages = story.messages.as_ref().unwrap();
    let sent: Vec<_> = messages
        .active
        .iter()
        .filter(|p| p.objective == OBJ01B_RACE)
        .collect();
    let [plan] = sent.as_slice() else {
        panic!("one invitation for Obj01b Circuit Race: {sent:?}")
    };
    let message = messages.catalog.by_hash(plan.hash).unwrap();
    assert!(
        message
            .name
            .ends_with("build_02_obj01b_pho_invite_caralreadypowerful_01"),
        "{}",
        message.name
    );
    assert_eq!(message.flat, 906);
    plan.hash
}

/// The story jobs queued for `objective`.
fn jobs(listener: &PlayerListener, objective: u64) -> Vec<Action> {
    listener
        .story_pending
        .iter()
        .filter(|r| r.action.completed_objective() == Some(objective))
        .map(|r| r.action.clone())
        .collect()
}

/// Commit the one queued job for `objective` and publish its view.
fn commit(listener: &mut PlayerListener, save: &Save, objective: u64) {
    let request = listener
        .story_pending
        .iter()
        .find(|r| r.action.completed_objective() == Some(objective))
        .unwrap()
        .clone();
    let committed = save.commit(&request);
    listener.story_pending.clear();
    listener.persistent = Some(committed);
}

/// The installed lists the start reads: both power comparisons at 350,
/// the two timers at 120 s and 10 s, and the latched invitation on `Obj01b
/// Circuit Race` (official: 746 + 120 = 866 s, 866 + 10 = 876 s).
// Spec: STY-B02-001
#[test]
fn the_installed_build02_power_gates_timers_and_latched_invitation_are_read() {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    assert_eq!(
        story
            .power_gates
            .iter()
            .map(|g| (g.objective, g.power))
            .collect::<Vec<_>>(),
        [(OBJ01_MSG_1, 350), (OBJ01A_UPGRADE, 350)]
    );
    for (objective, seconds) in [(OBJ01_DELAY, 120), (OBJ01B_DELAY, 10)] {
        assert!(
            story
                .objective_delays
                .iter()
                .any(|d| (d.objective, d.duration) == (objective, Duration::from_secs(seconds))),
            "{objective} {seconds} s"
        );
    }
    invitation(&story);
}

/// From `Obj01 Delay` active: its expiry at 120 s; with the car at or above
/// 350 the two comparisons complete `Obj01 Msg 1` and `Obj01a Upgrade car
/// HP` on the next ticks; `Obj01b Delay` then expires 10 s later carrying
/// the already-powerful invitation for `Obj01b Circuit Race`, which its
/// completion activates. Below 350, or with no readable car, nothing
/// completes `Obj01 Msg 1` (the low-power path is held).
// Spec: STY-B02-001
// Spec: STY-B02-002
// Spec: STY-B02-003
#[test]
fn the_installed_build02_thread_sends_the_already_powerful_invitation_ten_seconds_after_the_power_completions()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    let story = installed_story(&mut installed);
    let hash = invitation(&story);
    for (power, powerful) in [(Some(349), false), (None, false), (Some(350), true)] {
        let save = Save::new(&story, &[Fact::Active(OBJ01_DELAY)], &[], 0);
        let (mut listener, _, _) = crate::net::players::prologue::tests::setup();
        listener.progression = Some(story.clone());
        listener.persistent = Some(save.loaded());
        listener.test_car_power = power;
        let start = listener.world_ms;
        for tick in [start, start + 60_000, start + 119_950] {
            listener.advance_objective_timers(tick).unwrap();
            assert!(jobs(&listener, OBJ01_DELAY).is_empty(), "early at {tick}");
        }
        listener.advance_objective_timers(start + 120_000).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01_DELAY),
            [Action::Complete {
                objective: OBJ01_DELAY
            }]
        );
        commit(&mut listener, &save, OBJ01_DELAY);
        let t = start + 120_050;
        if !powerful {
            for tick in [t, t + 50, t + 600_000] {
                listener.advance_objective_timers(tick).unwrap();
                assert!(listener.story_pending.is_empty(), "{power:?} at {tick}");
            }
            assert_eq!(
                objective_states(
                    &story,
                    listener.persistent.as_ref().unwrap(),
                    &[OBJ01_MSG_1, OBJ01A_UPGRADE]
                ),
                [(OBJ01_MSG_1, true, false), (OBJ01A_UPGRADE, false, false)]
            );
            continue;
        }
        listener.advance_objective_timers(t).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01_MSG_1),
            [Action::Complete {
                objective: OBJ01_MSG_1
            }]
        );
        commit(&mut listener, &save, OBJ01_MSG_1);
        listener.advance_objective_timers(t + 50).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01A_UPGRADE),
            [Action::Complete {
                objective: OBJ01A_UPGRADE
            }]
        );
        commit(&mut listener, &save, OBJ01A_UPGRADE);
        let t = t + 100;
        for tick in [t, t + 5_000, t + 9_950] {
            listener.advance_objective_timers(tick).unwrap();
            assert!(jobs(&listener, OBJ01B_DELAY).is_empty(), "early at {tick}");
        }
        listener.advance_objective_timers(t + 10_000).unwrap();
        assert_eq!(
            jobs(&listener, OBJ01B_DELAY),
            [Action::CompleteAndInvite {
                objective: OBJ01B_DELAY,
                invitations: vec![Invitation {
                    objective: OBJ01B_RACE,
                    hash,
                    manager: Manager::Normal,
                }],
            }]
        );
        commit(&mut listener, &save, OBJ01B_DELAY);
        assert_eq!(
            objective_states(
                &story,
                listener.persistent.as_ref().unwrap(),
                &[
                    OBJ01_DELAY,
                    OBJ01_MSG_1,
                    OBJ01A_UPGRADE,
                    OBJ01B_DELAY,
                    OBJ01B_RACE
                ]
            ),
            [
                (OBJ01_DELAY, false, true),
                (OBJ01_MSG_1, false, true),
                (OBJ01A_UPGRADE, false, true),
                (OBJ01B_DELAY, false, true),
                (OBJ01B_RACE, true, false)
            ]
        );
    }
}

/// The power a build02 power gate reads on the production path (no
/// `test_car_power`): the owned, ready car's CURRENT dyno maximum power from
/// the inventory, not its stock figure from the item definition. An upgraded
/// car whose stock power is below the gate opens it; its stock figure alone
/// would not. CONSTRUCTED: a car item (the harness car, item 1) holding
/// 400 hp on a definition whose stock is 215 hp (the generation-238 Civic's
/// figure, OBSERVED in the won-build01-fmv-chapter account copy).
// Spec: STY-B02-001
#[test]
fn a_build02_power_gate_reads_the_owned_car_s_current_power_not_its_stock() {
    use nfs_world::items::{
        Collection, Definition, DefinitionClass, DefinitionFlags, Derived, InventoryCatalog, Item,
        OwnershipLevel,
    };
    let Some(mut installed) = installed() else {
        return;
    };
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(&mut installed, &sprint);
    let content = crate::net::players::events::tests::touge::touge_content(
        &sprint,
        "gameplay/gamemodes/sprint_race_007",
    );
    let mut h = harness(&world, content);
    let derived = |hp: u32| Derived::RaceVehicle {
        default_paint: [0; 3],
        material: [0; 3],
        window_tint: 0,
        default_license_plate_text: [0; 8],
        max_hp: hp,
        max_torque: 0,
        zero_to_sixty: 6.0f32.to_bits(),
        zero_to_one_hundred: 0,
        top_speed_mph: 150,
        quarter_mile_mph: 0,
        quarter_mile_time: 0,
        vehicle_item_flags: 0,
    };
    let catalog = InventoryCatalog::new(
        [(
            [7; 16],
            Definition {
                class: DefinitionClass::RaceVehicleItemData,
                buy_price: 0,
                sell_price: 0,
                quantity: 1,
                ownership_level: OwnershipLevel::Owned,
                flags: DefinitionFlags::default(),
                sub_items: vec![],
                additional_items: vec![],
                default_derived: Some(derived(215)),
            },
        )],
        vec![],
    )
    .unwrap();
    let mut items = Collection::default();
    items.items.insert(
        1,
        Item {
            id: 1,
            definition: [7; 16],
            owner: 0,
            defaults: vec![],
            children: vec![],
            state: 2,
            buy_price: 0,
            sell_price: 0,
            derived: derived(400),
        },
    );
    let listener = &mut h.listener;
    assert_eq!(listener.test_car_power, None, "the production path");
    assert_eq!(
        listener.timer_car_power(world.participant),
        None,
        "no inventory yet"
    );
    listener.scoring = Some(Arc::new(
        crate::scoring::Content::new(installed.scoring.clone())
            .unwrap()
            .with_items(Arc::new(catalog)),
    ));
    listener.inventory = Some(crate::vehicle_content::population::Inventory {
        slots: nfs_world::garage::Slots::new([Some(1), None, None, None, None]).unwrap(),
        items: Arc::new(items),
    });
    assert_eq!(
        listener.participant_power(world.participant).unwrap(),
        Some((400, 215))
    );
    assert_eq!(listener.timer_car_power(world.participant), Some(400));
    // A car that is not ready (spawn not assigned) is not read.
    listener
        .world_cars
        .insert(world.car, (world.participant, false));
    assert_eq!(listener.timer_car_power(world.participant), None);
}

/// The DRAFT Build 02 feature (`specs/story/build-02-already-powerful-car.feature`).
pub(super) const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/story/build-02-already-powerful-car.feature"
));

/// The installed tests return early without a game directory; a scenario
/// binding must fail instead.
pub(super) fn require_installation() {
    assert!(
        nfs_content::installed_fixture::game_dir().is_some(),
        "requires AFTERHOURS_GAME_DIR"
    );
}

// Executes: STY-B02-001
// Spec: STY-B02-001
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_001() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-001",
        &[
            "Given the driver has watched the Build 01 garage video, which starts the Build 02 chapter",
            "Given the driver's car has at least 350 horsepower",
            "When 120 seconds of world time have passed since the chapter started",
            "Then the server completes the chapter's first timer",
            "Then it completes the \"upgrade the car\" message objective and the upgrade objective without sending either lower-power invitation",
        ],
        || {
            require_installation();
            // The installed gates (350 on the car's maximum power) and timers.
            the_installed_build02_power_gates_timers_and_latched_invitation_are_read();
            // From `Obj01 Delay` active: nothing before 120 s, its completion
            // at 120 s, then both power objectives as plain completions (no
            // invitation) at 350 hp, and only the already-powerful
            // invitation afterwards.
            the_installed_build02_thread_sends_the_already_powerful_invitation_ten_seconds_after_the_power_completions();
            // The production path reads the owned car's current power.
            a_build02_power_gate_reads_the_owned_car_s_current_power_not_its_stock();
        },
    );
}

// Executes: STY-B02-002
// Spec: STY-B02-002
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_002() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-002",
        &[
            "Given the server has completed both power objectives because the car had at least 350 horsepower",
            "When 10 more seconds of world time have passed",
            "Then the server activates the first Build 02 race objective",
            "Then Amy's message for a car that is already powerful arrives in the phone, once, with the activation",
        ],
        || {
            require_installation();
            // The latched invitation is flat 906, sent by `Obj01b Circuit
            // Race`'s activation.
            the_installed_build02_power_gates_timers_and_latched_invitation_are_read();
            // `Obj01b Delay` expires 10 s after the power completions, not
            // earlier, with one CompleteAndInvite carrying flat 906; its
            // commit leaves `Obj01b Circuit Race` active.
            the_installed_build02_thread_sends_the_already_powerful_invitation_ten_seconds_after_the_power_completions();
        },
    );
}

// Executes: STY-B02-003
// Spec: STY-B02-003
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_sty_b02_003() {
    crate::feature_steps::example(
        FEATURE,
        "STY-B02-003",
        &[
            "Given the Build 02 chapter's first timer has completed",
            "Given the driver's car has less than 350 horsepower, or no car can be read",
            "When any amount of world time passes",
            "Then the server completes neither power objective and sends no Build 02 race invitation",
        ],
        || {
            require_installation();
            // At 349 hp and with no readable car: after `Obj01 Delay`
            // completes, no job is queued over the next 600 s and both power
            // objectives stay uncompleted.
            the_installed_build02_thread_sends_the_already_powerful_invitation_ten_seconds_after_the_power_completions();
        },
    );
}
