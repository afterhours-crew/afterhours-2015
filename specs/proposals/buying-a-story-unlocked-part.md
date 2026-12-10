# Buying a story-unlocked part, and claiming a parts-inbox reward

Proposed for the owner's approval. Section 1 is an amendment to
`specs/garage/buying-parts.feature` (APPROVED 2026-12-07); section 2 is an addition to
`specs/items/parts-inbox-claim.feature` (APPROVED 2026-12-07). Both files are unchanged.
Until a decision is made, no story case or test cites a scenario for these behaviours.
Section 3 holds one open question for the owner (the amount debited); section 4 lists the
differences between the official result rows and the server's, as server findings.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## 1. A story-unlocked part is bought and re-offered like a REP-unlocked one

Reason: the header of `buying-parts.feature` (line 6) says "Story unlocks and nested or
livery kits are outside this purchase scope", and `rep/shop-unlocks.feature` REP-UNL-004
states the replacement offer for a REP tire only. Of the definitions the official recordings
buy by item id, three are listed in ITEMS `story_unlocks` (RAN `unlockkind.py`, r21 trace-a
6.4): ExhaustManifold `680b3526...` (list 960), SuspensionTuning `b4e27501...` (515) and
IntakeManifold `fcbcd4ff...` (320). Everything after Amy must work, including these
purchases.

Evidence that the official exchange is the same as for a REP offer (r21 trace-a 6.2 and 6.4,
review lines "ITEM 6, story unlock" of round 21):

- OBSERVED e1285 470.123 row 23255: the client buys the ExhaustManifold offer by its item id
  (26 bytes: sequence, operation 02, owner = the car, tag 2, count 1, the offer's id).
  470.623 row 23280: the 70-byte reply holds the same id with owner = the car and state 2,
  buy 864, sell 561. 471.123 row 23306: an 82-byte change notification adds a new state-4,
  owner-0 record of the same definition at the list prices (960 / 624), removed empty
  (r21 trace-a/out/e1285-items.txt lines 82-84).
- OBSERVED spike-easy 328.157 / 328.626 / 329.224: the same three steps for the
  SuspensionTuning offer (reply buy 463 of list 515).
- OBSERVED e1285 442.323 (IntakeManifold) and 480.556 (SuspensionTuning): the same shape.
- OBSERVED e1285 436.623 / 437.021 / 437.321: a REP offer (AirFilter `e9f2c048...`) in the
  same minute carries the same three files with the same fields.
- READ the server already treats a story offer this way: `crates/services/src/purchase/policy.rs:154-171`,
  `crates/services/src/purchase.rs:244-259` and `:452-531` (the replacement is written in the
  same batch as the debit).
- OBSERVED the official debit (r21 trace-a/out/tl-470.txt): inside each purchase reply the host
  sends the Gameplay balance RPC (ref 151, selector 12, component 13, method 0, 37 bits: a
  32-bit balance, high bit first, then 5 more bits). The 5 trailing bits are `10000` in 6 of
  the 10 official rows (tl-470.txt lines 62, 159, 361, 433; tl-buy.txt lines 117, 319) and
  `00000` in 4 (tl-470.txt lines 252, 476; tl-buy.txt line 411; tl-claim.txt line 70), RAN
  decode of every row. What they are is not traced: the vault note "2026-10-14 - Garage
  upgrade persistence" (lines 131-141) records the official writer emitting the balance as
  32 bits and the client reader reading 32 bits, so the 5 bits lie after the value the client
  reads, in the byte-aligned payload (INFERRED alignment bits; why the official host leaves a
  1 in the first of them is not known). Its value goes 27500 (461.922, line 62)
  -> 24476 (466.422, line 159) -> 23612 (470.422, line 252) -> 21632 (473.825, line 361).
  Each step equals the buy price of that purchase's reply: CamShaft 3024; ExhaustManifold
  864 = 0.9 x 960; ExhaustSystem 1980. spike-easy (r21 trace-a/out/tl-buy.txt lines 117 and
  319): 41550 (222.488) -> 41357 (232.724) = 193, the reply buy price of TireComposition
  `e74eb505...` (list 215) at 233.022. Every official purchase reply carries 0.9 of the list
  price (51 of 51, r21 trace-a 6.2); why is not traced (INFERRED an account discount).

Proposed text: replace the last sentence of line 6 with

    # Story-unlocked parts are bought like REP-unlocked ones. Nested or livery kits are outside this purchase scope.

and add, after GAR-PRT-003:

    # Evidence [OBSERVED]: e1285 470.123 / 470.623 / 471.123 (ExhaustManifold) and spike-easy 328.157 / 328.626 / 329.224 (SuspensionTuning): purchase by item id, same id owned by the car, then a new offer of the same definition. Balance RPC (Gameplay selector 12) inside each reply: e1285 24476 -> 23612 at 470.422, the reply's buy price 864 (0.9 of the list price 960).
    @GAR-PRT-010
    Scenario: A part the story unlocked is bought and offered again
      Given the story has unlocked a part the car does not own and its offer is unpurchased
      When the player buys that offer for the car in the garage
      Then the reply returns the same item, now owned by the car
      And the balance falls once by the buy price the reply carries
      And another offer of the same part becomes available

The balance step states what the official host did. It is not what the server does today,
and it differs from the approved GAR-PRT-003; see section 3. Until the owner decides, the
story case `won-collect-four-garage-buy` asserts the server's debit (cash -320, the list
price) and labels it the server's GAR-PRT-003 rule, not an official row.

