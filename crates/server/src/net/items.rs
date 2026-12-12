// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::players::{
    AwardRequest, Credited, EquipmentRequest, GarageOperation, GarageRequest, PlayerListener,
};
mod claim;
pub(super) mod distance;
mod garage;
pub(super) mod story;
use crate::inventory;
use nfs_storage::{AccountId, InventoryRepository, Timestamp};
use nfs_world::{
    files::Completed,
    items::InventoryCatalog,
    session::{Event, Host},
};
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::{sync::Semaphore, task::JoinSet, time::timeout};
use tracing::{info, warn};

const WORKERS: usize = 4;
/// An account job slower than this is logged, not abandoned. Its blocking
/// write cannot be cancelled: reporting a failure while it may still commit
/// ended the session over a write that landed (story persistence Deadline
/// under CPU and disk contention, 2026-11-03).
const SLOW_JOB: Duration = Duration::from_secs(5);
/// A job still unfinished after this ends its session (stuck storage). The
/// worker semaphore keeps the backpressure: later jobs wait for a permit.
const JOB_CEILING: Duration = Duration::from_secs(120);

/// The job outlived [`JOB_CEILING`].
#[derive(Debug)]
struct Ceiling;

/// Wait for an account job, warning once it is slower than [`SLOW_JOB`].
async fn patient<F: std::future::Future>(job: F) -> Result<F::Output, Ceiling> {
    patient_within(job, SLOW_JOB, JOB_CEILING).await
}
async fn patient_within<F: std::future::Future>(
    job: F,
    slow: Duration,
    ceiling: Duration,
) -> Result<F::Output, Ceiling> {
    let mut job = std::pin::pin!(job);
    if let Ok(output) = timeout(slow, &mut job).await {
        return Ok(output);
    }
    warn!(
        slow_ms = slow.as_millis() as u64,
        "slow account job; waiting for its commit"
    );
    timeout(ceiling.saturating_sub(slow), job)
        .await
        .map_err(|_| Ceiling)
}
/// The transfer of one Items reply, from its queueing to the client's
/// completion. The account job before it has its own bound, [`JOB_CEILING`]:
/// one clock for both let a 60-second exchange end a slow job's session
/// before the job's own ceiling, with the write still free to commit.
const EXCHANGE_MS: u64 = 60_000;
/// Separate notifications per kind and credit; more changes share them.
const MAX_SEPARATE: usize = 16;

/// Notifications for what a committed credit changed, in the official order:
/// every new record in its own change notification (one per part a level-up
/// unlocked, E926) and every changed root (the category unlock controller)
/// in its own update notification, the first new record before the changed
/// roots and the others after them (E1026 flow 9 levels 3 and 5: item,
/// controller, item at 260.196/260.792/261.393 s and 1,021.506 s; one-item
/// levels item, controller). Also returns the changed roots no notification
/// describes: removals, which a credit never makes, and updates beyond the
/// bound.
fn credit_notifications(
    player_index: u32,
    before: &nfs_world::items::Collection,
    after: &nfs_world::items::Collection,
    catalog: &nfs_world::items::Catalog,
) -> Result<(Vec<Vec<u8>>, usize), nfs_world::items::Error> {
    let new = after.changes_since(before)?.added.len();
    let per = new.div_ceil(MAX_SEPARATE).max(1);
    let (mut notifications, unannounced) =
        notifications_with(player_index, before, after, catalog, per)?;
    let added = new.div_ceil(per);
    let changed = notifications.len() - added;
    if added > 1 && changed > 0 {
        // [a0, a1.., c..] -> [a0, c.., a1..]
        notifications[1..].rotate_left(added - 1);
    }
    Ok((notifications, unannounced))
}

/// Notifications for a story award: every new record in one change
/// notification. The official career start sent the starter car's complete
/// item tree as a single 3,926-byte Items change notification, together with
/// the car's creation and before the selection callback (E1026 497.299 s,
/// E1249); changed roots keep their own update notifications.
fn award_notifications(
    player_index: u32,
    before: &nfs_world::items::Collection,
    after: &nfs_world::items::Collection,
    catalog: &nfs_world::items::Catalog,
) -> Result<(Vec<Vec<u8>>, usize), nfs_world::items::Error> {
    notifications_with(player_index, before, after, catalog, usize::MAX)
}

fn notifications_with(
    player_index: u32,
    before: &nfs_world::items::Collection,
    after: &nfs_world::items::Collection,
    catalog: &nfs_world::items::Catalog,
    per: usize,
) -> Result<(Vec<Vec<u8>>, usize), nfs_world::items::Error> {
    let changes = after.changes_since(before)?;
    let mut notifications = Vec::new();
    for roots in changes.added.chunks(per) {
        notifications.push(
            nfs_world::items::ChangeNotification {
                player_index,
                added: after.for_roots(roots.to_vec())?,
                removed: Default::default(),
            }
            .encode(catalog)?,
        );
    }
    for &root in changes.changed.iter().take(MAX_SEPARATE) {
        notifications.push(
            nfs_world::items::UpdateNotification {
                player_index,
                items: after.for_roots(vec![root])?,
            }
            .encode(catalog)?,
        );
    }
    let unannounced = changes.removed.len() + changes.changed.len().saturating_sub(MAX_SEPARATE);
    Ok((notifications, unannounced))
}

#[derive(Clone)]
pub struct Service {
    repository: Arc<dyn InventoryRepository>,
    catalog: Arc<InventoryCatalog>,
    persistent: Option<Arc<crate::persistent::Catalog>>,
    offers: Option<Arc<nfs_services::purchase::Offers>>,
    car_offers: Option<Arc<nfs_services::garage::Offers>>,
    category_unlocks: Option<Arc<nfs_services::category_unlocks::Policy>>,
    unlock_notifications: Option<Arc<nfs_services::messages::unlocks::Policy>>,
    /// The story catalog whose completed objectives the inventory load
    /// repairs (story offers granted before this server modelled them).
    story: Option<Arc<crate::progression::Content>>,
    records: Option<Arc<dyn nfs_storage::records::Repository>>,
    /// Narrative record ID to standard event ID of the prepared events.
    narrative_events: Option<Arc<std::collections::BTreeMap<u32, u32>>>,
    /// Drift-corner speed wall to the corner's authored event REP, for the
    /// legacy drift-corner row migration.
    corner_walls: Option<Arc<std::collections::BTreeMap<u32, i32>>>,
    workers: Arc<Semaphore>,
}
impl Service {
    pub fn new(repository: Arc<dyn InventoryRepository>, catalog: Arc<InventoryCatalog>) -> Self {
        Self {
            repository,
            catalog,
            persistent: None,
            offers: None,
            car_offers: None,
            category_unlocks: None,
            unlock_notifications: None,
            story: None,
            records: None,
            narrative_events: None,
            corner_walls: None,
            workers: Arc::new(Semaphore::new(WORKERS)),
        }
    }
    /// Fold legacy drift-corner rows into the Score-and-REP speed-wall table
    /// (`nfs_services::event_rewards::normalize_walls`) and return the
    /// snapshot to read from. A refused fold leaves the legacy rows unread
    /// and is logged; it never fails the read.
    fn fold_walls(
        &self,
        account: AccountId,
        snapshot: nfs_storage::Snapshot,
        now: Timestamp,
    ) -> nfs_storage::Snapshot {
        let Some(corners) = &self.corner_walls else {
            return snapshot;
        };
        match nfs_services::event_rewards::normalize_walls(
            self.repository.as_ref(),
            account,
            corners,
            snapshot.clone(),
            now,
        ) {
            Ok(folded) => folded,
            Err(error) => {
                tracing::error!(
                    ?error,
                    producer = "speed-wall migration",
                    reason = "legacy drift-corner rows could not join the Score-and-REP table",
                    "drift-corner wall fold refused; the legacy rows stay unread"
                );
                snapshot
            }
        }
    }
    /// [`Self::fold_walls`] on the account's current snapshot.
    fn normalize_walls(&self, account: AccountId, now: Timestamp) {
        if self.corner_walls.is_none() {
            return;
        }
        match self.repository.snapshot(account) {
            Ok(snapshot) => {
                self.fold_walls(account, snapshot, now);
            }
            Err(error) => tracing::error!(
                ?error,
                producer = "speed-wall migration",
                reason = "account snapshot unreadable",
                "drift-corner wall fold skipped"
            ),
        }
    }
    pub fn with_persistent(mut self, catalog: Arc<crate::persistent::Catalog>) -> Self {
        self.persistent = Some(catalog);
        self
    }
    pub fn with_records(mut self, records: Arc<dyn nfs_storage::records::Repository>) -> Self {
        self.records = Some(records);
        self
    }
    pub fn with_purchase_offers(mut self, offers: nfs_services::purchase::Offers) -> Self {
        self.offers = Some(Arc::new(offers));
        self
    }
    pub fn with_car_offers(mut self, offers: nfs_services::garage::Offers) -> Self {
        self.car_offers = Some(Arc::new(offers));
        self
    }
    pub fn with_category_unlocks(mut self, policy: nfs_services::category_unlocks::Policy) -> Self {
        self.category_unlocks = Some(Arc::new(policy));
        self
    }
    pub fn bind(&self, account: AccountId) -> Profile {
        Profile {
            service: self.clone(),
            account,
            garage_session: Arc::new(std::sync::Mutex::new(None)),
        }
    }
}

