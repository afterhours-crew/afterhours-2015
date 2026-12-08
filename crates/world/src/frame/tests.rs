// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

#[test]
fn client_movement_keeps_clock_component_boundaries_and_neighboring_messages() {
    let mut header = BitWriter::new();
    header.put(0x12345678, 32).put(0x90abcdef, 32).put(47, 32);
    let mut a = BitWriter::new();
    a.put(0x1a73, 13);
    let mut b = BitWriter::new();
    b.put(5, 3);
    let reports = Movement {
        header: Some(header.span()),
        records: vec![
            MovementRecord {
                id: 700,
                component: 0,
                data: a.span(),
            },
            MovementRecord {
                id: 65535,
                component: 15,
                data: b.span(),
            },
        ],
    };
    let encoded = Builder::new()
        .messages(
            None,
            vec![Group {
                channel: 1,
                sequence: None,
                messages: vec![Message::State(1)],
            }],
        )
        .client_movement(reports.clone())
        .build()
        .unwrap();
    let parsed = parse(encoded.span(), Direction::FromClient).unwrap();
    assert!(parsed.complete);
    assert_eq!(parsed.mask, 6);
    assert_eq!(
        parsed.messages.unwrap().groups[0].messages,
        vec![Message::State(1)]
    );
    let decoded = parsed.movement.unwrap();
    let decoded_header = decoded.header.unwrap();
    assert_eq!(decoded_header.len(), 96);
    for offset in [0, 32, 64] {
        assert_eq!(
            decoded_header.read_u32(offset, 32),
            header.span().read_u32(offset, 32)
        );
    }
    assert_eq!(decoded.records.len(), reports.records.len());
    for (actual, expected) in decoded.records.iter().zip(&reports.records) {
        assert_eq!(
            (actual.id, actual.component, actual.data.len()),
            (expected.id, expected.component, expected.data.len())
        );
        assert_eq!(
            actual.data.read_u32(0, actual.data.len() as u8),
            expected.data.read_u32(0, expected.data.len() as u8)
        );
    }
    assert!(
        parse(
            encoded.span().slice(0, encoded.len() - 8).unwrap(),
            Direction::FromClient
        )
        .is_err()
    );

    let alone = Builder::new().client_movement(reports).build().unwrap();
    assert_eq!(bits(&alone, 6, 32), 0x12345678);
    assert_eq!(bits(&alone, 70, 32), 47);
    assert_eq!(bits(&alone, 102, 6), 2);
    assert_eq!(bits(&alone, 108, 16), 700);
    assert_eq!(bits(&alone, 128, 16), 13);
    assert_eq!(bits(&alone, 144, 13), 0x1a73);
    assert_eq!(bits(&alone, 157, 16), 65535);
}

#[test]
fn client_movement_rejects_unrepresentable_lengths_and_selectors() {
    let mut header = BitWriter::new();
    header.put_bytes(&[0; 12]);
    let mut body = BitWriter::new();
    body.put_bytes(&[0; 8192]);
    let record = MovementRecord {
        id: 1,
        component: 0,
        data: body.span().slice(0, 1).unwrap(),
    };
    let build = |header, records| {
        Builder::new()
            .client_movement(Movement { header, records })
            .build()
    };
    assert!(build(None, vec![]).is_err());
    for length in [0, 95] {
        assert!(build(Some(header.span().slice(0, length).unwrap()), vec![]).is_err());
    }
    assert!(build(Some(header.span()), vec![record.clone(); 64]).is_err());
    assert!(
        build(
            Some(header.span()),
            vec![MovementRecord {
                component: 16,
                ..record.clone()
            }]
        )
        .is_err()
    );
    assert!(
        build(
            Some(header.span()),
            vec![MovementRecord {
                data: body.span(),
                ..record.clone()
            }]
        )
        .is_err()
    );
    let full = build(Some(header.span()), vec![record; 63]).unwrap();
    assert_eq!(
        parse(full.span(), Direction::FromClient)
            .unwrap()
            .movement
            .unwrap()
            .records
            .len(),
        63
    );
}

