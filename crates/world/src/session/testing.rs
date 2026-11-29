// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A constructed client and a session ready to send replication, for the
//! session tests and for flow tests in dependent crates (feature
//! `test-support`). Synthetic key, MAC template, identities and words; no
//! captured bytes. This is not a game client and validates no loading.
use super::*;
use crate::{
    application::{Fixed, HOST_SELECTOR},
    crypto::session_key,
    transport::{self, Header, Part},
};
use nfs_protocol::world::{
    admission::{Decoded as Admission, Message, type_zero::Client5},
    challenge::{OpaqueAnswer16, Request13},
};

pub const CLIENT: u32 = 0x0102_0304;
pub const HOST: u32 = 0x0a0b_0c0d;
pub const CLIENT_INDEX: u16 = 9;
pub const HOST_INDEX: u16 = 0;
pub const TOKEN: u32 = 0x5151_0001;

pub fn codec() -> Codec {
    let key = session_key(
        "11111111-2222-3333-4444-555555555555",
        "66666666-7777-8888-9999-aaaaaaaaaaaa",
    )
    .unwrap();
    Codec::new(key, std::array::from_fn(|i| (i * 5) as u8)).unwrap()
}

pub struct Client {
    codec: Codec,
    tx: u16,
    unreliable: u32,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        Self {
            codec: codec(),
            tx: 0,
            unreliable: 128,
        }
    }
    pub fn send(&mut self, header: Header, bytes: Vec<u8>) -> Vec<u8> {
        let wire = self
            .codec
            .encode(header, &[Part { channel: 0, bytes }])
            .unwrap();
        let header_len = match header {
            Header::Initial { .. } => 11,
            Header::Ordinary { .. } => 4,
        };
        self.tx = transport::advance(self.tx, wire.len() - header_len).unwrap();
        wire
    }
    pub fn request(&mut self) -> Vec<u8> {
        let header = Header::Initial {
            sender: CLIENT,
            index: CLIENT_INDEX,
            peer_known: false,
            cursor: self.tx,
        };
        self.send(
            header,
            [1, TOKEN, CLIENT]
                .iter()
                .flat_map(|w| w.to_be_bytes())
                .collect(),
        )
    }
    pub fn ordinary(&self) -> Header {
        Header::Ordinary {
            index: HOST_INDEX,
            cursor: self.tx,
        }
    }
    pub fn confirm(&mut self) -> Vec<u8> {
        let header = self.ordinary();
        self.send(
            header,
            [2, TOKEN].iter().flat_map(|w| w.to_be_bytes()).collect(),
        )
    }
    pub fn close(&mut self) -> Vec<u8> {
        let header = self.ordinary();
        self.send(
            header,
            [3, TOKEN].iter().flat_map(|w| w.to_be_bytes()).collect(),
        )
    }
    pub fn sync(&mut self, now: u32) -> Vec<u8> {
        let mut inner = 256u32.to_be_bytes().to_vec();
        inner.extend_from_slice(&256u32.to_be_bytes());
        inner.extend_from_slice(&now.to_be_bytes());
        inner.extend_from_slice(&(now + 3).to_be_bytes());
        inner.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 16, 0x40]);
        let header = self.ordinary();
        self.send(header, inner)
    }
    pub fn app(&mut self, body: &[u8]) -> Vec<u8> {
        let mut inner = self.unreliable.to_be_bytes().to_vec();
        self.unreliable += 1;
        inner.extend_from_slice(&256u32.to_be_bytes());
        inner.extend_from_slice(body);
        inner.push(6);
        let header = self.ordinary();
        self.send(header, inner)
    }
    pub fn open(&self, wire: &[u8]) -> Option<Vec<u8>> {
        let inner = self.codec.decode(wire).unwrap().parts[0].bytes.clone();
        let parsed = crate::link::parse(&inner).unwrap();
        parsed
            .envelopes
            .iter()
            .find(|e| e.kind == 6)
            .map(|e| e.body.to_vec())
    }
}

/// Reassemble the application frames in one host poll using the constructed client's codec.
pub fn host_frames(client: &Client, wires: &[Vec<u8>]) -> Vec<(Vec<u8>, usize)> {
    let mut assembler = nfs_protocol::world::fragment::Assembler::new(1 << 20).unwrap();
    let mut frames = Vec::new();
    for wire in wires {
        let Some(body) = client.open(wire) else {
            continue;
        };
        let e = nfs_protocol::world::envelope::ZeroTail::new(1600)
            .unwrap()
            .decode(&body)
            .unwrap();
        let Ok(nfs_protocol::world::payload::Route::Queued { body: q, .. }) =
            nfs_protocol::world::payload::Route::decode(e.payload())
        else {
            continue;
        };
        let fragment = nfs_protocol::world::fragment::Fragment::decode(q).unwrap();
        if let Ok(nfs_protocol::world::fragment::Outcome::Complete(f)) = assembler.push(fragment) {
            frames.push((f.data().bytes().to_vec(), f.data().len()));
        }
    }
    frames
}

pub fn client5(client_fresh: u32) -> Vec<u8> {
    Client5 {
        peer_echo: 0x4444_4444,
        client_fresh,
        client_selector: 7,
        callback: vec![],
    }
    .new_body(HOST_SELECTOR)
    .unwrap()
}