#[derive(Clone)]
pub struct Profile {
    service: Service,
    account: AccountId,
    garage_session: Arc<std::sync::Mutex<Option<u64>>>,
}
impl std::fmt::Debug for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InventoryProfile").finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Error {
    Inventory(inventory::Error),
    Worker,
    Deadline,
    Purchase(nfs_services::purchase::Error),
    Equipment(nfs_services::equipment::Error),
    Garage(nfs_services::garage::Error),
}
/// A finished Items job: handler index, operation, the request's rejected
/// reply (when it carries a sequence) and the outcome.
type Job = (
    usize,
    u8,
    Option<[u8; 5]>,
    Result<Option<LoadedReply>, Error>,
);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReplyKind {
    Load,
    Purchase,
    Garage,
    Claim,
    Rejected,
}
#[derive(Debug)]
struct LoadedReply {
    reply: inventory::Reply,
    items: Arc<nfs_world::items::Collection>,
    kind: ReplyKind,
    previous: Option<crate::vehicle_content::population::Inventory>,
}
struct Equipped {
    loaded: Arc<crate::persistent::Loaded>,
    items: Arc<nfs_world::items::Collection>,
    notification: Vec<u8>,
    edit: nfs_services::equipment::Edit,
    presentation: crate::vehicle_content::EquipmentPresentation,
}

fn guid_hex(guid: [u8; 16]) -> String {
    guid.iter().map(|b| format!("{b:02x}")).collect()
}

/// The log reason of a refused or failed login story repair (E1288
/// story-save 5.2.2).
fn story_repair_reason(outcome: &nfs_services::story::unlocks::Outcome) -> Option<&'static str> {
    use nfs_services::story::unlocks::SkipReason;
    if let Some(skipped) = outcome.skipped {
        return Some(match skipped {
            SkipReason::NoMessagePolicy => "no unlock message policy",
            SkipReason::NoCapacity => "no inbox capacity",
            SkipReason::NoPartMessage { .. } => "no part message",
            SkipReason::LedgerMismatch => "ledger mismatch",
        });
    }
    match outcome.failed {
        Some(inventory::Error::Store(nfs_storage::Error::Conflict)) => Some("conflict"),
        Some(_) => Some("plan refused"),
        None => None,
    }
}

/// Report what one inventory load's story repair did. A refusal never fails
/// the load; it leaves the account as it was and is logged here.
fn report_story_repair(account: AccountId, outcome: &nfs_services::story::unlocks::Outcome) {
    for &(hash, part) in &outcome.dropped {
        warn!(
            producer = "story unlock reconcile",
            reason = "dynamic inbox full",
            ?account,
            hash,
            part,
            "story part message not stored; its offer and claim are"
        );
    }
    if let Some(reason) = story_repair_reason(outcome) {
        let definition = match outcome.skipped {
            Some(nfs_services::story::unlocks::SkipReason::NoPartMessage { definition }) => {
                Some(guid_hex(definition))
            }
            _ => None,
        };
        warn!(
            producer = "story unlock reconcile",
            reason,
            ?account,
            failed = ?outcome.failed,
            definition,
            "story offers not repaired; the load continues unchanged"
        );
    }
    for &(objective, definition) in &outcome.repaired {
        info!(
            ?account,
            objective,
            definition = guid_hex(definition),
            "story offers repaired"
        );
    }
}

fn supported_request(bytes: &[u8]) -> Result<bool, nfs_world::items::Error> {
    use nfs_world::items;
    match bytes.get(4) {
        Some(&items::PURCHASE_ITEMS) => items::PurchaseRequest::decode(bytes).map(|_| true),
        Some(&items::SELL_ITEMS) => items::SellRequest::decode(bytes).map(|_| true),
        Some(&items::CLAIM_ITEMS) => items::ClaimRequest::decode(bytes).map(|_| true),
        _ => items::Request::decode(bytes).map(|r| r.operation == items::LOAD_INVENTORY),
    }
}
impl Profile {
    pub fn with_unlock_notifications(
        mut self,
        policy: nfs_services::messages::unlocks::Policy,
    ) -> Result<Self, crate::Failure> {
        policy
            .validate_grants(
                self.service.category_unlocks.as_deref(),
                self.service.offers.as_ref().and_then(|o| o.item_unlocks()),
            )
            .map_err(|_| crate::Failure::ProfileConfig)?;
        self.service.unlock_notifications = Some(Arc::new(policy));
        Ok(self)
    }

    /// Repair story offers at each inventory load (E1288 story rewards).
    /// Item content with story parts needs the installed unlock-message
    /// delivery and its policy: a story completion or repair would otherwise
    /// offer a part without its message (E1288 story-save 5.3.1).
    pub fn with_story_progression(
        mut self,
        progression: Arc<crate::progression::Content>,
    ) -> Result<Self, crate::Failure> {
        let story = self
            .service
            .offers
            .as_ref()
            .and_then(|o| o.item_unlocks())
            .and_then(|p| p.story())
            .is_some_and(|s| !s.is_empty());
        let delivery = progression
            .messages
            .as_ref()
            .and_then(|m| m.unlocks.as_ref())
            .is_some();
        if story && (!delivery || self.service.unlock_notifications.is_none()) {
            tracing::error!(
                producer = "story unlock configuration",
                reason = "story parts without an unlock message policy",
                "item content offers story parts but no unlock message delivery is installed"
            );
            return Err(crate::Failure::ProfileConfig);
        }
        tracing::info!(
            objectives = progression.catalog.objective_count(),
            "story ledger catalog prepared; a saved ledger of another size is reported at load"
        );
        self.service.story = Some(progression);
        Ok(self)
    }

