// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Parts-inbox claims on the Items channel (operation 0x20, E1130).
use super::*;
use nfs_services::claim;
use nfs_world::items::{ClaimReply, ClaimRequest};

impl Profile {
    pub(super) async fn answer_claim(
        &self,
        bytes: Vec<u8>,
        now: Timestamp,
    ) -> Result<Option<LoadedReply>, Error> {
        let service = self.service.clone();
        let account = self.account;
        timeout(JOB_TIMEOUT, async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| Error::Worker)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let request =
                    ClaimRequest::decode(&bytes).map_err(|e| Error::Inventory(e.into()))?;
                let (snapshot, claimed, kind) = match claim::claim(
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    &request,
                    now,
                ) {
                    Ok(changed) => (changed.snapshot, Some(changed.items), ReplyKind::Claim),
                    Err(claim::Error::Rejected(reason)) => {
                        info!(?reason, "claim rejected without mutation");
                        (
                            service
                                .repository
                                .snapshot(account)
                                .map_err(|e| Error::Inventory(e.into()))?,
                            None,
                            ReplyKind::Rejected,
                        )
                    }
                    Err(claim::Error::Storage(error)) => {
                        return Err(Error::Inventory(error.into()));
                    }
                    Err(claim::Error::Inventory(error)) => return Err(Error::Inventory(error)),
                };
                let items = inventory::collection(&snapshot, service.catalog.bindings())
                    .map_err(Error::Inventory)?;
                let persistent = service
                    .persistent
                    .as_ref()
                    .map(|tables| {
                        tables
                            .view(&snapshot)
                            .map(Arc::new)
                            .map_err(|e| Error::Inventory(e.into()))
                    })
                    .transpose()?;
                let bytes = ClaimReply {
                    sequence: request.sequence,
                    claimed,
                }
                .encode(service.catalog.bindings())
                .map_err(|e| Error::Inventory(e.into()))?;
                Ok(Some(LoadedReply {
                    reply: inventory::Reply {
                        generation: snapshot.generation,
                        bytes,
                        persistent,
                        garage: snapshot
                            .garage
                            .ok_or(Error::Worker)?
                            .0
                            .map(|id| id.map(nfs_storage::ItemId::get)),
                    },
                    items: Arc::new(items),
                    kind,
                    previous: None,
                }))
            })
            .await
            .map_err(|_| Error::Worker)?
        })
        .await
        .map_err(|_| Error::Deadline)?
    }
}