#[test]
fn challenge_progress_preserves_native_words_flags_and_following_message() {
    let expected = ChallengeProgress {
        entries: vec![
            ChallengeProgressEntry {
                words: [0x80000000, 0xffffffff, 0x7fc01234],
                flag: true,
            },
            ChallengeProgressEntry {
                words: [9, 0, 42],
                flag: false,
            },
        ],
        trailing_word: 0xabcdef01,
    };
    // Independently written schema, including the final word after the list.
    let mut wire = BitWriter::new();
    wire.put(2, 32)
        .put(0x80000000, 32)
        .put(0xffffffff, 32)
        .put(0x7fc01234, 32)
        .put(1, 1);
    wire.put(9, 32)
        .put(0, 32)
        .put(42, 32)
        .put(0, 1)
        .put(0xabcdef01, 32);
    let mut reader = Reader {
        span: wire.span(),
        pos: 0,
    };
    assert_eq!(
        message(&mut reader, EX_CHALLENGE_PROGRESS).unwrap(),
        Message::ChallengeProgress(expected.clone())
    );
    assert_eq!(reader.pos, 258);
    for end in 0..wire.len() {
        let mut reader = Reader {
            span: wire.span().slice(0, end).unwrap(),
            pos: 0,
        };
        assert_eq!(
            message(&mut reader, EX_CHALLENGE_PROGRESS),
            Err(Error::Truncated)
        );
    }
    let mut encoded = BitWriter::new();
    Builder::put_message(&mut encoded, &Message::ChallengeProgress(expected.clone())).unwrap();
    let mut whole = BitWriter::new();
    whole.put(76, 7).put_span(wire.span());
    assert_eq!(encoded, whole);
    let messages = vec![Message::ChallengeProgress(expected), Message::Sentinel(-7)];
    let frame = Builder::new()
        .messages(
            None,
            vec![Group {
                channel: 0,
                sequence: Some(0),
                messages: messages.clone(),
            }],
        )
        .build()
        .unwrap();
    let decoded = parse(frame.span(), Direction::FromHost).unwrap();
    assert!(decoded.complete);
    assert_eq!(decoded.messages.unwrap().groups[0].messages, messages);
}

#[test]
fn challenge_progress_empty_and_count_bounds_are_explicit() {
    let empty = Message::ChallengeProgress(ChallengeProgress {
        entries: vec![],
        trailing_word: 17,
    });
    let mut wire = BitWriter::new();
    wire.put(0, 32).put(17, 32);
    assert_eq!(
        assembled_message(EX_CHALLENGE_PROGRESS, wire.bytes()).unwrap(),
        empty
    );
    wire.put(0, 8);
    assert_eq!(
        assembled_message(EX_CHALLENGE_PROGRESS, wire.bytes()),
        Err(Error::Shape)
    );
    for count in [MAX_CHALLENGE_PROGRESS_ENTRIES as u32 + 1, u32::MAX] {
        let mut wire = BitWriter::new();
        wire.put(u64::from(count), 32);
        let mut reader = Reader {
            span: wire.span(),
            pos: 0,
        };
        assert_eq!(
            message(&mut reader, EX_CHALLENGE_PROGRESS),
            Err(Error::Bound)
        );
    }
    let entry = ChallengeProgressEntry {
        words: [0; 3],
        flag: false,
    };
    let oversized = Message::ChallengeProgress(ChallengeProgress {
        entries: vec![entry.clone(); MAX_CHALLENGE_PROGRESS_ENTRIES + 1],
        trailing_word: 0,
    });
    assert_eq!(
        Builder::put_message(&mut BitWriter::new(), &oversized),
        Err(Error::Bound)
    );
    let maximum = Message::ChallengeProgress(ChallengeProgress {
        entries: vec![entry; MAX_CHALLENGE_PROGRESS_ENTRIES],
        trailing_word: 7,
    });
    let mut wire = BitWriter::new();
    Builder::put_message(&mut wire, &maximum).unwrap();
    let mut reader = Reader {
        span: wire.span().after(7).unwrap(),
        pos: 0,
    };
    assert_eq!(
        message(&mut reader, EX_CHALLENGE_PROGRESS).unwrap(),
        maximum
    );
    assert_eq!(reader.rest().unwrap().len(), 0);
}

fn bits(w: &BitWriter, offset: usize, width: u8) -> u32 {
    w.span().read_u32(offset, width).unwrap()
}

#[test]
fn file_start_and_finish_after_object_records_are_resumed_atomically() {
    use crate::{files::Record, replication::section::Bindings};
    let start = Record::Start {
        name: b"Items".to_vec(),
        bytes: 256,
    };
    let mut w = BitWriter::new();
    w.put(0b11_1000, 6)
        .put(0, 1)
        .put(0, 1)
        .put(1, 13)
        .put(0, 1)
        .put(1, 13)
        .put(1, 1)
        .put(4, 5)
        .put(0, 1);
    let section_bits = w.len() - 6;
    w.put_span(start.encode(None).unwrap().span());
    let before_finish = w.len();
    w.put_span(Record::Finish.encode(None).unwrap().span());
    let end = w.len();
    w.align();
    let mut frame = parse(w.span(), Direction::FromClient).unwrap();
    assert!(!frame.complete && frame.files.is_empty());
    let decoded = Bindings::from_client(1)
        .unwrap()
        .decode(w.span().after(6).unwrap())
        .unwrap();
    assert_eq!(decoded.bits, section_bits);
    assert_eq!(
        frame
            .finish_ghost(w.span(), decoded.bits, [None; 2])
            .unwrap(),
        end
    );
    assert!(frame.complete);
    assert_eq!(frame.files, [(4, start), (5, Record::Finish)]);
    let short = BitSpan::new(w.bytes(), 0, before_finish + 1).unwrap();
    let mut incomplete = parse(short, Direction::FromClient).unwrap();
    assert!(
        incomplete
            .finish_ghost(short, decoded.bits, [None; 2])
            .is_err()
    );
    assert!(!incomplete.complete && incomplete.files.is_empty());
    w.put(0, 8);
    let mut extra = parse(w.span(), Direction::FromClient).unwrap();
    assert_eq!(
        extra.finish_ghost(w.span(), decoded.bits, [None; 2]),
        Err(Error::Shape)
    );
    assert!(extra.files.is_empty());
}

