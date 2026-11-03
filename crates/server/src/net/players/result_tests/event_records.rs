// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The race-event record (2050/71 `EVEN`) and the sprint speed-wall row
//! (2050/20) of an owned finish, through the production completion path: the
//! owned finish builds the completion and the account worker commits it.
//! The official server keeps one row per standard event for the story and
//! normal variants alike (E1283: E1026 and two later official recordings list
//! only standard event IDs; the narrative IDs never appear in a record).
use super::*;
use nfs_content::events::recommendations::NarrativeEventMap;

/// Constructed asset names; the IDs are their djb2-xor record IDs.
const NARRATIVE_MODE: &str = "gameplay/gamemodes/sprint_race_007_nar";
const NARRATIVE: u32 = 3_196_290_035;
const STANDARD: u32 = 1_761_118_161;

struct Case {
    listener: PlayerListener,
    profile: crate::net::items::Profile,
    repository: Arc<MemoryRepository>,
    account: AccountId,
    participant: u16,
}

fn case() -> Case {
    let (listener, participant, _) = prologue::tests::setup();
    let repository = Arc::new(MemoryRepository::new());
    let account = AccountId::from_owned_config([78; 16]).unwrap();
    let inventory = Arc::new(nfs_world::items::InventoryCatalog::new([], vec![]).unwrap());
    let tables = tables();
    let initial =
        nfs_services::inventory::load(repository.as_ref(), account, &inventory, 1, Timestamp(1))
            .unwrap();
    tables
        .ensure_loaded(repository.as_ref(), account, initial, Timestamp(2))
        .unwrap();
    let profile = Service::new(repository.clone(), inventory)
        .with_persistent(tables)
        .bind(account);
    let mut listener = listener;
    listener.logic = Some(Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(Thresholds::new(vec![0, 5000, 25000]).unwrap()),
        )
        .unwrap(),
    ));
    Case {
        listener,
        profile,
        repository,
        account,
        participant,
    }
}

fn content(narrative: bool) -> crate::event_logic::Content {
    let mut event = crate::event_logic::tests::event();
    if narrative {
        event.game_mode_id = NARRATIVE_MODE.into();
    }
    event.rewards = nfs_content::events::Rewards {
        cash: 2000,
        rep: 9000,
    };
    event.placement_rewards = Some([event.rewards; 4]);
    let content = crate::event_logic::Content::new(event, "SpeedWall_SprintRace".into()).unwrap();
    content.with_speedwall_event(&NarrativeEventMap::from_pairs([(NARRATIVE, STANDARD)]).unwrap())
}

fn finish(position: i32) -> crate::event_logic::Finish {
    crate::event_logic::Finish {
        race_ms: 147_062,
        position,
        participants: 4,
    }
}

impl Case {
    async fn complete(
        &self,
        content: &crate::event_logic::Content,
        ordinal: u64,
        position: i32,
    ) -> nfs_services::event_rewards::Completion {
        let award = self
            .listener
            .event_completion(
                content,
                self.participant,
                ordinal,
                finish(position),
                0,
                None,
            )
            .unwrap()
            .unwrap();
        self.profile
            .credit_for_test(&award, Timestamp(10 + ordinal))
            .await
            .unwrap();
        award.event.unwrap()
    }
    fn events(&self) -> Vec<(u32, u32, u32)> {
        let saved = self.repository.snapshot(self.account).unwrap();
        nfs_services::awards::State::load(&saved)
            .unwrap()
            .events
            .iter()
            .map(|(id, e)| (*id, e.attempts, e.position))
            .collect()
    }
}

#[tokio::test]
async fn narrative_finish_records_under_the_standard_event_id() {
    let c = case();
    let story = content(true);
    assert_eq!(story.record_id(), NARRATIVE);
    let completion = c.complete(&story, 1, 1).await;
    assert_eq!(completion.event_id, STANDARD);
    assert_eq!(
        c.events(),
        [(STANDARD, 1, 0)],
        "2050/71 lists the standard EVID, never the narrative record ID"
    );
}