What a replay shows today (RAN, Lane G of round 24, the case
`won-collect-four-garage-buy` in the research repo's `story-cases.json`): the IntakeManifold
offer `0x69` (state 4, owner 0) of the stored save after `won-collect-four` is bought for the
garage car `0x34`: reply 70 bytes, the same id owned by the car in state 2, buy 320, sell 208;
balance RPC 7680 (8000 - 320); change notification 82 bytes adding a new state-4 offer. The
IntakeManifold is in the installed scope of that car (RAN `scope.py` on `item-content.json`,
vehicle `0b18c941...`: fcbcd4ff, 680b3526 and b4e27501 all in scope).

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
70-byte reply holds the same id with owner = the car and state 2 at list prices; no change
notification and no balance RPC follow. The same at 2261.351 and 2267.452. None of the three
claimed records is shown to be a donor-car part (their award is not in the capture); a claim
OF a donor part is in no recording (INFERRED identical: the request carries only an id and a
car). A claim does not fit the part: fitting is the client's separate Equip, Dyno and Commit
call that follows the reply (OBSERVED e1285 2246.586, r21 trace-a 6.3).

Proposed addition after ITM-CLM-001:

    # Evidence [OBSERVED]: e1285 2245.952 / 2246.528, 2261.351, 2267.452: the claim reply returns the same record owned by the car, and the record leaves the inbox. A donor-part claim itself is INFERRED identical.
    @ITM-CLM-002
    Scenario: Claiming an inbox reward gives it to the chosen car
      Given the driver has an unclaimed part in the parts inbox
      When the player claims it for a car in the garage
      Then the reply returns the same part, now owned by that car
      And the part is no longer listed in the parts inbox

Not built into the scenario, and kept as the server's own rules with no official sample:

- Server rule: a repeated claim of the same part is refused with `seq | 03` and the
  inventory stays the same (READ `crates/services/src/claim.rs:64-144`: a record that is no
  longer state 8 is refused; TRACED client reader `0x14406f9e0` reads the refusal). No
  capture holds a refused claim.
- Server rule: the claim does not check the car's scope (READ `crates/services/src/claim.rs:64-144`).
  The replay's claimed record `0x6a` is LightsItemData `0e158595...` (READ prepared content
  `b7d6eb89` `item-content.json`: purchasable, 350 / 228), and it is OUTSIDE the installed
  scope of the garage car `0x34` (RAN `scope.py`, vehicle `0b18c941...`: in scope False). The
  case `won-collect-four-claim-part` expects that claim to succeed: that expectation is the
  server's rule, not an official row (whether the three official claims were in their car's
  scope was not checked).

## 3. Open question for the owner: which amount does a purchase debit?

- OBSERVED (section 1): the official host debits the buy price its reply carries, 0.9 of the
  list price in every recorded purchase (e1285 24476 -> 23612 for the 960 ExhaustManifold;
  spike-easy 41550 -> 41357 for the 215 TireComposition).
- READ the server debits the definition's list price: `crates/services/src/purchase.rs:431-433`
  (`debit(definition.buy_price)`) and its reply carries the list prices (`:498-499`). RAN in
  the replay: cash 8000 -> 7680 for the 320 IntakeManifold, reply buy 320, balance RPC 7680.
- READ the APPROVED `specs/garage/buying-parts.feature` says the list price: GAR-PRT-003
  "Buying an unlocked part debits its listed price ... the balance falls by exactly <price>
  dollars" with a tire at 215 (the class and price of `e74eb505...`; the same definition is
  INFERRED), and GAR-PRT-001 / GAR-PRT-002 "its listed price once".