#[test]
fn file_blocks_after_ghost_require_the_previously_observed_start() {
    use crate::files::Record;
    let mut w = BitWriter::new();
    w.put(0b01_1000, 6)
        .put(0, 1)
        .put(0, 1)
        .put(1, 13)
        .put(0, 1)
        .put(1, 13)
        .put(0, 1)
        .put(0, 1);
    let section_bits = w.len() - 6;
    let block = Record::Blocks {
        first: 0,
        blocks: vec![vec![0x5a; 128]],
    };
    w.put_span(block.encode(Some(256)).unwrap().span());
    w.align();
    let mut frame = parse(w.span(), Direction::FromClient).unwrap();
    assert_eq!(
        frame.finish_ghost(w.span(), section_bits, [None; 2]),
        Err(Error::File(crate::files::Error::MissingStart))
    );
    assert!(frame.files.is_empty());
    frame
        .finish_ghost(w.span(), section_bits, [Some(256), None])
        .unwrap();
    assert_eq!(frame.files, [(4, block)]);
}

#[test]
fn initializer_has_independent_field_offsets_and_parses_back() {
    let w = initializer(1800, 60.0, 0);
    assert_eq!(w.len(), 232, "232-bit single-fragment frame");
    let f = |o, n| bits(&w, o, n);
    assert_eq!(f(0, 6), 3, "mask: TimeSync and MessageEX");
    assert_eq!((f(6, 1), f(7, 1)), (1, 0), "init branch, flag 0");
    assert_eq!(f(8, 32), 60.0f32.to_bits());
    assert_eq!((f(40, 8), f(48, 4)), (16, 1));
    assert_eq!(f(52, 32), 5.0f32.to_bits());
    assert_eq!(f(84, 4), 2, "two messages");
    assert_eq!((f(88, 1), f(89, 12)), (1, 1728), "channel state advertised");
    assert_eq!(
        (f(101, 1), f(102, 3), f(105, 7)),
        (1, 0, 0),
        "group, channel 0, sequence 0"
    );
    assert_eq!(f(112, 7), 80);
    assert_eq!(
        (f(119, 1), f(120, 32), f(152, 32)),
        (1, 1800, 60.0f32.to_bits())
    );
    assert_eq!((f(184, 1), f(185, 7)), (1, 56));
    assert_eq!(f(192, 32), u32::MAX, "sentinel -1");
    assert_eq!(
        (f(224, 1), f(225, 7)),
        (0, 0),
        "no more messages; zero alignment"
    );

    let frame = parse(w.span(), Direction::FromHost).unwrap();
    assert_eq!(frame.mask, 3);
    assert_eq!(frame.time_sync, Some(TimeSync::Init(TimeSyncInit::DEFAULT)));
    let m = frame.messages.unwrap();
    assert_eq!(m.state, Some(INITIAL_CHANNEL_STATE));
    assert_eq!(
        m.groups,
        vec![Group {
            channel: 0,
            sequence: Some(0),
            messages: vec![
                Message::Time {
                    flag: true,
                    tick: 1800,
                    time: 60.0
                },
                Message::Sentinel(-1)
            ],
        }]
    );
    assert!(frame.complete && frame.ghost.is_none() && frame.movement.is_none());
}

fn client_frame() -> (BitWriter, Vec<u8>) {
    let inner: Vec<u8> = (0..36).map(|i| i as u8 * 3).collect();
    let builder = Builder::new().messages(
        Some(0),
        vec![Group {
            channel: 0,
            sequence: Some(0),
            messages: vec![
                Message::Chunk {
                    ordinal: 0,
                    target: Some(23),
                    last: false,
                    bytes: inner[..32].to_vec(),
                },
                Message::Chunk {
                    ordinal: 1,
                    target: None,
                    last: true,
                    bytes: inner[32..].to_vec(),
                },
                Message::CreatePlayer {
                    name: b"driver1".to_vec(),
                    flag: true,
                    slot: 0,
                },
            ],
        }],
    );
    let mut w = BitWriter::new();
    w.put(0b1010, 6);
    builder.append(&mut w).unwrap();
    assert_eq!(w.len(), 451, "the message group ends at bit 451");
    w.put(0, 1).put(0, 1).put(1, 13).put(0, 1).put(0x1_2345, 33);
    w.align();
    (w, inner)
}

