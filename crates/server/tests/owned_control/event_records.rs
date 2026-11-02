// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! A story finish as the owned menu and speed-wall routes read it back on the
//! owned control session. The official server lists the story and normal
//! variants of an event under the standard event ID (E1283: Sprint_Race_007
//! story and normal are both 1761118161 in the E1026 `2050/71` rows). The
//! account is constructed from independently named synthetic tables.
use super::*;
use nfs_protocol::autolog::*;
use nfs_services::{
    awards, event_rewards, persistent,
    reputation::{self, Thresholds},
    speedwall,
};
use nfs_storage::{AccountId, InventoryRepository, MemoryRepository, Snapshot, Timestamp};
use serde_json::json;
use std::collections::BTreeMap;

const NARRATIVE: u32 = 3_196_290_035;
const STANDARD: u32 = 1_761_118_161;

/// Every required table, with the column names the reward and menu services
/// read; other columns are placeholders.
fn tables() -> persistent::Catalog {
    let named: BTreeMap<&str, Vec<&str>> = BTreeMap::from([
        ("ProgressionObjective", vec!["Active", "Completed"]),
        (
            "RepValuesTable",
            vec![
                "RepScore",
                "RepLevel",
                "BuildScore",
                "CrewScore",
                "OutlawScore",
                "SpeedScore",
                "StyleScore",
            ],
        ),
        (
            "GameplayStatsTable",
            vec![
                "LargestFineEscaped",
                "LargestFineBusted",
                "CashEarned",
                "DistanceDriven",
                "DistanceDrifted",
                "FavoriteVehicleId",
                "TotalTimePlayed",
                "TopSpeed",
                "Spare",
            ],
        ),
        (
            "GarageItemsTable",
            vec![
                "PrimaryVehicleItem",
                "Vehicle1",
                "Vehicle2",
                "Vehicle3",
                "Vehicle4",
            ],
        ),
        ("ProgressionStats", vec!["IntroCompleted"]),
        (
            "SpeedListStatsTable",
            vec![
                "Started", "Finished", "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8",
            ],
        ),
        (
            "PrestigeMedalTable",
            vec![
                "BuildMedal",
                "CrewMedal",
                "OutlawMedal",
                "SpeedMedal",
                "StyleMedal",
                "FinalEventMedal",
            ],
        ),
        ("ActivitiesTable", vec!["Collected"]),
        ("CollectiblesTable", vec!["Collected"]),
    ]);
    let tables: Vec<_> = persistent::required_tables()
        .iter()
        .map(|&(table, secondary, count)| {
            let columns: Vec<_> = (0..count)
                .map(|i| {
                    let name = named
                        .get(table)
                        .map_or_else(|| format!("Column{i}"), |n| n[i].to_owned());
                    let kind = if table == "GarageItemsTable" { "string" } else { "int" };
                    json!({"key":persistent::key(&name),"name":name,"value_type":kind,"default":"0"})
                })
                .collect();
            json!({"name":table,"key":persistent::key(table),"secondary_key":secondary,
                "using_stores":secondary.is_none(),"write_whole_rows":false,"columns":columns})
        })
        .collect();
    persistent::Catalog::from_json(
        &json!({"version":1,"build_sha256":nfs_services::SUPPORTED_BUILD_SHA256,
        "source":{"path":"synthetic-test","sha256":"00".repeat(32)},"tables":tables}),
    )
    .unwrap()
}

struct Account {
    repo: MemoryRepository,
    account: AccountId,
    tables: persistent::Catalog,
    inventory: nfs_world::items::InventoryCatalog,
    thresholds: Thresholds,
}
impl Account {
    fn new(id: u8) -> Self {
        let a = Self {
            repo: MemoryRepository::default(),
            account: AccountId::from_owned_config([id; 16]).unwrap(),
            tables: tables(),
            inventory: nfs_world::items::InventoryCatalog::new([], vec![]).unwrap(),
            thresholds: Thresholds::new(vec![0, 5000, 25_000]).unwrap(),
        };
        let snapshot =
            nfs_services::inventory::load(&a.repo, a.account, &a.inventory, 1, Timestamp(1))
                .unwrap();
        let snapshot = a
            .tables
            .ensure_loaded(&a.repo, a.account, snapshot, Timestamp(2))
            .unwrap()
            .0;
        awards::ensure_empty(&a.repo, a.account, snapshot, Timestamp(3)).unwrap();
        a
    }
    /// One finished sprint as the owned event commits it.
    fn finish(&self, event_id: u32, batch_id: u64, position: u32) {
        let rep = reputation::Scores {
            total: 9000,
            build: 0,
            crew: 0,
            outlaw: 0,
            speed: 0,
            style: 0,
        };
        let completion = event_rewards::Completion {
            event_id,
            kind: "SpeedWall_SprintRace".into(),
            position,
            cash: 2000,
            rep,
            batch_id,
            speedwall: Some(speedwall::Sprint {
                time_ms: 147_062,
                rep: 9000,
                vehicle: "ID_CAR_CONSTRUCTED".into(),
            }),
        };
        let policy = reputation::earned::Policy {
            tables: &self.tables,
            inventory: &self.inventory,
            thresholds: &self.thresholds,
            categories: None,
            items: None,
            notifications: None,
        };
        event_rewards::commit(
            &self.repo,
            self.account,
            &policy,
            &completion,
            None,
            Timestamp(batch_id),
        )
        .unwrap();
    }
    fn snapshot(&self) -> Snapshot {
        self.repo.snapshot(self.account).unwrap()
    }
}

