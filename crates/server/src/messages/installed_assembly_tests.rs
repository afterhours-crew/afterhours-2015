// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The phone content the server's start assembles ([`installed`], called by
//! `cli.rs` `prepare`) carries every installed message plan of its list.
//! Each plan is read again from the installation on its own and compared
//! with the assembled content, so dropping one link of the assembly (for
//! example `.with_won_feedback(..)`) fails here and names that link.
//! Gated on `AFTERHOURS_GAME_DIR`; without it the test prints "skipped" and
//! passes without asserting anything about the installation.
use super::*;
use nfs_content::{Options, assets::AssetIndex};
use std::{collections::BTreeSet, path::Path};

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn the_start_assembly_links_every_installed_message_plan() {
    let Some(dir) = nfs_content::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let content = installed(&mut index).unwrap();

    // Every plan of the list, read from the installation on its own.
    let base = Content::prepare(&mut index).unwrap();
    let mut active = index
        .active_objective_messages(&names(&ACTIVE_INVITATIONS))
        .unwrap();
    // build02's power-latched member of restrictor #122 (DRAFT STY-B02-002;
    // official Amy Medium flow 9 row 41291, flat 906), read on its own.
    let latched = index
        .power_latched_message(
            super::chapters::build02::POWER_LATCHED,
            super::chapters::build02::POWER_LATCHED_MEMBER,
            &super::chapters::build02::POWER_GATES
                .iter()
                .copied()
                .collect(),
        )
        .unwrap();
    assert_eq!(latched.power, 350);
    active.push(nfs_content::messages::active::Invitation {
        objective: latched.objective,
        hash: latched.hash,
        manager: latched.manager,
    });
    let power = index.power_objective_messages(POWER_INVITATIONS).unwrap();
    let result = index.result_objective_messages(RESULT_INVITATIONS).unwrap();
    let unlocks = index.unlock_delivery(&unlock_senders()).unwrap();
    let chapters = index.chapter_messages(&CHAPTER_SELECTION).unwrap();
    let reminders = index.reminder_messages(&names(&REMINDERS)).unwrap();
    assert!(
        !RESULT_MESSAGES.is_empty(),
        "the list names latched results"
    );
    let latches = index
        .result_latch_messages(&names(&RESULT_MESSAGES))
        .unwrap();
    assert!(!WON_FEEDBACK.is_empty(), "the list names won feedback");
    let won_feedback: Vec<_> = WON_FEEDBACK
        .iter()
        .map(|(chapter, members, delay)| {
            let [delay] = index
                .objective_delays(chapter, &BTreeSet::from([*delay]))
                .unwrap()[..]
            else {
                panic!("one won feedback delay in {chapter}")
            };
            index.won_feedback_messages(*members, delay).unwrap()
        })
        .collect();

    // The plans the list names are not empty, so an unlinked plan (left at
    // `Content::prepare`'s empty value) differs from its expected value.
    assert!(!active.is_empty());
    assert!(!chapters.gated.is_empty() && !chapters.thresholds.is_empty());
    assert!(!reminders.is_empty());
    assert!(!latches.is_empty());
    assert!(won_feedback.iter().all(|plan| !plan.won.is_empty()));

    // Compare every link and report every one that differs.
    let mut unlinked = Vec::new();
    let mut check = |link: &str, same: bool| {
        if !same {
            unlinked.push(link.to_owned());
        }
    };
    check("Content::prepare catalog", content.catalog == base.catalog);
    check(
        "Content::prepare managers",
        content.managers == base.managers,
    );
    check(
        "Content::prepare licensed",
        content.licensed == base.licensed,
    );
    check("with_active", content.active == active);
    check("with_power", content.power == vec![power]);
    check("with_result", content.result == vec![result]);
    check("with_unlocks", content.unlocks == Some(unlocks));
    check("with_chapters", content.chapters == chapters);
    check("with_reminders", content.reminders == reminders);
    check("with_result_latches", content.result_latches == latches);
    check("with_won_feedback", content.won_feedback == won_feedback);
    // The start adds these later, with content the phone list does not hold.
    check("no out-driving senders yet", content.out_driving.is_empty());
    check("no unrestored messages yet", content.unrestored.is_empty());
    assert!(
        unlinked.is_empty(),
        "assembled content differs from the installed plans: {unlinked:?}"
    );
}
