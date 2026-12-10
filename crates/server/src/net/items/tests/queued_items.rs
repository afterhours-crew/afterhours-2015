// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Test access to a connection's Items notification queue for the session
//! tests outside this module (`players/events/tests/installed/
//! thread_past_items.rs`): an earlier credit's notifications are queued
//! and go out one file at a time; a story commit is handed to the
//! connection as its account worker returns one.
use crate::net::items::{Exchanges, story};
use nfs_world::files::Completed;

impl Exchanges {
    /// Queue `count` constructed Items notifications, as a credit's
    /// (`publish_award`), the first one on the request handler.
    pub(in crate::net) fn queue_items_for_test(&mut self, count: u8) {
        self.notifications.extend((0..count).map(|n| Completed {
            name: b"Items".to_vec(),
            bytes: vec![n],
        }));
        self.promote();
    }
    /// The Items file on the request handler went out (its FileComplete
    /// accepted) and the next queued one takes the handler.
    pub(in crate::net) fn send_item_for_test(&mut self) {
        assert!(self.pending[0].take().is_some(), "an Items file to send");
        self.started[0] = None;
        self.promote();
    }
    /// Items notifications not yet sent: queued or on the request handler.
    pub(in crate::net) fn unsent_items_for_test(&self) -> usize {
        self.notifications.len() + self.pending.iter().flatten().count()
    }
    /// Hand the connection a story commit as its account worker returns
    /// one (`completed` takes it next).
    pub(in crate::net) fn deliver_story_for_test(
        &mut self,
        request: story::Request,
        committed: story::Committed,
    ) {
        self.story.spawn(async move { (request, Ok(committed)) });
    }
    /// A committed story request is held, not yet announced.
    pub(in crate::net) fn story_held_for_test(&self) -> bool {
        self.story_delivery.is_some()
    }
}
