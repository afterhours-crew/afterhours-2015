// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Open events (DRAFT `specs/events/open-events.feature`): with the saved
//! setting on, the map's projection answers every authored REP-level range
//! as met (`discovery::rep_level_gate`), so an ordinary event's unlock
//! notification holds whatever the driver's REP level, and nothing else
//! changes. CONSTRUCTED fixtures with the installed unlock shape
//! (`availability::rep_gated_fixture`, `rep_swap_fixture`): one ordinary
//! event that unlocks at REP level [`UNLOCK_LEVEL`], a driver at REP level 0.
use super::*;
use crate::ai_settings::AiSettings;
use nfs_storage::{
    AccountId, Batch, GarageSlots, InventoryRepository, MemoryRepository, Op, Timestamp,
};

/// The REP level the constructed ordinary event unlocks at.
const UNLOCK_LEVEL: i32 = 7;

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/events/open-events.feature"
));

/// The progression test tables with the REP table's real column names, so
/// the saved REP level is where the authored range's store names it.
fn level_tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    let table = definition["tables"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["name"] == "RepValuesTable")
        .unwrap();
    table["columns"] = serde_json::json!(
        REP_COLUMNS
            .iter()
            .map(|c| serde_json::json!({"name":c,"key":key(c),"value_type":"int","default":"0"}))
            .collect::<Vec<_>>()
    );
    crate::persistent::Catalog::from_json(&definition).unwrap()
}
const REP_COLUMNS: [&str; 7] = [
    "RepScore",
    "RepLevel",
    "BuildScore",
    "CrewScore",
    "OutlawScore",
    "SpeedScore",
    "StyleScore",
];

/// A committed save view at REP `level`, with the story objective (30) as
/// given.
fn saved_level(level: i32, active: bool, completed: bool) -> Arc<crate::persistent::Loaded> {
    let tables = level_tables();
    let repository = MemoryRepository::default();
    let account = AccountId::from_owned_config([43; 16]).unwrap();
    repository.open(account).unwrap();
    repository
        .apply(
            account,
            &Batch {
                id: 1,
                expected_generation: 0,
                ops: vec![Op::SetGarage(GarageSlots::default())],
            },
            Timestamp(1),
        )
        .unwrap();
    let mut snapshot = tables
        .ensure_loaded(
            &repository,
            account,
            repository.snapshot(account).unwrap(),
            Timestamp(2),
        )
        .unwrap()
        .0;
    snapshot
        .tables
        .get_mut(&key("ProgressionObjective"))
        .unwrap()
        .rows
        .insert(
            30,
            BTreeMap::from([
                (key("Active"), Value::Int(i32::from(active))),
                (key("Completed"), Value::Int(i32::from(completed))),
            ]),
        );
    snapshot
        .tables
        .get_mut(&key("RepValuesTable"))
        .unwrap()
        .rows
        .insert(
            0,
            REP_COLUMNS
                .iter()
                .map(|c| (key(c), Value::Int(if *c == "RepLevel" { level } else { 0 })))
                .collect(),
        );
    Arc::new(tables.view(&snapshot).unwrap())
}

/// The gated harness with one ordinary event that unlocks at
/// [`UNLOCK_LEVEL`] and a driver at REP level 0 in free roam; the story
/// condition is false and open events is off.
fn locked_setup() -> Harness {
    let mut h = setup();
    let availability = event_logic::availability::rep_gated_fixture(&h.content, UNLOCK_LEVEL);
    h.listener.events = Some(Arc::new(
        Catalog::new_gated(vec![h.content.as_ref().clone()], availability).unwrap(),
    ));
    h.listener.persistent = Some(saved_level(0, false, false));
    h
}

/// Save the setting as the settings watcher delivers it to a session.
fn set_open(h: &mut Harness, open: bool) {
    h.listener
        .set_ai_settings(AiSettings::default().with_open_events(open));
}

/// The event's unlock (start-area eligibility) notifications' selectors.
fn unlock_selectors(h: &Harness) -> BTreeSet<u16> {
    h.content
        .event()
        .area_notifications
        .iter()
        .map(|&serializer| h.selector(serializer))
        .collect()
}

/// The calls of `delivered` on the unlock notifications with `method`
/// (0 switches a notification on, 1 off), as their selectors.
fn unlock_calls(h: &Harness, delivered: &Delivered, method: u32) -> BTreeSet<u16> {
    let unlock = unlock_selectors(h);
    delivered
        .calls()
        .into_iter()
        .filter(|call| unlock.contains(&call.1) && call.2 == method)
        .map(|call| call.1)
        .collect()
}

fn area(h: &Harness) -> &Area {
    &h.listener.event_state.entries[&h.participant].areas[&h.content.record_id()]
}