Question: should a purchase debit the list price (GAR-PRT-003 and the server today) or the
price the official host debited and put in its reply (0.9 of list in 51 of 51 recorded
purchases)? This proposal does not decide it and asks for no change to GAR-PRT-003; if the
owner chooses the official amount, GAR-PRT-003's amendment would be a proposal of its own.

## 4. Server findings: the official result window against the server's

Compared row by row (RAN): official r21 trace-a/out/tl-470.txt 469.823-471.323 (purchase)
and tl-claim.txt 2245.552-2246.828 (claim) against the decoded rows of the replay cases
`won-collect-four-garage-buy` and `won-collect-four-claim-part` (the lane report names the
runs and rows: round 24b run, purchase rows 1505-1559 at 38.600-39.550, claim rows
1505-1586 at 38.600-40.050). Each line names one difference; none is fixed here (no server
code in this change). Equal: the request (26 and 25 bytes, sequence 3), the reply (70 bytes),
the change notification (82 bytes) and the balance RPC's shape (Gameplay selector 12,
component 13, method 0, 37 bits); no balance RPC after a claim, as officially.

- Server finding: the balance RPC is sent in the reply's first tick, in its own host row
  right after the row of the reply's Start record (ours: row 1528 beside the Start in row
  1527, both at 39.000). The ten official balance RPCs (RAN, every row of r21 trace-a
  tl-470.txt, tl-buy.txt and tl-claim.txt) sit in three places, 0 to 186 ms after the reply's
  Start record: in the reply-start row, AHEAD of the Start record (spike-easy 222.488 row
  10792 and 236.223 row 11481, the two purchases by definition, 0 ms); in a host row
  without an Items record between the Start and the block (e1285 461.922 row 22838, 97 ms
  after the Start; 466.422 row 23062, 100 ms; 480.822 row 23800, 82 ms; 2250.430 row 116259,
  87 ms; spike-easy 232.724 row 11302, 83 ms); in the block row, ahead of the block record (e1285
  470.422 row 23269, 106 ms; 473.825 row 23443, 186 ms; 478.024 row 23660, 184 ms). None is
  in a separate row in the same tick after the Start, as ours is.
- Server finding: the balance RPC's 5 trailing bits are always `00000` in ours (READ
  `crates/world/src/bank.rs:25-30`: the 32-bit amount, then the payload is aligned with zero
  bits; RAN row 1528, value 7680); officially `10000` in 6 of 10 rows (section 1), among them
  5 of the 8 purchases by item id (e1285 461.922, 466.422, 473.825, 478.024; spike-easy
  232.724; `00000` at e1285 470.422, 480.822 and 2250.430). The field is not identified.
- Server finding: the debit amount and the reply's buy and sell prices are the list prices;
  officially 0.9 of them (section 3).
- Server finding: request finish -> reply finish is 250 ms; officially 500 ms for a purchase
  (470.123 -> 470.623) and 576 ms for a claim (2245.952 -> 2246.528). Request finish -> reply
  start is 50 ms; officially 193 ms (470.123 -> 470.316) and 191 ms (2245.952 -> 2246.143).
- Server finding: the reply's records (Start, block, Finish) go out 100 ms apart; the
  official ones 106 and 201 ms (470.316 / 470.422 / 470.623) and 187 and 198 ms (2246.143 /
  2246.330 / 2246.528).
- Server finding: the change notification's records go out 100 ms apart, 150 ms after the
  reply's Finish; officially 102 and 199 ms apart, 199 ms after it (470.822 / 470.924 /
  471.123).
- Server finding (not identified): inside the official notification the host sends one
  more call, refs [198, 18, 41], selector 0, component 1, method 9, 37 bits (32-bit value
  10), at 471.023 row 23301; the server sends no such call in the window. It is the only
  such call in r21 trace-a (tl-470.txt) and none is in trace-b; what it is was not traced.
- Not a server finding: the official world sends ambient participant creations and
  deletions in the same rows (for example 470.422 and 470.623); the replay world has none
  there.
- Not a server finding: the official client fits the part right after each reply (Equip,
  Dyno, Commit at 470.689 and 2246.586) and the host then sends the car's update (4,434
  bytes at 471.323; 4,742 bytes at 2246.828). The replay sends no fit (not built), so these
  rows have no counterpart (INFERRED the update answers the fit, not the purchase: r21
  trace-a 6.3 and 6.5). The client rows of the same fit in the window have none either: the
  CONTENT t47 at 470.689 (row 23283) and the client's selector 2, component 3, method 4 call
  at 471.156 (row 23307; after the claim at 2247.352, tl-claim.txt row 116094).
