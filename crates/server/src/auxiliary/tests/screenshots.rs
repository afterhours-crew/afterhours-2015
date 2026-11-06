// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The post-race snapshot upload: `PUT .../categories/Screenshots/records/
//! <RECN>` and `<RECN>p` after `2053/8`, in the request shape the client sent
//! to this server in E1282 (header order, query, ProtoHttp agent, JPEG body)
//! with independently constructed image bytes. Official replies (E1283, Amy
//! Hard/Medium): `200 OK` for every screenshot upsert, new or overwritten
//! (E1288: 66 of 66), with the upsertRecord headers and a JSON record
//! description.
use super::*;
use nfs_storage::{InventoryRepository, SqliteRepository, records::SqliteRecords};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "nfs-screenshots-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const PERSONA: i64 = 7;
const ACCOUNT: i64 = 9;
const AUTHORITY: &str = "127.0.0.1:1234";

/// A constructed baseline JPEG of `len` bytes: SOI, a JFIF APP0 segment,
/// filler and EOI. Only the framing resembles a picture.
pub(super) fn jpeg(len: usize, fill: u8) -> Vec<u8> {
    let mut bytes = vec![
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
    ];
    bytes.resize(len - 2, fill);
    bytes.extend_from_slice(&[0xff, 0xd9]);
    bytes
}
/// The client's upload as recorded in E1282, headers in its order.
pub(super) fn upload(authority: &str, user: i64, owner: i64, name: &str, body: &[u8]) -> Vec<u8> {
    let mut bytes = format!(
        "PUT /1.0/contexts/nfs-2016-pc/categories/Screenshots/records/{name}?ownerId={owner}&ownerType=2&subrecordupdate=false HTTP/1.1\r\nHost: {authority}\r\nContent-Length: {}\r\nUser-Agent: ProtoHttp 1.3/DS 15.1.1.0.0 (Windows)\r\nX-USER-ID: {user}\r\nX-TOKEN-TYPE: NUCLEUS_ACCESS_TOKEN\r\nAuthorization: NFS16-PC-Client;constructed-token\r\nContent-Type: image/jpeg\r\nX-USER-TYPE: NUCLEUS_PERSONA\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend_from_slice(body);
    bytes
}
fn download(user: i64, owner: i64, name: &str) -> Vec<u8> {
    format!("GET /1.0/contexts/nfs-2016-pc/categories/Screenshots/records/{name}?ownerId={owner}&ownerType=2&subrecord= HTTP/1.1\r\nHost: {AUTHORITY}\r\nUser-Agent: ProtoHttp 1.3/DS 15.1.1.0.0 (Windows)\r\nX-USER-ID: {user}\r\nX-TOKEN-TYPE: NUCLEUS_ACCESS_TOKEN\r\nAuthorization: NFS16-PC-Client;constructed-token\r\nX-USER-TYPE: NUCLEUS_PERSONA\r\nContent-Type: application/json\r\n\r\n").into_bytes()
}
fn setup() -> (Temp, LocalRecords) {
    let temp = Temp::new();
    let account = AccountId::from_owned_config([1; 16]).unwrap();
    let repo = SqliteRepository::open_owned_directory(&temp.0).unwrap();
    repo.open(account).unwrap();
    let records = LocalRecords::new(PERSONA, ACCOUNT)
        .unwrap()
        .with_storage(Arc::new(SqliteRecords(repo)), account);
    (temp, records)
}

/// E1282: the client's first post-race snapshot PUT (154,835-byte JPEG) to
/// this server over loopback. Before the Screenshots category existed the
/// request was refused with no reply, so the client sent no `<RECN>p` and no
/// `2053/9`.
#[tokio::test]
async fn post_race_snapshot_upload_over_loopback_is_stored() {
    let (_temp, records) = setup();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let task =
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        );
    let request = upload(
        &address.to_string(),
        PERSONA,
        PERSONA,
        "1761118161",
        &jpeg(154_835, 0x5a),
    );
    for chunk in request.chunks(16 * 1024) {
        client.write_all(chunk).await.unwrap();
    }
    let mut reply = Vec::new();
    timeout_at(
        Instant::now() + Duration::from_secs(5),
        client.read_to_end(&mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    let observed = task.await.unwrap().first.unwrap();
    assert_eq!(observed.stop, Stop::Stored, "the upload is accepted");
    assert!(
        reply.starts_with(b"HTTP/1.1 200 OK\r\n"),
        "{:?}",
        String::from_utf8_lossy(&reply[..reply.len().min(64)])
    );
}

fn at(bytes: &[u8], records: &LocalRecords, time: u64) -> Result<(Stop, Vec<u8>), Stop> {
    response_at(bytes, AUTHORITY, records, &[3; 32], UnixMicros(time))?.ok_or(Stop::PeerClosed)
}
/// Status line, lower-cased header names in order, and the body.
fn parts(wire: &[u8]) -> (String, Vec<(String, String)>, String) {
    let end = head_end(wire);
    let head = std::str::from_utf8(&wire[..end]).unwrap();
    let body = String::from_utf8_lossy(&wire[end + 4..]);
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().to_owned();
    let headers = lines
        .map(|l| {
            let (k, v) = l.split_once(": ").unwrap();
            (k.to_ascii_lowercase(), v.to_owned())
        })
        .collect();
    (status, headers, body.into_owned())
}
fn head_end(bytes: &[u8]) -> usize {
    bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap()
}
/// Replace text in the request head only; bodies are binary.
fn swap(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let end = head_end(bytes);
    let mut out = std::str::from_utf8(&bytes[..end])
        .unwrap()
        .replace(from, to)
        .into_bytes();
    out.extend_from_slice(&bytes[end..]);
    out
}
fn md5_hex(bytes: &[u8]) -> String {
    openssl::hash::hash(openssl::hash::MessageDigest::md5(), bytes)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// E1288: every official screenshot upsert answered `200 OK` (66 of 66, Amy
/// Hard and Medium), the first upload of a record included; only new livery
/// records answered `201 Created`. The record description still carries the
/// record's own times.
#[test]
fn first_screenshot_upsert_answers_200() {
    let (_temp, records) = setup();
    let first = jpeg(240_000, 1);
    let (stop, wire) = at(
        &upload(AUTHORITY, PERSONA, PERSONA, "1761118161", &first),
        &records,
        1_000,
    )
    .unwrap();
    assert_eq!(stop, Stop::Stored);
    let (status, headers, body) = parts(&wire);
    assert_eq!(status, "HTTP/1.1 200 OK", "a new screenshot record");
    let names: Vec<_> = headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        [
            "x-blaze-errorcode",
            "x-blaze-component",
            "x-blaze-command",
            "x-lastupdate",
            "etag",
            "content-type",
            "content-length"
        ]
    );
    let header = |name: &str| headers.iter().find(|(k, _)| k == name).unwrap().1.clone();
    assert_eq!(header("x-blaze-errorcode"), "0");
    assert_eq!(header("x-blaze-component"), "bytevault");
    assert_eq!(header("x-blaze-command"), "upsertRecord");
    assert_eq!(header("x-lastupdate"), "1000");
    assert_eq!(header("etag"), md5_hex(&first));
    assert_eq!(header("content-type"), "application/json;charset=utf-8");
    assert_eq!(header("content-length"), body.len().to_string());
    assert_eq!(
        body,
        r#"{"recordName":"1761118161","lastUpdateTime":1000,"creationTime":1000,"owner":{"type":"NUCLEUS_PERSONA","id":7}}"#
    );
    // The thumbnail is its own new record.
    let thumbnail = jpeg(70_000, 2);
    let wire = at(
        &upload(AUTHORITY, PERSONA, PERSONA, "1761118161p", &thumbnail),
        &records,
        1_001,
    )
    .unwrap()
    .1;
    let (status, _, body) = parts(&wire);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert!(
        body.starts_with(
            r#"{"recordName":"1761118161p","lastUpdateTime":1001,"creationTime":1001,"#
        )
    );
    // A repeat of the event overwrites: 200, creation kept, update advanced.
    let repeat = jpeg(250_000, 3);
    let wire = at(
        &upload(AUTHORITY, PERSONA, PERSONA, "1761118161", &repeat),
        &records,
        2_000,
    )
    .unwrap()
    .1;
    let (status, headers, body) = parts(&wire);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert_eq!(headers[4], ("etag".into(), md5_hex(&repeat)));
    assert_eq!(
        body,
        r#"{"recordName":"1761118161","lastUpdateTime":2000,"creationTime":1000,"owner":{"type":"NUCLEUS_PERSONA","id":7}}"#
    );
    // An identical retry is an overwrite that changes nothing.
    let retry = at(
        &upload(AUTHORITY, PERSONA, PERSONA, "1761118161", &repeat),
        &records,
        3_000,
    )
    .unwrap();
    assert_eq!(retry.1, wire);
    // The owner reads its own records back.
    let read = at(&download(PERSONA, PERSONA, "1761118161"), &records, 3_001).unwrap();
    assert_eq!(read.0, Stop::Record);
    let (status, headers, _) = parts(&read.1);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert!(headers.contains(&("content-type".into(), "image/jpeg".into())));
    assert!(read.1.ends_with(&repeat));
    let read = at(&download(PERSONA, PERSONA, "1761118161p"), &records, 3_002).unwrap();
    assert!(read.1.ends_with(&thumbnail));
    assert_eq!(
        at(&download(PERSONA, PERSONA, "1761118193p"), &records, 3_003)
            .unwrap()
            .0,
        Stop::MissingRecord
    );
}

/// E1288: the three official `201 Created` upserts (Amy Medium) were new
/// livery records; a livery overwrite answers `200 OK`.
#[test]
fn livery_create_still_answers_201() {
    let (_temp, records) = setup();
    let put = |body: &[u8]| {
        swap(
            &upload(AUTHORITY, PERSONA, PERSONA, "LiveryRecipe_0X1234", body),
            "Screenshots",
            "Liveries",
        )
    };
    let (stop, created) = at(&put(b"recipe"), &records, 20).unwrap();
    assert_eq!(stop, Stop::Stored);
    assert_eq!(parts(&created).0, "HTTP/1.1 201 Created");
    let (_, overwritten) = at(&put(b"recipe 2"), &records, 21).unwrap();
    assert_eq!(parts(&overwritten).0, "HTTP/1.1 200 OK");
}

#[test]
fn screenshots_and_liveries_are_separate_categories() {
    let (_temp, records) = setup();
    let picture = jpeg(1_000, 4);
    at(
        &upload(
            AUTHORITY,
            PERSONA,
            PERSONA,
            "LiveryHeader2_0X1234",
            &picture,
        ),
        &records,
        10,
    )
    .unwrap();
    // The livery of the same name is not the screenshot.
    let livery = replace(
        &download(PERSONA, PERSONA, "LiveryHeader2_0X1234"),
        "Screenshots",
        "Liveries",
    );
    assert_eq!(at(&livery, &records, 11).unwrap().0, Stop::MissingRecord);
    let livery_put = swap(
        &upload(
            AUTHORITY,
            PERSONA,
            PERSONA,
            "LiveryHeader2_0X1234",
            b"livery",
        ),
        "Screenshots",
        "Liveries",
    );
    let (stop, wire) = at(&livery_put, &records, 12).unwrap();
    assert_eq!(stop, Stop::Stored);
    assert!(wire.starts_with(b"HTTP/1.1 201 Created\r\n"));
    assert!(wire.ends_with(
        br#"{"recordName":"LiveryHeader2_0X1234","lastUpdateTime":12,"creationTime":12,"owner":{"type":"NUCLEUS_PERSONA","id":7}}"#
    ));
    assert!(at(&livery, &records, 13).unwrap().1.ends_with(b"livery"));
    let screenshot = download(PERSONA, PERSONA, "LiveryHeader2_0X1234");
    assert!(at(&screenshot, &records, 14).unwrap().1.ends_with(&picture));
}

#[test]
fn screenshots_are_owner_bound_jpeg_uploads_within_the_body_bound() {
    let (_temp, records) = setup();
    let body = jpeg(310_000, 5);
    // Another persona, the account address or a foreign owner is refused.
    for (user, owner) in [(PERSONA, 11), (11, PERSONA), (11, 11), (PERSONA, ACCOUNT)] {
        assert_eq!(
            at(
                &upload(AUTHORITY, user, owner, "1761118161", &body),
                &records,
                1
            )
            .unwrap()
            .0,
            Stop::Forbidden,
            "{user} {owner}"
        );
    }
    let request = upload(AUTHORITY, PERSONA, PERSONA, "1761118161", &body);
    for (from, to) in [
        ("image/jpeg", "application/octet-stream"),
        ("ownerType=2", "ownerType=1"),
        ("subrecordupdate=false", "subrecordupdate=true"),
        ("PUT ", "DELETE "),
    ] {
        assert!(at(&swap(&request, from, to), &records, 1).is_err(), "{to}");
    }
    let qualified = "1".repeat(nfs_storage::records::Category::Screenshots.max_name_bytes() + 1);
    assert!(
        at(
            &upload(AUTHORITY, PERSONA, PERSONA, &qualified, b"x"),
            &records,
            1
        )
        .is_err()
    );
    // The largest observed picture (308,270 bytes) fits with margin; the
    // bound is the record bound.
    const { assert!(308_270 * 3 / 2 < MAX_BODY_BYTES) };
    let largest = jpeg(MAX_BODY_BYTES, 6);
    let accepted = upload(AUTHORITY, PERSONA, PERSONA, "1761118161", &largest);
    assert_eq!(at(&accepted, &records, 2).unwrap().0, Stop::Stored);
    let over = upload(
        AUTHORITY,
        PERSONA,
        PERSONA,
        "1761118193",
        &jpeg(MAX_BODY_BYTES + 1, 6),
    );
    assert_eq!(at(&over, &records, 3), Err(Stop::BodyLimit));
    assert_eq!(
        at(&download(PERSONA, PERSONA, "1761118193"), &records, 4)
            .unwrap()
            .0,
        Stop::MissingRecord
    );
    // Without account storage nothing is acknowledged.
    assert_eq!(
        at(&request, &LocalRecords::new(PERSONA, ACCOUNT).unwrap(), 5),
        Err(Stop::UnsupportedRequest)
    );
}

/// Read one HTTP response (head and `Content-Length` body) from a kept-alive
/// connection, without waiting for it to close.
async fn read_reply(client: &mut TcpStream, buffer: &mut Vec<u8>) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = std::str::from_utf8(&buffer[..end])
                .unwrap()
                .to_ascii_lowercase();
            let length: usize = head
                .split("\r\n")
                .find_map(|l| l.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            if buffer.len() >= end + 4 + length {
                return buffer.drain(..end + 4 + length).collect();
            }
        }
        let mut chunk = [0u8; 4096];
        let n = timeout_at(deadline, client.read(&mut chunk))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0, "the connection closed before the reply");
        buffer.extend_from_slice(&chunk[..n]);
    }
}

