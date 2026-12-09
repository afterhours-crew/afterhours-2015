// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

std::thread_local! {
    static CLIENT_PADDING: std::cell::Cell<u64> = const { std::cell::Cell::new(0b0100110) };
}

pub(super) fn client_padding() -> u64 {
    CLIENT_PADDING.get()
}

/// One client frame reporting every car's movement (the human's own car and
/// the AI cars it simulates), as the client sends it.
pub(super) fn movement(
    cars: &[(u16, nfs_world::replication::vehicle::Physics)],
) -> nfs_world::bits::BitWriter {
    use nfs_world::{bits::BitWriter, frame, replication::vehicle::movement::Sample};
    let encoded: Vec<_> = cars
        .iter()
        .map(|(id, physics)| {
            let (header, body) = Sample {
                physics: physics.clone(),
                flag: true,
            }
            .encode()
            .unwrap();
            (*id, header, body)
        })
        .collect();
    let mut wire = BitWriter::new();
    wire.put(1 << frame::MOVEMENT, 6)
        .put_span(encoded[0].1.span())
        .put(encoded.len() as u64, 6);
    for (id, _, body) in &encoded {
        wire.put((*id).into(), 16)
            .put(0, 4)
            .put(body.len() as u64, 16)
            .put_span(body.span());
    }
    wire.align();
    wire
}

/// A client zone report (REQUEST or RELEASE) on the SpawnPoints endpoint.
pub(super) fn zone_report(
    endpoint: nfs_world::participants::Endpoint,
    participant: u16,
    method: u32,
    token: u32,
) -> nfs_world::bits::BitWriter {
    let mut payload = nfs_world::bits::BitWriter::new();
    payload
        .put(endpoint.selector.into(), 9)
        .put(method.into(), 32)
        .put(6.0f64.to_bits(), 64)
        .put(token.into(), 32)
        .align();
    let mut request = nfs_world::bits::BitWriter::new();
    request
        .put(0, 32)
        .put(0, 32)
        .put(2, 8)
        .put(endpoint.scene.into(), 13)
        .put(participant.into(), 13)
        .put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    request
}

/// A real world session for queue tests: the flush and its admission run on
/// it exactly as in the world loop (synthetic key and MAC template).
pub(super) fn session_host() -> nfs_world::session::Host {
    let key = nfs_world::crypto::session_key(
        "11111111-2222-3333-4444-555555555555",
        "66666666-7777-8888-9999-aaaaaaaaaaaa",
    )
    .unwrap();
    let codec =
        nfs_world::transport::Codec::new(key, std::array::from_fn(|i| (i * 5) as u8)).unwrap();
    nfs_world::session::Host::new(
        codec,
        nfs_world::session::Ids {
            client: 0x0102_0304,
            host: 0x0a0b_0c0d,
            host_index: 0,
        },
        nfs_world::application::Policy::default(),
        Box::new(nfs_world::application::Fixed::new([1, 2, 3])),
    )
    .unwrap()
}

/// A sending session that has received the listener's world, and its clock.
pub(super) fn session_with_world(
    listener: &super::PlayerListener,
) -> (nfs_world::session::Host, u64) {
    let (host, _, clock) = session_with_world_and_client(listener);
    (host, clock)
}

/// [`session_with_world`] with the client that can open the host's datagrams.
pub(super) fn session_with_world_and_client(
    listener: &super::PlayerListener,
) -> (
    nfs_world::session::Host,
    nfs_world::session::testing::Client,
    u64,
) {
    use nfs_world::replication::Initial;
    let snapshot = listener.players.objects().snapshot();
    let levels: Vec<u16> = snapshot
        .iter()
        .filter_map(|record| match &record.initial {
            Some(Initial::SubLevel { prefix, .. }) => Some(prefix.level_id),
            _ => None,
        })
        .collect();
    let (mut host, client, mut clock) =
        nfs_world::session::testing::sending_host_with_client(levels);
    for section in
        super::split_scenes(snapshot, nfs_world::application::OUTBOUND_FRAME_BITS - 104).unwrap()
    {
        host.queue_replication(section).unwrap();
    }
    while host.replication_progress().1 > 0 {
        clock += 50;
        host.poll(clock);
        assert!(clock < 10_000, "the world snapshot drains");
    }
    (host, client, clock)
}