/// The fixture is the installed shape: at REP level 0 with the setting off
/// the unlock notifications stay off while the mission-switch notification
/// and the start volume hold; at the unlock level the authored rule alone
/// offers the event; open events does not change a driver the rule already
/// admits.
#[test]
fn the_authored_rule_decides_while_open_events_is_off_or_already_met() {
    let mut h = locked_setup();
    let joined = h.run(1000, vec![]);
    assert!(unlock_calls(&h, &joined, 0).is_empty());
    assert_eq!(
        joined.calls().len(),
        h.content.event().scene_notifications.len(),
        "only the mission-switch notification is on"
    );
    assert!(h.listener.event_area_open(&h.content, h.participant));
    assert!(!h.listener.event_available(&h.content, h.participant));
    // Reaching the level unlocks it by the authored range.
    h.listener.persistent = Some(saved_level(UNLOCK_LEVEL, false, false));
    let unlocked = h.run(2000, vec![]);
    assert_eq!(unlock_calls(&h, &unlocked, 0), unlock_selectors(&h));
    assert!(h.listener.event_available(&h.content, h.participant));
    // Switching the setting on or off changes nothing for this driver.
    for open in [true, false] {
        set_open(&mut h, open);
        assert!(h.run(3000, vec![]).rpcs.is_empty(), "open {open}");
        assert!(h.listener.event_available(&h.content, h.participant));
    }
    assert_eq!(
        h.listener
            .observation(0, 0, 0, false)
            .health
            .event_availability_failures,
        0
    );
}

/// The setting is the session's own: another session keeps the authored
/// rule, and a rebuilt session with the setting on offers the event again.
#[test]
fn open_events_is_per_session_and_survives_a_rebuilt_session() {
    let mut open = locked_setup();
    set_open(&mut open, true);
    let mut closed = locked_setup();
    open.run(1000, vec![]);
    closed.run(1000, vec![]);
    assert!(open.listener.event_available(&open.content, open.participant));
    assert!(
        !closed
            .listener
            .event_available(&closed.content, closed.participant)
    );
    let mut rebuilt = locked_setup();
    set_open(&mut rebuilt, true);
    let offered = rebuilt.run(1000, vec![]);
    assert_eq!(
        unlock_calls(&rebuilt, &offered, 0),
        unlock_selectors(&rebuilt)
    );
}

// Executes: EVT-OPEN-001
// Spec: EVT-OPEN-001
#[test]
fn executes_evt_open_001() {
    crate::feature_steps::run(
        FEATURE,
        "EVT-OPEN-001",
        || (locked_setup(), BTreeSet::new()),
        |(h, switched_on), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "an ordinary event unlocks at a REP level the driver has not reached",
                ) => {
                    // The authored rule alone locks it (EVT-OPEN-002).
                    let locked = h.run(1000, vec![h.start_crossing(2)]);
                    assert!(locked.created().is_empty());
                    assert!(!h.listener.event_available(&h.content, h.participant));
                    h.run(1100, vec![h.start_crossing(3)]);
                }
                ("Given", "open events is on") => set_open(h, true),
                (
                    "When",
                    "the driver is in free roam and drives into the event's start area",
                ) => {
                    let offered = h.run(2000, vec![]);
                    *switched_on = unlock_calls(h, &offered, 0);
                    assert!(h.run(2100, vec![]).rpcs.is_empty(), "published once");
                    h.run(2200, vec![h.start_crossing(2)]);
                }
                (
                    "Then",
                    "the server switches the event's unlock notification on for that driver",
                ) => {
                    assert_eq!(*switched_on, unlock_selectors(h));
                    assert!(h.listener.event_available(&h.content, h.participant));
                }
                ("Then", "the server creates the start prompt for that driver") => {
                    let area = area(h);
                    assert!(area.inside);
                    assert_eq!(area.area.len(), 3, "the three start-area logics");
                    assert!(h.world().get(area.area[1]).is_some());
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: EVT-OPEN-002
// Spec: EVT-OPEN-002
#[test]
fn executes_evt_open_002() {
    crate::feature_steps::run(
        FEATURE,
        "EVT-OPEN-002",
        || (locked_setup(), BTreeSet::new(), Vec::new()),
        |(h, switched_on, created), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "an ordinary event unlocks at a REP level the driver has not reached",
                ) => {}
                ("Given", "open events is off") => set_open(h, false),
                (
                    "When",
                    "the driver is in free roam and drives into the event's start area",
                ) => {
                    let joined = h.run(2000, vec![]);
                    *switched_on = unlock_calls(h, &joined, 0);
                    *created = h.run(2200, vec![h.start_crossing(2)]).created();
                }
                (
                    "Then",
                    "the server leaves the event's unlock notification off for that driver",
                ) => {
                    assert!(switched_on.is_empty());
                    assert!(!h.listener.event_available(&h.content, h.participant));
                }
                ("Then", "the server creates no start prompt") => {
                    assert!(created.is_empty());
                    let area = area(h);
                    assert!(area.inside && area.area.is_empty() && area.filters.is_empty());
                }
                _ => return false,
            }
            true
        },
    );
}

