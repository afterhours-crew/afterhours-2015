// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The story lists, one file per mission chapter. Each chapter file holds
//! that chapter's entries of every list the startup reads (`cli.rs`): the
//! delay objectives the session runs, the held and gated ones, the messages
//! each sender kind sends (invitations, reminders, conditional senders,
//! latched result messages) and the story events it prepares. `messages.rs`
//! and `event_logic/request.rs` join the chapters, in the order of [`ALL`],
//! into the lists their callers read; inside one chapter the order is the
//! order written in its file.
//!
//! To add an entry, edit the one chapter file. To add a chapter, add its
//! file, its `mod` line and its line in [`ALL`]; a new chapter goes at the
//! end unless its entries must precede another chapter's in a joined list.
pub mod build01;
pub mod build02;
pub mod build03;
pub mod build04;
pub mod carstorage01;
pub mod crew01;
pub mod dragrace01;
pub mod eddie01;
pub mod hotrods01;
pub mod outlaw01;
pub mod outlaw02;
pub mod speed01;
pub mod speedlists01;
pub mod style01;

/// One mission chapter's entries. Every list may be empty.
#[derive(Clone, Copy, Debug)]
pub struct Chapter {
    /// The lower-case chapter asset (`gameplay/progression/missionchapters/..`).
    pub name: &'static str,
    /// Delay objectives the session runs (`messages::STORY_DELAYS`), by
    /// stable id.
    pub delays: &'static [u64],
    /// Delay objectives compiled and checked against the installation but
    /// not run (`messages::HELD_STORY_DELAYS`).
    pub held_delays: &'static [u64],
    /// Objective timers behind a gate another objective's completion opens
    /// (`messages::GATED_DELAYS`).
    pub gated_delays: &'static [u64],
    /// Unique invitations sent by an objective's `IsActive`, directly or as
    /// the NotRecommended member of a `messagefork_recommended` pair
    /// (`messages::ACTIVE_INVITATIONS`).
    pub invitations: &'static [&'static str],
    /// Gated reminders, `missionprefabs/reminderswitchgated`
    /// (`messages::REMINDERS`).
    pub reminders: &'static [&'static str],
    /// Out-driving invitations, `missionprefabs/isoutdrivingmessagesender`
    /// (`messages::OUT_DRIVING`).
    pub out_driving: &'static [&'static str],
    /// The conditional senders of `messages::CHAPTER_SELECTION`: objective
    /// gates, REP threshold forks (below, at or above), count gates,
    /// restrictor pairs and counter forks (below, at or above).
    pub gated_messages: &'static [&'static str],
    pub thresholds: &'static [[&'static str; 2]],
    pub counts: &'static [&'static str],
    pub restricted: &'static [[&'static str; 2]],
    pub counters: &'static [[&'static str; 2]],
    /// Latched result messages: a unique sender behind one Bool that the
    /// event's reported result, or one filter's pass on it, sets
    /// (`messages::RESULT_MESSAGES`).
    pub result_messages: &'static [&'static str],
    /// Prepared story events with the objective each one's result reports to
    /// (`event_logic::request::OPENING_STORY_EVENTS`).
    pub story_events: &'static [(&'static str, u64)],
    /// Won-result feedback restrictors (`messages::WON_FEEDBACK`): the
    /// chapter, the restrictor's four members (won below the REP threshold,
    /// won at or above it, then the two others) and the delay objective the
    /// session runs only once a member is stored.
    pub won_feedback: &'static [(&'static str, [&'static str; 4], u64)],
}
impl Chapter {
    /// A chapter with no entries: the base of every chapter file.
    pub const fn named(name: &'static str) -> Self {
        Self {
            name,
            delays: &[],
            held_delays: &[],
            gated_delays: &[],
            invitations: &[],
            reminders: &[],
            out_driving: &[],
            gated_messages: &[],
            thresholds: &[],
            counts: &[],
            restricted: &[],
            counters: &[],
            result_messages: &[],
            story_events: &[],
            won_feedback: &[],
        }
    }
}

/// Every chapter, in the order the joined lists keep.
pub const ALL: &[Chapter] = &[
    build01::CHAPTER,
    carstorage01::CHAPTER,
    speed01::CHAPTER,
    hotrods01::CHAPTER,
    speedlists01::CHAPTER,
    style01::CHAPTER,
    crew01::CHAPTER,
    outlaw01::CHAPTER,
    outlaw02::CHAPTER,
    build02::CHAPTER,
    dragrace01::CHAPTER,
    eddie01::CHAPTER,
    build03::CHAPTER,
    build04::CHAPTER,
];

/// The number of entries of one [`Chapter`] list over [`ALL`].
macro_rules! count {
    ($field:ident) => {{
        let all = $crate::messages::chapters::ALL;
        let mut n = 0;
        let mut i = 0;
        while i < all.len() {
            n += all[i].$field.len();
            i += 1;
        }
        n
    }};
}
/// One [`Chapter`] list joined over [`ALL`] into an array of
/// `count!(field)` entries; `fill` is any value of the entry type.
macro_rules! join {
    ($field:ident, $fill:expr) => {{
        let all = $crate::messages::chapters::ALL;
        let mut out = [$fill; $crate::messages::chapters::count!($field)];
        let (mut k, mut i) = (0, 0);
        while i < all.len() {
            let part = all[i].$field;
            let mut j = 0;
            while j < part.len() {
                out[k] = part[j];
                k += 1;
                j += 1;
            }
            i += 1;
        }
        out
    }};
}
/// The number of chapters whose delay list `field` is not empty.
macro_rules! count_chapters {
    ($field:ident) => {{
        let all = $crate::messages::chapters::ALL;
        let mut n = 0;
        let mut i = 0;
        while i < all.len() {
            if !all[i].$field.is_empty() {
                n += 1;
            }
            i += 1;
        }
        n
    }};
}
/// `(chapter, its delay list)` for every chapter whose delay list `field`
/// is not empty, in the order of [`ALL`].
macro_rules! join_chapters {
    ($field:ident) => {{
        let all = $crate::messages::chapters::ALL;
        let empty: (&str, &[u64]) = ("", &[]);
        let mut out = [empty; $crate::messages::chapters::count_chapters!($field)];
        let (mut k, mut i) = (0, 0);
        while i < all.len() {
            if !all[i].$field.is_empty() {
                out[k] = (all[i].name, all[i].$field);
                k += 1;
            }
            i += 1;
        }
        out
    }};
}
pub(crate) use {count, count_chapters, join, join_chapters};