/// What the flush refused: the queue, the session error and the held entry.
pub(super) type Refused = (
    &'static str,
    Option<nfs_world::session::Error>,
    Option<Box<(super::Section, Vec<nfs_world::participants::HostRpc>)>>,
);

/// Flush the listener's owned output into `host` with the world loop's code.
pub(super) fn flush(
    listener: &mut super::PlayerListener,
    host: &mut nfs_world::session::Host,
) -> Result<(), Refused> {
    crate::net::flush_owned(listener, host, 1)
        .map_err(|refused| (refused.queue, refused.error, refused.entry))
}

/// The world loop's flush followed by its Speedwall handoff.
pub(super) fn flush_with_speedwalls(
    listener: &mut super::PlayerListener,
    host: &mut nfs_world::session::Host,
) -> Result<(), String> {
    flush(listener, host).map_err(|refused| format!("{refused:?}"))?;
    crate::net::queue_speedwalls(listener, host, 1).map_err(|end| format!("{end:?}"))
}

/// Everything a scenario left for the world host must be sendable: the host
/// closes the session on a section or call it cannot encode (E1180), on a
/// section or entry the session does not admit once stamped (E1186, E1188),
/// and on a call naming an object the client was never given.
/// Queue lengths before a step, so only that step's own output is checked
/// (scenarios fill the queues with placeholders to simulate backpressure).
pub(super) fn queued(listener: &super::PlayerListener) -> [usize; 3] {
    [
        listener.outbound.sections.len(),
        listener.outbound.rpcs.len(),
        listener.outbound.entries.len(),
    ]
}

pub(super) fn assert_wire_ready(listener: &super::PlayerListener, before: [usize; 3]) {
    let entries = || listener.outbound.entries.iter().skip(before[2]);
    let sections = listener
        .outbound
        .sections
        .iter()
        .skip(before[0])
        .chain(entries().map(|(section, _)| section));
    let mut deleted_now = std::collections::BTreeSet::new();
    for section in sections {
        if let Err(error) = section.encode() {
            panic!("unsendable section {error:?}: {section:?}");
        }
        deleted_now.extend(section.deleted.iter().copied());
    }
    let admitted = listener
        .outbound
        .sections
        .iter()
        .skip(before[0])
        .map(|section| (section, &[][..]))
        .chain(entries().map(|(section, calls)| (section, calls.as_slice())));
    for (section, calls) in admitted {
        assert!(
            super::entry_admitted(section, calls),
            "the session refuses this {:?}-bit entry ({} records, {} calls)",
            nfs_world::session::queued_replication_bits(section, calls),
            section.records.len(),
            calls.len()
        );
    }
    let calls = listener
        .outbound
        .rpcs
        .iter()
        .skip(before[1])
        .chain(entries().flat_map(|(_, calls)| calls));
    for &call in calls {
        if let Err(error) = call.encode() {
            panic!("unsendable call {error:?}: {call:?}");
        }
        // A call may name an object this step retires: its deletion is
        // queued after the call (departures before the deletion section).
        for object in call.objects() {
            assert!(
                listener.players.objects().get(object).is_some() || deleted_now.contains(&object),
                "call names object {object} the world does not hold: {call:?}"
            );
        }
    }
}

/// Exercise each complete scenario with zero and native nonzero alignment.
/// The setting is local to this test thread; each invocation gets fresh owners.
pub(super) fn with_native_padding(test: impl Fn()) {
    for padding in [0, 0b0100110, 0b1000000, 0b1111111] {
        CLIENT_PADDING.set(padding);
        test();
    }
    CLIENT_PADDING.set(0b0100110);
}

/// The WARN and ERROR lines `run` writes through `tracing` on this thread.
pub(super) fn warnings<T>(run: impl FnOnce() -> T) -> (T, String) {
    #[derive(Clone, Default)]
    struct Lines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Lines {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    crate::diagnostics::testing::share_callsite_interest();
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .without_time()
        .with_max_level(tracing::Level::WARN)
        .finish();
    let out = tracing::subscriber::with_default(subscriber, run);
    let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    (out, text)
}