#[test]
fn client_frame_parses_chunks_create_player_and_the_ghost_prefix() {
    let (w, inner) = client_frame();
    assert_eq!(w.len(), 504, "504-bit frame");
    let frame = parse(w.span(), Direction::FromClient).unwrap();
    assert_eq!(frame.mask, 0b1010);
    assert!(frame.time_sync.is_none() && frame.movement.is_none());
    let m = frame.messages.as_ref().unwrap();
    assert_eq!(m.state, Some(0));
    let [group] = m.groups.as_slice() else {
        panic!()
    };
    assert_eq!((group.channel, group.sequence), (0, Some(0)));
    assert_eq!(group.messages.len(), 3);
    assert_eq!(
        reassemble(&[&group.messages[0], &group.messages[1]]),
        Some((23, inner))
    );
    assert_eq!(
        group.messages[2],
        Message::CreatePlayer {
            name: b"driver1".to_vec(),
            flag: true,
            slot: 0
        }
    );
    let ghost = frame.ghost.as_ref().unwrap();
    assert_eq!(ghost.prefix.record_count(), 1);
    assert!(ghost.prefix.deleted().is_empty());
    assert_eq!(
        ghost.records.len(),
        33 + 4,
        "opaque record bits plus alignment"
    );
    assert!(frame.complete, "Ghost is the last handler");
}

#[test]
fn chunking_round_trips_through_reassembly() {
    for len in [1usize, 31, 32, 33, 64, 86, 252, 651] {
        let bytes: Vec<u8> = (0..len).map(|i| (i * 7) as u8).collect();
        let parts = chunks(85, &bytes).unwrap();
        assert_eq!(parts.len(), len.div_ceil(32));
        assert!(matches!(
            parts[0],
            Message::Chunk {
                ordinal: 0,
                target: Some(85),
                ..
            }
        ));
        let refs: Vec<&Message<'_>> = parts.iter().collect();
        assert_eq!(reassemble(&refs), Some((85, bytes)));
        let group = Group {
            channel: 0,
            sequence: Some(3),
            messages: parts[..parts.len().min(CHUNKS_PER_FRAME)].to_vec(),
        };
        let built = Builder::new()
            .messages(Some(INITIAL_CHANNEL_STATE), vec![group])
            .build()
            .unwrap();
        let parsed = parse(built.span(), Direction::FromHost).unwrap();
        assert_eq!(
            parsed.messages.unwrap().groups[0].messages.len(),
            parts.len().min(15)
        );
    }
    assert!(chunks(85, &[]).is_none());
    assert!(chunks(85, &[0; 32 * 64 + 1]).is_none());
    assert!(chunks(107, &[1]).is_none());
}

#[test]
fn reassembly_rejects_wrong_order_and_bad_chunk_shapes() {
    let (w, _) = client_frame();
    let frame = parse(w.span(), Direction::FromClient).unwrap();
    let g = &frame.messages.as_ref().unwrap().groups[0];
    assert_eq!(reassemble(&[&g.messages[1], &g.messages[0]]), None);
    assert_eq!(reassemble(&[&g.messages[0]]), None, "missing final chunk");
    assert_eq!(reassemble(&[&g.messages[2]]), None);
    let bad = [
        Message::Chunk {
            ordinal: 0,
            target: Some(23),
            last: false,
            bytes: vec![0; 31],
        },
        Message::Chunk {
            ordinal: 1,
            target: Some(23),
            last: true,
            bytes: vec![0; 4],
        },
        Message::Chunk {
            ordinal: 0,
            target: Some(23),
            last: true,
            bytes: vec![],
        },
        Message::CreatePlayer {
            name: vec![],
            flag: false,
            slot: 9,
        },
    ];
    for m in bad {
        let b = Builder::new().messages(
            None,
            vec![Group {
                channel: 1,
                sequence: None,
                messages: vec![m],
            }],
        );
        assert_eq!(b.build().err(), Some(Error::Shape));
    }
    let no_sequence = Builder::new().messages(
        None,
        vec![Group {
            channel: 0,
            sequence: None,
            messages: vec![Message::Empty],
        }],
    );
    assert_eq!(no_sequence.build().err(), Some(Error::Shape));
}

