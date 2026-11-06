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
    repo: std::sync::Arc<MemoryRepository>,
    account: AccountId,
    tables: persistent::Catalog,
    inventory: nfs_world::items::InventoryCatalog,
    thresholds: Thresholds,
}
impl Account {
    fn new(id: u8) -> Self {
        let a = Self {
            repo: Default::default(),
            account: AccountId::from_owned_config([id; 16]).unwrap(),
            tables: tables(),
            inventory: nfs_world::items::InventoryCatalog::new([], vec![]).unwrap(),
            thresholds: Thresholds::new(vec![0, 5000, 25_000]).unwrap(),
        };
        let snapshot = nfs_services::inventory::load(
            a.repo.as_ref(),
            a.account,
            &a.inventory,
            1,
            Timestamp(1),
        )
        .unwrap();
        let snapshot = a
            .tables
            .ensure_loaded(a.repo.as_ref(), a.account, snapshot, Timestamp(2))
            .unwrap()
            .0;
        awards::ensure_empty(a.repo.as_ref(), a.account, snapshot, Timestamp(3)).unwrap();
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
            layout: speedwall::Layout::TimeRep,
            position,
            cash: 2000,
            rep,
            batch_id,
            speedwall: Some(
                speedwall::Sprint {
                    time_ms: 147_062,
                    rep: 9000,
                    vehicle: "ID_CAR_CONSTRUCTED".into(),
                }
                .into(),
            ),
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
            self.repo.as_ref(),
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
        a.repo.as_ref(),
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
            a.repo.as_ref(),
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
    event_rewards::commit_screenshot(
        a.repo.as_ref(),
        a.account,
        committed.name,
        second,
        Timestamp(61),
    )
    .unwrap();
    let (events, _) = read_back(&p, &a);
    assert_eq!(events, [(STANDARD, 2, 0, second)]);
    // A snapshot naming no recorded event leaves the rows alone.
    let before = a.snapshot();
    let (other, committed) = snapshot(&p, &a, 1_761_118_193, 1_700_000_200_000_000);
    assert!(
        !event_rewards::commit_screenshot(
            a.repo.as_ref(),
            a.account,
            committed.unwrap().name,
            other,
            Timestamp(62)
        )
        .unwrap()
    );
    assert_eq!(a.snapshot(), before);
}

/// The menu bundle's last-week winner (`2053/17`) and speed-wall brief
/// (`2050/79`) for a local account. The official captures (E742, E1026, Amy
/// Hard/Medium) are established accounts answered with data: a server-wide
/// winner tile of another player and the brief of wall 505123777 with a
/// global rank. No official reply for an account without a winner or an own
/// row was recorded, so those keep the client's own not-found codes rather
/// than an invented tile or rank. A raced wall's brief answers the own row.
#[test]
fn menu_winner_and_wall_brief_answer_from_local_state() {
    let p = profiles(14);
    let a = Account::new(14);
    a.finish(STANDARD, 0x10_0001, 0);
    let current = speedwall::Current::from_snapshot(a.account, &a.snapshot()).unwrap();
    let baseline = speedwall::State::new(a.account, vec![]).unwrap();
    let kickback = nfs_services::kickback::State::new(a.account, 0, 100, None).unwrap();
    let mut session = ControlSession::new(&p)
        .with_kickback(&kickback, a.account)
        .with_speedwall(&baseline, a.account);
    bootstrap(&mut session);
    reply(&mut session, &login());
    session.committed().unwrap();
    reply(&mut session, &postauth());
    session.committed().unwrap();
    super::speedwall::open_services(&mut session);
    let error = |wire: &[u8]| {
        let f = nfs_fire2::decode(wire, nfs_server::frame_limits())
            .unwrap()
            .unwrap()
            .frame;
        assert_eq!(f.fields.category, 3);
        assert!(f.body.is_empty());
        nfs_protocol::metadata::Fire2Metadata::decode(f.metadata, Default::default())
            .unwrap()
            .error_code
    };
    let winner = reply(&mut session, &frame(2053, 17, &[]));
    assert_eq!(
        error(&winner[0]),
        Some(nfs_protocol::metadata::KICKBACK_ERR_NOT_FOUND)
    );
    session.committed().unwrap();
    let brief = |wall: u32| {
        frame(
            2050,
            79,
            &SpeedWallBriefInfoRequest {
                blaze_id: Some(p.persona),
                speed_wall_id: Some(wall),
                speed_wall_stat_type: Some(0),
                ..Default::default()
            }
            .encode(speedwall::body_limits())
            .unwrap(),
        )
    };
    // The menu's featured wall in E1282 (never raced on this account).
    session.speedwall_view(current.clone());
    let unraced = reply(&mut session, &brief(505_123_777));
    assert_eq!(
        error(&unraced[0]),
        Some(nfs_protocol::metadata::AUTOLOG_ERR_NOT_FOUND)
    );
    session.committed().unwrap();
    session.speedwall_view(current);
    let raced = reply(&mut session, &brief(STANDARD));
    let f = nfs_fire2::decode(&raced[0], nfs_server::frame_limits())
        .unwrap()
        .unwrap()
        .frame;
    assert_eq!(f.fields.category, 1);
    let r = SpeedWallBriefInfoResponse::decode(f.body, speedwall::body_limits()).unwrap();
    assert_eq!(r.speed_wall_id, Some(STANDARD));
    assert_eq!(
        r.speed_wall.unwrap().stats_int.unwrap().0,
        vec![(b"Attempts".as_slice(), 1)]
    );
    session.committed().unwrap();
    assert_eq!(session.phase(), PhaseName::Startup);
}

/// The post-race snapshot path through the real listeners: the control
/// connection (`run_control` with a real `ControlSession` and the account's
/// record services) and the auxiliary record listener on loopback, with
/// ephemeral ports, temporary storage and bounded waits.
mod loopback {
    use super::*;
    use nfs_protocol::kickback::{
        AddPendingScreenshotRequest, AddPendingScreenshotResponse, CommitScreenshotRequest,
        CommitScreenshotResponse,
    };
    use nfs_server::{
        auxiliary::LocalRecords,
        net::{AccountServices, End, InventoryService, run_control},
        record,
    };
    use std::{
        path::PathBuf,
        sync::{Arc, atomic::AtomicU32},
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        time::timeout,
    };

