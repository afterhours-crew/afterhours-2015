// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The phone content the server's start reads from the installation
//! (`cli.rs` `prepare`), assembled in one place so that a test can build
//! exactly what the start builds.
use super::{
    ACTIVE_INVITATIONS, CHAPTER_SELECTION, Content, REMINDERS, RESULT_MESSAGES, WON_FEEDBACK,
};
use std::collections::BTreeSet;

/// build01's power-objective invitation, one sender per car class.
pub const POWER_INVITATIONS: [&str; 3] = [
    "gameplay/progression/messages/build_01_obj02_pho_invite_basic_01",
    "gameplay/progression/messages/build_01_obj02_pho_invite_performance_01",
    "gameplay/progression/messages/build_01_obj02_pho_invite_heavy_01",
];

/// build01's result-objective invitation: the good, bad and autolog senders.
pub const RESULT_INVITATIONS: [&str; 3] = [
    "gameplay/progression/messages/build_01_obj04_pho_invite02_goodresult_02",
    "gameplay/progression/messages/build_01_obj04_pho_invite03_badresult_01",
    "gameplay/progression/messages/build_01_obj04_pho_invite03_autolog_recommended_03",
];

/// The unlock notification senders: the general unlock message, then one
/// per part family.
pub fn unlock_senders() -> BTreeSet<String> {
    ["gameplay/progression/messages/unlockmessage".to_owned()]
        .into_iter()
        .chain(
            [
                "bodykits",
                "brakediscs",
                "calipers",
                "frontbumpers",
                "frontcanards",
                "frontfenders",
                "headlights",
                "rearbumpers",
                "rearcanards",
                "rearfenders",
                "sideskirts",
                "taillights",
                "tirebombing",
                "trunklid",
                "wingmirror",
            ]
            .map(|name| format!("gameplay/progression/messages/unlockmessages/{name}")),
        )
        .collect()
}

/// The installed phone content as the server's start prepares it: the
/// managers' catalog and licensed messages, the direct invitations, build01's
/// power and result invitations, the unlock delivery, the chapter senders,
/// the reminders, the latched result messages and the won-result feedback
/// restrictors and the won-or-lost-and-REP forks with their delays. The
/// start adds the out-driving senders and the unrestored donor messages
/// later, with the content they need.
pub fn installed(
    index: &mut nfs_content::assets::AssetIndex,
) -> Result<Content, nfs_content::Error> {
    let names = |list: &[&str]| -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    };
    let mut invitations = index.active_objective_messages(&names(&ACTIVE_INVITATIONS))?;
    // build02: the already-powerful member of restrictor #122, sent on
    // `Obj01b Circuit Race`'s activation. Its latch (Bool #59) is set only by
    // the power comparisons, and those are the only completers of `Obj01a`
    // this server runs (the low-power path is held), so in owned play the
    // latch is set whenever the objective turns active.
    {
        use super::chapters::build02;
        let latched = index.power_latched_message(
            build02::POWER_LATCHED,
            build02::POWER_LATCHED_MEMBER,
            &build02::POWER_GATES.iter().copied().collect(),
        )?;
        invitations.push(nfs_content::messages::active::Invitation {
            objective: latched.objective,
            hash: latched.hash,
            manager: latched.manager,
        });
    }
    let power = index.power_objective_messages(POWER_INVITATIONS)?;
    let result = index.result_objective_messages(RESULT_INVITATIONS)?;
    let unlocks = index.unlock_delivery(&unlock_senders())?;
    let chapters = index.chapter_messages(&CHAPTER_SELECTION)?;
    let reminders = index.reminder_messages(&names(&REMINDERS))?;
    let latched = names(&RESULT_MESSAGES);
    let latches = if latched.is_empty() {
        Vec::new()
    } else {
        index.result_latch_messages(&latched)?
    };
    let won_feedback = WON_FEEDBACK
        .iter()
        .map(|(chapter, members, delay)| {
            let delays = index.objective_delays(chapter, &BTreeSet::from([*delay]))?;
            let [delay] = delays[..] else {
                return Err(nfs_content::Error::Content("won feedback delay".into()));
            };
            index.won_feedback_messages(*members, delay)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let result_forks = super::RESULT_FORKS
        .iter()
        .map(|(chapter, members, delay)| {
            let delays = index.objective_delays(chapter, &BTreeSet::from([*delay]))?;
            let [delay] = delays[..] else {
                return Err(nfs_content::Error::Content("result fork delay".into()));
            };
            index.result_fork_messages(*members, delay)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Content::prepare(index)?
        .with_active(invitations)?
        .with_power(vec![power])?
        .with_result(vec![result])?
        .with_unlocks(unlocks)?
        .with_chapters(chapters)?
        .with_reminders(reminders)?
        .with_result_latches(latches)?
        .with_won_feedback(won_feedback)?
        .with_result_forks(result_forks)
}