/// F3 (findings lane, 2026-11-03): the official ByteVault service answered
/// record requests without a `connection` header and kept the connection
/// for the next request, closing it 36.0 s after the last reply (E1283
/// packet listings). The client's post-race upload sequence (`PUT <RECN>`,
/// `PUT <RECN>p`, later `GET`s) completes on one connection; the host closes
/// it when idle, and at once when the client asks to close.
#[tokio::test]
async fn the_upload_sequence_reuses_one_kept_alive_connection() {
    let (_temp, records) = setup();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let authority = address.to_string();
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let served = {
        let records = records.clone();
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        )
    };
    let picture = jpeg(154_835, 0x5a);
    let thumbnail = jpeg(48_000, 0x33);
    let mut buffer = Vec::new();
    let mut statuses = Vec::new();
    for request in [
        upload(&authority, PERSONA, PERSONA, "1761118161", &picture),
        upload(&authority, PERSONA, PERSONA, "1761118161p", &thumbnail),
        swap(
            &download(PERSONA, PERSONA, "1761118161p"),
            AUTHORITY,
            &authority,
        ),
        swap(&download(PERSONA, PERSONA, "0002p"), AUTHORITY, &authority),
        // The repeat of the event overwrites on the same connection.
        upload(&authority, PERSONA, PERSONA, "1761118161", &picture),
    ] {
        for chunk in request.chunks(16 * 1024) {
            client.write_all(chunk).await.unwrap();
        }
        let reply = read_reply(&mut client, &mut buffer).await;
        let (status, headers, _) = parts(&reply);
        assert!(
            !headers.iter().any(|(k, _)| k == "connection"),
            "{status}: kept alive"
        );
        statuses.push(status);
    }
    assert_eq!(
        statuses,
        [
            "HTTP/1.1 200 OK",
            "HTTP/1.1 200 OK",
            "HTTP/1.1 200 OK",
            "HTTP/1.1 404 Not Found",
            "HTTP/1.1 200 OK"
        ]
    );
    // Idle: the host closes the connection (100 ms in this test, 36 s live).
    let mut tail = Vec::new();
    timeout_at(
        Instant::now() + Duration::from_secs(5),
        client.read_to_end(&mut tail),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(tail.is_empty());
    let served = served.await.unwrap();
    assert_eq!(
        served.stops,
        [
            Stop::Stored,
            Stop::Stored,
            Stop::Record,
            Stop::MissingRecord,
            Stop::Stored,
            Stop::Idle
        ]
    );
    assert_eq!(IDLE, Duration::from_secs(36));

    // A client that asks to close gets `Connection: close` and the close.
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let served = {
        let records = records.clone();
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        )
    };
    let request = swap(
        &download(PERSONA, PERSONA, "1761118161p"),
        "X-USER-TYPE",
        "Connection: close\r\nX-USER-TYPE",
    );
    let request = swap(&request, AUTHORITY, &authority);
    client.write_all(&request).await.unwrap();
    let mut reply = Vec::new();
    timeout_at(
        Instant::now() + Duration::from_secs(5),
        client.read_to_end(&mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    let (status, headers, _) = parts(&reply);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert!(headers.contains(&("connection".into(), "close".into())));
    assert_eq!(served.await.unwrap().stops, [Stop::Record]);

    // Two requests in one write are answered in order.
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let served =
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        );
    let mut both = swap(
        &download(PERSONA, PERSONA, "1761118161"),
        AUTHORITY,
        &authority,
    );
    both.extend(swap(
        &download(PERSONA, PERSONA, "missing"),
        AUTHORITY,
        &authority,
    ));
    client.write_all(&both).await.unwrap();
    let mut buffer = Vec::new();
    let first = read_reply(&mut client, &mut buffer).await;
    let second = read_reply(&mut client, &mut buffer).await;
    assert!(first.starts_with(b"HTTP/1.1 200 OK\r\n"));
    assert!(second.starts_with(b"HTTP/1.1 404 Not Found\r\n"));
    drop(client);
    assert_eq!(
        served.await.unwrap().stops,
        [Stop::Record, Stop::MissingRecord, Stop::PeerClosed]
    );
}