/// The gated fixture's event locked at [`UNLOCK_LEVEL`] beside its narrative
/// variant on the same scene (the swap fixture's shape, `swap_setup`).
fn locked_swap_setup() -> (Harness, event_logic::Content) {
    let mut h = setup();
    let mut event = fixture::event();
    event.game_mode_id = "constructed/narrative_variant".into();
    event.start_volume = 12;
    event.area_notifications = vec![11];
    event.scene_notifications = vec![];
    let narrative = event_logic::Content::new(
        event,
        "narrative_category".into(),
        nfs_services::speedwall::Layout::TimeRep,
    )
    .unwrap();
    let availability = event_logic::availability::rep_swap_fixture(
        (&h.content, 8),
        (&narrative, 9),
        UNLOCK_LEVEL,
    );
    h.listener.events = Some(Arc::new(
        Catalog::new_gated(
            vec![h.content.as_ref().clone(), narrative.clone()],
            availability,
        )
        .unwrap(),
    ));
    h.listener.persistent = Some(saved_level(0, false, false));
    (h, narrative)
}

// Executes: EVT-OPEN-003
// Spec: EVT-OPEN-003
#[test]
fn executes_evt_open_003() {
    crate::feature_steps::run(
        FEATURE,
        "EVT-OPEN-003",
        locked_swap_setup,
        |(h, narrative), keyword, step| {
            let p = h.participant;
            match (keyword, step) {
                ("Given", "open events is on") => {
                    set_open(h, true);
                    // Before its story version opens, the setting offers the
                    // ordinary event to this REP level 0 driver.
                    h.run(1000, vec![]);
                    assert!(h.listener.event_available(&h.content, p));
                    assert!(!h.listener.event_available(narrative, p));
                }
                (
                    "Given",
                    "the story version of an ordinary event is open for the driver",
                ) => {
                    h.listener.persistent = Some(saved_level(0, true, false));
                }
                ("When", "the driver is in free roam") => {
                    h.run(2000, vec![]);
                }
                ("Then", "the server offers the story version to that driver") => {
                    assert!(h.listener.event_available(narrative, p));
                }
                (
                    "Then",
                    "the server does not offer the ordinary event to that driver",
                ) => {
                    assert!(!h.listener.event_available(&h.content, p));
                    // The story objective completes: the ordinary event is
                    // offered again in the story version's place.
                    h.listener.persistent = Some(saved_level(0, true, true));
                    h.run(3000, vec![]);
                    assert!(h.listener.event_available(&h.content, p));
                    assert!(!h.listener.event_available(narrative, p));
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: EVT-OPEN-004
// Spec: EVT-OPEN-004
#[test]
fn executes_evt_open_004() {
    crate::feature_steps::run(
        FEATURE,
        "EVT-OPEN-004",
        || (locked_setup(), BTreeSet::new(), 0),
        |(h, switched, prompt), keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "a driver in free roam below an ordinary event's REP level with open events off",
                ) => {
                    let joined = h.run(1000, vec![]);
                    assert!(unlock_calls(h, &joined, 0).is_empty());
                    assert!(!h.listener.event_available(&h.content, h.participant));
                }
                ("When", "open events is switched on while the session runs") => {
                    set_open(h, true);
                    let offered = h.run(2000, vec![]);
                    *switched = unlock_calls(h, &offered, 0);
                }
                (
                    "Then",
                    "the server switches the event's unlock notification on for that driver",
                ) => {
                    assert_eq!(*switched, unlock_selectors(h));
                    assert!(h.listener.event_available(&h.content, h.participant));
                    // The driver takes the offer as far as the start prompt.
                    h.run(2100, vec![h.start_crossing(2)]);
                    *prompt = area(h).area[1];
                    assert!(h.world().get(*prompt).is_some());
                }
                ("When", "open events is switched off again") => {
                    set_open(h, false);
                    let withdrawn = h.run(3000, vec![]);
                    *switched = unlock_calls(h, &withdrawn, 1);
                }
                (
                    "Then",
                    "the server switches the event's unlock notification off for that driver",
                ) => {
                    assert_eq!(*switched, unlock_selectors(h));
                    assert!(!h.listener.event_available(&h.content, h.participant));
                    assert!(h.run(3100, vec![]).rpcs.is_empty(), "published once");
                }
                ("Then", "the event's start prompt can no longer start a race") => {
                    let started = h.run(3200, vec![logic(START, *prompt)]);
                    assert!(started.created().is_empty());
                    assert!(
                        h.listener.event_state.entries[&h.participant]
                            .race
                            .is_none()
                    );
                }
                _ => return false,
            }
            true
        },
    );
}
