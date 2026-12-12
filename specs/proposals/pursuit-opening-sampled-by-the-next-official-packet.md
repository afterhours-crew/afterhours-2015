# A pursuit's opening takes charges only until the official host's next packet

Proposed for the owner's approval as an addition to `specs/police/opening-fine-total.feature`
(DRAFT, unchanged). PUR-FIN-OPEN-001 says the announcement holds the charges incurred when the host
publishes it. This names how late that publication can be: the official host sends a new pursuit in
its next packet, so a charge made after that packet is never in the announcement, even when our
own queue still holds the creation.

Labels: OBSERVED (official decode, world seconds, row), RAN, INFERRED, CONSTRUCTED.

## Scenario text as proposed

    @PUR-FIN-OPEN-005
    Scenario: A charge made after the host's next packet is not in the announcement
      Given police have just created a pursuit
      And the host could not send it at once
      When the driver is charged a fine more than 0.1 seconds after the pursuit was made
      Then the announcement does not show that fine
      And the fine arrives once, as its own charge, after the announcement

## Evidence

OBSERVED, official ref-mro decode (`r37/precreation/mro/ep6.txt`, fixture
`pursuit-order-mro-tt020-ep6.json`): TT020 ep6 created at 3019.483 (row 157051) with the snapshot
`[[0, 1, 385], [10, 1, 115]]`; the activation charge (action 0) made after the creation decision is
in it. The Racing fine (action 16, amount 0) at +0.398 s is a call of its own, not in the snapshot.
Host packets come about every 100 ms and each carries every pending ghost (ref-mro row 154829: five
creations with 17 updates of other ghosts; ep6.txt: participants and vehicles are created in the
packets around the creation, rows 157028, 157033 and 157056, and none waits for another).

OBSERVED, ours (round 37 gymvol lane, `r37/gymvol-lane/run1/won-time-trial-020-nar/server.log`):
a roaming rival's car handover queued a section that waits for a level the client has not reported
(ReplicationWaiting level 186) 3.7 ms before the ep6 creation was queued; the creation reached the
wire 0.35 s after it was made, and the Racing fine made 0.267 s after it was folded into the
snapshot (`[[0, 1, 385], [10, 1, 115], [16, 1, 0]]`).

CONSTRUCTED: the window is one official packet, 100 ms after the creation was queued, measured on
the session's poll clock. INFERRED: the official host's phase within its packet cycle is not known,
so a charge made in the window but after the official packet would have left is still folded; the
activation charge of the recorded pursuits comes one host frame (50 ms in our world loop) after
the creation and is folded as the official snapshots show.

RAN: server test `a_charge_after_one_official_packet_is_not_folded_into_a_held_creation`
(`crates/server/src/net/players/pursuits/tests/queue_order.rs`): four sections ahead hold the
creation from 20,250 to 20,500 ms; the activation charge at 20,300 is in the snapshot once, the
VehicleCollision at 20,400 is not and arrives once after the creation.
