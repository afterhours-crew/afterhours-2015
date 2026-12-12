// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Every repository batch ID (retry key) the server writes, in one place.
//!
//! The repository answers a batch whose ID it has recorded from history,
//! whatever the batch contains (`nfs_storage::port::decide`). Two features
//! that key their batches by the same value would therefore turn a stale
//! write of one into a "replayed" success of the other instead of a
//! conflict. Each feature owns a distinct namespace here:
//!
//! - **Generation-keyed** features write `namespace | generation`, the
//!   snapshot generation they were prepared against. With the generation
//!   below [`GENERATION_LIMIT`] each one occupies `[namespace, namespace +
//!   GENERATION_LIMIT)`.
//! - **Story operations** write `STORY_OPERATIONS | operation` with the
//!   story ledger's operation below [`STORY_OPERATION_LIMIT`].
//! - **Session credits** (owned driving credits and event completions) write
//!   [`session_credit`] or [`event_completion`] from a per-session base taken
//!   from the host clock, all with the top bit set.
//! - **Initialization** batches are the fixed IDs below.
//!
//! The test in this module checks that all of these ranges are pairwise
//! disjoint. A generation reaches the limit only after 2^47 committed
//! batches on one account.

/// Exclusive bound of the generation a generation-keyed ID can carry.
pub const GENERATION_LIMIT: u64 = 1 << 47;
/// Exclusive bound of a story ledger operation.
pub const STORY_OPERATION_LIMIT: u64 = 1 << 60;

/// Inventory initialization (`inventory::INITIAL_BATCH`).
pub const INVENTORY_INITIAL: u64 = 1;
/// Initial garage assignment (`inventory::INITIAL_GARAGE_BATCH`).
pub const INVENTORY_INITIAL_GARAGE: u64 = u64::MAX;
/// Persistent-table initialization.
pub const PERSISTENT_INITIAL: u64 = u64::MAX - 1;
/// Awards document initialization.
pub const AWARDS_INITIAL: u64 = u64::MAX - 2;
/// Challenges document initialization.
pub const CHALLENGES_INITIAL: u64 = u64::MAX - 3;
/// Fresh account creation.
pub const FRESH_ACCOUNT_INITIAL: u64 = u64::MAX - 4;

/// Event row screenshot ID after a Kickback commit (`event_rewards`).
pub const EVENT_SCREENSHOT: u64 = 1 << 47;
/// Narrative race-event and sprint rows folded into the standard event.
pub const NARRATIVE_FOLD: u64 = 1 << 48;
/// Free-roam activity completions: speed runs and drift corners
/// (`activities`). It sits between the narrative fold and the claims.
pub const ACTIVITIES: u64 = 3 << 47;
/// Reserved: parts-inbox claims (collectibles lane).
pub const CLAIM: u64 = 1 << 49;
/// Login repair of story offers completed before their grant existed
/// (`story::unlocks`). It sits between the claims and the collectibles.
pub const STORY_UNLOCK_RECONCILE: u64 = 5 << 47;
/// Legacy drift-corner wall rows folded into the Score-and-REP speed-wall
/// table (`speedwall::records::fold_corner_walls`). It sits between the
/// story unlock reconcile and the collectibles.
pub const SPEEDWALL_CORNER_FOLD: u64 = 6 << 47;
/// Saved story integers (`story::values`: a race leg's persister). It sits
/// between the speed-wall corner fold and the collectibles.
pub const STORY_VALUES: u64 = 7 << 47;
/// Reserved: collected spots (collectibles lane).
pub const COLLECTIBLES: u64 = 1 << 50;
/// Driving distance statistic.
pub const DRIVING_DISTANCE: u64 = 1 << 51;
/// Seen map points.
pub const MAP_POINTS: u64 = 1 << 52;
/// Static, underground and unlock messages.
pub const MESSAGES: u64 = 1 << 53;
/// Story rewards.
pub const STORY_REWARDS: u64 = 1 << 54;
/// Garage edits.
pub const GARAGE: u64 = 1 << 55;
/// Tutorials.
pub const TUTORIALS: u64 = 1 << 56;
/// Item unlocks.
pub const ITEM_UNLOCKS: u64 = 1 << 57;
/// Category unlocks.
pub const CATEGORY_UNLOCKS: u64 = 1 << 58;
/// Operator REP adjustments.
pub const REPUTATION_OPERATOR: u64 = 1 << 59;
/// Bank balance adjustments.
pub const BANK: u64 = 1 << 60;
/// Equipment edits.
pub const EQUIPMENT: u64 = 1 << 61;
/// Purchases.
pub const PURCHASE: u64 = 1 << 62;
/// Story ledger operations, keyed by operation rather than generation.
pub const STORY_OPERATIONS: u64 = 3 << 60;
/// Session credits: driving credits and event completions of one session.
pub const SESSION_CREDITS: u64 = 1 << 63;

/// Every generation-keyed namespace, for the registry's own checks.
pub const GENERATION_KEYED: [(&str, u64); 20] = [
    ("event screenshot", EVENT_SCREENSHOT),
    ("narrative fold", NARRATIVE_FOLD),
    ("activities", ACTIVITIES),
    ("claim", CLAIM),
    ("story unlock reconcile", STORY_UNLOCK_RECONCILE),
    ("speed-wall corner fold", SPEEDWALL_CORNER_FOLD),
    ("story values", STORY_VALUES),
    ("collectibles", COLLECTIBLES),
    ("driving distance", DRIVING_DISTANCE),
    ("map points", MAP_POINTS),
    ("messages", MESSAGES),
    ("story rewards", STORY_REWARDS),
    ("garage", GARAGE),
    ("tutorials", TUTORIALS),
    ("item unlocks", ITEM_UNLOCKS),
    ("category unlocks", CATEGORY_UNLOCKS),
    ("reputation operator", REPUTATION_OPERATOR),
    ("bank", BANK),
    ("equipment", EQUIPMENT),
    ("purchase", PURCHASE),
];

