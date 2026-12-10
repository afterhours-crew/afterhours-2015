# The order of a REP level's part message and category message in one row

Proposed for the owner's approval as an addition to `specs/rep/shop-unlocks.feature`
(APPROVED 2026-12-07), which is unchanged; no APPROVED scenario states this order today.
Until a decision is made, no test cites a scenario for it.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## Proposed rule (official behaviour)

When a REP level grants both a part and a category, the host sends the part message
(`unlockmessage`, 77 bits, attachment = one zero byte and the part's `ItemData.Id`) and the
category message (37 bits) in the same row, 6.5 s after the crossing. Their order is:

| Level | Parts granted (authored order) | Official order | Attachment | Official row |
| --- | --- | --- | --- | --- |
| 3 | tire3, tire7 | category, part | tire7 `236bb051` (2nd of 2) | E1026 266.791 |
| 5 | nos_3, nos_3_time | category, part | nos_3_time `41d61bb8` (2nd of 2) | E1026 1,028.096 |
| 2, 4, 6, 8, 17 | one part | part, category | that part | E1026 224.991, 554.094, 1,665.597; spike-easy 862.532; manu-easy 597.987 |
| 10 | 8 forced-induction parts | part, category | specialcase turbo_a `f7575111` (8th of 8) | spike-easy 1,588.040, row 78736 |
| 20 | one part | category, part | engineblock_3 `37409c47` | mro-easy 470.245 |

OBSERVED: the rows above (`families-evidence/mgr-calls-{e1026,spike-easy,manu-easy,mro-easy}.txt`,
`s107 m2`, decoded with the r21 `unlockrows.py` layout: 13 header bits, 12-bit flat id, 8-bit
length, the attachment, then the alignment tail).

## Evidence for the parts

- READ (installed EBX, RAN `lane-lvrows/scripts/guids.py`): `specialcase_forcedinduction_item2_turbo_a`
  has guid `53498416` and Id `f7575111`; level 10's eight grants in authored order are
  `5259d084, 5d289bdd, 67c3a91c, 84fd4d22, 1ccd712a, 9206d0c9, 96345efa, 53498416`
  (prepared `item_unlocks`; the same order as `unlocksparticipantlogic` CompareIntRange #66's
  event connections #145-#152, the category #153 after them, RAN `scripts/graph2.py`).
  The official attachment names the LAST grant, as at levels 3, 5 and 14 (tire8 `236bb05e`).
- READ (`unlocksparticipantlogic` object 26, `IncludeFilter` false): the filter excludes the
  last four level-10 parts, `f7575111` among them; parts 2 to 4 pass it.
- OBSERVED (official Items notifications, RAN `scripts/cut.py` + r21 `classify2.py`): E1026 L3
  adds tire3 (260.593), updates the category controller (261.192), adds tire7 (261.791); L5 the
  same shape (1,021.896 / 1,022.495 / 1,023.094); spike-easy L8 adds the part (856.335), then the
  controller (856.632); mro-easy L20 updates the controller first (464.443), then adds the part
  (464.944). The message order follows that change order at every level where both are decoded.
- OBSERVED: the level-10 Items notifications are not readable: every host frame of spike-easy
  1,580-1,592 s is decoded with `frame_complete` false (206 of 206, RAN `scripts/frag.py`), while
  the level-8 window's file rows decode.
- READ (installed `DelayEntityData` #98-#115 of `unlocksparticipantlogic`): every sender's delay
  is 6.5 s with `RemoveDuplicateEvents` true, `RunOnce` false. What the native delay does with a
  second start while running is not traced.

## What the server does (INFERRED rule, untraced in the game)

The server plans one level's changes as: the first part, the category controller's change, then
the remaining parts (READ `crates/services/src/messages/unlocks.rs`). The part rule's attachment
is updated by every later part. Only the first and the LAST part of one grant are events for
the part rule: a passing last part restarts it after the controller (levels 3 and 5), a part
between them only updates the attachment. This reproduces levels 3, 5, 8 and 10 on the installed
catalog (`net::players::events::tests::installed::level_unlock_order`). It is a fit to the four
official rows, not a traced mechanism.

The rule also changes two other installed levels: 25 (12 parts, the last 6 filtered out) and 40
(16 parts, the last 8 filtered out). Neither grants a category, so the wire is unchanged (one part
message carrying the last part's attachment); only the stored pending order changes (0 instead of
5 or 7). Every other installed level is unchanged (RAN by the round 24c review over the prepared
`item-content.json` with the object-26 exclusion set).

## Not built

- Level 20 (mro-easy): the native controller change came before the part, so the category
  message came first. The server always plans the first part before the controller, so it sends
  the part first at a one-part level. The rule that orders the native changes is not known
  (single-part levels 2, 4, 6, 8 and 17 put the part first).

## Open differences in the same rows (round 32, lane mrotool; nothing built, nothing traced)

Read with the research tool `tools/conformance/nar_level_companion.py` over whole decodes (RAN its
reader on E1026, mro-easy and our trial decodes of server 56722cea; receipts in the round's
scratch, `r32/mrotool/levels/scan.out`). Times are world time of the `replevelcalculationlogic
s5 m0 a37` call; the bundle row follows 6.130 to 6.792 s later in the nine official crossings and
6.550 to 6.600 s later in ours.

- OBSERVED: the level's bundle agrees with the installed tables at nine official crossings, E1026
  levels 2 to 6 (218.199, 260.293, 547.594, 1,021.506, 1,659.195) and mro-easy levels 20 to 23
  (464.115, 1,442.456, 2,308.467, 2,764.187): a 37-bit category message only where
  `category_unlocks` has a requirement at the level's score, and one 77-bit part message where
  `item_unlocks` has one or two parts there (levels 21 and 23 one part and no category; level 22
  two parts, one message, no category).
- OBSERVED difference, not explained: the last 4 bits of a 37-bit message (13 header bits, 12-bit
  flat id, 8-bit length 0, then these 4 bits, which the layout above calls the alignment tail) are
  `0100` in every official row read, 8 of 8: the six category messages of E1026 levels 2 to 6 and
  mro-easy level 20, and the `s106 m2 a37` story messages at mro-easy 377.443 (flat id 316) and
  3,041.280 (flat id 749). Ours sends `0000`, 3 of 3: the category messages of our levels 2 and 3
  (amy-won, bundle rows 691.400 and 864.300) and the `s106 m2 a37` message of
  won-time-trial-020-nar (227.650, flat id 749). The 77-bit part message ends in `0000` on both
  sides (9 official, 3 ours). What the client reads there is not traced.
- OBSERVED difference, not explained: the last 5 bits of the `replevelcalculationlogic s5 m0 a37`
  argument (its first 32 bits read as the level in all nine official rows) are `00111` (level 2),
  `01011` (levels 3, 4 and 5), `00000` (level 6), `11111` (levels 20 and 21), `00111` (level 22)
  and `10010` (level 23) officially; ours sends `00000` at levels 2, 3 and 7. Like for like:
  level 2 `00111` against `00000`, level 3 `01011` against `00000`. What the bits are is not
  traced; no rule is proposed for them.