    const WAIT: Duration = Duration::from_secs(5);
    const OTHER: u32 = 1_761_118_193;

    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "nfs-server-snapshot-loopback-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(path.join("artifacts")).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A constructed baseline JPEG of `len` bytes: SOI, a JFIF APP0 segment,
    /// filler and EOI. Only the framing resembles a picture.
    fn jpeg(len: usize, fill: u8) -> Vec<u8> {
        let mut bytes = vec![
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0,
            0,
        ];
        bytes.resize(len - 2, fill);
        bytes.extend_from_slice(&[0xff, 0xd9]);
        bytes
    }
    /// The client's screenshot upload (`PUT .../Screenshots/records/<name>`).
    fn upload(authority: &str, persona: i64, name: &str, body: &[u8]) -> Vec<u8> {
        let mut bytes = format!(
            "PUT /1.0/contexts/nfs-2016-pc/categories/Screenshots/records/{name}?ownerId={persona}&ownerType=2&subrecordupdate=false HTTP/1.1\r\nHost: {authority}\r\nContent-Length: {}\r\nUser-Agent: ProtoHttp 1.3/DS 15.1.1.0.0 (Windows)\r\nX-USER-ID: {persona}\r\nX-TOKEN-TYPE: NUCLEUS_ACCESS_TOKEN\r\nAuthorization: NFS16-PC-Client;constructed-token\r\nContent-Type: image/jpeg\r\nX-USER-TYPE: NUCLEUS_PERSONA\r\n\r\n",
            body.len()
        )
        .into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    /// One account's two connections and what the test reads from them.
    struct Client {
        persona: i64,
        control: TcpStream,
        control_buffer: Vec<u8>,
        records: TcpStream,
        records_buffer: Vec<u8>,
        authority: String,
    }
    impl Client {
        async fn read(stream: &mut TcpStream, buffer: &mut Vec<u8>) {
            let mut chunk = [0u8; 4096];
            let n = timeout(WAIT, stream.read(&mut chunk))
                .await
                .expect("a reply within the bound")
                .unwrap();
            assert!(n > 0, "the connection closed before the reply");
            buffer.extend_from_slice(&chunk[..n]);
        }
        /// Send one control request and return its reply frame.
        async fn call(&mut self, request: Vec<u8>) -> Vec<u8> {
            let wanted = nfs_fire2::decode(&request, nfs_server::frame_limits())
                .unwrap()
                .unwrap()
                .frame
                .fields
                .routing_b;
            self.control.write_all(&request).await.unwrap();
            loop {
                if let Some(d) =
                    nfs_fire2::decode(&self.control_buffer, nfs_server::frame_limits()).unwrap()
                {
                    let fields = d.frame.fields;
                    let frame: Vec<u8> = self.control_buffer.drain(..d.consumed).collect();
                    if fields.routing_b == wanted && matches!(fields.category, 1 | 3) {
                        return frame;
                    }
                    continue;
                }
                Self::read(&mut self.control, &mut self.control_buffer).await;
            }
        }
        /// Upload one record on the kept-alive record connection; returns the
        /// status line.
        async fn put(&mut self, name: &str, body: &[u8]) -> String {
            let request = upload(&self.authority, self.persona, name, body);
            self.records.write_all(&request).await.unwrap();
            loop {
                if let Some(end) = self
                    .records_buffer
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                {
                    let head = String::from_utf8(self.records_buffer[..end].to_vec()).unwrap();
                    let length: usize = head
                        .to_ascii_lowercase()
                        .split("\r\n")
                        .find_map(|l| l.strip_prefix("content-length: ").map(str::to_owned))
                        .unwrap()
                        .parse()
                        .unwrap();
                    if self.records_buffer.len() >= end + 4 + length {
                        self.records_buffer.drain(..end + 4 + length);
                        return head.split("\r\n").next().unwrap().to_owned();
                    }
                }
                Self::read(&mut self.records, &mut self.records_buffer).await;
            }
        }
        /// `2053/8` for `name`: the allocated ID and record name.
        async fn add(&mut self, name: u64) -> (u64, String) {
            let limits = nfs_services::kickback::body_limits();
            let body = AddPendingScreenshotRequest {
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
            let reply = self.call(frame(2053, 8, &body)).await;
            let f = nfs_fire2::decode(&reply, nfs_server::frame_limits())
                .unwrap()
                .unwrap()
                .frame;
            assert_eq!(f.fields.category, 1);
            let r = AddPendingScreenshotResponse::decode(f.body, limits).unwrap();
            (
                r.screenshot_id.unwrap(),
                String::from_utf8(r.record_name.unwrap().to_vec()).unwrap(),
            )
        }
        /// `2053/9` for `id`: the reply's category and body.
        async fn commit(&mut self, id: u64) -> (u8, Option<(u32, u32)>) {
            let limits = nfs_services::kickback::body_limits();
            let body = CommitScreenshotRequest {
                screenshot_id: Some(id),
                ..Default::default()
            }
            .encode(limits)
            .unwrap();
            let reply = self.call(frame(2053, 9, &body)).await;
            let f = nfs_fire2::decode(&reply, nfs_server::frame_limits())
                .unwrap()
                .unwrap()
                .frame;
            let counts = (f.fields.category == 1).then(|| {
                let r = CommitScreenshotResponse::decode(f.body, limits).unwrap();
                (r.screenshot_count.unwrap(), r.screenshot_count_max.unwrap())
            });
            (f.fields.category, counts)
        }
        /// The menu's race-event rows (`2050/71`): EVID and SCID.
        async fn rows(&mut self) -> Vec<(u32, u64)> {
            let body = StatsAndAwardsRequest {
                blaze_id: Some(self.persona),
                ..Default::default()
            }
            .encode(awards::body_limits())
            .unwrap();
            let reply = self.call(frame(2050, 71, &body)).await;
            let f = nfs_fire2::decode(&reply, nfs_server::frame_limits())
                .unwrap()
                .unwrap()
                .frame;
            assert_eq!(f.fields.category, 1);
            StatsAndAwardsResponse::decode(f.body, awards::body_limits())
                .unwrap()
                .race_events
                .unwrap()
                .0
                .iter()
                .map(|e| (e.event_id.unwrap(), e.screenshot_id.unwrap()))
                .collect()
        }
        /// The snapshot upload pair of `record`, on one kept-alive connection.
        async fn upload_pair(&mut self, record: &str, fill: u8) {
            assert_eq!(self.put(record, &jpeg(4096, fill)).await, "HTTP/1.1 200 OK");
            assert_eq!(
                self.put(&format!("{record}p"), &jpeg(1024, fill)).await,
                "HTTP/1.1 200 OK"
            );
        }
    }

    /// A session opened to the startup phase in process, as the other owned
    /// control tests open it, then served over a real socket.
    fn opened<'p>(
        p: &'p SessionProfiles,
        state: &'p nfs_services::kickback::State,
        a: &Account,
    ) -> ControlSession<'p> {
        let mut session = ControlSession::new(p)
            .with_kickback(state, a.account)
            .with_owned_menu_awards();
        bootstrap(&mut session);
        reply(&mut session, &login());
        session.committed().unwrap();
        reply(&mut session, &postauth());
        session.committed().unwrap();
        super::super::speedwall::open_services(&mut session);
        session
    }
    fn services(a: &Account) -> AccountServices {
        let service = InventoryService::new(a.repo.clone(), Arc::new(a.inventory.clone()))
            .with_persistent(Arc::new(a.tables.clone()));
        AccountServices {
            settings: None,
            stats: Some((service.bind(a.account), a.thresholds.clone())),
            challenges: None,
            speedwall: None,
        }
    }
    /// The auxiliary record listener for one persona's records, on an
    /// ephemeral loopback port.
    async fn record_listener(
        root: &Root,
        p: &SessionProfiles,
        a: &Account,
        recorder: &record::Recorder,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let directory = root.0.join(format!("records-{}", p.persona));
        std::fs::create_dir_all(&directory).unwrap();
        let repository = nfs_storage::SqliteRepository::open_owned_directory(&directory).unwrap();
        repository.open(a.account).unwrap();
        let records = LocalRecords::new(p.persona, p.persona + 1)
            .unwrap()
            .with_storage(
                Arc::new(nfs_storage::records::SqliteRecords(repository)),
                a.account,
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let authority = listener.local_addr().unwrap().to_string();
        let task = tokio::spawn(nfs_server::auxiliary::listener(
            listener,
            records,
            [1; 32],
            Arc::new(AtomicU32::new(1)),
            recorder.clone(),
        ));
        (authority, task)
    }
    async fn connect(persona: i64, authority: &str) -> (Client, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let control = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server, _) = listener.accept().await.unwrap();
        let records = TcpStream::connect(authority).await.unwrap();
        (
            Client {
                persona,
                control,
                control_buffer: Vec::new(),
                records,
                records_buffer: Vec::new(),
                authority: authority.to_owned(),
            },
            server,
        )
    }
    fn screenshot(a: &Account, event: u32) -> Option<u64> {
        awards::State::load(&a.snapshot())
            .unwrap()
            .events
            .iter()
            .find(|(id, _)| *id == event)
            .map(|(_, e)| e.record.screenshot)
    }

