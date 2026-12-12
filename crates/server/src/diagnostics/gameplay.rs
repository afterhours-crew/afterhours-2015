// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Low-volume records at the producer's decision, commit and queue boundaries.
use nfs_diagnostics::Diagnostic;
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct LeaderboardQueued {
    connection: u32,
    event_id: u32,
    score: f32,
    time_ms: f32,
    rep: f32,
    position: u32,
}

impl LeaderboardQueued {
    pub fn from_progress(connection: u32, row: &nfs_world::speedwall::Progress) -> Self {
        Self {
            connection,
            event_id: row.event_id,
            score: f32::from_bits(row.score_bits),
            time_ms: f32::from_bits(row.time_ms_bits),
            rep: f32::from_bits(row.rep_bits),
            position: row.position,
        }
    }
}

impl Diagnostic for LeaderboardQueued {
    const NAME: &'static str = "leaderboard.queued";
}

#[derive(Serialize)]
pub(crate) struct RewardCommitted {
    pub participant: u16,
    pub event_id: u32,
    pub batch_id: u64,
    pub replayed: bool,
    pub cash: u32,
    pub rep: i32,
    pub total_rep_after: Option<i32>,
}
impl Diagnostic for RewardCommitted {
    const NAME: &'static str = "reward.committed";
}

#[cfg(test)]
mod tests {
    use super::*;
    // Spec: LCH-DIA-006
    #[test]
    fn executes_lch_dia_006() {
        let reward = RewardCommitted {
            participant: 3,
            event_id: 8,
            batch_id: 17,
            replayed: false,
            cash: 20,
            rep: 30,
            total_rep_after: Some(44),
        };
        let receipt = serde_json::to_value(reward.record()).unwrap();
        let output = crate::diagnostics::testing::capture(|| reward.emit());
        assert_eq!(
            crate::diagnostics::testing::records(&output, "reward.committed"),
            std::slice::from_ref(&receipt)
        );
        assert_eq!(receipt["schema"], 1);
        assert_eq!(receipt["severity"], "info");
        assert_eq!(receipt["fields"]["replayed"], false);
        assert_eq!(receipt["fields"]["cash"], 20);
    }
}
