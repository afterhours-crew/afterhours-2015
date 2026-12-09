// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Outlaw 02 tail (#409, lane outlaw2), resolved from the installation
//! as the server selects it: the two latched result messages, the two
//! reminders, and the hold at the chapter end. Gated on
//! `AFTERHOURS_GAME_DIR`; without it each test returns without asserting.
use super::*;
use nfs_content::{
    Options,
    assets::AssetIndex,
    progression::{conditions::Fact, results::Compare},
};
use std::{collections::BTreeSet, path::Path, time::Duration};

/// outlaw02 `EVENT: Obj02 Time trial` and `EVENT: Obj05 Drift trial`.
const OBJ02_TIME_TRIAL: u64 = 2_357_013_514_779_745_870;
const OBJ05_DRIFT_TRIAL: u64 = 2_866_680_567_972_885_865;
/// HashIds of the installed messages (flat catalog).
const OBJ02_INVITE: u32 = 510_938_056;
const OBJ05_INVITE: u32 = 1_983_160_939;
const OBJ02_FEEDBACK_WON: u32 = 294_495_804;
const OBJ05_FEEDBACK_GOOD: u32 = 652_227_434;
const OBJ02_REMINDER: u32 = 597_229_227;
const OBJ05_REMINDER: u32 = 441_182_600;

fn index() -> Option<AssetIndex> {
    let dir = nfs_content::installed_fixture::game_dir()?;
    Some(AssetIndex::open(Path::new(&dir), &Options::default()).unwrap())
}

