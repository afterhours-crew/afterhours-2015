// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

fn mixed(position: usize) -> (Header, Vec<Part>) {
    let decoded = codec().decode(&request(0, 77)).unwrap();
    let mut parts: Vec<_> = (0..7)
        .map(|i| Part {
            channel: 1,
            bytes: vec![i; 40],
        })
        .collect();
    parts.insert(position, decoded.parts[0].clone());
    (decoded.header, parts)
}

#[derive(Debug, Eq, PartialEq)]
struct Snapshot {
    state: State,
    rx: u16,
    tx: u16,
    token: Option<u32>,
    client_index: Option<u16>,
    reply: Option<Vec<u8>>,
}

fn snapshot(h: &HostHandshake) -> Snapshot {
    Snapshot {
        state: h.state,
        rx: h.rx,
        tx: h.tx,
        token: h.token,
        client_index: h.client_index,
        reply: h.reply.clone(),
    }
}

#[test]
fn multiplexed_request_preserves_reply_and_opaque_order_for_every_position() {
    let mut baseline = HostHandshake::new(codec(), CLIENT, HOST, 3).unwrap();
    let Step::Send(reply) = baseline.receive(&request(0, 77)) else {
        panic!()
    };
    for position in 0..8 {
        let (header, parts) = mixed(position);
        let wire = codec().encode(header, &parts).unwrap();
        let mut host = HostHandshake::new(codec(), CLIENT, HOST, 3).unwrap();
        let received = host.receive_with_opaque(&wire);
        assert_eq!(received.step, Step::Send(reply.clone()));
        assert_eq!(
            received.opaque_parts,
            parts
                .iter()
                .filter(|p| p.channel != 0)
                .cloned()
                .collect::<Vec<_>>()
        );
        assert_eq!(
            host.rx,
            codec().decode(&wire).unwrap().next_cursor().unwrap()
        );
        let before = snapshot(&host);
        let repeated = host.receive_with_opaque(&wire);
        assert_eq!(repeated.step, Step::Send(reply.clone()));
        assert_eq!(repeated.opaque_parts, received.opaque_parts);
        assert_eq!(snapshot(&host), before);
        let confirmation = codec().decode(&confirm(host.rx, 77, 3)).unwrap();
        let confirmation_parts = [
            Part {
                channel: 6,
                bytes: vec![0xff; 13],
            },
            confirmation.parts[0].clone(),
        ];
        let wire = codec()
            .encode(confirmation.header, &confirmation_parts)
            .unwrap();
        let received = host.receive_with_opaque(&wire);
        assert_eq!(received.step, Step::Established);
        assert_eq!(received.opaque_parts, [confirmation_parts[0].clone()]);
        let (_, cursors) = host.established().unwrap();
        assert_eq!(
            cursors.rx,
            codec().decode(&wire).unwrap().next_cursor().unwrap()
        );
        assert_eq!(cursors.tx, 4, "opaque input cannot alter the modeled reply");
    }
}

#[test]
fn invalid_multiplexed_controls_never_partially_advance_state() {
    let (header, parts) = mixed(3);
    let mut cases = Vec::new();
    let mut duplicate = parts[..7].to_vec();
    duplicate.push(parts[3].clone());
    cases.push(duplicate);
    let mut conflicting = cases[0].clone();
    conflicting.last_mut().unwrap().bytes = Control::Confirm { token: 77 }.encode();
    cases.push(conflicting);
    cases.push(parts.iter().filter(|p| p.channel != 0).cloned().collect());
    let mut short_control = parts.clone();
    short_control[3].bytes.pop();
    cases.push(short_control);
    let mut foreign = parts.clone();
    foreign[3].bytes = Control::Request {
        token: 77,
        sender: CLIENT + 1,
    }
    .encode();
    cases.push(foreign);
    for parts in cases {
        let wire = codec().encode(header, &parts).unwrap();
        let mut host = HostHandshake::new(codec(), CLIENT, HOST, 3).unwrap();
        let before = snapshot(&host);
        assert!(matches!(
            host.receive_with_opaque(&wire).step,
            Step::Ignored(_)
        ));
        assert_eq!(snapshot(&host), before);
        assert!(matches!(host.receive(&request(0, 77)), Step::Send(_)));
        let before = snapshot(&host);
        assert!(matches!(
            host.receive(&confirm(host.rx, 78, 3)),
            Step::Ignored(Ignored::Identity)
        ));
        assert_eq!(snapshot(&host), before);
    }
}

#[test]
fn truncated_or_unauthenticated_extra_never_yields_parts_or_state_changes() {
    let (header, parts) = mixed(3);
    let wire = codec().encode(header, &parts).unwrap();
    let mut host = HostHandshake::new(codec(), CLIENT, HOST, 3).unwrap();
    let before = snapshot(&host);
    for end in 0..wire.len() {
        let received = host.receive_with_opaque(&wire[..end]);
        assert!(matches!(
            received.step,
            Step::Ignored(Ignored::Transport(_))
        ));
        assert!(received.opaque_parts.is_empty());
        assert_eq!(snapshot(&host), before);
    }
    let mut damaged = wire;
    *damaged.last_mut().unwrap() ^= 1;
    let received = host.receive_with_opaque(&damaged);
    assert_eq!(
        received.step,
        Step::Ignored(Ignored::Transport(transport::Error::Authentication))
    );
    assert!(received.opaque_parts.is_empty());
    assert_eq!(snapshot(&host), before);
}