/// A kept-alive connection is bounded: it closes after `MAX_EXCHANGES`
/// requests, and a refused request still closes it at once.
#[tokio::test]
async fn a_kept_alive_connection_is_bounded() {
    let (_temp, records) = setup();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let authority = address.to_string();
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let served = {
        let records = records.clone();
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        )
    };
    let request = swap(
        &download(PERSONA, PERSONA, "missing"),
        AUTHORITY,
        &authority,
    );
    let mut buffer = Vec::new();
    for _ in 0..MAX_EXCHANGES {
        client.write_all(&request).await.unwrap();
        read_reply(&mut client, &mut buffer).await;
    }
    let mut tail = Vec::new();
    timeout_at(
        Instant::now() + Duration::from_secs(5),
        client.read_to_end(&mut tail),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(tail.is_empty());
    let stops = served.await.unwrap().stops;
    assert_eq!(stops.len(), MAX_EXCHANGES + 1);
    assert_eq!(stops.last(), Some(&Stop::ExchangeLimit));

    // Another owner's record is refused and the connection closes.
    let mut client = TcpStream::connect(address).await.unwrap();
    let (stream, _) = listener.accept().await.unwrap();
    let served =
        tokio::spawn(
            async move { serve_one(stream, &records, &[1; 32], Duration::from_secs(5)).await },
        );
    client
        .write_all(&swap(
            &download(PERSONA, PERSONA + 1, "x"),
            AUTHORITY,
            &authority,
        ))
        .await
        .unwrap();
    let mut reply = Vec::new();
    timeout_at(
        Instant::now() + Duration::from_secs(5),
        client.read_to_end(&mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(reply.starts_with(b"HTTP/1.1 403 Forbidden\r\n"));
    assert_eq!(served.await.unwrap().stops, [Stop::Forbidden]);
}
