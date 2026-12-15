// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Open events on the installed availability (DRAFT
//! `specs/events/open-events.feature`, EVT-OPEN-006): the setting's answer
//! (`availability::Content::rep_level_gate`, every authored REP-level range
//! met) unlocks every ordinary event of the installation for a constructed
//! new driver, and changes nothing for the story and Prestige variants.
//! Gated on `AFTERHOURS_GAME_DIR` like every installed check.
use super::installed;
use crate::event_logic::{availability, request::story_variant};
use nfs_content::events::discovery::membership::Fact;
use std::{collections::BTreeSet, sync::Arc};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/events/open-events.feature"
));

/// The installed availability with the installed progression catalog's
/// condition owners, as startup prepares it (`cli`), without a cache, and
/// the authored definitions it was prepared from.
fn prepared() -> Option<(
    Arc<availability::Content>,
    nfs_content::events::discovery::Availability,
)> {
    let mut installed = installed()?;
    let generated = installed.generated.clone();
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&generated.progression_content).unwrap()).unwrap();
    let progression = crate::progression::Content::from_json(&json).unwrap();
    let content =
        availability::Content::prepare(&mut installed.index, &progression.catalog, None).unwrap();
    let authored = installed.index.event_availability().unwrap();
    Some((Arc::new(content), authored))
}

/// The variants a constructed driver may start: REP level 0, no objective
/// active or complete, no invitation read and no positive progression
/// integer (so no story mission is open or complete and Prestige mode is
/// off), in free roam (in none of the states a membership excludes).
/// `open` is the open-events setting, answered as a session's projection
/// answers it (`net::players::events::discovery`).
fn offered(content: &Arc<availability::Content>, open: bool) -> BTreeSet<String> {
    const DRIVER: u64 = 1;
    let roster = BTreeSet::from([DRIVER]);
    let mut state = availability::State::new(content.clone()).unwrap();
    let mut answer = |_: u64, fact: &Fact| match fact {
        Fact::Player(owner) => Some(owner == content.player_manager()),
        Fact::States(_) => Some(false),
        Fact::IntegerRange(id) if open && content.rep_level_gate(id) => Some(true),
        Fact::IntegerRange(id) => content.integer(id).map(|(range, _)| range.contains(0)),
        Fact::Boolean(id) => content
            .conditions()
            .get(id)?
            .evaluate(|_| Some(false))
            .ok(),
        _ => None,
    };
    // The copied memberships settle on the driver's first evaluations.
    let mut result = state.update(&roster, &[], &mut answer).unwrap();
    for _ in 0..8 {
        if state.settled() {
            break;
        }
        result = state.update(&roster, &[], &mut answer).unwrap();
    }
    assert!(state.settled(), "the constructed driver's state is fixed");
    result.remove(&DRIVER).unwrap().eligible
}

// Executes: EVT-OPEN-006
// Spec: EVT-OPEN-006
#[test]
#[ignore = "requires AFTERHOURS_GAME_DIR"]
fn executes_evt_open_006() {
    let Some((content, _)) = prepared() else {
        return;
    };
    let (ordinary, variants): (BTreeSet<String>, BTreeSet<String>) = content
        .entries()
        .iter()
        .map(|entry| entry.id.clone())
        .partition(|id| !story_variant(id));
    crate::feature_steps::run(
        FEATURE,
        "EVT-OPEN-006",
        BTreeSet::<String>::new,
        |offer, keyword, step| {
            match (keyword, step) {
                (
                    "Given",
                    "the installed game's events and a driver at REP level 0 with no story mission open or complete",
                ) => {
                    assert_eq!(
                        (ordinary.len(), variants.len()),
                        (99, 135),
                        "99 ordinary events; 94 story and 41 Prestige variants"
                    );
                }
                (
                    "When",
                    "the server evaluates which events that driver may start in free roam with open events off",
                ) => *offer = offered(&content, false),
                ("Then", "no ordinary event is offered") => {
                    assert!(offer.is_disjoint(&ordinary), "{offer:?}");
                }
                (
                    "When",
                    "the server evaluates the same driver with open events on",
                ) => *offer = offered(&content, true),
                ("Then", "every ordinary event of the installed game is offered") => {
                    let locked: Vec<_> = ordinary.difference(offer).collect();
                    assert!(locked.is_empty(), "still locked: {locked:?}");
                }
                ("Then", "no story or Prestige variant is offered") => {
                    assert!(offer.is_disjoint(&variants), "{offer:?}");
                }
                _ => return false,
            }
            true
        },
    );
}

/// The setting's reach on the installation: every authored range is a
/// REP-level gate (so the setting answers all of them and nothing else),
/// with the maximum 99 and a minimum of 0 to 50, or 999 for an event no REP
/// level unlocks. Ordinary events author 1 or more; 0 is a story or
/// Prestige variant's own notification, met at any level. A Prestige
/// variant can also read its ordinary event's range (READ
/// circuitrace_015_pres: 12).
// Spec: EVT-OPEN-006 (partly: the authored ranges the setting answers; the offered events are in `executes_evt_open_006`)
#[test]
fn every_installed_range_is_a_rep_level_gate_with_the_maximum_99() {
    let Some((content, authored)) = prepared() else {
        return;
    };
    let programs: std::collections::BTreeMap<_, _> = authored
        .memberships
        .iter()
        .map(|binding| (binding.notification, &binding.program))
        .collect();
    let (mut ordinary, mut variants) = (BTreeSet::new(), BTreeSet::new());
    let mut ranges = 0;
    for entry in &authored.entries {
        for site in authored.visibility[&entry.id].conditions.keys() {
            for (id, range) in programs[site].ranges() {
                let store = &authored.integers[&range.input];
                assert_eq!(
                    (store.table.as_str(), store.column.as_str()),
                    ("RepValuesTable", "RepLevel"),
                    "{}",
                    entry.id
                );
                assert!(content.rep_level_gate(id), "{}: {id:?}", entry.id);
                assert_eq!(range.maximum, 99, "{}", entry.id);
                assert!(
                    (0..=50).contains(&range.minimum) || range.minimum == 999,
                    "{}: {}",
                    entry.id,
                    range.minimum
                );
                if story_variant(&entry.id) {
                    variants.insert(range.minimum);
                } else {
                    ordinary.insert(range.minimum);
                }
                ranges += 1;
            }
        }
    }
    // No other program of the model reads a range.
    assert!(
        authored
            .start_volumes
            .values()
            .chain(authored.copies.values().map(|control| &control.input))
            .all(|program| program.ranges().is_empty())
    );
    assert!(ranges >= authored.entries.len(), "{ranges}");
    // Ordinary events unlock at REP level 1 to 50, or at none (999).
    assert_eq!(ordinary.first(), Some(&1), "{ordinary:?}");
    assert_eq!(ordinary.last(), Some(&999), "{ordinary:?}");
    // A story or Prestige variant's own notification is met at any level.
    assert_eq!(variants.first(), Some(&0), "{variants:?}");
}