/// EVID, ACTI, COMP and SCID of each race-event row.
type Rows = Vec<(u32, u32, u32, u64)>;

/// The menu's race-event rows and the in-game wall's own row after login.
fn read_back(p: &SessionProfiles, a: &Account) -> (Rows, Vec<i32>) {
    let baseline = speedwall::State::new(a.account, vec![]).unwrap();
    let mut session = ControlSession::new(p)
        .with_owned_menu_awards()
        .with_speedwall(&baseline, a.account);
    bootstrap(&mut session);
    reply(&mut session, &login());
    session.committed().unwrap();
    reply(&mut session, &postauth());
    session.committed().unwrap();
    super::speedwall::open_services(&mut session);
    let menu = frame(
        2050,
        71,
        &StatsAndAwardsRequest {
            blaze_id: Some(p.persona),
            ..Default::default()
        }
        .encode(awards::body_limits())
        .unwrap(),
    );
    assert!(session.needs_awards_view(&menu));
    let snapshot = a.snapshot();
    let loaded = a.tables.view(&snapshot).unwrap();
    session.awards_view(awards::Current::from_snapshot(&snapshot, loaded, &a.thresholds).unwrap());
    let replies = reply(&mut session, &menu);
    let f = nfs_fire2::decode(&replies[0], nfs_server::frame_limits())
        .unwrap()
        .unwrap()
        .frame;
    assert_eq!((f.fields.routing_b, f.fields.category), (71, 1));
    let events = StatsAndAwardsResponse::decode(f.body, awards::body_limits())
        .unwrap()
        .race_events
        .unwrap()
        .0
        .iter()
        .map(|e| {
            assert_eq!(e.type_string, Some(b"SpeedWall_SprintRace".as_slice()));
            (
                e.event_id.unwrap(),
                e.attempts.unwrap(),
                e.position.unwrap(),
                e.screenshot_id.unwrap(),
            )
        })
        .collect();
    session.committed().unwrap();
    let walls = frame(
        2050,
        20,
        &InGameSpeedWallsRequest {
            blaze_id: Some(p.persona),
            speed_wall_ids: Some(SpeedWallIds(vec![STANDARD])),
            usge: Some(0),
            uspg: Some(0),
            ..Default::default()
        }
        .encode(speedwall::walls_limits())
        .unwrap(),
    );
    assert!(session.needs_speedwall_view(&walls));
    session.speedwall_view(speedwall::Current::from_snapshot(a.account, &a.snapshot()).unwrap());
    let replies = reply(&mut session, &walls);
    let f = nfs_fire2::decode(&replies[0], nfs_server::frame_limits())
        .unwrap()
        .unwrap()
        .frame;
    let attempts = InGameSpeedWallResponse::decode(f.body, speedwall::walls_limits())
        .unwrap()
        .speed_walls
        .unwrap()
        .0
        .into_iter()
        .flat_map(|(_, walls)| {
            walls
                .into_iter()
                .flat_map(|w| w.rows.map(|r| r.0).unwrap_or_default())
        })
        .map(|row| {
            assert_eq!(row.blaze_user.unwrap().blaze_id, Some(p.persona));
            let ints = row.stats_int.unwrap().0;
            assert_eq!(ints.len(), 1);
            assert_eq!(ints[0].0, b"Attempts".as_slice());
            ints[0].1
        })
        .collect();
    session.committed().unwrap();
    (events, attempts)
}

#[test]
fn story_finish_reads_back_under_the_standard_event_on_both_routes() {
    let p = profiles(9);
    let a = Account::new(9);
    // The owned story finish commits under the standard event (the unit tests
    // of the finish path pin that mapping); position 1 is a win.
    a.finish(STANDARD, 0x10_0001, 0);
    let (events, attempts) = read_back(&p, &a);
    assert_eq!(
        events,
        [(STANDARD, 1, 0, 0)],
        "EVID 1761118161, ACTI 1, COMP 0"
    );
    assert_eq!(
        attempts,
        [1, 1],
        "own row with Attempts 1 for both stat types"
    );
}