#[tokio::test]
async fn story_and_normal_finishes_share_one_row() {
    let c = case();
    c.complete(&content(true), 1, 2).await;
    c.complete(&content(false), 2, 1).await;
    // ACTI counts both completions; COMP keeps the best 0-based position.
    assert_eq!(c.events(), [(STANDARD, 2, 0)]);
}

/// E1282's save holds the story finish under the narrative record ID. Reading
/// the account folds it into the standard row before the menu and speed-wall
/// views are built; a later finish then adds to that one row.
#[tokio::test]
async fn reading_a_legacy_save_folds_narrative_rows_into_the_standard_row() {
    let c = case();
    // An earlier build's story finish: the same completion keyed by the
    // narrative record ID.
    let mut award = c
        .listener
        .event_completion(&content(true), c.participant, 1, finish(1), 0, None)
        .unwrap()
        .unwrap();
    award.event.as_mut().unwrap().event_id = NARRATIVE;
    c.profile
        .credit_for_test(&award, Timestamp(11))
        .await
        .unwrap();
    assert_eq!(c.events(), [(NARRATIVE, 1, 0)]);
    let profile = c
        .profile
        .clone()
        .with_narrative_events(std::collections::BTreeMap::from([(NARRATIVE, STANDARD)]));
    let thresholds = Thresholds::new(vec![0, 5000, 25000]).unwrap();
    profile
        .current_awards(Timestamp(12), &thresholds)
        .await
        .unwrap();
    assert_eq!(c.events(), [(STANDARD, 1, 0)]);
    let saved = c.repository.snapshot(c.account).unwrap();
    profile.current_speedwall(Timestamp(13)).await.unwrap();
    assert_eq!(
        c.repository.snapshot(c.account).unwrap(),
        saved,
        "a second read changes nothing"
    );
    // The normal variant's finish through the folding profile: one row.
    let normal = c
        .listener
        .event_completion(&content(false), c.participant, 2, finish(2), 0, None)
        .unwrap()
        .unwrap();
    profile
        .credit_for_test(&normal, Timestamp(14))
        .await
        .unwrap();
    assert_eq!(c.events(), [(STANDARD, 2, 0)]);
}

/// A lost story race is an attempt (E1026: Sprint_Race_034 story finished
/// second of two and the official ACTI counted it; Amy Hard: Javelin story
/// lost, then won, then the normal variant gave ACTI 3). The finish commits
/// the completion and the sprint row whatever the position.
#[tokio::test]
async fn lost_story_finish_counts_as_an_attempt() {
    let c = case();
    let story = content(true);
    let progress = |position| nfs_world::speedwall::Progress {
        score_bits: 0,
        time_ms_bits: 152_000f32.to_bits(),
        rep_bits: 4000f32.to_bits(),
        position,
        event_id: STANDARD,
        vehicle: b"ID_CAR_CONSTRUCTED".to_vec(),
    };
    let lost = crate::event_logic::Finish {
        race_ms: 152_000,
        position: 2,
        participants: 2,
    };
    let award = c
        .listener
        .event_completion(&story, c.participant, 1, lost, 0, Some(&progress(2)))
        .unwrap()
        .unwrap();
    assert_eq!(award.event.as_ref().unwrap().position, 1);
    c.profile
        .credit_for_test(&award, Timestamp(11))
        .await
        .unwrap();
    assert_eq!(
        c.events(),
        [(STANDARD, 1, 1)],
        "ACTI 1, COMP 1 after the loss"
    );
    let walls = c.profile.current_speedwall(Timestamp(12)).await.unwrap();
    let state = nfs_services::speedwall::State::new(c.account, vec![])
        .unwrap()
        .with_current(&walls)
        .unwrap();
    assert!(
        state
            .rows()
            .iter()
            .all(|r| r.speed_wall_id == STANDARD && r.integers == [("Attempts".to_owned(), 1)])
    );
    // The retry of the lost attempt pays and counts once; the later win
    // counts again and keeps the better position.
    assert!(
        c.profile
            .credit_for_test(&award, Timestamp(13))
            .await
            .unwrap()
            .replayed
    );
    c.complete(&story, 2, 1).await;
    assert_eq!(c.events(), [(STANDARD, 2, 0)]);
}

