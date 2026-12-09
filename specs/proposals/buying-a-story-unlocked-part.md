# Buying a story-unlocked part, and claiming a parts-inbox reward

Proposed for the owner's approval. Section 1 is an amendment to
`specs/garage/buying-parts.feature` (APPROVED 2026-12-07); section 2 is an addition to
`specs/items/parts-inbox-claim.feature` (APPROVED 2026-12-07). Both files are unchanged.
Until a decision is made, no story case or test cites a scenario for these behaviours.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## 1. A story-unlocked part is bought and re-offered like a REP-unlocked one

Reason: the header of `buying-parts.feature` (line 6) says "Story unlocks and nested or
livery kits are outside this purchase scope", and `rep/shop-unlocks.feature` REP-UNL-004
states the replacement offer for a REP tire only. The story's first chapters unlock three
parts that are bought in the garage (READ ITEMS `story_unlocks`, r21 trace-a 6.4):
ExhaustManifold `680b3526...` (list 960), SuspensionTuning `b4e27501...` (515) and
IntakeManifold `fcbcd4ff...` (320). Everything after Amy must work, including these
purchases.

Evidence that the official exchange is the same as for a REP offer (r21 trace-a 6.2 and 6.4,
review lines "ITEM 6, story unlock" of round 21):

- OBSERVED e1285 470.123 row 23255: the client buys the ExhaustManifold offer by its item id
  (26 bytes: sequence, operation 02, owner = the car, tag 2, count 1, the offer's id).
  470.623: the reply holds the same id with owner = the car and state 2. 471.123: a change
  notification adds a new state-4, owner-0 record of the same definition at the list prices,
  removed empty.
- OBSERVED spike-easy 328.157 / 328.626 / 329.224: the same three steps for the
  SuspensionTuning offer.
- OBSERVED e1285 442.323 (IntakeManifold) and 480.556 (SuspensionTuning): the same shape.
- OBSERVED e1285 436.623 / 437.021 / 437.321: a REP offer (AirFilter `e9f2c048...`) in the
  same minute carries the same three files with the same fields.
- READ the server already treats a story offer this way: `crates/services/src/purchase/policy.rs:154-171`,
  `crates/services/src/purchase.rs:244-259` and `:452-531` (the replacement is written in the
  same batch as the debit).
- Price: every official purchase reply carries 0.9 of the list price (51 of 51, INFERRED an
  account discount); the server charges the list price per GAR-PRT-003. This proposal does
  not change the price.

Proposed text: replace the last sentence of line 6 with

    # Story-unlocked parts are bought like REP-unlocked ones. Nested or livery kits are outside this purchase scope.

and add, after GAR-PRT-003:

    # Evidence [OBSERVED]: e1285 470.123 / 470.623 / 471.123 (ExhaustManifold) and spike-easy 328.157 / 328.626 / 329.224 (SuspensionTuning): purchase by item id, same id owned by the car, then a new offer of the same definition.
    @GAR-PRT-010
    Scenario: A part the story unlocked is bought and offered again
      Given the story has unlocked a part the car does not own and its offer is unpurchased
      When the player buys that offer for the car in the garage
      Then the reply returns the same item, now owned by the car
      And the balance falls by the part's listed price once
      And another offer of the same part becomes available

What a replay shows today (RAN, Lane G of round 24, the case
`won-collect-four-garage-buy` in the research repo's `story-cases.json`): the IntakeManifold
offer `0x69` (state 4, owner 0) of the stored save after `won-collect-four` is bought for the
garage car `0x34`; see the lane report for the run and its rows. The IntakeManifold is in the
installed scope of that car (RAN `scope.py` on `item-content.json`, vehicle
`0b18c941...`: fcbcd4ff, 680b3526 and b4e27501 all in scope).

Not covered here, and kept as the server's own rule with no official sample: a second
purchase of a definition the car already owns is refused with `seq | 03`
(READ `crates/services/src/purchase.rs:415-419`). In every stored story save the car already
owns the ExhaustManifold (item `0x4d`), so its offer `0x66` is refused. No recording buys one
definition twice for one car (e1285 2250.152 buys it for the second car).

## 2. Claiming a parts-inbox reward

Reason: ITM-CLM-001 states only the listing; E1130 hung on the claim because the server of
that day sent no reply (READ the E1130 note lines 44-62). The server replies today
(`crates/server/src/net/items/claim.rs`, `crates/services/src/claim.rs:64-144`).

Evidence (r21 trace-a 6.5): OBSERVED e1285 2245.952 row 116018, the client's 25-byte claim
(sequence, operation 20, count 1, the record's id, owner = the car); 2246.528 row 116048, the
reply holds the same id with owner = the car and state 2 at list prices; no change
notification follows. The same at 2261.351 and 2267.452. None of the three claimed records
is shown to be a donor-car part (their award is not in the capture); a claim OF a donor part
is in no recording (INFERRED identical: the request carries only an id and a car).

Proposed addition after ITM-CLM-001:

    # Evidence [OBSERVED]: e1285 2245.952 / 2246.528, 2261.351, 2267.452: the claim reply returns the same record owned by the car. A donor-part claim itself is INFERRED identical.
    @ITM-CLM-002
    Scenario: Claiming an inbox reward fits it to the chosen car's inventory
      Given the driver has an unclaimed part in the parts inbox
      When the player claims it for the car in the garage
      Then the reply returns the same part, now owned by that car
      And the part is no longer listed in the parts inbox
      When the player claims the same part again
      Then the claim is refused and the inventory stays the same

The refusal of a repeated claim is the server's rule (`seq | 03`, READ
`crates/services/src/claim.rs`; TRACED client reader `0x14406f9e0`); no capture holds one.