#[test]
fn unknown_shapes_and_truncation_stop_the_parse() {
    let mut w = BitWriter::new();
    w.put(0b10, 6)
        .put(1, 4)
        .put(0, 1)
        .put(1, 1)
        .put(1, 3)
        .put(99, 7);
    assert_eq!(
        parse(w.span(), Direction::FromClient).err(),
        Some(Error::Unsupported(99))
    );
    let mut zero = BitWriter::new();
    zero.put(0b10, 6).put(1, 4).put(0, 1).put(0, 1);
    assert_eq!(
        parse(zero.span(), Direction::FromClient).err(),
        Some(Error::Shape)
    );
    let mut short = BitWriter::new();
    short.put(0b1, 6).put(5, 10);
    assert_eq!(
        parse(short.span(), Direction::FromClient).err(),
        Some(Error::Truncated)
    );
    let mut files = BitWriter::new();
    files.put(0b1_0000, 6).put(1, 2);
    assert_eq!(
        parse(files.span(), Direction::FromClient).err(),
        Some(Error::File(crate::files::Error::Truncated))
    );
    let empty = BitWriter::new();
    assert_eq!(
        parse(empty.span(), Direction::FromClient).err(),
        Some(Error::Truncated)
    );
}

#[test]
fn direction_specific_handlers_and_opaque_bodies_parse() {
    let mut w = BitWriter::new();
    w.put(0b101, 6).put(0x3_0000_0005, 38);
    w.put(0xabcd, 96 - 32).put(0x1234_5678, 32).put(1, 6);
    w.put(0x2a, 16).put(3, 4).put(8, 16).put(0x5a, 8);
    w.align();
    let frame = parse(w.span(), Direction::FromClient).unwrap();
    assert_eq!(frame.time_sync, Some(TimeSync::Sample(0x3_0000_0005)));
    let mv = frame.movement.unwrap();
    assert_eq!(mv.header.unwrap().len(), 96);
    assert_eq!((mv.records[0].id, mv.records[0].component), (0x2a, 3));
    assert_eq!(mv.records[0].data.read_u32(0, 8).unwrap(), 0x5a);
    let mut h = BitWriter::new();
    h.put(0b101, 6).put(0, 1).put(1, 38).put(2, 38).put(3, 38);
    h.put(1, 8).put(7, 16).put(2, 4).put(0xff, 8);
    h.align();
    let frame = parse(h.span(), Direction::FromHost).unwrap();
    assert_eq!(frame.time_sync, Some(TimeSync::Times([1, 2, 3])));
    let mv = frame.movement.unwrap();
    assert!(mv.header.is_none());
    assert_eq!((mv.records[0].id, mv.records[0].data.len()), (7, 8));
    let mut o = BitWriter::new();
    o.put(0b10, 6).put(2, 4).put(0, 1).put(1, 1).put(1, 3);
    o.put(70, 7).put(0xdead_beef, 32).put(1, 1);
    o.put(47, 7)
        .put(0, 32)
        .put(0, 32)
        .put(0, 8)
        .put(2, 9)
        .put(0xbeef, 16)
        .put(0, 1);
    o.align();
    let frame = parse(o.span(), Direction::FromClient).unwrap();
    let g = &frame.messages.unwrap().groups[0];
    assert_eq!((g.channel, g.sequence), (1, None));
    assert!(matches!(g.messages[0], Message::Opaque { index: 70, body } if body.len() == 32));
    assert!(
        matches!(g.messages[1], Message::Opaque { index: 47, body } if body.len() == 64 + 8 + 9 + 16)
    );
    let mut gh = BitWriter::new();
    gh.put(0b11000, 6)
        .put(0, 1)
        .put(0, 1)
        .put(0, 13)
        .put(1, 2)
        .put(0, 10)
        .put(0, 24);
    gh.align();
    let frame = parse(gh.span(), Direction::FromClient).unwrap();
    assert!(frame.complete);
    assert_eq!(frame.files.len(), 1);
    assert_eq!(frame.ghost.unwrap().prefix.record_count(), 0);
}

#[test]
fn host_time_sync_times_build_and_parse() {
    let w = Builder::new()
        .time_sync_times([97228, 97250, 97286])
        .build()
        .unwrap();
    assert_eq!(w.len(), 128, "128-bit Times frames");
    let parsed = parse(w.span(), Direction::FromHost).unwrap();
    assert_eq!(parsed.mask, 1);
    assert_eq!(
        parsed.time_sync,
        Some(TimeSync::Times([97228, 97250, 97286]))
    );
    assert!(parsed.messages.is_none());
}

