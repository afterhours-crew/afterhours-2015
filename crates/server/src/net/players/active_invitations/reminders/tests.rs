// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::messages::reminders::Reminder;
use nfs_content::progression::conditions::Condition;

const REMINDER: u32 = 72;
const INVITE: u32 = 71;
const OBJECTIVE: u64 = 30;
const KEY: (Manager, u32) = (Manager::Normal, REMINDER);

/// The constructed invitation catalog plus one reminder on the normal
/// manager whose gate is "objective 30 active and the invitation read"; the
/// objective's result rule carries category 91.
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
            objective: OBJECTIVE,
            categories: BTreeSet::from([91]),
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

/// One session's reminder state.
#[derive(Default)]
struct Session {
    timers: BTreeMap<(Manager, u32), Timer>,
    warned: BTreeSet<(Manager, u32)>,
}
impl Session {
    /// One committed generation; `held` is whether the objective's game mode
    /// holds this session's participant.
    fn eval(
        &mut self,
        stored: &[(Manager, u32)],
        facts: impl FnMut(Fact) -> Option<bool>,
        world_ms: u64,
        seed: u32,
        held: Option<bool>,
    ) {
        reconcile(
            &mut self.timers,
            &mut self.warned,
            &content(),
            &stored.iter().copied().collect(),
            facts,
            world_ms,
            draw(seed),
            |_| held,
        )
        .unwrap();
    }
    /// A held-event change between generations.
    fn held(&mut self, held: Option<bool>) {
        reset_by_context(&mut self.timers, &content(), |_| held);
    }
    fn deadline(&self) -> u64 {
        match self.timers[&KEY] {
            Timer::Armed { deadline_ms, .. } => deadline_ms,
            Timer::Spent => panic!("spent"),
        }
    }
}

fn delay_ms(seed: u32) -> u64 {
    let seconds = nfs_world::scoring::random_float::draw(seed, 1200., 1800.).unwrap();
    assert!((1200. ..=1800.).contains(&seconds));
    (f64::from(seconds) * 1000.).ceil() as u64
}

#[test]
fn an_open_gate_at_session_start_sends_once_after_its_drawn_delay() {
    let mut s = Session::default();
    let delay = delay_ms(12_345);
    s.eval(&[], facts(true, true), 35_400, 12_345, Some(false));
    assert_eq!(s.deadline(), 35_400 + delay);
    assert!(due(&mut s.timers, 35_400 + delay - 1, 4).is_empty());
    // A later generation with the gate still open keeps the deadline.
    s.eval(&[], facts(true, true), 100_000, 1, Some(false));
    assert_eq!(s.deadline(), 35_400 + delay);
    assert_eq!(due(&mut s.timers, 35_400 + delay, 4), [KEY]);
    assert!(due(&mut s.timers, 35_400 + delay + 60_000, 4).is_empty());
    // A queued send is not reset by a later event entry.
    s.held(Some(true));
    assert!(matches!(s.timers[&KEY], Timer::Armed { queued: true, .. }));
    // Once stored, the unique sender never arms again.
    s.eval(&[KEY], facts(true, true), 4_000_000, 1, Some(false));
    assert!(s.timers.is_empty());
}

#[test]
fn a_later_read_starts_the_delay_and_a_closed_gate_drops_it() {
    let mut s = Session::default();
    // Invitation unread: nothing runs.
    s.eval(&[], facts(true, false), 50, 7, None);
    assert!(s.timers.is_empty());
    // Read at 600 s: the delay starts there.
    s.eval(&[], facts(true, true), 600_000, 7, None);
    let first = s.deadline();
    assert!((600_000 + 1_200_000..=600_000 + 1_800_000).contains(&first));
    // The objective completes (or becomes inactive): the delay is dropped.
    s.eval(&[], facts(false, true), 700_000, 7, None);
    assert!(s.timers.is_empty());
    assert!(due(&mut s.timers, first, 4).is_empty());
    // Reopened: a new delay from then.
    s.eval(&[], facts(true, true), 800_000, 9, None);
    assert!(s.deadline() >= 800_000 + 1_200_000);
}