    /// Correct race-event and sprint records an earlier build kept under a
    /// narrative event ID whenever this account is read for them.
    pub fn with_narrative_events(mut self, events: std::collections::BTreeMap<u32, u32>) -> Self {
        self.service.narrative_events = (!events.is_empty()).then(|| Arc::new(events));
        self
    }

    /// Fold drift-corner rows an earlier build kept in a table no reply read
    /// into the Score-and-REP speed walls whenever this account is read
    /// (E1288: the official drift-corner walls carry REP, Score, Attempts and
    /// both vehicles). `corners` maps each installed drift corner's wall to
    /// its authored event REP.
    pub fn with_corner_walls(mut self, corners: std::collections::BTreeMap<u32, i32>) -> Self {
        self.service.corner_walls = (!corners.is_empty()).then(|| Arc::new(corners));
        self
    }

    pub(super) fn bind_records(
        &self,
        records: crate::auxiliary::LocalRecords,
    ) -> crate::auxiliary::LocalRecords {
        match &self.service.records {
            Some(repository) => records.with_storage(repository.clone(), self.account),
            None => records,
        }
    }
    async fn equip(&self, request: &EquipmentRequest, now: Timestamp) -> Result<Equipped, Error> {
        let service = self.service.clone();
        let account = self.account;
        let request = request.clone();
        patient(async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| Error::Worker)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let tables = service.persistent.as_ref().ok_or(Error::Worker)?;
                let mut edit = nfs_services::equipment::prepare_vehicle(
                    account,
                    request.generation,
                    &request.items,
                    request.car,
                    &service.catalog,
                )
                .map_err(Error::Equipment)?;
                for operation in &request.part_edits {
                    use nfs_services::item_builder::Operation;
                    edit = match *operation {
                        Operation::StockPerformance { .. } => {
                            edit.with_stock_performance(&request.items, &service.catalog)
                        }
                        Operation::StockVisual { keep_wheels, .. } => {
                            edit.with_stock_visual(&request.items, &service.catalog, keep_wheels)
                        }
                        Operation::StockPaint => edit.with_stock_paint(&service.catalog),
                        Operation::LicensePlate { plate } => edit.with_license_plate(plate),
                        Operation::WindowTint { tint } => edit.with_window_tint(tint),
                        Operation::Livery {
                            item,
                            data_id,
                            preset,
                        } => edit.with_livery(
                            &request.items,
                            &service.catalog,
                            item,
                            data_id,
                            preset,
                        ),
                        Operation::Equip { item, .. } => edit.with_part(
                            &request.items,
                            item,
                            &service.catalog,
                            service.offers.as_deref().ok_or(Error::Worker)?,
                        ),
                        Operation::RemovePart { item, .. } => edit.without_part(
                            &request.items,
                            item,
                            &service.catalog,
                            service.offers.as_deref().ok_or(Error::Worker)?,
                        ),
                        Operation::Paint { paint } => edit.with_paint(
                            &request.items,
                            &service.catalog,
                            service.offers.as_deref().ok_or(Error::Worker)?,
                            paint,
                        ),
                        Operation::RimSize { item, size } => {
                            request
                                .content
                                .vehicles
                                .validate_rim_size(
                                    &edit.preview(&request.items).map_err(Error::Equipment)?,
                                    request.car,
                                    item,
                                    size,
                                )
                                .map_err(|_| Error::Worker)?;
                            edit.with_rim_size(&request.items, &service.catalog, item, size)
                        }
                        _ => return Err(Error::Worker),
                    }
                    .map_err(Error::Equipment)?;
                }
                let transmission = if request.handling.transmission().is_some() {
                    Some(
                        request
                            .content
                            .vehicles
                            .transmission_values(
                                &edit.preview(&request.items).map_err(Error::Equipment)?,
                                request.car,
                            )
                            .map_err(|_| Error::Worker)?,
                    )
                } else {
                    None
                };
                let edit = edit
                    .with_handling(
                        &request.items,
                        &service.catalog,
                        request.handling,
                        transmission,
                    )
                    .map_err(Error::Equipment)?;
                let edit = if let Some(stats) = request.dyno {
                    edit.with_dyno(stats).map_err(Error::Equipment)?
                } else {
                    edit
                };
                // Validate the exact outbound update before the durable write.
                let preview = edit.preview(&request.items).map_err(Error::Equipment)?;
                let presentation = request
                    .content
                    .vehicles
                    .equipment(
                        &preview,
                        request.car,
                        request.owner.clone(),
                        &request.registrations,
                    )
                    .map_err(|_| Error::Worker)?;
                let notification = nfs_world::items::UpdateNotification {
                    player_index: request.player_index,
                    items: edit
                        .preview(&request.items)
                        .map_err(Error::Equipment)?
                        .for_roots(vec![request.car])
                        .map_err(|e| Error::Inventory(e.into()))?,
                }
                .encode(service.catalog.bindings())
                .map_err(|e| Error::Inventory(e.into()))?;
                let snapshot = nfs_services::equipment::commit(
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    &edit,
                    now,
                )
                .map_err(Error::Equipment)?;
                let items = inventory::collection(&snapshot, service.catalog.bindings())
                    .map_err(Error::Inventory)?;
                let loaded = tables
                    .view(&snapshot)
                    .map_err(|e| Error::Inventory(e.into()))?;
                Ok(Equipped {
                    loaded: Arc::new(loaded),
                    items: Arc::new(items),
                    notification,
                    edit,
                    presentation,
                })
            })
            .await
            .map_err(|_| Error::Worker)?
        })
        .await
        .map_err(|_| Error::Deadline)?
    }

    pub fn bindings(&self) -> &nfs_world::items::Catalog {
        self.service.catalog.bindings()
    }
    /// The item definitions (stock vehicle figures for free-roam scoring).
    pub fn item_catalog(&self) -> Arc<InventoryCatalog> {
        self.service.catalog.clone()
    }
    pub(super) fn vehicle_parts(&self) -> Option<Arc<nfs_services::purchase::Offers>> {
        self.service.offers.clone()
    }
    pub async fn current_tables(
        &self,
        now: Timestamp,
    ) -> Result<crate::persistent::Loaded, crate::Failure> {
        self.current_account(now, false)
            .await
            .map(|(_, loaded)| loaded)
    }
    pub async fn current_awards(
        &self,
        now: Timestamp,
        thresholds: &nfs_services::reputation::Thresholds,
    ) -> Result<nfs_services::awards::Current, crate::Failure> {
        let (snapshot, loaded) = self.current_account(now, true).await?;
        nfs_services::awards::Current::from_snapshot(&snapshot, loaded, thresholds)
            .map_err(|_| crate::Failure::ProfileConfig)
    }
    pub async fn current_speedwall(
        &self,
        now: Timestamp,
    ) -> Result<nfs_services::speedwall::Current, crate::Failure> {
        let (snapshot, _) = self.current_account(now, false).await?;
        nfs_services::speedwall::Current::from_snapshot(self.account, &snapshot)
            .map_err(|_| crate::Failure::ProfileConfig)
    }
    /// Record a committed Kickback screenshot on the event row its `NAME`
    /// names (see `nfs_services::event_rewards::commit_screenshot`).
    pub async fn commit_screenshot(
        &self,
        name: u64,
        screenshot_id: u64,
        now: Timestamp,
    ) -> Result<bool, crate::Failure> {
        let service = self.service.clone();
        let account = self.account;
        patient(async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| crate::Failure::Io)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                nfs_services::event_rewards::commit_screenshot(
                    service.repository.as_ref(),
                    account,
                    name,
                    screenshot_id,
                    now,
                )
                .map_err(|_| crate::Failure::ProfileConfig)
            })
            .await
            .map_err(|_| crate::Failure::Io)?
        })
        .await
        .map_err(|_| crate::Failure::Io)?
    }
    pub async fn current_challenges(
        &self,
        now: Timestamp,
    ) -> Result<nfs_services::challenges::Current, crate::Failure> {
        let service = self.service.clone();
        let account = self.account;
        patient(async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| crate::Failure::Io)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let snapshot = inventory::load(
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    1,
                    now,
                )
                .map_err(|_| crate::Failure::ProfileConfig)?;
                let snapshot = nfs_services::challenges::ensure_empty(
                    service.repository.as_ref(),
                    account,
                    snapshot,
                    now,
                )
                .map_err(|_| crate::Failure::ProfileConfig)?;
                nfs_services::challenges::Current::from_snapshot(&snapshot)
                    .map_err(|_| crate::Failure::ProfileConfig)
            })
            .await
            .map_err(|_| crate::Failure::Io)?
        })
        .await
        .map_err(|_| crate::Failure::Io)?
    }
    async fn current_account(
        &self,
        now: Timestamp,
        awards: bool,
    ) -> Result<(nfs_storage::Snapshot, crate::persistent::Loaded), crate::Failure> {
        let service = self.service.clone();
        let account = self.account;
        patient(async move {
            let permit = service
                .workers
                .clone()
                .acquire_owned()
                .await
                .map_err(|_| crate::Failure::Io)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let tables = service
                    .persistent
                    .as_ref()
                    .ok_or(crate::Failure::ProfileConfig)?;
                let snapshot = inventory::load(
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    1,
                    now,
                )
                .map_err(|_| crate::Failure::ProfileConfig)?;
                let snapshot = if awards {
                    nfs_services::awards::ensure_empty(
                        service.repository.as_ref(),
                        account,
                        snapshot,
                        now,
                    )
                    .map_err(|_| crate::Failure::ProfileConfig)?
                } else {
                    snapshot
                };
                let snapshot = match &service.narrative_events {
                    Some(events) => nfs_services::event_rewards::normalize_narrative(
                        service.repository.as_ref(),
                        account,
                        events,
                        snapshot,
                        now,
                    )
                    .map_err(|_| crate::Failure::ProfileConfig)?,
                    None => snapshot,
                };
                let snapshot = service.fold_walls(account, snapshot, now);
                tables
                    .ensure_loaded(service.repository.as_ref(), account, snapshot, now)
                    .map_err(|_| crate::Failure::ProfileConfig)
            })
            .await
            .map_err(|_| crate::Failure::Io)?
        })
        .await
        .map_err(|_| crate::Failure::Io)?
    }
    /// Apply one banked driving credit as a single retry-safe batch: the
    /// score columns, the derived level and every newly eligible category
    /// and item grant commit together. The refreshed account view and item
    /// collection come back for the listener to adopt.
    async fn credit(&self, request: &AwardRequest, now: Timestamp) -> Result<Credited, Error> {
        let service = self.service.clone();
        let account = self.account;
        let credit = request.credit;
        let batch_id = request.batch_id;
        let thresholds = request.thresholds.clone();
        let player_index = request.player_index;
        let event = request.event.clone();
        let withdrawal = request.withdrawal;
        let zero = nfs_services::reputation::Scores {
            total: 0,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        };
        if (request.story.is_some() && event.is_none())
            || event
                .as_ref()
                .is_some_and(|e| e.batch_id != batch_id || e.rep != credit)
            || request.check_grants().is_err()
            // A pursuit fine commits alone (`AwardRequest::withdrawal`).
            || (withdrawal.is_some()
                && (credit != zero
                    || event.is_some()
                    || request.story.is_some()
                    || !request.grants.is_empty()))
        {
            return Err(Error::Inventory(nfs_storage::Error::Invalid.into()));
        }
        let credited = patient(async move {
            let permit = service
                .workers
                .acquire_owned()
                .await
                .map_err(|_| Error::Worker)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let tables = service.persistent.as_deref().ok_or(Error::Worker)?;
                let snapshot = inventory::load(
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    1,
                    now,
                )
                .map_err(Error::Inventory)?;
                let policy = nfs_services::reputation::earned::Policy {
                    tables,
                    inventory: &service.catalog,
                    thresholds: &thresholds,
                    categories: service.category_unlocks.as_deref(),
                    notifications: service.unlock_notifications.as_deref(),
                    items: service
                        .offers
                        .as_ref()
                        .and_then(|offers| offers.item_unlocks()),
                };
                let before = inventory::collection(&snapshot, service.catalog.bindings())
                    .map_err(Error::Inventory)?;
                let applied = match (&event, withdrawal) {
                    // A busted or surrendered pursuit's fine.
                    (None, Some(fine)) => nfs_services::pursuit_fines::withdraw(
                        service.repository.as_ref(),
                        account,
                        fine,
                        batch_id,
                        now,
                    )
                    .map_err(|e| Error::Inventory(e.into()))?,
                    // An event completion's rewards commit as one transaction.
                    (Some(event), _) => {
                        let snapshot = nfs_services::awards::ensure_empty(
                            service.repository.as_ref(),
                            account,
                            snapshot,
                            now,
                        )
                        .map_err(|_| Error::Inventory(nfs_storage::Error::Config.into()))?;
                        // Fold legacy narrative rows first, so this completion
                        // adds to the one standard row.
                        if let Some(events) = &service.narrative_events {
                            nfs_services::event_rewards::normalize_narrative(
                                service.repository.as_ref(),
                                account,
                                events,
                                snapshot,
                                now,
                            )
                            .map_err(Error::Inventory)?;
                        }
                        nfs_services::event_rewards::commit(
                            service.repository.as_ref(),
                            account,
                            &policy,
                            event,
                            // Finish rewards precede the outro. The owned event
                            // reports its attributed story result afterwards;
                            // paying the finish must not start that handoff.
                            None,
                            now,
                        )
                        .map_err(Error::Inventory)?
                    }
                    (None, None) => {
                        let batch = policy
                            .prepare(&snapshot, credit, batch_id)
                            .map_err(Error::Inventory)?;
                        nfs_services::reputation::earned::apply_recording_total(
                            service.repository.as_ref(),
                            account,
                            tables,
                            &snapshot,
                            &batch,
                            now,
                        )
                        .map_err(Error::Inventory)?
                    }
                };
                // The REP Total the batch's own commit recorded, also on a
                // replay (lost response, or a retry after a restart).
                let total = applied
                    .note
                    .map(i32::try_from)
                    .transpose()
                    .map_err(|_| Error::Inventory(nfs_storage::Error::Config.into()))?;
                let snapshot = service
                    .repository
                    .snapshot(account)
                    .map_err(|e| Error::Inventory(e.into()))?;
                let loaded = tables
                    .view(&snapshot)
                    .map_err(|e| Error::Inventory(e.into()))?;
                let items = inventory::collection(&snapshot, service.catalog.bindings())
                    .map_err(Error::Inventory)?;
                // The commit stands whatever happens here; an unannounced
                // change still reaches the client at its next load.
                let (notifications, unannounced) = player_index
                    .and_then(|index| {
                        credit_notifications(index, &before, &items, service.catalog.bindings())
                            .ok()
                    })
                    .unwrap_or_else(|| (Vec::new(), usize::from(before != items)));
                Ok(Credited {
                    loaded: Arc::new(loaded),
                    items: Arc::new(items),
                    replayed: applied.replayed,
                    total,
                    notifications,
                    unannounced,
                })
            })
            .await
            .map_err(|_| Error::Worker)?
        })
        .await
        .map_err(|_| Error::Deadline)??;
        if let Some(event) = &request.event {
            use nfs_diagnostics::Diagnostic as _;
            crate::diagnostics::gameplay::RewardCommitted {
                participant: request.participant,
                batch_id,
                event_id: event.event_id,
                rep: event.rep.total,
                cash: event.cash,
                replayed: credited.replayed,
                total_rep_after: credited.total,
            }
            .emit();
        }
        Ok(credited)
    }
    #[cfg(test)]
    pub(in crate::net) async fn credit_for_test(
        &self,
        request: &AwardRequest,
        now: Timestamp,
    ) -> Result<Credited, String> {
        self.credit(request, now)
            .await
            .map_err(|e| format!("{e:?}"))
    }
    async fn answer(&self, request: Vec<u8>, now: Timestamp) -> Result<Option<LoadedReply>, Error> {
        if !supported_request(&request).map_err(|e| Error::Inventory(e.into()))? {
            return Ok(None);
        }
        if request[4] == nfs_world::items::CLAIM_ITEMS {
            return self.answer_claim(request, now).await;
        }
        let purchase = (request[4] == nfs_world::items::PURCHASE_ITEMS)
            .then(|| nfs_world::items::PurchaseRequest::decode(&request))
            .transpose()
            .map_err(|e| Error::Inventory(e.into()))?;
        if request[4] == nfs_world::items::SELL_ITEMS
            || purchase.as_ref().is_some_and(|p| p.owner == 0)
        {
            return self.answer_garage(request, now).await;
        }
        if purchase.is_some() && self.service.offers.is_none() {
            return Ok(None);
        }
        let service = self.service.clone();
        let account = self.account;
        patient(async move {
            let permit = service
                .workers
                .acquire_owned()
                .await
                .map_err(|_| Error::Worker)?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if let Some(request) = purchase {
                    let offers = service.offers.as_deref().ok_or(Error::Worker)?;
                    let (snapshot, purchased, kind) = match nfs_services::purchase::buy(
                        service.repository.as_ref(),
                        account,
                        &service.catalog,
                        offers,
                        &request,
                        now,
                    ) {
                        Ok(result) => (result.snapshot, Some(result.items), ReplyKind::Purchase),
                        Err(nfs_services::purchase::Error::Rejected(reason)) => {
                            info!(?reason, "owned purchase rejected without mutation");
                            (
                                service
                                    .repository
                                    .snapshot(account)
                                    .map_err(|e| Error::Inventory(e.into()))?,
                                None,
                                ReplyKind::Rejected,
                            )
                        }
                        Err(error) => return Err(Error::Purchase(error)),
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
                    let bytes = nfs_world::items::PurchaseReply {
                        sequence: request.sequence,
                        purchased,
                    }
                    .encode(service.catalog.bindings())
                    .map_err(|e| Error::Inventory(e.into()))?;
                    return Ok(Some(LoadedReply {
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
                    }));
                }
                let item_unlocks = service
                    .offers
                    .as_ref()
                    .and_then(|offers| offers.item_unlocks());
                let story = service
                    .story
                    .as_deref()
                    .map(|progression| progression.catalog.story_policy(progression.settings));
                let mut outcome = nfs_services::story::unlocks::Outcome::default();
                // The unlock-message policy and the ring capacity come from
                // the same installed delivery; without either the repair is
                // refused explicitly (no offer without its message).
                let delivery = service
                    .story
                    .as_deref()
                    .and_then(|p| p.messages.as_ref())
                    .and_then(|m| m.unlocks.as_ref());
                let (messages, capacity) = match (service.unlock_notifications.as_deref(), delivery)
                {
                    (Some(messages), Some(delivery)) => (Some(messages), delivery.dynamic_capacity),
                    _ => (None, 0),
                };
                let at_load = match (&story, item_unlocks) {
                    (Some(policy), Some(items)) => Some(nfs_services::story::unlocks::AtLoad {
                        story: policy,
                        unlocks: nfs_services::story::unlocks::Unlocks {
                            items,
                            messages,
                            capacity,
                        },
                        outcome: &mut outcome,
                    }),
                    _ => None,
                };
                let reply = inventory::answer_load_with_unlocks(
                    &request,
                    service.repository.as_ref(),
                    account,
                    &service.catalog,
                    1,
                    now,
                    service.persistent.as_deref(),
                    service.category_unlocks.as_deref(),
                    item_unlocks,
                    at_load,
                )
                .map_err(Error::Inventory)?;
                report_story_repair(account, &outcome);
                reply
                    .map(|reply| {
                        let items = nfs_world::items::Envelope::decode(&reply.bytes)
                            .and_then(|e| e.collection(service.catalog.bindings()))
                            .map_err(|e| Error::Inventory(e.into()))?;
                        Ok(LoadedReply {
                            reply,
                            items: Arc::new(items),
                            kind: ReplyKind::Load,
                            previous: None,
                        })
                    })
                    .transpose()
            })
            .await
            .map_err(|_| Error::Worker)?
        })
        .await
        .map_err(|_| Error::Deadline)?
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum UnsupportedRoute {
    File { handler: usize, name_bytes: usize },
    Items { handler: usize, operation: u8 },
}