    /// E1282/E1283: after a finish the client allocates a screenshot record
    /// (`2053/8`), uploads the picture and its thumbnail to the record
    /// service (`PUT <RECN>`, `PUT <RECN>p`, 200 each, E1288), commits it
    /// (`2053/9`) and later reads the menu rows (`2050/71`), whose event row
    /// then carries the committed ID as SCID, replaced by each later commit
    /// of that event.
    #[tokio::test]
    async fn snapshot_commit_reaches_the_event_row_over_the_control_and_record_listeners() {
        let root = Root::new();
        let (recorder, thread) = record::start_with_options(
            &root.0,
            &root.0.join("artifacts").join("run"),
            record::Options::raw(),
        )
        .unwrap();
        let p = profiles(15);
        let a = Account::new(15);
        a.finish(STANDARD, 0x10_0001, 0);
        let state = nfs_services::kickback::State::new(a.account, 1, 70, None).unwrap();
        let (authority, records_task) = record_listener(&root, &p, &a, &recorder).await;

        // First connection: two commits of the event, an unknown ID, and a
        // snapshot naming an event without a row.
        let mut session = opened(&p, &state, &a);
        let (mut client, mut server) = connect(p.persona, &authority).await;
        let served = run_control(
            &mut server,
            &mut session,
            1,
            &recorder,
            WAIT,
            None,
            Some(services(&a)),
        );
        let script = async move {
            let (first, name) = client.add(u64::from(STANDARD)).await;
            assert_eq!(name, STANDARD.to_string(), "RECN is the event's NAME");
            client.upload_pair(&name, 1).await;
            assert_eq!(client.commit(first).await, (1, Some((1, 70))));
            assert_eq!(client.rows().await, [(STANDARD, first)]);
            let (second, name) = client.add(u64::from(STANDARD)).await;
            assert!(second > first);
            client.upload_pair(&name, 2).await;
            assert_eq!(client.commit(second).await.0, 1);
            assert_eq!(
                client.rows().await,
                [(STANDARD, second)],
                "the later commit replaces SCID"
            );
            assert_eq!(client.commit(second + 1_000).await, (3, None), "unknown ID");
            assert_eq!(client.rows().await, [(STANDARD, second)]);
            let (other, name) = client.add(u64::from(OTHER)).await;
            client.upload_pair(&name, 3).await;
            assert_eq!(client.commit(other).await.0, 1);
            assert_eq!(
                client.rows().await,
                [(STANDARD, second)],
                "a NAME without a recorded event changes no row"
            );
            // The client closes the control connection.
            drop(client);
            second
        };
        let (end, second) = tokio::join!(served, script);
        assert_eq!(end, End::PeerClosed);
        assert_eq!(screenshot(&a, STANDARD), Some(second));

        // Second connection: the uploads go through, the control connection
        // closes before 2053/9; the row keeps the committed ID.
        let mut session = opened(&p, &state, &a);
        let (mut client, mut server) = connect(p.persona, &authority).await;
        let served = run_control(
            &mut server,
            &mut session,
            2,
            &recorder,
            WAIT,
            None,
            Some(services(&a)),
        );
        let (end, ()) = tokio::join!(served, async {
            let (_, name) = client.add(u64::from(STANDARD)).await;
            client.upload_pair(&name, 4).await;
            drop(client);
        });
        assert_eq!(end, End::PeerClosed);
        assert_eq!(screenshot(&a, STANDARD), Some(second), "no commit, no SCID");

        // Another account on its own connections, at the same time as a
        // further commit of the first: each row takes only its own commit.
        let q = profiles(16);
        let b = Account::new(16);
        b.finish(STANDARD, 0x10_0001, 0);
        let other_state = nfs_services::kickback::State::new(b.account, 1, 70, None).unwrap();
        let (other_authority, other_records) = record_listener(&root, &q, &b, &recorder).await;
        let mut first_session = opened(&p, &state, &a);
        let mut other_session = opened(&q, &other_state, &b);
        let (mut first_client, mut first_server) = connect(p.persona, &authority).await;
        let (mut other_client, mut other_server) = connect(q.persona, &other_authority).await;
        let (first_end, other_end, fourth, theirs) = tokio::join!(
            run_control(
                &mut first_server,
                &mut first_session,
                3,
                &recorder,
                WAIT,
                None,
                Some(services(&a)),
            ),
            run_control(
                &mut other_server,
                &mut other_session,
                4,
                &recorder,
                WAIT,
                None,
                Some(services(&b)),
            ),
            async {
                let (fourth, name) = first_client.add(u64::from(STANDARD)).await;
                first_client.upload_pair(&name, 5).await;
                assert_eq!(first_client.commit(fourth).await.0, 1);
                assert_eq!(first_client.rows().await, [(STANDARD, fourth)]);
                drop(first_client);
                fourth
            },
            async {
                let (theirs, name) = other_client.add(u64::from(STANDARD)).await;
                other_client.upload_pair(&name, 6).await;
                assert_eq!(other_client.commit(theirs).await.0, 1);
                assert_eq!(other_client.rows().await, [(STANDARD, theirs)]);
                drop(other_client);
                theirs
            },
        );
        assert_eq!((first_end, other_end), (End::PeerClosed, End::PeerClosed));
        assert_eq!(screenshot(&a, STANDARD), Some(fourth));
        assert_eq!(screenshot(&b, STANDARD), Some(theirs));
        // The record listeners hold the recorder; the recorder thread ends
        // with the process.
        records_task.abort();
        other_records.abort();
        drop(thread);
    }
}