#[test]
fn state_reports_and_inline_collections_round_trip() {
    let w = Builder::new()
        .messages(
            None,
            vec![Group {
                channel: 0,
                sequence: Some(3),
                messages: vec![Message::State(7)],
            }],
        )
        .build()
        .unwrap();
    assert_eq!(w.len(), 40, "34 bits of content, zero-padded");
    assert_eq!(bits(&w, 22, 7), u32::from(EX_STATE));
    assert_eq!(bits(&w, 29, 4), 7);
    let parsed = parse(w.span(), Direction::FromHost).unwrap();
    assert_eq!(parsed.rest, 34);
    let group = &parsed.messages.unwrap().groups[0];
    assert_eq!(group.messages, vec![Message::State(7)]);
    assert!(
        Builder::new()
            .messages(
                None,
                vec![Group {
                    channel: 0,
                    sequence: Some(0),
                    messages: vec![Message::State(11)],
                }]
            )
            .build()
            .is_err(),
        "values above 10 are not a state report"
    );
    let collection = |enum3: u64| {
        let mut w = BitWriter::new();
        w.put(0b10, 6)
            .put(1, 4)
            .put(0, 1)
            .put(1, 1)
            .put(0, 3)
            .put(0, 7);
        w.put(u64::from(EX_COLLECTION), 7);
        w.put(0x1234, 34).put(1, 32);
        w.put(5, 16)
            .put(6, 16)
            .put(0, 16)
            .put(9, 32)
            .put(254, 8)
            .put(0, 1);
        w.put(enum3, 3).put(0, 32).put(1, 1).put(0, 2).put(0, 32);
        w.put(3, 10).put_bytes(b"abc");
        w.put(0, 1);
        w.align();
        w
    };
    let w = collection(3);
    let parsed = parse(w.span(), Direction::FromHost).unwrap();
    let group = &parsed.messages.unwrap().groups[0];
    assert!(matches!(
        group.messages[0],
        Message::Opaque { index: EX_COLLECTION, body } if body.len() == 34 + 32 + 159 + 34
    ));
    assert_eq!(
        parse(collection(7).span(), Direction::FromHost).err(),
        Some(Error::Shape)
    );
    let mut w = BitWriter::new();
    w.put(6, 34).put(2, 32);
    for h in [7u64, 9] {
        w.put(h, 16)
            .put(h + 1, 16)
            .put(0, 16)
            .put(h + 4, 32)
            .put(254, 8);
        w.put(0, 1)
            .put(3, 3)
            .put(0, 32)
            .put(1, 1)
            .put(0, 2)
            .put(0, 32);
        w.put(0, 10);
    }
    w.align();
    assert_eq!(collection_handles(w.bytes()), Some(vec![7, 9]));
    assert_eq!(collection_handles(&[0xff; 12]), None);
    assert_eq!(
        sublevel_report_ids(BitSpan::new(&[0, 0, 0, 1, 0, 0, 0, 1, 0, 42], 0, 80).unwrap()),
        vec![42]
    );
}

#[test]
fn host_movement_grants_build_in_the_official_layout_and_parse() {
    // E101 host frame at 37986 ms: cars 293 and 294, one selector 0 each.
    let w = Builder::new()
        .movement(vec![(293, vec![0]), (294, vec![0])])
        .build()
        .unwrap();
    assert_eq!(bits(&w, 0, 6), 1 << MOVEMENT);
    assert_eq!(bits(&w, 6, 8), 2);
    assert_eq!(
        (bits(&w, 14, 16), bits(&w, 30, 4), bits(&w, 34, 4)),
        (293, 1, 0)
    );
    assert_eq!(
        (bits(&w, 38, 16), bits(&w, 54, 4), bits(&w, 58, 4)),
        (294, 1, 0)
    );
    assert_eq!(w.len(), 64);
    let parsed = parse(w.span(), Direction::FromHost).unwrap();
    let movement = parsed.movement.unwrap();
    assert_eq!(movement.header, None);
    let records: Vec<_> = movement
        .records
        .iter()
        .map(|r| (r.id, r.data.len(), r.data.read_u32(0, 4).unwrap()))
        .collect();
    assert_eq!(records, vec![(293, 4, 0), (294, 4, 0)]);

    // Combined with messages, the section follows the message groups.
    let both = Builder::new()
        .messages(
            None,
            vec![Group {
                channel: 0,
                sequence: Some(3),
                messages: vec![Message::Empty],
            }],
        )
        .movement(vec![(424, vec![0, 2])])
        .build()
        .unwrap();
    let parsed = parse(both.span(), Direction::FromHost).unwrap();
    assert_eq!(parsed.mask, (1 << MESSAGES) | (1 << MOVEMENT));
    let record = &parsed.movement.unwrap().records[0];
    assert_eq!((record.id, record.data.len()), (424, 8));
    assert_eq!(record.data.read_u32(4, 4).unwrap(), 2);

    for bad in [
        vec![(1, vec![])],
        vec![(1, vec![16])],
        vec![(1, vec![0; 16])],
    ] {
        assert_eq!(
            Builder::new().movement(bad).build().err(),
            Some(Error::Shape)
        );
    }
    let many = (0..=MAX_MOVEMENT_RECORDS as u16)
        .map(|i| (i, vec![0]))
        .collect();
    assert_eq!(
        Builder::new().movement(many).build().err(),
        Some(Error::Bound)
    );
}

