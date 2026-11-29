// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Event, Host, Output, Stage, application};
use crate::{
    bits::BitWriter,
    files::{
        Completed, Record,
        sender::{Error, Policy, Sender},
    },
};
use application::delivery::{Status, Ticket};

/// How long a file queued with [`Host::queue_file_after_calls`] waits for its
/// calls before it starts anyway. Local policy, not a native value: far below
/// the transfer deadline, so a blocked notification flush cannot stall a file.
pub const FILE_ORDER_WAIT_MS: u64 = 5_000;

/// Why a file's Start stopped waiting for the calls queued ahead of it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileRelease {
    /// The calls were not published within [`FILE_ORDER_WAIT_MS`].
    Deadline,
    /// The session is not in the state that publishes notifications.
    NotPublishing,
}

/// An ordering point: the Start record follows the frames that publish the
/// notification with ordinal `calls` (`Host::rpc_sent`) and the entry with
/// ordinal `entries` (`Host::replication_sent`), whose calls ride with its
/// section and are not counted as notifications.
#[derive(Clone, Copy)]
struct AfterCalls {
    calls: usize,
    entries: usize,
    queued_ms: u64,
}

pub(super) struct Outgoing {
    sender: Sender<Ticket>,
    pub receipt: Option<Ticket>,
    after_calls: Option<AfterCalls>,
}

impl Host {
    pub fn queue_file(&mut self, handler: u8, data: &Completed, now: u64) -> Result<(), Error> {
        self.queue_file_at(handler, data, now, None)
    }

    /// Queue a file whose Start record must follow every notification queued
    /// in this session up to this point. The Start leaves in the poll that
    /// publishes the last of them, as the host frame directly after that
    /// frame, ahead of the time-sync, movement and acknowledgement frames; a
    /// file queued with [`Host::queue_file`] keeps its place ahead of the
    /// notification flush. The wait is bounded by [`FILE_ORDER_WAIT_MS`] on
    /// the caller's clock and ends at once when the session cannot publish
    /// notifications; both report [`Event::FileStartReleased`].
    pub fn queue_file_after_calls(
        &mut self,
        handler: u8,
        data: &Completed,
        now: u64,
    ) -> Result<(), Error> {
        let calls = self.rpc_sent + self.rpc_queue.len();
        let entries = self
            .replication_queue
            .iter()
            .rposition(|(_, _, before, _)| !before.is_empty())
            .map_or(0, |last| self.replication_sent + last + 1);
        let marker =
            (calls > self.rpc_sent || entries > self.replication_sent).then_some(AfterCalls {
                calls,
                entries,
                queued_ms: now,
            });
        self.queue_file_at(handler, data, now, marker)
    }

    fn queue_file_at(
        &mut self,
        handler: u8,
        data: &Completed,
        now: u64,
        after_calls: Option<AfterCalls>,
    ) -> Result<(), Error> {
        let index = handler
            .checked_sub(4)
            .filter(|i| *i < 2)
            .ok_or(Error::Bound)? as usize;
        if !matches!(&self.stage, Stage::Running { application, .. }
            if application.phase_name() == application::PhaseName::Sequenced)
            || self.files[index].is_some()
        {
            return Err(Error::State);
        }
        if data.name.len() > crate::files::MAX_NAME || data.bytes.len() > crate::files::MAX_BYTES {
            return Err(Error::Bound);
        }
        self.files[index] = Some(Outgoing {
            sender: Sender::new(data.clone(), Policy::default(), now)?,
            receipt: None,
            after_calls,
        });
        Ok(())
    }

    pub fn cancel_file(&mut self, handler: u8) -> bool {
        let Some(index) = handler.checked_sub(4).filter(|i| *i < 2) else {
            return false;
        };
        let Some(file) = self.files[index as usize].take() else {
            return false;
        };
        if let Stage::Running { application, .. } = &mut self.stage
            && let Some(ticket) = file.receipt
        {
            application.release_delivery(ticket);
        }
        true
    }