/// `namespace | generation`, or `None` at or beyond the generation limit.
pub fn keyed(namespace: u64, generation: u64) -> Option<u64> {
    (generation < GENERATION_LIMIT).then_some(namespace | generation)
}

/// Bits of a session base taken from the host clock (about 51 days of
/// microseconds), above the 20 bits of per-session sequence.
const SESSION_CLOCK_BITS: u32 = 42;
/// Driving credits use sequences below this; event completions set it.
pub const SESSION_SEQUENCE_LIMIT: u64 = 1 << 19;

/// The per-session base of session credits from the host's wall clock.
pub fn session_base(session_micros: u64) -> u64 {
    SESSION_CREDITS | ((session_micros & ((1 << SESSION_CLOCK_BITS) - 1)) << 20)
}
/// A driving credit of the session, `None` once the sequence is exhausted.
pub fn session_credit(base: u64, sequence: u64) -> Option<u64> {
    (sequence < SESSION_SEQUENCE_LIMIT).then_some(base | sequence)
}
/// An event completion of the session (its ordinal within the session).
pub fn event_completion(base: u64, ordinal: u64) -> Option<u64> {
    (ordinal < SESSION_SEQUENCE_LIMIT).then_some(base | SESSION_SEQUENCE_LIMIT | ordinal)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inclusive ID ranges each feature can write.
    fn ranges() -> Vec<(&'static str, u64, u64)> {
        let mut ranges: Vec<_> = GENERATION_KEYED
            .iter()
            .map(|&(name, ns)| (name, ns, ns + GENERATION_LIMIT - 1))
            .collect();
        ranges.push((
            "story operations",
            STORY_OPERATIONS,
            STORY_OPERATIONS + STORY_OPERATION_LIMIT - 1,
        ));
        ranges.push((
            "session credits",
            session_base(0),
            session_base(u64::MAX) | (2 * SESSION_SEQUENCE_LIMIT - 1),
        ));
        for (name, id) in [
            ("inventory initial", INVENTORY_INITIAL),
            ("inventory initial garage", INVENTORY_INITIAL_GARAGE),
            ("persistent initial", PERSISTENT_INITIAL),
            ("awards initial", AWARDS_INITIAL),
            ("challenges initial", CHALLENGES_INITIAL),
            ("fresh account initial", FRESH_ACCOUNT_INITIAL),
        ] {
            ranges.push((name, id, id));
        }
        ranges
    }

    #[test]
    fn every_namespace_is_distinct_and_their_ranges_never_overlap() {
        let ranges = ranges();
        for (i, a) in ranges.iter().enumerate() {
            assert!(a.1 <= a.2, "{} is a range", a.0);
            assert_ne!(a.1, 0, "{}: batch ID 0 is invalid", a.0);
            for b in &ranges[i + 1..] {
                assert!(
                    a.2 < b.1 || b.2 < a.1,
                    "{} {:#x}..={:#x} overlaps {} {:#x}..={:#x}",
                    a.0,
                    a.1,
                    a.2,
                    b.0,
                    b.1,
                    b.2
                );
            }
        }
        // A namespace never carries generation bits.
        for (name, ns) in GENERATION_KEYED {
            assert_eq!(ns & (GENERATION_LIMIT - 1), 0, "{name}");
        }
    }

    #[test]
    fn helpers_stay_inside_their_ranges() {
        assert_eq!(keyed(MESSAGES, 7), Some(MESSAGES | 7));
        assert_eq!(keyed(MESSAGES, GENERATION_LIMIT), None);
        assert_ne!(keyed(EVENT_SCREENSHOT, 4), keyed(MAP_POINTS, 4));
        assert_ne!(keyed(NARRATIVE_FOLD, 4), keyed(MESSAGES, 4));
        // Activities fill the gap between the narrative fold and the claims.
        assert_eq!(
            keyed(NARRATIVE_FOLD, GENERATION_LIMIT - 1).map(|id| id + 1),
            Some(ACTIVITIES)
        );
        assert_eq!(
            keyed(ACTIVITIES, GENERATION_LIMIT - 1).map(|id| id + 1),
            Some(CLAIM)
        );
        // Story values fill the gap between the corner fold and the
        // collectibles.
        assert_eq!(
            keyed(SPEEDWALL_CORNER_FOLD, GENERATION_LIMIT - 1).map(|id| id + 1),
            Some(STORY_VALUES)
        );
        assert_eq!(
            keyed(STORY_VALUES, GENERATION_LIMIT - 1).map(|id| id + 1),
            Some(COLLECTIBLES)
        );
        let base = session_base(1_793_229_486_171_947);
        assert!((SESSION_CREDITS..FRESH_ACCOUNT_INITIAL).contains(&base));
        assert_eq!(base & ((1 << 20) - 1), 0);
        let last = session_credit(base, SESSION_SEQUENCE_LIMIT - 1).unwrap();
        assert!(last < event_completion(base, 0).unwrap());
        assert_eq!(session_credit(base, SESSION_SEQUENCE_LIMIT), None);
        assert_eq!(event_completion(base, SESSION_SEQUENCE_LIMIT), None);
        assert!(
            event_completion(session_base(u64::MAX), SESSION_SEQUENCE_LIMIT - 1).unwrap()
                < FRESH_ACCOUNT_INITIAL
        );
    }
}