#[test]
fn legacy_narrative_rows_read_back_under_the_standard_event_after_the_fold() {
    let p = profiles(10);
    let a = Account::new(10);
    // An earlier build's story finish under the narrative record ID: the
    // client asks for the standard wall and finds no own row.
    a.finish(NARRATIVE, 0x10_0001, 0);
    let (events, attempts) = read_back(&p, &a);
    assert_eq!(events, [(NARRATIVE, 1, 0, 0)]);
    assert!(attempts.is_empty());
    let folded = event_rewards::normalize_narrative(
        &a.repo,
        a.account,
        &BTreeMap::from([(NARRATIVE, STANDARD)]),
        a.snapshot(),
        Timestamp(50),
    )
    .unwrap();
    assert_eq!(folded, a.snapshot());
    a.finish(STANDARD, 0x10_0002, 1);
    let (events, attempts) = read_back(&p, &a);
    assert_eq!(events, [(STANDARD, 2, 0, 0)], "one row: ACTI 2, best COMP");
    assert_eq!(attempts, [2, 2]);
}

/// One `2053/8` and `2053/9` pair on a session with Kickback state; returns the
/// allocated screenshot ID and what the session handed over for recording.
fn snapshot(
    p: &SessionProfiles,
    a: &Account,
    name: u64,
    unix_micros: i64,
) -> (u64, Option<nfs_services::kickback::Committed>) {
    let state = nfs_services::kickback::State::new(a.account, 1, 70, None).unwrap();
    let mut session = ControlSession::new(p).with_kickback(&state, a.account);
    bootstrap(&mut session);
    reply(&mut session, &login());
    session.committed().unwrap();
    reply(&mut session, &postauth());
    session.committed().unwrap();
    super::speedwall::open_services(&mut session);
    let limits = nfs_services::kickback::body_limits();
    let add = nfs_protocol::kickback::AddPendingScreenshotRequest {
        automatic: Some(1),
        description: Some(b"2:4:6:0:ID_CAR_CONSTRUCTED_SHORT_NAME"),
        name: Some(name),
        st: Some(1),
        x: Some(159),
        y: Some(102),
        ..Default::default()
    }
    .encode(limits)
    .unwrap();
    let request = frame(2053, 8, &add);
    let outcome = session.on_frame(&request, 100, unix_micros).unwrap();
    let Outcome::Reply(replies) = outcome else {
        panic!("2053/8 reply")
    };
    let f = nfs_fire2::decode(&replies[0], nfs_server::frame_limits())
        .unwrap()
        .unwrap()
        .frame;
    let id = nfs_protocol::kickback::AddPendingScreenshotResponse::decode(f.body, limits)
        .unwrap()
        .screenshot_id
        .unwrap();
    session.committed().unwrap();
    assert_eq!(
        session.take_committed_screenshot(),
        None,
        "not before 2053/9"
    );
    let commit = nfs_protocol::kickback::CommitScreenshotRequest {
        screenshot_id: Some(id),
        ..Default::default()
    }
    .encode(limits)
    .unwrap();
    reply(&mut session, &frame(2053, 9, &commit));
    let committed = session.take_committed_screenshot();
    assert_eq!(
        session.take_committed_screenshot(),
        None,
        "handed over once"
    );
    session.committed().unwrap();
    // A repeated commit of the same ID is refused and records nothing.
    reply(&mut session, &frame(2053, 9, &commit));
    assert_eq!(session.take_committed_screenshot(), None);
    session.committed().unwrap();
    (id, committed)
}

/// E1283: after each commit the official event row's SCID is the committed
/// screenshot ID, replaced by the latest commit of that event.
#[test]
fn committed_snapshot_becomes_the_event_row_screenshot() {
    let p = profiles(13);
    let a = Account::new(13);
    a.finish(STANDARD, 0x10_0001, 0);
    let (first, committed) = snapshot(&p, &a, u64::from(STANDARD), 1_700_000_000_000_000);
    let committed = committed.unwrap();
    assert_eq!(
        (committed.screenshot_id, committed.name),
        (first, u64::from(STANDARD))
    );
    assert!(
        event_rewards::commit_screenshot(
            &a.repo,
            a.account,
            committed.name,
            committed.screenshot_id,
            Timestamp(60)
        )
        .unwrap()
    );
    let (events, _) = read_back(&p, &a);
    assert_eq!(events, [(STANDARD, 1, 0, first)]);
    // A repeat of the event: the later screenshot replaces the earlier one.
    a.finish(STANDARD, 0x10_0002, 1);
    let (second, committed) = snapshot(&p, &a, u64::from(STANDARD), 1_700_000_100_000_000);
    assert!(second > first);
    let committed = committed.unwrap();
    event_rewards::commit_screenshot(&a.repo, a.account, committed.name, second, Timestamp(61))
        .unwrap();
    let (events, _) = read_back(&p, &a);
    assert_eq!(events, [(STANDARD, 2, 0, second)]);
    // A snapshot naming no recorded event leaves the rows alone.
    let before = a.snapshot();
    let (other, committed) = snapshot(&p, &a, 1_761_118_193, 1_700_000_200_000_000);
    assert!(
        !event_rewards::commit_screenshot(
            &a.repo,
            a.account,
            committed.unwrap().name,
            other,
            Timestamp(62)
        )
        .unwrap()
    );
    assert_eq!(a.snapshot(), before);
}