#[test]
fn speed_wall_sync_has_its_native_bounded_layout() {
    // Independently packed: value 0x0102_0304_0506_0708, count 2, then two
    // (u32, f32, f32) entries.
    let mut w = BitWriter::new();
    w.put(0x0102_0304, 32).put(0x0506_0708, 32).put(2, 32);
    for (id, a, b) in [(1_761_118_161u32, 117_128f32, 22_087f32), (7, 0., 1.5)] {
        w.put(u64::from(id), 32)
            .put(u64::from(a.to_bits()), 32)
            .put(u64::from(b.to_bits()), 32);
    }
    let bytes = w.bytes().to_vec();
    assert_eq!(bytes.len() * 8, 64 + 32 + 2 * 96);
    let Ok(Message::Opaque { index, body }) = assembled_message(EX_SPEED_WALLS_TO_SERVER, &bytes)
    else {
        panic!("decoded")
    };
    assert_eq!(
        (index, body.len()),
        (EX_SPEED_WALLS_TO_SERVER, 64 + 32 + 2 * 96)
    );
    // A truncated entry, trailing whole bytes and an oversized count are refused.
    assert_eq!(
        assembled_message(EX_SPEED_WALLS_TO_SERVER, &bytes[..bytes.len() - 1]),
        Err(Error::Truncated)
    );
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(
        assembled_message(EX_SPEED_WALLS_TO_SERVER, &longer),
        Err(Error::Shape)
    );
    let mut huge = BitWriter::new();
    huge.put(0, 32)
        .put(0, 32)
        .put((MAX_SPEED_WALL_ENTRIES + 1) as u64, 32);
    assert_eq!(
        assembled_message(EX_SPEED_WALLS_TO_SERVER, huge.bytes()),
        Err(Error::Bound)
    );
}

#[test]
fn recommendations_sync_entries_have_their_native_layout() {
    // Value 9, count 1, then (u32, f32, u32, u64, Boolean, Boolean); 2 pad bits.
    let mut w = BitWriter::new();
    w.put(9, 32).put(0, 32).put(1, 32);
    w.put(5, 32).put(u64::from(1.5f32.to_bits()), 32).put(3, 32);
    w.put(7, 32).put(0, 32).put(1, 1).put(0, 1);
    let bytes = w.bytes().to_vec();
    let Ok(Message::RecommendationSync(sync)) = assembled_message(89, &bytes) else {
        panic!("decoded")
    };
    assert_eq!(sync.persona, 9);
    assert_eq!(
        sync.entries,
        vec![RecommendationEntry {
            word: 5,
            value_bits: 1.5f32.to_bits(),
            key: 3,
            wide_word: 7,
            flags: [true, false],
        }]
    );
    assert_eq!(
        assembled_message(89, &bytes[..bytes.len() - 2]),
        Err(Error::Truncated)
    );
}

#[test]
fn load_reports_require_the_entire_declared_list_before_proving_readiness() {
    let mut valid = BitWriter::new();
    valid.put(1, 32).put(2, 32).put(175, 16).put(511, 16);
    assert_eq!(sublevel_report_ids(valid.span()), [175, 511]);
    for count in [2, u32::MAX] {
        let mut truncated = BitWriter::new();
        truncated.put(1, 32).put(count.into(), 32).put(175, 16);
        assert!(sublevel_report_ids(truncated.span()).is_empty());
    }
    assert!(sublevel_report_ids(BitWriter::new().span()).is_empty());
}

#[test]
fn decoded_handler_boundary_distinguishes_padding_from_unparsed_bytes() {
    let w = Builder::new()
        .movement(vec![(293, vec![0])])
        .build()
        .unwrap();
    let decoded = parse(w.span(), Direction::FromHost).unwrap();
    // Mask 6, count 8, id 16, selector count 4 and one selector 4.
    assert_eq!(decoded.consumed_bits, Some(38));
    assert_eq!(w.len() - decoded.consumed_bits.unwrap(), 2);
    let mut extended = w.clone();
    extended.put(0, 8);
    let parsed = parse(extended.span(), Direction::FromHost).unwrap();
    assert_eq!(extended.len() - parsed.consumed_bits.unwrap(), 10);
    assert_eq!(
        parse_prefix(w.span(), Direction::FromHost)
            .unwrap()
            .consumed_bits,
        None
    );
}

// Spec: WLD-FRM-001
#[test]
fn executes_wld_frm_001() {
    crate::feature_steps::example(
        include_str!("../../../../specs/world/frame-and-message-codec.feature"),
        "WLD-FRM-001",
        &[
            "Given the server is reading a client world frame",
            "When the frame is truncated or names an unsupported message shape",
            "Then the reader rejects it without returning a decoded frame",
        ],
        unknown_shapes_and_truncation_stop_the_parse,
    );
}