/// E1288 story-save 5.5: entering the objective's own event resets the
/// delay; leaving it does not re-arm it. Before this change the reminder
/// still arrived at its deadline.
#[test]
fn the_objectives_own_event_spends_the_reminder_until_the_gate_reopens() {
    let mut s = Session::default();
    s.eval(&[], facts(true, true), 0, 3, Some(false));
    let deadline = s.deadline();
    s.held(Some(true));
    assert_eq!(s.timers[&KEY], Timer::Spent);
    // Left the event: still spent, nothing at the deadline or after.
    s.held(Some(false));
    s.eval(&[], facts(true, true), 900_000, 4, Some(false));
    assert_eq!(s.timers[&KEY], Timer::Spent);
    assert!(due(&mut s.timers, deadline, 4).is_empty());
    assert!(due(&mut s.timers, deadline + 3_600_000, 4).is_empty());
    // The gate closes and opens again: armed with a new draw.
    s.eval(&[], facts(false, true), 1_000_000, 4, Some(false));
    assert!(s.timers.is_empty());
    s.eval(&[], facts(true, true), 1_100_000, 4, Some(false));
    assert_eq!(s.deadline(), 1_100_000 + delay_ms(4));
}

#[test]
fn a_gate_that_opens_while_held_by_its_event_is_spent_at_once() {
    let mut s = Session::default();
    s.eval(&[], facts(true, true), 0, 3, Some(true));
    assert_eq!(s.timers[&KEY], Timer::Spent);
    assert!(due(&mut s.timers, 1_800_000, 4).is_empty());
}

/// E1026 1,557.994 s: the speed reminder arrived while the player was in the
/// drift contest, another objective's event.
#[test]
fn another_objectives_event_or_unknown_content_keeps_the_reminder_armed() {
    let mut s = Session::default();
    s.eval(&[], facts(true, true), 0, 3, Some(false));
    let deadline = s.deadline();
    s.held(Some(false));
    s.held(None);
    assert_eq!(s.deadline(), deadline);
    assert_eq!(due(&mut s.timers, deadline, 4), [KEY]);
}

#[test]
fn a_gate_error_keeps_an_armed_deadline_and_a_spent_reminder() {
    let mut s = Session::default();
    s.eval(&[], facts(true, true), 0, 3, Some(false));
    let deadline = s.deadline();
    // Before this change unavailable state dropped the running delay.
    s.eval(&[], |_| None, 500_000, 8, Some(false));
    assert_eq!(s.deadline(), deadline);
    assert!(s.warned.contains(&KEY));
    s.eval(&[], facts(true, true), 600_000, 8, Some(false));
    assert!(s.warned.is_empty());
    s.held(Some(true));
    s.eval(&[], |_| None, 700_000, 8, Some(false));
    assert_eq!(s.timers[&KEY], Timer::Spent);
    // A gate whose state is missing opens nothing in a fresh session.
    let mut fresh = Session::default();
    fresh.eval(&[], |_| None, 0, 3, Some(false));
    assert!(fresh.timers.is_empty());
}

#[test]
fn sessions_keep_independent_timers_and_contexts() {
    let (mut one, mut two) = (Session::default(), Session::default());
    one.eval(&[], facts(true, true), 0, 3, Some(false));
    two.eval(&[], facts(true, true), 0, 3, Some(false));
    // Only the second session's participant enters the objective's event.
    two.held(Some(true));
    assert_eq!(due(&mut one.timers, 1_800_000, 4), [KEY]);
    assert!(due(&mut two.timers, 1_800_000, 4).is_empty());
    // Capacity defers, never drops.
    let mut three = Session::default();
    three.eval(&[], facts(true, true), 0, 3, None);
    assert!(due(&mut three.timers, 1_800_000, 0).is_empty());
    assert_eq!(due(&mut three.timers, 1_800_001, 1), [KEY]);
}

// Spec: PHO-REM-001
#[test]
fn executes_pho_rem_001() {
    crate::feature_steps::example(
        include_str!("../../../../../../../specs/phone/reminders.feature"),
        "PHO-REM-001",
        &[
            "Given the driver opens a session with the invitation already read, its objective active and its reminder still outstanding",
            "When the reminder’s delay of 20 to 30 minutes of world time expires with that objective still active",
            "Then the reminder becomes due at that deadline",
            "Then a later check does not queue the same reminder twice",
        ],
        an_open_gate_at_session_start_sends_once_after_its_drawn_delay,
    );
}

// Spec: PHO-REM-002
#[test]
fn executes_pho_rem_002() {
    crate::feature_steps::example(
        include_str!("../../../../../../../specs/phone/reminders.feature"),
        "PHO-REM-002",
        &[
            "Given reading an invitation has armed its reminder",
            "When the invitation becomes ineligible before the reminder deadline",
            "Then the pending timer is canceled and passing its former deadline sends nothing",
        ],
        a_later_read_starts_the_delay_and_a_closed_gate_drops_it,
    );
}