    /// The files whose Start still waits for calls queued ahead of it. A
    /// file whose calls are published, whose wait ran out or whose session
    /// cannot publish notifications (`publishing` false) is released here.
    pub(super) fn held_files(
        files: &mut [Option<Outgoing>; 2],
        (rpc_sent, replication_sent): (usize, usize),
        publishing: bool,
        now: u64,
        out: &mut Output,
    ) -> [bool; 2] {
        let mut held = [false; 2];
        for (index, slot) in files.iter_mut().enumerate() {
            let Some(file) = slot else { continue };
            let Some(marker) = file.after_calls else {
                continue;
            };
            let waited_ms = now.saturating_sub(marker.queued_ms);
            let reason = if marker.calls <= rpc_sent && marker.entries <= replication_sent {
                None
            } else if !publishing {
                Some(FileRelease::NotPublishing)
            } else if waited_ms >= FILE_ORDER_WAIT_MS {
                Some(FileRelease::Deadline)
            } else {
                held[index] = true;
                continue;
            };
            file.after_calls = None;
            if let Some(reason) = reason {
                out.events.push(Event::FileStartReleased {
                    handler: index as u8 + 4,
                    waited_ms,
                    unsent_calls: marker.calls.saturating_sub(rpc_sent),
                    reason,
                });
            }
        }
        held
    }

    /// Offer the next record of each file selected in `offer`.
    pub(super) fn poll_files(
        files: &mut [Option<Outgoing>; 2],
        offer: [bool; 2],
        application: &mut application::Application,
        link: &mut crate::link::Link,
        now: u64,
        out: &mut Output,
    ) {
        for (index, slot) in files.iter_mut().enumerate() {
            if !offer[index] {
                continue;
            }
            let Some(file) = slot else { continue };
            let handler = index as u8 + 4;
            let result = (|| -> Result<(), Error> {
                if let Some(ticket) = file.receipt {
                    match application.delivery_status(ticket) {
                        Some(Status::Pending) => {}
                        Some(status) => {
                            application.release_delivery(ticket);
                            file.receipt = None;
                            file.sender
                                .acknowledge(ticket, status == Status::Accepted, now)?;
                        }
                        None => return Err(Error::State),
                    }
                }
                let Some(record) = file.sender.offer(now)? else {
                    return Ok(());
                };
                let body = record
                    .encode(file.sender.size())
                    .map_err(|_| Error::Bound)?;
                let mut bits = BitWriter::new();
                bits.put(1 << handler, 6).put_span(body.span()).align();
                if bits.len() > application::OUTBOUND_FRAME_BITS {
                    return Err(Error::Bound);
                }
                let (ticket, bodies) = match application
                    .send_tracked_frame(bits.span(), super::DEFAULT_FRAGMENT_BITS)
                {
                    Ok(sent) => sent,
                    Err(application::Error::Window) => return Ok(()),
                    Err(error) => {
                        out.events.push(Event::ApplicationError(error));
                        return Err(Error::State);
                    }
                };
                if let Err(error) = file.sender.sent(&record, ticket, now) {
                    application.release_delivery(ticket);
                    return Err(error);
                }
                if let Some(old) = file.receipt.replace(ticket) {
                    application.release_delivery(old);
                }
                for body in bodies {
                    match link.send_application(&body, now) {
                        Ok(wire) => out.send.push(wire),
                        Err(error) => out.events.push(Event::Link(error)),
                    }
                }
                let kind = match record {
                    Record::Start { .. } => 1,
                    Record::Blocks { .. } => 2,
                    Record::Finish => 3,
                };
                out.events.push(Event::FileRecord { handler, kind });
                Ok(())
            })();
            if let Err(error) = result {
                if let Some(ticket) = file.receipt.take() {
                    application.release_delivery(ticket);
                }
                *slot = None;
                out.events.push(Event::FileError { handler, error });
            } else if file.sender.done() {
                *slot = None;
                out.events.push(Event::FileComplete { handler });
            }
        }
    }
}
