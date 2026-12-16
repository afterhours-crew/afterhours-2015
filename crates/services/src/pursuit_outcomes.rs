// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Atomic, retry-safe account mutations for completed police pursuits:
//! - Escaped: credits pursuit/Outlaw REP (with derived level and unlocks) and
//!   updates `GameplayStatsTable.LargestFineEscaped`.
//! - Busted: debits `min(fine, balance)` from `bank::Balance` (matching
//!   `PursuitScoring_Busted`'s balance clamp) and updates
//!   `GameplayStatsTable.LargestFineBusted`.
//! - Surrendered: debits `min(fine, balance)` from `bank::Balance`.
//!
//! Each outcome commits in one generation-guarded `nfs_storage::Batch` with a
//! stable `batch_id`, so a retried commit never double-debits cash or
//! double-credits REP.
use crate::{bank::Balance, inventory, persistent, reputation};
use nfs_storage::{Batch, Op, Snapshot, tables::Value};

const STATS_TABLE: &str = "GameplayStatsTable";
const LARGEST_FINE_ESCAPED: &str = "LargestFineEscaped";
const LARGEST_FINE_BUSTED: &str = "LargestFineBusted";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    Escaped {
        fine: u32,
        rep: reputation::Scores,
        batch_id: u64,
    },
    Busted {
        fine: u32,
        batch_id: u64,
    },
    Surrendered {
        fine: u32,
        batch_id: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Summary {
    pub new_balance: Balance,
    pub fine_deducted: u32,
}

fn update_max_stat(
    policy: &reputation::earned::Policy,
    snapshot: &Snapshot,
    column_name: &str,
    candidate: u32,
) -> Result<Option<Op>, inventory::Error> {
    let loaded = policy.tables.view(snapshot)?;
    let table_key = persistent::key(STATS_TABLE);
    let column = persistent::key(column_name);
    let current = *loaded
        .stores()
        .get(&(table_key, column))
        .ok_or(nfs_storage::Error::Config)?;
    let next_val = i32::try_from(candidate).unwrap_or(i32::MAX);
    if next_val <= current {
        return Ok(None);
    }
    let mut table = snapshot
        .tables
        .get(&table_key)
        .ok_or(nfs_storage::Error::Config)?
        .clone();
    table
        .rows
        .entry(0)
        .or_default()
        .insert(column, Value::Int(next_val));
    let mut proposed = snapshot.clone();
    proposed.tables.insert(table_key, table.clone());
    policy.tables.view(&proposed)?;
    Ok(Some(Op::SetTable(table_key, table)))
}

/// Prepare one pursuit outcome as a single generation-guarded storage batch.
/// Returns `Ok(None)` when the outcome requires no storage mutation (for
/// example, a zero-REP escape whose fine does not exceed `LargestFineEscaped`).
pub fn prepare(
    policy: &reputation::earned::Policy,
    snapshot: &Snapshot,
    outcome: &Outcome,
) -> Result<Option<(Batch, Summary)>, inventory::Error> {
    let balance = Balance::from_snapshot(snapshot)?;
    match *outcome {
        Outcome::Escaped {
            fine,
            rep,
            batch_id,
        } => {
            let fields = [
                rep.total, rep.build, rep.crew, rep.outlaw, rep.speed, rep.style,
            ];
            if fields.iter().any(|v| *v < 0) {
                return Err(nfs_storage::Error::Invalid.into());
            }
            let mut ops: Vec<Op> = if fields.iter().any(|v| *v != 0) {
                policy.prepare(snapshot, rep, batch_id)?.ops
            } else {
                Vec::new()
            };
            if let Some(op) = update_max_stat(policy, snapshot, LARGEST_FINE_ESCAPED, fine)? {
                ops.push(op);
            }
            if ops.is_empty() {
                return Ok(None);
            }
            let batch = Batch {
                id: batch_id,
                expected_generation: snapshot.generation,
                ops,
            };
            batch.validate()?;
            Ok(Some((
                batch,
                Summary {
                    new_balance: balance,
                    fine_deducted: 0,
                },
            )))
        }
        Outcome::Busted { fine, batch_id } => {
            let deducted = fine.min(balance.0);
            let new_balance = balance.debit(deducted).ok_or(nfs_storage::Error::Bounds)?;
            let mut ops = vec![new_balance.store()];
            if let Some(op) = update_max_stat(policy, snapshot, LARGEST_FINE_BUSTED, fine)? {
                ops.push(op);
            }
            let batch = Batch {
                id: batch_id,
                expected_generation: snapshot.generation,
                ops,
            };
            batch.validate()?;
            Ok(Some((
                batch,
                Summary {
                    new_balance,
                    fine_deducted: deducted,
                },
            )))
        }
        Outcome::Surrendered { fine, batch_id } => {
            let deducted = fine.min(balance.0);
            let new_balance = balance.debit(deducted).ok_or(nfs_storage::Error::Bounds)?;
            let batch = Batch {
                id: batch_id,
                expected_generation: snapshot.generation,
                ops: vec![new_balance.store()],
            };
            batch.validate()?;
            Ok(Some((
                batch,
                Summary {
                    new_balance,
                    fine_deducted: deducted,
                },
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reputation::{Scores, Thresholds};
    use nfs_storage::{
        AccountId, InventoryRepository, MemoryRepository, SqliteRepository, Timestamp,
    };
    use nfs_world_core::items::InventoryCatalog;
    use serde_json::json;

    fn account(n: u8) -> AccountId {
        AccountId::from_owned_config([n; 16]).unwrap()
    }

    fn ts(ms: u64) -> Timestamp {
        Timestamp(ms)
    }

    fn scores(total: i32, outlaw: i32) -> Scores {
        Scores {
            total,
            build: 0,
            crew: 0,
            outlaw,
            speed: 0,
            style: 0,
        }
    }

    fn catalog() -> persistent::Catalog {
        let mut data = persistent::tests::content();
        for (name, columns) in [
            (
                "RepValuesTable",
                &[
                    "RepScore",
                    "RepLevel",
                    "BuildScore",
                    "CrewScore",
                    "OutlawScore",
                    "SpeedScore",
                    "StyleScore",
                ][..],
            ),
            (
                "GameplayStatsTable",
                &[
                    "LargestFineEscaped",
                    "LargestFineBusted",
                    "CashEarned",
                    "DistanceDriven",
                    "DistanceDrifted",
                    "FavoriteVehicleId",
                    "TotalTimePlayed",
                    "TopSpeed",
                    "Spare",
                ][..],
            ),
        ] {
            let table = data["tables"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|t| t["name"] == name)
                .unwrap();
            table["columns"] = json!(
                columns
                    .iter()
                    .map(|c| json!({"name": c, "key": persistent::key(c), "value_type": "int", "default": "0"}))
                    .collect::<Vec<_>>()
            );
        }
        persistent::Catalog::from_json(&data).unwrap()
    }

    fn thresholds() -> Thresholds {
        Thresholds::new(vec![0, 500, 1500, 3000]).unwrap()
    }

    fn empty_inventory() -> InventoryCatalog {
        InventoryCatalog::new([], vec![]).unwrap()
    }

    fn seed_store(
        store: &dyn InventoryRepository,
        tables: &persistent::Catalog,
        inv: &InventoryCatalog,
        account: AccountId,
        cash: u32,
    ) {
        let initial = inventory::load(store, account, inv, 1, ts(1)).unwrap();
        let (loaded, _) = tables
            .ensure_loaded(store, account, initial, ts(500))
            .unwrap();
        let batch = Batch {
            id: 2,
            expected_generation: loaded.generation,
            ops: vec![Balance(cash).store()],
        };
        store.apply(account, &batch, ts(1000)).unwrap();
    }

    #[test]
    fn busted_deducts_fine_clamps_to_zero_and_is_idempotent() {
        let store = MemoryRepository::default();
        let account = account(7);
        let tables = catalog();
        let inv = empty_inventory();
        seed_store(&store, &tables, &inv, account, 600);
        let th = thresholds();
        let policy = reputation::earned::Policy {
            tables: &tables,
            inventory: &inv,
            thresholds: &th,
            categories: None,
            items: None,
        };

        // First bust: fine 250 from 600 -> 350.
        let snap = store.snapshot(account).unwrap();
        let (batch, summary) = prepare(
            &policy,
            &snap,
            &Outcome::Busted {
                fine: 250,
                batch_id: 10,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(summary.fine_deducted, 250);
        assert_eq!(summary.new_balance, Balance(350));
        assert!(!store.apply(account, &batch, ts(2000)).unwrap().replayed);
        // Retrying the same batch ID does not debit twice.
        assert!(store.apply(account, &batch, ts(2001)).unwrap().replayed);
        let after = store.snapshot(account).unwrap();
        assert_eq!(Balance::from_snapshot(&after).unwrap(), Balance(350));

        // Second bust: fine 1000 exceeds remaining 350 -> clamps to 0, records LargestFineBusted=1000.
        let (batch2, summary2) = prepare(
            &policy,
            &after,
            &Outcome::Busted {
                fine: 1000,
                batch_id: 11,
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(summary2.fine_deducted, 350);
        assert_eq!(summary2.new_balance, Balance(0));
        store.apply(account, &batch2, ts(3000)).unwrap();
        let final_snap = store.snapshot(account).unwrap();
        assert_eq!(Balance::from_snapshot(&final_snap).unwrap(), Balance(0));
        let view = tables.view(&final_snap).unwrap();
        assert_eq!(
            view.stores()
                .get(&(
                    persistent::key(STATS_TABLE),
                    persistent::key(LARGEST_FINE_BUSTED)
                ))
                .copied(),
            Some(1000)
        );
    }

    #[test]
    fn escaped_credits_outlaw_rep_updates_stat_and_survives_sqlite_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "afterhours-pursuit-outcomes-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let account = account(42);
        let tables = catalog();
        let inv = empty_inventory();
        let th = thresholds();
        let policy = reputation::earned::Policy {
            tables: &tables,
            inventory: &inv,
            thresholds: &th,
            categories: None,
            items: None,
        };

        {
            let store = SqliteRepository::open_owned_directory(&dir).unwrap();
            seed_store(&store, &tables, &inv, account, 5000);
            let snap = store.snapshot(account).unwrap();
            let (batch, summary) = prepare(
                &policy,
                &snap,
                &Outcome::Escaped {
                    fine: 1500,
                    rep: scores(1000, 1000),
                    batch_id: 20,
                },
            )
            .unwrap()
            .unwrap();
            assert_eq!(summary.new_balance, Balance(5000));
            assert_eq!(summary.fine_deducted, 0);
            store.apply(account, &batch, ts(4000)).unwrap();

            // A subsequent zero-REP escape with a smaller fine is a clean no-op (Ok(None)).
            let snap_noop = store.snapshot(account).unwrap();
            assert!(
                prepare(
                    &policy,
                    &snap_noop,
                    &Outcome::Escaped {
                        fine: 200,
                        rep: scores(0, 0),
                        batch_id: 22,
                    },
                )
                .unwrap()
                .is_none()
            );

            // Follow-up bust deducts 400 -> 4600.
            let snap2 = store.snapshot(account).unwrap();
            let (bust_batch, _) = prepare(
                &policy,
                &snap2,
                &Outcome::Busted {
                    fine: 400,
                    batch_id: 21,
                },
            )
            .unwrap()
            .unwrap();
            store.apply(account, &bust_batch, ts(5000)).unwrap();
        }

        // Reopen SQLite from disk (simulating server + game restart) and verify persistence.
        let reopened = SqliteRepository::open_existing_directory(&dir).unwrap();
        let snap = reopened.snapshot(account).unwrap();
        assert_eq!(Balance::from_snapshot(&snap).unwrap(), Balance(4600));
        let view = tables.view(&snap).unwrap();
        let scores = Scores::load(&view).unwrap();
        assert_eq!(scores.total, 1000);
        assert_eq!(scores.outlaw, 1000);
        assert_eq!(
            view.stores()
                .get(&(
                    persistent::key(STATS_TABLE),
                    persistent::key(LARGEST_FINE_ESCAPED)
                ))
                .copied(),
            Some(1500)
        );
        assert_eq!(
            view.stores()
                .get(&(
                    persistent::key(STATS_TABLE),
                    persistent::key(LARGEST_FINE_BUSTED)
                ))
                .copied(),
            Some(400)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