pub fn message_frame(number: u16, index: u8, width: usize, value: u64) -> Vec<u8> {
    let mut w = crate::bits::BitWriter::new();
    w.put(0b10, 6)
        .put(1, 4)
        .put(0, 1)
        .put(1, 1)
        .put(0, 3)
        .put(u64::from(number.saturating_sub(2) & 127), 7);
    w.put(u64::from(index), 7).put(value, width).put(0, 1);
    w.align();
    let mut queued = crate::bits::BitWriter::new();
    queued
        .put(0, 1)
        .put(0, 1)
        .put(u64::from(number), 16)
        .put(0, 6)
        .put(w.len() as u64, 15)
        .put(1, 1)
        .put_span(w.span());
    crate::application::sequenced(HOST_SELECTOR, number, 0, 0, &queued)
}

struct Accept;

impl Listener for Accept {
    fn frame(&mut self, _: application::Queued<'_>) -> bool {
        true
    }
}

/// A session past the transport, admission, state and time exchange, with
/// `levels` reported loaded, at the returned world time. Delivery is assumed
/// (`Policy::assume_delivered`), so the host's own send pacing is the only
/// limit on what it sends: one replication frame per interval, as live.
pub fn sending_host(levels: impl IntoIterator<Item = u16>) -> (Host, u64) {
    let (host, _, now) = sending_host_with_client(levels);
    (host, now)
}

/// The handler mask of every host frame in one poll's datagrams, in send
/// order (bit 1 messages, bit 2 movement, bit 3 replication, bits 4 and 5
/// the two file handlers).
pub fn host_masks(client: &Client, wires: &[Vec<u8>]) -> Vec<u8> {
    host_frames(client, wires)
        .into_iter()
        .map(|(bytes, len)| {
            let span = nfs_protocol::world::BitSpan::new(&bytes, 0, len).expect("frame span");
            crate::frame::parse_prefix(span, crate::frame::Direction::FromHost)
                .expect("host frame")
                .mask
        })
        .collect()
}

/// [`sending_host`] with the constructed client that can open its datagrams.
pub fn sending_host_with_client(levels: impl IntoIterator<Item = u16>) -> (Host, Client, u64) {
    let mut host = Host::new(
        codec(),
        Ids {
            client: CLIENT,
            host: HOST,
            host_index: HOST_INDEX,
        },
        Policy {
            assume_delivered: true,
            ..Policy::default()
        },
        Box::new(Fixed::new([0x1111_1111, 0x2222_2222, 0x3333_3333])),
    )
    .expect("synthetic identities");
    let mut client = Client::new();
    let mut listener = Accept;
    host.receive(&client.request(), 1_000, &mut listener);
    host.receive(&client.confirm(), 1_010, &mut listener);
    host.receive(&client.sync(1_010), 1_020, &mut listener);
    host.receive(
        &client.app(&Request13::new([1, 2]).encode()),
        1_100,
        &mut listener,
    );
    host.receive(
        &client.app(&OpaqueAnswer16::new([1; 20], &[]).expect("answer").encode()),
        1_110,
        &mut listener,
    );
    host.receive(
        &client.app(
            &Admission::new(Message::Client2 {
                peer_token: 0x4444_4444,
                engine_echo: 0x2222_2222,
                opaque: vec![1; 45],
            })
            .expect("client2")
            .encode()
            .expect("client2"),
        ),
        1_120,
        &mut listener,
    );
    host.receive(&client.app(&client5(0x5555_5555)), 1_130, &mut listener);
    let frame = [0x5a; 29];
    let mut queued = crate::bits::BitWriter::new();
    queued
        .put(0, 1)
        .put(0, 1)
        .put(0, 16)
        .put(0, 6)
        .put(232, 15)
        .put(1, 1);
    queued.put_span(nfs_protocol::world::BitSpan::new(&frame, 0, 232).expect("frame"));
    let body = crate::application::sequenced(HOST_SELECTOR, 1, 0, 0, &queued);
    host.receive(&client.app(&body), 1_150, &mut listener);
    host.receive(
        &client.app(&message_frame(2, crate::frame::EX_STATE, 4, 0)),
        2_250,
        &mut listener,
    );
    let Stage::Running { world, .. } = &mut host.stage else {
        panic!("the constructed exchange establishes the session")
    };
    let now = 2_300;
    // No world content is queued here: its delivery counts as complete.
    world.content_done_ms = Some(now);
    world.state_sent = Some((now, world.state_reports));
    world.time_sent = Some((now, world.state_reports));
    world.client_level_linked = true;
    world.client_time_ready = true;
    world.reported.extend(levels);
    host.level_loaded = Some(frame::LevelLoadedAck {
        level: b"test/level/long-enough-for-two-chunks".to_vec(),
        identity: [4; 16],
    });
    (host, client, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sending_host_sends_one_replication_frame_per_interval() {
        let (mut host, now) = sending_host([]);
        let Stage::Running { world, .. } = &host.stage else {
            panic!("running")
        };
        assert!(world.initialized.is_some(), "initialized");
        for _ in 0..3 {
            host.queue_replication(Section {
                float_bits: None,
                flag: false,
                deleted: vec![],
                setup: None,
                records: vec![],
            })
            .unwrap();
        }
        let mut sent = Vec::new();
        for tick in 1..=6 {
            let at = now + tick * 50;
            if host
                .poll(at)
                .events
                .iter()
                .any(|e| matches!(e, Event::Replication { .. }))
            {
                sent.push(at);
            }
        }
        assert_eq!(sent.len(), 3, "{sent:?}");
        assert!(sent.windows(2).all(|w| w[1] - w[0] >= 50));
    }
}