/// Whether a committed story request announces its world state before its
/// Items notifications: a main-branch objective completion whose commit
/// carries story-grant notifications. Officially the completion calls go
/// first and the offer's Items file starts in the same or the next frame
/// (E1026 flow 9: 269.798/269.891 s, 809.698/809.698 s). A timer Delay
/// completion grants nothing. A prologue intro completion keeps its items
/// first: its official order is not established.
fn announced_first(request: &story::Request, committed: &story::Committed) -> bool {
    request
        .action
        .completed_objective()
        .is_some_and(|objective| {
            !committed.notifications.is_empty()
                && request
                    .progression
                    .catalog
                    .objective_ids(crate::progression::Branch::Main)
                    .contains(&objective)
        })
}

pub(super) struct Exchanges {
    profile: Option<Profile>,
    challenges: JoinSet<Result<nfs_services::challenges::Current, crate::Failure>>,
    jobs: JoinSet<Job>,
    equipment: JoinSet<(EquipmentRequest, Result<Equipped, Error>)>,
    garage: JoinSet<(GarageRequest, Result<garage::Updated, Error>)>,
    awards: JoinSet<(AwardRequest, Result<Credited, Error>)>,
    award_delivery: Option<(AwardRequest, Credited)>,
    story: JoinSet<(story::Request, Result<story::Committed, Error>)>,
    story_delivery: Option<(story::Request, story::Committed)>,
    /// The held commit is a timer Delay completion that carried no Items
    /// notification of its own: it is announced while earlier Items
    /// notifications are still queued or in flight
    /// ([`story::Request::timer_completion`]). SERVER RULE, not an official
    /// row: only timer completions, and only those without notifications of
    /// their own, pass the Items gate (the official rows show only level
    /// 10's `ThreadStartDelay` completion). Set with every story commit
    /// (`completed`) and read only while that commit is held
    /// (`story_delivery`), so it needs no reset at the announcement.
    story_past_items: bool,
    /// The first Items notification of an announced commit waits for the
    /// session to hold the commit's calls (`announce`): everything the
    /// listener produced before this barrier, since this clock time.
    announced: Option<(super::players::outbound::Stamp, u64)>,
    pending: [Option<Completed>; 2],
    started: [Option<u64>; 2],
    /// A request's account job is in flight on this handler: its time is
    /// bounded by [`JOB_CEILING`], not by the exchange deadline.
    answering: [bool; 2],
    /// Unsolicited notifications awaiting the request handler, in order.
    notifications: VecDeque<Completed>,
    /// Display objects may refer to newly purchased item IDs. Publish them only
    /// after the client has acknowledged delivery of the Items result.
    garage_delivery: Option<garage::Updated>,
    failed: bool,
    connection: u32,
    unsupported: crate::diagnostics::Unsupported<UnsupportedRoute>,
}
impl Exchanges {
    pub(super) fn new(profile: Option<Profile>, connection: u32) -> Self {
        Self {
            profile,
            challenges: JoinSet::new(),
            jobs: JoinSet::new(),
            equipment: JoinSet::new(),
            garage: JoinSet::new(),
            awards: JoinSet::new(),
            award_delivery: None,
            story: JoinSet::new(),
            story_delivery: None,
            story_past_items: false,
            announced: None,
            pending: [None, None],
            started: [None, None],
            answering: [false, false],
            notifications: VecDeque::new(),
            garage_delivery: None,
            failed: false,
            connection,
            unsupported: crate::diagnostics::Unsupported::new("world-file", connection),
        }
    }
    /// Items files queued or waiting on a request handler.
    #[cfg(test)]
    pub(super) fn queued_items(&self) -> usize {
        self.notifications.len() + self.pending.iter().flatten().count()
    }
    pub(super) fn working(&self) -> bool {
        !self.challenges.is_empty()
            || !self.jobs.is_empty()
            || !self.equipment.is_empty()
            || !self.awards.is_empty()
            || !self.garage.is_empty()
            || !self.story.is_empty()
    }
    /// No Items notification is queued, waiting on a request handler or in
    /// flight.
    fn items_idle(&self) -> bool {
        self.pending.iter().all(Option::is_none)
            && self.started.iter().all(Option::is_none)
            && self.notifications.is_empty()
    }
    fn spawn_story(&mut self, request: story::Request, utc: Timestamp) {
        if let Some(profile) = self.profile.clone() {
            request.trace_phone(story::PhoneStage::Queued, Some(self.connection), None);
            self.story.spawn(async move {
                let result = profile.story(&request, utc).await;
                (request, result)
            });
        } else {
            request.trace_phone(story::PhoneStage::Failed, Some(self.connection), None);
            warn!(
                connection = self.connection,
                "story persistence service not configured"
            );
            self.failed = true;
        }
    }
    pub(super) fn start(&mut self, listener: &mut PlayerListener, now: u64, utc: Timestamp) {
        if self.award_delivery.is_some() {
            self.failed = !self.publish_award(listener);
            if self.failed || self.award_delivery.is_some() {
                return;
            }
        }
        if (self.items_idle() || self.story_past_items)
            && let Some((request, committed)) = &self.story_delivery
            // A commit whose world moment has not come (a result delay's
            // expiry before its deadline, an opening sprint's result
            // before its outro's end) stays here, durable and unannounced.
            && !listener.story_announcement_held(request)
        {
            match listener.story_committed(request, committed.clone()) {
                Ok(()) => {
                    // Notifications held back until the commit's world state
                    // was announced (`announced_first`). The first one's
                    // file is queued behind the announcement's calls
                    // (`announce`); the others follow it one at a time.
                    if let Some((_, committed)) = self.story_delivery.take() {
                        if !committed.notifications.is_empty() {
                            self.announced = Some((listener.outbound.barrier(), now));
                        }
                        self.notifications
                            .extend(committed.notifications.into_iter().map(|bytes| Completed {
                                name: b"Items".to_vec(),
                                bytes,
                            }));
                    }
                }
                Err(nfs_world::replication::Error::Bound) => return,
                Err(error) => {
                    // Notifications held for the announcement are never
                    // sent; the commit stays durable and the next session's
                    // Items load carries its items.
                    let dropped = self
                        .story_delivery
                        .as_ref()
                        .map_or(0, |(_, committed)| committed.notifications.len());
                    warn!(
                        connection = self.connection,
                        ?error,
                        dropped_notifications = dropped,
                        "committed story snapshot rejected"
                    );
                    self.failed = true;
                }
            }
        }
        if self.pending.iter().all(Option::is_none)
            && self.started.iter().all(Option::is_none)
            && let Some(updated) = self.garage_delivery.take()
            && let Err(error) = listener.garage_inventory(
                &updated.previous,
                updated.loaded.garage(),
                updated.loaded,
                updated.items,
            )
        {
            warn!(
                connection = self.connection,
                ?error,
                "delivered garage snapshot rejected"
            );
            self.failed = true;
        }
        if self.failed {
            return;
        }
        if self.working() || self.story_delivery.is_some() {
            return;
        }
        if !self.items_idle() {
            // A timer Delay completion does not wait for Items
            // notifications (`story::Request::timer_completion`); every
            // other request does.
            if let Some(request) = listener.take_timer_story() {
                self.spawn_story(request, utc);
            }
            return;
        }
        if let Some(request) = listener.take_story() {
            self.spawn_story(request, utc);
            return;
        }
        if let Some(request) = listener.take_equipment() {
            if let Some(profile) = self.profile.clone() {
                self.equipment.spawn(async move {
                    let result = profile.equip(&request, utc).await;
                    (request, result)
                });
            } else {
                warn!(
                    connection = self.connection,
                    "equipment service not configured"
                );
            }
            return;
        }
        if let Some(request) = listener.take_garage() {
            if let Some(profile) = self.profile.clone() {
                self.garage.spawn(async move {
                    let result = profile.garage_command(&request, utc).await;
                    (request, result)
                });
            } else {
                warn!(
                    connection = self.connection,
                    "garage service not configured"
                );
            }
            return;
        }
        if let Some(request) = listener.take_award() {
            if let Some(profile) = self.profile.clone() {
                self.awards.spawn(async move {
                    let result = profile.credit(&request, utc).await;
                    (request, result)
                });
            } else {
                warn!(
                    connection = self.connection,
                    "reputation credit dropped: inventory service not configured"
                );
                listener.release_award(request.batch_id);
            }
            return;
        }
        if listener.has_challenge_request() {
            if let Some(profile) = self.profile.clone() {
                self.challenges
                    .spawn(async move { profile.current_challenges(utc).await });
            } else {
                warn!(
                    connection = self.connection,
                    "challenge account service not configured"
                );
                self.failed = true;
            }
            return;
        }
        for index in 0..2 {
            if self.started[index].is_some() {
                continue;
            }
            let Some(request) = listener.take_file(index) else {
                continue;
            };
            let handler = index + 4;
            if request.name != b"Items" {
                self.unsupported.record(UnsupportedRoute::File {
                    handler,
                    name_bytes: request.name.len(),
                });
                continue;
            }
            let Some(profile) = self.profile.clone() else {
                warn!(
                    connection = self.connection,
                    handler, "Items service not configured"
                );
                if self.reject(index, &request.bytes, now) {
                    return;
                }
                continue;
            };
            match supported_request(&request.bytes) {
                Ok(false) => {
                    self.unsupported.record(UnsupportedRoute::Items {
                        handler,
                        operation: request.bytes[4],
                    });
                    if self.reject(index, &request.bytes, now) {
                        return;
                    }
                    continue;
                }
                Err(error) => {
                    warn!(
                        connection = self.connection,
                        handler,
                        operation = request.bytes.get(4).copied(),
                        bytes = request.bytes.len(),
                        ?error,
                        "invalid Items request rejected"
                    );
                    if self.reject(index, &request.bytes, now) {
                        return;
                    }
                    continue;
                }
                _ => {}
            }
            let car_request = request.bytes[4] == nfs_world::items::SELL_ITEMS
                || (request.bytes[4] == nfs_world::items::PURCHASE_ITEMS
                    && nfs_world::items::PurchaseRequest::decode(&request.bytes)
                        .is_ok_and(|p| p.owner == 0));
            if car_request && !listener.garage_ready() {
                // A loading garage is a normal rejected transaction, not an
                // unsupported request that leaves the client's File waiting.
                if self.reject(index, &request.bytes, now) {
                    return;
                }
                continue;
            }
            if request.bytes[4] == nfs_world::items::PURCHASE_ITEMS && !listener.purchase_ready() {
                warn!(
                    connection = self.connection,
                    handler, "purchase before owned inventory is ready; rejected"
                );
                if self.reject(index, &request.bytes, now) {
                    return;
                }
                continue;
            }
            self.started[index] = Some(now);
            self.answering[index] = true;
            let operation = request.bytes[4];
            let rejection = nfs_world::items::rejected_reply(&request.bytes);
            self.jobs.spawn(async move {
                (
                    index,
                    operation,
                    rejection,
                    profile.answer(request.bytes, utc).await,
                )
            });
            break;
        }
    }
    /// Answer a request this server does not serve with the rejected
    /// transaction. E1130: an Items File left without a reply keeps the client
    /// in its loading screen. `false` when the request carries no sequence.
    fn reject(&mut self, index: usize, request: &[u8], now: u64) -> bool {
        let Some(bytes) = nfs_world::items::rejected_reply(request) else {
            warn!(
                connection = self.connection,
                handler = index + 4,
                bytes = request.len(),
                "Items request without a sequence; no reply possible"
            );
            return false;
        };
        self.started[index] = Some(now);
        self.pending[index] = Some(Completed {
            name: b"Items".to_vec(),
            bytes: bytes.to_vec(),
        });
        true
    }
    /// A durable credit and its Items notifications wait together until the
    /// outbound FIFO can accept the entire group. Only this connection's
    /// next storage job waits. The world can continue draining its FIFO.
    fn publish_award(&mut self, listener: &mut PlayerListener) -> bool {
        let Some((request, credited)) = self.award_delivery.take() else {
            return true;
        };
        match listener.present_award(&request, &credited) {
            Ok(false) => self.award_delivery = Some((request, credited)),
            Ok(true) => {
                if credited.unannounced > 0 {
                    warn!(
                        connection = self.connection,
                        batch_id = request.batch_id,
                        unannounced = credited.unannounced,
                        "credited inventory changes left for the next load"
                    );
                }
                if !credited.notifications.is_empty() {
                    info!(
                        connection = self.connection,
                        batch_id = request.batch_id,
                        count = credited.notifications.len(),
                        "credited inventory changes queued"
                    );
                }
                self.notifications
                    .extend(credited.notifications.into_iter().map(|bytes| Completed {
                        name: b"Items".to_vec(),
                        bytes,
                    }));
            }
            Err(error) => {
                warn!(
                    connection = self.connection,
                    ?error,
                    batch_id = request.batch_id,
                    "reputation credit snapshot rejected"
                );
                listener.release_award(request.batch_id);
                return false;
            }
        }
        true
    }
    pub(super) async fn completed(&mut self, listener: &mut PlayerListener) -> bool {
        if !self.challenges.is_empty() {
            return match self.challenges.join_next().await {
                Some(Ok(Ok(current))) => match listener.challenges_loaded(current) {
                    Ok(()) => true,
                    Err(error) => {
                        warn!(
                            connection = self.connection,
                            ?error,
                            "challenge cache rejected"
                        );
                        false
                    }
                },
                failure => {
                    warn!(
                        connection = self.connection,
                        ?failure,
                        "challenge account read failed"
                    );
                    false
                }
            };
        }
        if !self.story.is_empty() {
            let Some(Ok((request, result))) = self.story.join_next().await else {
                return false;
            };
            return match result {
                Ok(mut committed) => {
                    request.trace_phone(
                        story::PhoneStage::Persisted,
                        Some(self.connection),
                        Some(&committed.loaded),
                    );
                    // A story award (the starter car) delivers its item tree
                    // before the world applies the commit; a main objective
                    // completion's offers follow its announced world state
                    // (`announced_first`).
                    self.story_past_items =
                        request.timer_completion() && committed.notifications.is_empty();
                    if !announced_first(&request, &committed) {
                        self.notifications.extend(
                            std::mem::take(&mut committed.notifications)
                                .into_iter()
                                .map(|bytes| Completed {
                                    name: b"Items".to_vec(),
                                    bytes,
                                }),
                        );
                    }
                    self.story_delivery = Some((request, committed));
                    true
                }
                Err(error) => {
                    request.trace_phone(story::PhoneStage::Failed, Some(self.connection), None);
                    warn!(
                        connection = self.connection,
                        ?error,
                        "story persistence failed"
                    );
                    listener.story_failed(&request);
                    matches!(request.action, story::Action::Distance { .. })
                }
            };
        }
        if !self.garage.is_empty() {
            let Some(Ok((request, result))) = self.garage.join_next().await else {
                return false;
            };
            return match result {
                Ok(updated) => match listener.garage_inventory(
                    &updated.previous,
                    updated.loaded.garage(),
                    updated.loaded,
                    updated.items,
                ) {
                    Ok(()) => {
                        info!(connection = self.connection, ?request.operation, "owned garage command committed");
                        true
                    }
                    Err(error) => {
                        warn!(
                            connection = self.connection,
                            ?error,
                            "garage snapshot rejected"
                        );
                        false
                    }
                },
                Err(error) => {
                    warn!(
                        connection = self.connection,
                        ?error,
                        "garage command failed"
                    );
                    false
                }
            };
        }
        // start() serializes account writes across Files, equipment and credits.
        if !self.awards.is_empty() {
            let Some(Ok((request, result))) = self.awards.join_next().await else {
                return false;
            };
            return match result {
                Ok(credited) => {
                    self.award_delivery = Some((request, credited));
                    self.publish_award(listener)
                }
                Err(error) => {
                    warn!(
                        connection = self.connection,
                        ?error,
                        batch_id = request.batch_id,
                        event_id = ?request.event.as_ref().map(|event| event.event_id),
                        "reputation credit failed"
                    );
                    listener.release_award(request.batch_id);
                    false
                }
            };
        }
        if !self.equipment.is_empty() {
            let Some(Ok((request, result))) = self.equipment.join_next().await else {
                return false;
            };
            return match result {
                Ok(Equipped {
                    loaded,
                    items,
                    notification,
                    edit,
                    presentation,
                }) => {
                    let generation = loaded.generation();
                    match listener.equipped_inventory(&request, loaded, items, &edit, presentation)
                    {
                        Ok(()) => {
                            self.pending[0] = Some(Completed {
                                name: b"Items".to_vec(),
                                bytes: notification,
                            });
                            info!(
                                connection = self.connection,
                                generation,
                                car = request.car,
                                items = ?request.selections,
                                dyno = request.dyno.is_some(),
                                handling = request.handling.iter().count(),
                                "owned equipment committed"
                            );
                            true
                        }
                        Err(error) => {
                            warn!(
                                connection = self.connection,
                                ?error,
                                "equipment snapshot rejected"
                            );
                            false
                        }
                    }
                }
                Err(error) => {
                    warn!(
                        connection = self.connection,
                        ?error,
                        "equipment commit failed"
                    );
                    false
                }
            };
        }
        let Some(Ok((index, operation, rejection, result))) = self.jobs.join_next().await else {
            return false;
        };
        // The job phase is over; the reply's transfer starts its own clock
        // when it is queued (`advance`). The pending reply keeps the handler.
        self.answering[index] = false;
        self.started[index] = None;
        match result {
            Ok(Some(LoadedReply {
                reply,
                items,
                kind,
                previous,
            })) => {
                let notifications = if kind == ReplyKind::Purchase {
                    let Some(profile) = &self.profile else {
                        return false;
                    };
                    match listener
                        .purchase_notifications(&items, profile.service.catalog.bindings())
                    {
                        Ok(notifications) => notifications,
                        Err(error) => {
                            warn!(
                                connection = self.connection,
                                ?error,
                                "purchase notification rejected"
                            );
                            return false;
                        }
                    }
                } else if kind == ReplyKind::Garage {
                    let Some(profile) = &self.profile else {
                        return false;
                    };
                    match listener
                        .garage_offer_notifications(&items, profile.service.catalog.bindings())
                    {
                        Ok(notifications) => notifications,
                        Err(_) => return false,
                    }
                } else {
                    Vec::new()
                };
                let applied = match kind {
                    ReplyKind::Load => listener.inventory_with_items(
                        reply.garage,
                        reply.persistent.clone(),
                        Some(items),
                    ),
                    ReplyKind::Purchase => {
                        listener.purchased_inventory(reply.garage, reply.persistent.clone(), items)
                    }
                    ReplyKind::Claim => {
                        listener.claimed_inventory(reply.garage, reply.persistent.clone(), items)
                    }
                    ReplyKind::Rejected => Ok(()),
                    ReplyKind::Garage => match (previous, reply.persistent.clone()) {
                        (Some(previous), Some(loaded)) if self.garage_delivery.is_none() => {
                            self.garage_delivery = Some(garage::Updated {
                                previous,
                                loaded,
                                items,
                            });
                            Ok(())
                        }
                        _ => Err(nfs_world::replication::Error::Shape),
                    },
                };
                if let Err(error) = applied {
                    warn!(
                        connection = self.connection,
                        ?error,
                        "player snapshot rejected"
                    );
                    return false;
                }
                info!(
                    connection = self.connection,
                    handler = index + 4,
                    generation = reply.generation,
                    ?kind,
                    bytes = reply.bytes.len(),
                    persistent_tables = reply.persistent.as_ref().map_or(0, |p| p.tables().len()),
                    persistent_stores = reply.persistent.as_ref().map_or(0, |p| p.stores().len()),
                    "owned Items reply committed"
                );
                self.pending[index] = Some(Completed {
                    name: b"Items".to_vec(),
                    bytes: reply.bytes,
                });
                self.notifications
                    .extend(notifications.into_iter().map(|bytes| Completed {
                        name: b"Items".to_vec(),
                        bytes,
                    }));
                true
            }
            Ok(None) => {
                // A modeled operation this profile cannot serve (no offers)
                // still completes the client's File as a rejected transaction.
                self.unsupported.record(UnsupportedRoute::Items {
                    handler: index + 4,
                    operation,
                });
                match rejection {
                    Some(bytes) => {
                        self.pending[index] = Some(Completed {
                            name: b"Items".to_vec(),
                            bytes: bytes.to_vec(),
                        });
                    }
                    None => self.started[index] = None,
                }
                true
            }
            Err(error) => {
                warn!(
                    connection = self.connection,
                    handler = index + 4,
                    ?error,
                    "Items request failed"
                );
                false
            }
        }
    }
    /// Unsolicited notifications use the request handler one at a time, each
    /// after the previous transfer completed (E926: an official level-up sent
    /// its notifications about 0.3 s apart).
    fn promote(&mut self) {
        if self.announced.is_none() && self.pending[0].is_none() && self.started[0].is_none() {
            self.pending[0] = self.notifications.pop_front();
        }
    }
    /// Queue the first Items notification of an announced commit behind the
    /// commit's calls. Officially an objective's Items file starts in the
    /// frame of its completion calls or in the next host frame, never before
    /// (E1026 flow 9: 269.798/269.891 s, 809.698/809.698 s, and the Obj04
    /// feedback and Items Start in one frame). The world loop runs this
    /// after every pass that moves the listener's output into the session
    /// and before the session's next poll, so the session takes the file
    /// while it still holds those calls and sends its Start directly after
    /// their frame (`Host::queue_file_after_calls`). Calls still waiting in
    /// the listener keep the notification here, for at most
    /// [`nfs_world::session::FILE_ORDER_WAIT_MS`]; then it takes the plain
    /// path, its order no longer guaranteed.
    pub(super) fn announce(
        &mut self,
        listener: &PlayerListener,
        host: &mut Host,
        now: u64,
    ) -> bool {
        let Some((barrier, since)) = self.announced else {
            return true;
        };
        if self.failed {
            return true;
        }
        let Some(reply) = self.notifications.front() else {
            self.announced = None;
            return true;
        };
        if self.pending[0].is_none()
            && self.started[0].is_none()
            && listener.outbound.passed(barrier)
        {
            match host.queue_file_after_calls(4, reply, now) {
                Ok(()) => {
                    self.started[0] = Some(now);
                    self.notifications.pop_front();
                    self.announced = None;
                    return true;
                }
                Err(nfs_world::files::sender::Error::State) => {}
                Err(error) => {
                    warn!(
                        connection = self.connection,
                        ?error,
                        "Items File queue failed"
                    );
                    return false;
                }
            }
        }
        let waited_ms = now.saturating_sub(since);
        if waited_ms >= nfs_world::session::FILE_ORDER_WAIT_MS {
            warn!(
                connection = self.connection,
                waited_ms,
                outbound = ?listener.outbound.len(),
                "Items notification released before its announcement's calls reached the session"
            );
            self.announced = None;
        }
        true
    }
    pub(super) fn advance(&mut self, host: &mut Host, events: &[Event], now: u64) -> bool {
        if self.failed {
            return false;
        }
        for event in events {
            match event {
                Event::FileComplete { handler } => self.started[usize::from(handler - 4)] = None,
                Event::FileError { .. } => return false,
                _ => {}
            }
        }
        self.promote();
        for index in 0..2 {
            if !self.answering[index]
                && self.started[index].is_some_and(|start| now.saturating_sub(start) >= EXCHANGE_MS)
            {
                warn!(
                    connection = self.connection,
                    handler = index + 4,
                    "Items exchange deadline"
                );
                return false;
            }
            if let Some(reply) = &self.pending[index] {
                // Unsolicited updates have no incoming request to start the clock.
                self.started[index].get_or_insert(now);
                match host.queue_file(index as u8 + 4, reply, now) {
                    Ok(()) => {
                        self.pending[index] = None;
                    }
                    Err(nfs_world::files::sender::Error::State) => {}
                    Err(error) => {
                        warn!(
                            connection = self.connection,
                            ?error,
                            "Items File queue failed"
                        );
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests;