/// One official host frame in the bit layout its decode gives (outlaw-drag
/// capture row 139888, 2719.902 s; derived fields only, no stream bytes):
/// section mask 14; one message group on channel 0, sequence 69, holding an
/// RPC (three references, an 11-byte body) and then registry entry 25 with
/// the words 30, 0 and 60; a movement section of twelve one-selector
/// records; a ghost section whose prefix announces 23 records.
fn official_host_frame_with_the_maintenance_notice(words: usize) -> BitWriter {
    let mut w = BitWriter::new();
    w.put(0b1110, 6).put(2, 4).put(0, 1);
    w.put(1, 1).put(0, 3).put(69, 7);
    w.put(47, 7).put(0, 32).put(0, 32).put(3, 8);
    for reference in [252, 108, 6348] {
        w.put(reference, 13);
    }
    w.put(11, 9);
    for _ in 0..11 {
        w.put(0, 8);
    }
    w.put(1, 1).put(u64::from(EX_MAINTENANCE_NOTICE), 7);
    for word in [30, 0, 60].into_iter().take(words) {
        w.put(word, 32);
    }
    if words < 3 {
        return w;
    }
    w.put(0, 1);
    let cars = [
        6610, 5820, 6625, 6654, 6690, 6632, 6663, 6598, 6401, 2973, 5741, 6302,
    ];
    w.put(cars.len() as u64, 8);
    for car in cars {
        w.put(car, 16).put(1, 4).put(0, 4);
    }
    w.put(0, 1).put(1, 1).put(23, 13).put(0, 1);
    w.align();
    w
}

/// TRACED reader `0x145535a30` (three 32-bit reads through `0x143410e30`
/// into object fields +0x48, +0x4c and +0x50) and writer `0x145535a90` of
/// `RaceUINotificationServerMaintenanceMessage` (creator `0x145534460`,
/// type key `0xb5c19472`): the body is 96 bits, so the sections behind it
/// are read from the right bit.
#[test]
fn an_official_host_frame_is_read_past_its_maintenance_notice() {
    let w = official_host_frame_with_the_maintenance_notice(3);
    let frame = parse(w.span(), Direction::FromHost).unwrap();
    let messages = frame.messages.unwrap();
    assert_eq!(messages.groups.len(), 1);
    let group = &messages.groups[0];
    assert_eq!((group.channel, group.sequence), (0, Some(69)));
    assert_eq!(group.messages.len(), 2);
    assert!(
        matches!(group.messages[0], Message::Opaque { index: 47, body } if body.len() == 64 + 8 + 39 + 9 + 88)
    );
    let Message::Opaque {
        index: EX_MAINTENANCE_NOTICE,
        body,
    } = group.messages[1]
    else {
        panic!("the notice is the group's second message");
    };
    assert_eq!(body.len(), 96);
    assert_eq!(
        [0, 32, 64].map(|at| body.read_u32(at, 32).unwrap()),
        [30, 0, 60]
    );
    let movement = frame.movement.unwrap();
    assert_eq!(movement.records.len(), 12);
    assert_eq!(
        (movement.records[0].id, movement.records[11].id),
        (6610, 6302)
    );
    assert!(movement.records.iter().all(|r| r.data.len() == 4));
    let ghost = frame.ghost.unwrap();
    assert_eq!(ghost.prefix.record_count(), 23);
    assert!(ghost.prefix.flag());
}

#[test]
fn a_host_maintenance_notice_shorter_than_three_words_is_truncated() {
    let w = official_host_frame_with_the_maintenance_notice(2);
    assert_eq!(
        parse(w.span(), Direction::FromHost).err(),
        Some(Error::Truncated)
    );
}

// Spec: WLD-FRM-001
#[test]
fn a_client_frame_naming_the_maintenance_notice_is_still_rejected() {
    // The same bits read as a client frame stop at the notice: only a host
    // sends it, and no client reader for it is traced.
    let w = official_host_frame_with_the_maintenance_notice(3);
    assert_eq!(
        parse(w.span(), Direction::FromClient).err(),
        Some(Error::Unsupported(EX_MAINTENANCE_NOTICE))
    );
    assert_eq!(
        parse_prefix(w.span(), Direction::FromClient).err(),
        Some(Error::Unsupported(EX_MAINTENANCE_NOTICE))
    );
    let mut alone = BitWriter::new();
    alone.put(0b10, 6).put(1, 4).put(0, 1).put(1, 1).put(1, 3);
    alone
        .put(u64::from(EX_MAINTENANCE_NOTICE), 7)
        .put(30, 32)
        .put(0, 32)
        .put(60, 32)
        .put(0, 1);
    alone.align();
    assert_eq!(
        parse(alone.span(), Direction::FromClient).err(),
        Some(Error::Unsupported(EX_MAINTENANCE_NOTICE))
    );
    // A reassembled copy keeps its old reading: opaque, whole.
    let bytes = [0u8; 12];
    assert!(matches!(
        assembled_message(EX_MAINTENANCE_NOTICE, &bytes),
        Ok(Message::Opaque { index: EX_MAINTENANCE_NOTICE, body }) if body.len() == 96
    ));
}