/// The startup wiring: `cli::attach_event_records` gives the account profile
/// the narrative map of the prepared event catalog, so reads and finishes of
/// a save written by an earlier build land in the standard row. Without the
/// catalog the legacy row stays where it was.
#[tokio::test]
async fn startup_attaches_the_catalog_narrative_map_to_the_account_profile() {
    let c = case();
    let mut narrative = crate::event_logic::tests::event();
    narrative.game_mode_id = NARRATIVE_MODE.into();
    narrative.start_volume = 12;
    narrative.rewards = nfs_content::events::Rewards {
        cash: 2000,
        rep: 9000,
    };
    narrative.placement_rewards = Some([narrative.rewards; 4]);
    let map = NarrativeEventMap::from_pairs([(NARRATIVE, STANDARD)]).unwrap();
    let story = crate::event_logic::Content::new(narrative, "SpeedWall_SprintRace".into())
        .unwrap()
        .with_speedwall_event(&map);
    let normal = content(false);
    let roster: Vec<_> = [&story, &normal]
        .into_iter()
        .map(|c| nfs_content::events::discovery::Entry {
            id: c.event().game_mode_id.clone(),
            scene: c.event().scene.clone(),
            game_mode: c.event().game_mode.layout.blueprint.clone(),
            volume: nfs_content::events::discovery::Endpoint {
                scene_key: c.event().scene_content_key,
                serializer: c.event().start_volume,
            },
            notifications: vec![],
        })
        .collect();
    let catalog =
        crate::event_logic::catalog::Catalog::new(vec![story.clone(), normal.clone()], &roster)
            .unwrap();
    assert_eq!(
        catalog.narrative_events(),
        std::collections::BTreeMap::from([(NARRATIVE, STANDARD)]),
        "only the story variant maps; the standard event maps to itself"
    );
    // An earlier build's story finish under the narrative record ID.
    let mut award = c
        .listener
        .event_completion(&story, c.participant, 1, finish(1), 0, None)
        .unwrap()
        .unwrap();
    award.event.as_mut().unwrap().event_id = NARRATIVE;
    c.profile
        .credit_for_test(&award, Timestamp(11))
        .await
        .unwrap();
    let thresholds = Thresholds::new(vec![0, 5000, 25000]).unwrap();
    // No catalog: nothing is attached and the legacy row stays.
    let bare = crate::cli::attach_event_records(Some(c.profile.clone()), None).unwrap();
    bare.current_awards(Timestamp(12), &thresholds)
        .await
        .unwrap();
    assert_eq!(c.events(), [(NARRATIVE, 1, 0)]);
    // The startup path with the prepared catalog folds it on the next read.
    let profile =
        crate::cli::attach_event_records(Some(c.profile.clone()), Some(&catalog)).unwrap();
    profile
        .current_awards(Timestamp(13), &thresholds)
        .await
        .unwrap();
    assert_eq!(c.events(), [(STANDARD, 1, 0)]);
    // A narrative finish from the catalog's own content lands in that row.
    let replay = c
        .listener
        .event_completion(
            catalog.get(NARRATIVE).unwrap(),
            c.participant,
            2,
            finish(2),
            0,
            None,
        )
        .unwrap()
        .unwrap();
    profile
        .credit_for_test(&replay, Timestamp(14))
        .await
        .unwrap();
    assert_eq!(c.events(), [(STANDARD, 2, 0)]);
    assert!(crate::cli::attach_event_records(None, Some(&catalog)).is_none());
}
