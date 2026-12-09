// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Latched result messages (`nfs_content::messages::result_latch`): a
//! unique sender whose `SendMessage` is one Bool that a result reporter's
//! report, or the pass of one filter on that report, sets true. The latch
//! is set by the reported result itself, so the message is chosen where the
//! owned event reports its result (`events::reporting::queue_result_story`)
//! and leaves with that result's story calls: a single message rides the
//! objective's completion, as the result-filter feedback does. Official
//! (#409): `outlaw_02_obj05_msg_feedback_goodresult_highrep_01` arrives in
//! the winning result's row (long 473.395 s, row 24536);
//! `crew_01_obj05_pho_invite_retry_01` after a 5th place of 5 (MRO
//! 1,334.855 s) with no completion; `style_01_obj02_pho_feedback_01` (Manu
//! Easy 860.487 s) and `outlaw_02_obj02_msg_feedback_won_01` (MRO
//! 3,041.280 s) on a reported result.
//!
//! A result sets a latch when the event carries all of the reporter's
//! categories, the reporter is enabled in the committed state the result is
//! reported against, and the finishing position passes the latch's filter
//! (none: every reported result). A unique sender never sends twice: a
//! message the account already holds is not sent again. An event that ends
//! without a reported result (a bust inside it) reaches none of this.
use super::*;
use nfs_content::{messages::result_latch::Latched, progression::conditions::Fact};

/// The latches a reported result sets, in content order. `fact` answers the
/// reporters' conditions from committed state (None: not known, an error);
/// `held` whether the account already holds a latch's message.
pub(super) fn set_by<'a>(
    latches: &'a [Latched],
    categories: &BTreeSet<u32>,
    position: i32,
    mut fact: impl FnMut(Fact) -> Option<bool>,
    mut held: impl FnMut(&Latched) -> bool,
) -> Result<Vec<&'a Latched>, replication::Error> {
    let mut out = Vec::new();
    for latch in latches {
        if !latch.categories.is_subset(categories) || !latch.accepts(position) || held(latch) {
            continue;
        }
        if latch
            .enabled
            .evaluate(&mut fact)
            .map_err(|_| replication::Error::Shape)?
        {
            out.push(latch);
        }
    }
    Ok(out)
}

impl PlayerListener {
    /// The latched result messages a reported result of an event with
    /// `categories` and the one-based finishing `position` sends, as
    /// (message hash, manager serializer). A state that cannot be read
    /// sends nothing and is logged.
    pub(in crate::net::players) fn result_latch_messages(
        &self,
        progression: &crate::progression::Content,
        categories: &BTreeSet<u32>,
        position: i32,
        loaded: &crate::persistent::Loaded,
    ) -> Vec<(u32, usize)> {
        let Some(content) = &progression.messages else {
            return Vec::new();
        };
        let latches = &content.result_latches;
        if !latches.iter().any(|l| l.categories.is_subset(categories)) {
            return Vec::new();
        }
        let chosen = (|| {
            let facts = progression
                .condition_facts(
                    &latches.iter().flat_map(|l| l.enabled.facts()).collect(),
                    &nfs_content::progression::conditions::owners::StateOwners::default(),
                    loaded,
                )
                .map_err(|_| replication::Error::Shape)?;
            let mut stored = BTreeSet::new();
            for manager in [Manager::Normal, Manager::Underground] {
                for row in nfs_services::messages::rows(loaded.tables(), manager.table())
                    .map_err(|_| replication::Error::Shape)?
                {
                    stored.insert((manager, row.hash));
                }
            }
            set_by(
                latches,
                categories,
                position,
                |fact| facts.get(&fact).copied(),
                |latch| {
                    content
                        .manager(latch.manager)
                        .is_none_or(|manager| stored.contains(&(manager, latch.hash)))
                },
            )
        })();
        match chosen {
            Ok(chosen) => chosen
                .into_iter()
                .inspect(|latch| {
                    tracing::info!(
                        hash = latch.hash,
                        position,
                        filtered = latch.requirement.is_some(),
                        "result latch set; its message is queued"
                    );
                })
                .map(|latch| (latch.hash, latch.manager))
                .collect(),
            Err(error) => {
                tracing::warn!(
                    producer = "result latch",
                    reason = "committed state unavailable",
                    ?error,
                    "latched result messages not sent"
                );
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_content::progression::{
        conditions::Condition,
        results::{Compare, Requirement},
    };

    fn latch(hash: u32, category: u32, objective: u64, filter: Option<(Compare, i32)>) -> Latched {
        Latched {
            hash,
            manager: 3,
            categories: BTreeSet::from([category]),
            details: ("constructed".into(), 0),
            enabled: Condition::all(&[Fact::Active(objective)]).unwrap(),
            requirement: filter.map(|compare| Requirement {
                tag: crate::progression::results::POSITION_TAG.into(),
                any: vec![compare],
            }),
        }
    }
    fn hashes(chosen: Vec<&Latched>) -> Vec<u32> {
        chosen.into_iter().map(|l| l.hash).collect()
    }

    /// The four installed shapes: any reported result (style01 #122,
    /// outlaw02 #95), position == 1 (outlaw02 #97) and position >= 4
    /// (crew01 #87). Official: the good-result feedback with a win, the
    /// retry after a 5th place of 5.
    #[test]
    fn a_reported_result_sets_the_latches_its_position_passes() {
        let latches = [
            latch(10, 91, 7, None),
            latch(11, 91, 7, Some((Compare::Equal, 1))),
            latch(12, 91, 7, Some((Compare::GreaterOrEqual, 4))),
            latch(13, 92, 8, None),
        ];
        let event = BTreeSet::from([91, 500]);
        let active = |fact| match fact {
            Fact::Active(7) => Some(true),
            Fact::Active(8) => Some(true),
            _ => None,
        };
        let set = |position| hashes(set_by(&latches, &event, position, active, |_| false).unwrap());
        assert_eq!(set(1), [10, 11]);
        assert_eq!(set(2), [10]);
        assert_eq!(set(3), [10]);
        assert_eq!(set(4), [10, 12]);
        assert_eq!(set(5), [10, 12]);
        // Another event's result sets none of them.
        assert!(
            set_by(&latches, &BTreeSet::from([500]), 1, active, |_| false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_disabled_reporter_or_a_held_message_sends_nothing() {
        let latches = [
            latch(10, 91, 7, None),
            latch(12, 91, 7, Some((Compare::GreaterOrEqual, 4))),
        ];
        let event = BTreeSet::from([91]);
        // The reporter is not enabled: its objective is not active.
        let inactive = |fact| matches!(fact, Fact::Active(7)).then_some(false);
        assert!(
            set_by(&latches, &event, 5, inactive, |_| false)
                .unwrap()
                .is_empty()
        );
        // A unique sender never sends twice.
        let active = |fact| matches!(fact, Fact::Active(7)).then_some(true);
        assert_eq!(
            hashes(set_by(&latches, &event, 5, active, |l| l.hash == 12).unwrap()),
            [10]
        );
        // Unknown state is an error, not a closed reporter.
        assert!(set_by(&latches, &event, 5, |_| None, |_| false).is_err());
        // A latch that the result cannot set is not evaluated at all.
        assert!(
            set_by(&latches[1..], &event, 1, |_| None, |_| false)
                .unwrap()
                .is_empty()
        );
    }
}