/// The two latched result messages outlaw02 lists: #95 on the time trial's
/// reporter, any reported result (official mro-easy 3,041.280 s, flat 749),
/// and #97 on filter #75 `position == 1` of the drift trial (official
/// outlaw-medium-long 473.395 s, row 24536, flat 670). Each carries its
/// event's result-rule categories and is enabled only with its objective
/// active and an invitation of it read.
#[test]
fn outlaw02_latched_result_messages_resolve_on_their_events() {
    let Some(mut index) = index() else {
        return;
    };
    let rules = index
        .objective_results(&BTreeSet::from([OBJ02_TIME_TRIAL, OBJ05_DRIFT_TRIAL]))
        .unwrap();
    let categories = |objective: u64| {
        rules
            .iter()
            .find(|r| r.objective == objective)
            .unwrap()
            .categories
            .clone()
    };
    let latches = index
        .result_latch_messages(
            &chapters::outlaw02::CHAPTER
                .result_messages
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
        .unwrap();
    let mut got: Vec<_> = latches
        .iter()
        .map(|l| {
            (
                l.hash,
                l.categories.clone(),
                l.requirement.as_ref().map(|r| r.any.clone()),
            )
        })
        .collect();
    got.sort_by_key(|g| g.0);
    let mut expected = vec![
        (OBJ02_FEEDBACK_WON, categories(OBJ02_TIME_TRIAL), None),
        (
            OBJ05_FEEDBACK_GOOD,
            categories(OBJ05_DRIFT_TRIAL),
            Some(vec![(Compare::Equal, 1)]),
        ),
    ];
    expected.sort_by_key(|e| e.0);
    assert_eq!(got, expected);
    for latch in &latches {
        let (objective, invitations) = if latch.hash == OBJ02_FEEDBACK_WON {
            (OBJ02_TIME_TRIAL, 2)
        } else {
            (OBJ05_DRIFT_TRIAL, 1)
        };
        let facts: Vec<_> = latch.enabled.facts().collect();
        assert!(facts.contains(&&Fact::Active(objective)), "{facts:?}");
        let read: Vec<u32> = facts
            .iter()
            .filter_map(|f| match f {
                Fact::MessageRead { hash, .. } => Some(*hash),
                _ => None,
            })
            .collect();
        assert_eq!(read.len(), invitations, "{facts:?}");
        assert!(
            read.contains(&if objective == OBJ02_TIME_TRIAL {
                OBJ02_INVITE
            } else {
                OBJ05_INVITE
            }),
            "{facts:?}"
        );
    }
    let content = Content::prepare(&mut index)
        .unwrap()
        .with_result_latches(latches)
        .unwrap();
    for hash in [OBJ02_FEEDBACK_WON, OBJ05_FEEDBACK_GOOD] {
        assert!(content.catalog.by_hash(hash).unwrap().persisted, "{hash}");
    }
}

/// outlaw02's two reminders that the gated-reminder reader takes: the time
/// trial's and the drift trial's, each open only with its objective active
/// and an invitation of it read, RandomFloat(1200, 1800), cancelled inside
/// its own event (its result rule's categories).
#[test]
fn outlaw02_event_reminders_resolve_on_their_objectives() {
    let Some(mut index) = index() else {
        return;
    };
    let reminders = index
        .reminder_messages(
            &chapters::outlaw02::CHAPTER
                .reminders
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        )
        .unwrap();
    let mut got: Vec<_> = reminders
        .iter()
        .map(|r| (r.hash, r.objective, (r.min, r.max)))
        .collect();
    got.sort_unstable_by_key(|g| g.0);
    assert_eq!(
        got,
        [
            (OBJ05_REMINDER, OBJ05_DRIFT_TRIAL, (1200., 1800.)),
            (OBJ02_REMINDER, OBJ02_TIME_TRIAL, (1200., 1800.)),
        ]
    );
    for reminder in &reminders {
        let rules = index
            .objective_results(&BTreeSet::from([reminder.objective]))
            .unwrap();
        let [rule] = rules.as_slice() else {
            panic!("one result rule")
        };
        assert_eq!(reminder.categories, rule.categories);
        let open = |active: bool, read: bool| {
            reminder
                .gate
                .evaluate(|f| {
                    Some(match f {
                        Fact::Active(_) => active,
                        Fact::MessageRead { .. } => read,
                        _ => false,
                    })
                })
                .unwrap()
        };
        assert!(open(true, true) && !open(true, false) && !open(false, true));
    }
}

/// The three other Outlaw reminders are not listed: the reader refuses
/// each, because their objectives complete on a pursuit result, not on an
/// event's (no result rule links their referer). They wait for a reader of
/// that kind.
#[test]
fn the_outlaw_pursuit_reminders_are_refused_by_the_event_reminder_reader() {
    let Some(mut index) = index() else {
        return;
    };
    for name in [
        "outlaw_01_obj02_msg_reminder_01",
        "outlaw_01_obj03_pho_reminder_01",
        "outlaw_02_obj01_msg_reminder_01",
    ] {
        let name = format!("gameplay/progression/messages/{name}");
        assert!(
            index
                .reminder_messages(&BTreeSet::from([name.clone()]))
                .is_err(),
            "{name}"
        );
        assert!(!REMINDERS.contains(&name.as_str()), "{name}");
    }
}

/// The hold at the chapter end: outlaw03's first delay, `Obj01 Delay`
/// (120 s; official outlaw-medium-long telemetry: completed at 783 s, id
/// 0x204e36687b7a8d4b, its invitation `outlaw_03_obj01_msg_invite_01` at
/// 783.597 s, 120 s after the OutlawFMV02 outro at 663.694 s), is in no
/// list the session runs, so nothing past OutlawFMV02 is offered.
#[test]
fn the_first_outlaw03_delay_is_held_at_the_outlaw02_chapter_end() {
    const OUTLAW03_OBJ01_DELAY: u64 = 2_327_857_879_773_252_939;
    let Some(mut index) = index() else {
        return;
    };
    let delays = index
        .objective_delays(
            "gameplay/progression/missionchapters/outlaw03",
            &BTreeSet::from([OUTLAW03_OBJ01_DELAY]),
        )
        .unwrap();
    let [delay] = delays.as_slice() else {
        panic!("one delay: {delays:?}")
    };
    assert_eq!(delay.duration, Duration::from_secs(120));
    assert!(
        STORY_DELAYS
            .iter()
            .chain(HELD_STORY_DELAYS.iter())
            .all(|(chapter, ids)| !chapter.contains("outlaw03")
                && !ids.contains(&OUTLAW03_OBJ01_DELAY))
    );
    assert!(!GATED_DELAYS.contains(&OUTLAW03_OBJ01_DELAY));
}

/// The HashIds the story cases of this tail name (`story-cases.json`), read
/// from the installed flat catalog with their flat indexes (the official
/// rows' flat: 571, 670, 749 and 57 as cited above).
#[test]
fn the_outlaw02_tail_message_hashes_name_the_installed_messages() {
    let Some(mut index) = index() else {
        return;
    };
    let catalog = index.message_catalog().unwrap();
    for (hash, name, flat) in [
        (OBJ05_INVITE, "outlaw_02_obj05_msg_invite_01", 571),
        (
            OBJ05_FEEDBACK_GOOD,
            "outlaw_02_obj05_msg_feedback_goodresult_highrep_01",
            670,
        ),
        (
            OBJ02_FEEDBACK_WON,
            "outlaw_02_obj02_msg_feedback_won_01",
            749,
        ),
        (OBJ05_REMINDER, "outlaw_02_obj05_msg_reminder_01", 57),
        (OBJ02_REMINDER, "outlaw_02_obj02_msg_reminder_01", 0),
        (1_464_684_972, "outlaw_02_pho_invitefmv_01", 0),
        (
            1_313_133_829,
            "outlaw_01_obj01_msg_feedback_escaped_01",
            448,
        ),
        (959_378_729, "outlaw_01_obj02_msg_invite_01", 393),
        (350_274_534, "outlaw_01_obj02_msg_feedback", 825),
        (337_220_297, "outlaw_01_obj03_msg_invite_01", 135),
    ] {
        let message = catalog.by_hash(hash).unwrap();
        assert_eq!(
            message.name,
            format!("gameplay/progression/messages/{name}"),
            "{hash}"
        );
        if flat != 0 {
            assert_eq!(message.flat, flat, "{name}");
        }
    }
}
