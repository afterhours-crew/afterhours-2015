// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::messages::reminders::Reminder;
use nfs_content::progression::conditions::Condition;

const REMINDER: u32 = 72;
const INVITE: u32 = 71;
const OBJECTIVE: u64 = 30;

/// The constructed invitation catalog plus one reminder on the normal
/// manager whose gate is "objective 30 active and the invitation read".
fn content() -> crate::messages::Content {
    let mut content = super::super::tests::messages();
    let rows = [(INVITE, "invitation", 10), (REMINDER, "reminder", 11)]
        .into_iter()
        .map(|(hash, name, flat)| {
            (
                (format!("constructed/{name}"), 0),
                nfs_content::messages::Message {
                    name: format!("constructed/{name}"),
                    hash,
                    flat,
                    persisted: true,
                },
            )
        })
        .collect();
    content.catalog = nfs_content::messages::Catalog::new(3, rows).unwrap();
    content
        .with_reminders(vec![Reminder {
            hash: REMINDER,
            manager: 3,
            gate: Condition::all(&[
                Fact::Active(OBJECTIVE),
                Fact::MessageRead {
                    hash: INVITE,
                    manager: 3,
                },
            ])
            .unwrap(),
            min: 1200.,
            max: 1800.,
        }])
        .unwrap()
}

/// The committed facts of one generation.
fn facts(active: bool, read: bool) -> impl FnMut(Fact) -> Option<bool> {
    move |fact| match fact {
        Fact::Active(OBJECTIVE) => Some(active),
        Fact::MessageRead { hash: INVITE, .. } => Some(read),
        _ => None,
    }
}

/// The native RandomFloat draw for a fixed injected seed.
fn draw(seed: u32) -> impl FnMut(&Reminder) -> Option<f32> {
    move |r| nfs_world::scoring::random_float::draw(seed, r.min, r.max).ok()
}

#[test]
fn an_open_gate_at_session_start_sends_once_after_its_drawn_delay() {
    let content = content();
    let mut timers = BTreeMap::new();
    let seconds = nfs_world::scoring::random_float::draw(12_345, 1200., 1800.).unwrap();
    assert!((1200. ..=1800.).contains(&seconds));
    let delay = (f64::from(seconds) * 1000.).ceil() as u64;
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        35_400,
        draw(12_345),
    )
    .unwrap();
    let key = (Manager::Normal, REMINDER);
    assert_eq!(timers[&key].deadline_ms, 35_400 + delay);
    assert!(due(&mut timers, 35_400 + delay - 1, 4).is_empty());
    // A later generation with the gate still open keeps the deadline.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        100_000,
        draw(1),
    )
    .unwrap();
    assert_eq!(timers[&key].deadline_ms, 35_400 + delay);
    assert_eq!(due(&mut timers, 35_400 + delay, 4), [key]);
    assert!(due(&mut timers, 35_400 + delay + 60_000, 4).is_empty());
    // Once stored, the unique sender never arms again.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::from([key]),
        facts(true, true),
        4_000_000,
        draw(1),
    )
    .unwrap();
    assert!(timers.is_empty());
}

#[test]
fn a_later_read_starts_the_delay_and_a_closed_gate_drops_it() {
    let content = content();
    let key = (Manager::Normal, REMINDER);
    let mut timers = BTreeMap::new();
    // Invitation unread: nothing runs.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(true, false),
        50,
        draw(7),
    )
    .unwrap();
    assert!(timers.is_empty());
    // Read at 600 s: the delay starts there.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        600_000,
        draw(7),
    )
    .unwrap();
    let first = timers[&key].deadline_ms;
    assert!((600_000 + 1_200_000..=600_000 + 1_800_000).contains(&first));
    // The objective completes (or becomes inactive): the delay is dropped.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(false, true),
        700_000,
        draw(7),
    )
    .unwrap();
    assert!(timers.is_empty());
    assert!(due(&mut timers, first, 4).is_empty());
    // Reopened: a new delay from then.
    reconcile(
        &mut timers,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        800_000,
        draw(9),
    )
    .unwrap();
    assert!(timers[&key].deadline_ms >= 800_000 + 1_200_000);
}

#[test]
fn sessions_keep_independent_timers_and_an_unknown_fact_closes_the_gate() {
    let content = content();
    let key = (Manager::Normal, REMINDER);
    let (mut one, mut two) = (BTreeMap::new(), BTreeMap::new());
    reconcile(
        &mut one,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        0,
        draw(3),
    )
    .unwrap();
    reconcile(
        &mut two,
        &content,
        &BTreeSet::new(),
        facts(true, false),
        0,
        draw(3),
    )
    .unwrap();
    assert!(one.contains_key(&key) && two.is_empty());
    assert_eq!(due(&mut one, 1_800_000, 4), [key]);
    assert!(due(&mut two, 1_800_000, 4).is_empty());
    // Capacity defers, never drops.
    let mut three = BTreeMap::new();
    reconcile(
        &mut three,
        &content,
        &BTreeSet::new(),
        facts(true, true),
        0,
        draw(3),
    )
    .unwrap();
    assert!(due(&mut three, 1_800_000, 0).is_empty());
    assert_eq!(due(&mut three, 1_800_001, 1), [key]);
    // A gate whose state is missing is not opened.
    let mut four = BTreeMap::new();
    reconcile(&mut four, &content, &BTreeSet::new(), |_| None, 0, draw(3)).unwrap();
    assert!(four.is_empty());
}
