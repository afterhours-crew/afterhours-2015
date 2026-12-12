// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::{Action, Request};
use crate::{messages::Manager, persistent::Loaded};
use nfs_diagnostics::{Diagnostic, Severity};
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::net) enum PhoneStage {
    Eligible,
    Queued,
    Persisted,
    Failed,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Stored {
    Missing,
    Unread,
    Read,
    Unavailable,
}

#[derive(Serialize)]
struct Phone {
    participant: u16,
    connection: Option<u32>,
    stage: PhoneStage,
    objective: Option<u64>,
    table: &'static str,
    message_hash: u32,
    requested_read: Option<bool>,
    stored_after: Option<Stored>,
}
impl Diagnostic for Phone {
    const NAME: &'static str = "story.phone";

    fn severity(&self) -> Severity {
        match self.stage {
            PhoneStage::Failed => Severity::Warn,
            _ => Severity::Info,
        }
    }
}

impl Request {
    /// Record the selected static phone work at a transition. A conditional
    /// offer can complete with its row absent because another tier won.
    pub(in crate::net) fn trace_phone(
        &self,
        stage: PhoneStage,
        connection: Option<u32>,
        loaded: Option<&Loaded>,
    ) {
        let emit = |manager: Manager, hash, objective, requested_read| {
            let table = manager.table();
            let stored_after =
                loaded.map(
                    |loaded| match nfs_services::messages::rows(loaded.tables(), table) {
                        Ok(rows) => match rows.iter().find(|row| row.hash == hash) {
                            None => Stored::Missing,
                            Some(row) if row.read => Stored::Read,
                            Some(_) => Stored::Unread,
                        },
                        Err(_) => Stored::Unavailable,
                    },
                );
            Phone {
                participant: self.participant,
                connection,
                stage,
                objective,
                table,
                message_hash: hash,
                requested_read,
                stored_after,
            }
            .emit();
        };
        match &self.action {
            Action::Message { hash, manager } => emit(*manager, *hash, None, None),
            Action::MessageRead {
                hash,
                manager,
                read,
            } => emit(*manager, *hash, None, Some(*read)),
            Action::CompleteWithFeedback {
                objective,
                hash,
                manager,
            }
            | Action::ConditionalMessage {
                objective,
                hash,
                manager,
            } => emit(*manager, *hash, Some(*objective), None),
            Action::CompleteAndInvite { invitations, .. } => {
                for invite in invitations {
                    emit(invite.manager, invite.hash, Some(invite.objective), None);
                }
            }
            _ => {}
        }
    }
}
