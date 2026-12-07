// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A finished pursuit's fine taken from the account's bank as one retry-safe
//! batch (#409). The caller decides that the pursuit ended busted or
//! surrendered and supplies its total fine; this module reads no wire request.
//!
//! Content (TRACED, `gameplay/cops/pursuitscoring_busted`): BankBalanceQuery,
//! CompareBool and IntHub feed a Withdraw of `min(Fine, Balance)`. Surrender
//! (`pursuitscoring_surrender`) withdraws the full Fine with no min. Wire
//! (TRACED, 5 of 5 official code-1/2 outcomes): the new balance is the old one
//! less the fine (MRO bust 104732 -> 103532, drag bust 86244 -> 83604, E1026
//! surrenders 31219 -> 31104 and 33104 -> 33054, drag surrender 84294 ->
//! 84244). A balance below the fine was never observed; the local bank cannot
//! go below zero, so a surrender's fine above the balance takes the whole
//! balance like the busted min (NOT MODELLED: the client's debt, the result
//! controller's TimeInDebt tag 3).
use crate::bank::Balance;
use nfs_storage::{Batch, Error};

/// The balance after the fine: `balance - min(fine, balance)`.
pub fn after(balance: Balance, fine: u32) -> Balance {
    Balance(balance.0 - fine.min(balance.0))
}

/// Withdraw `fine` from the account's bank under `batch_id`. A repeated batch
/// ID is answered from history, so a retried withdrawal takes the fine once.
pub fn withdraw(
    repository: &dyn nfs_storage::InventoryRepository,
    account: nfs_storage::AccountId,
    fine: u32,
    batch_id: u64,
    now: nfs_storage::Timestamp,
) -> Result<nfs_storage::Applied, Error> {
    if let Some(receipt) = repository.receipt(account, batch_id)? {
        return Ok(receipt);
    }
    let snapshot = repository.snapshot(account)?;
    let balance = Balance::from_snapshot(&snapshot)?;
    let batch = Batch {
        id: batch_id,
        expected_generation: snapshot.generation,
        ops: vec![after(balance, fine).store()],
    };
    batch.validate()?;
    repository.apply(account, &batch, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Timestamp};

    fn account_with(balance: u32) -> (MemoryRepository, AccountId) {
        let repository = MemoryRepository::default();
        let account = AccountId::from_owned_config([1; 16]).unwrap();
        repository.open(account).unwrap();
        crate::bank::set_for_operator(&repository, account, 0, Balance(balance), Timestamp(1))
            .unwrap();
        (repository, account)
    }
    fn balance(repository: &MemoryRepository, account: AccountId) -> u32 {
        Balance::from_snapshot(&repository.snapshot(account).unwrap())
            .unwrap()
            .0
    }

    /// The official outcomes (TRACED updateBalance values): MRO ep2's bust
    /// takes 1200 (104732 -> 103532), drag ep3's 2640 (86244 -> 83604) and
    /// E1026 ep4's surrender 50 (33104 -> 33054); a retried batch takes the
    /// fine once; a fine above the balance empties the bank.
    // Spec: PUR-BST-BNK-001 (partly: both examples' balances, from a withdrawal call, not from a bust.)
    // Spec: PUR-BST-BNK-002 (partly: a fine of 50 against a balance of 30 leaves 0; from a withdrawal call, not from a bust, and not the scenario's 120 and 1200.)
    // Spec: PUR-SUR-BANK-001 (partly: two of the three rows (31219 and 33104, not 84294); the withdrawal is called directly with the fine, not by a surrender.)
    // Spec: PUR-SUR-BANK-003 (partly: a repeated withdrawal under the same batch takes the fine once; the path from a surrender to the withdrawal is not run.)
    #[test]
    fn the_fine_leaves_the_bank_once() {
        for (before, fine, expected) in [
            (104_732, 1_200, 103_532),
            (86_244, 2_640, 83_604),
            (33_104, 50, 33_054),
            (31_219, 115, 31_104),
        ] {
            let (repository, account) = account_with(before);
            let applied = withdraw(&repository, account, fine, 1 << 63, Timestamp(2)).unwrap();
            assert!(!applied.replayed);
            assert_eq!(balance(&repository, account), expected);
            let again = withdraw(&repository, account, fine, 1 << 63, Timestamp(3)).unwrap();
            assert!(again.replayed);
            assert_eq!(balance(&repository, account), expected);
        }
        let (repository, account) = account_with(30);
        withdraw(&repository, account, 50, 1 << 63, Timestamp(2)).unwrap();
        assert_eq!(balance(&repository, account), 0);
        assert_eq!(after(Balance(0), 50), Balance(0));
    }
}
