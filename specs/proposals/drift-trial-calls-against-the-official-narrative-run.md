# The drift trial's game-mode calls against the official narrative run

Proposed for the owner's approval as an addition to `specs/events/drift-trials-and-contests.feature`
(APPROVED 2026-12-07), which is unchanged; no APPROVED scenario states the order or presence of
these calls today (its two scenarios are about the reward tier and the contest placing). Until a
decision is made, no test cites a scenario for it. Point 1 is built (a server rule from the
official rows below; test `net::players::events::tests::installed::drift_trial_order`). Points 2
to 4 are not built, and the keyed MRO comparison row `drifttrial-023-nar` reports them as failing
classes.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

Source of every OBSERVED row: the mro-easy capture, DriftTrial_023_NAR (one AI opponent), game
mode 1737 created 362.151 and deleted 478.047; P is participant 377, the AI is participant 1734.
Ours: the story case `won-drift-trial-023-nar` on server 56722cea, game mode 325 created 85.700
and deleted 210.950; P is 181, the AI is 321. RAN: the round 31 lane's dump of both keyed streams
(`cache/scratch/post-prologue/r31/mrorows/dump-drift/`, `order.py`, `rawc.py`); the classes are
listed in `CLASSES.md` and `GAPS.md` beside it. A second official drift trial of the same capture
is used where it is named: DriftTrial_025_NAR (telemetry string READ from the anchor scan), game
mode 2718, 1988.280 to 2126.668, P and two AI opponents (2714, 2715); RAN `order_all.py` over the
whole decode (`order-all-official-mro.txt`). No selector below is traced in the client; they
are written as the decode gives them (game-mode ghost, selector, method, argument bits).

## 1. The DNF refresh comes before the progress call, for both racers

OBSERVED: in every update row of the run the host sends `s6 m0 a69` and then `s5 m2 a133` with the
same racer reference: 37 of 37 `s5 m2` calls follow an `s6 m0` of the same racer in the same row
(RAN `order.py`, `order.out`). First rows: the AI at 377.042, P at 377.841. Two further `s6 m0`
calls stand in the countdown-end row (373.242) before `s5 m3`. DriftTrial_025_NAR shows the same
order in 49 of 49 rows, for all three racers: 86 of 86 in the two official drift trials decoded.

Ours before this change (server 56722cea): `s5 m2 a133` and then `s6 m0 a69` in all 38 update
rows (first 102.450). The crossing sender in `crates/server/src/net/players/events.rs` sent the
DNF refresh first only for the human of a sprint, a time trial or a drag; every other racer and
family got the progress call first.

Built: that branch now also takes the drift trial, for every racer. The installed-catalog test
drives drifttrial_023_nar and requires every crossing row of the driver to be the DNF refresh
(installed selector 6) and then the progress call (installed selector 5); it fails on the old
branch. The harness drives the driver's crossings only; the opponent's row comes from the same
branch.

Proposed scenario:

```gherkin
Scenario: A drift trial refreshes the DNF deadline before it announces a crossing
  Given a drift trial with the driver and one opponent is running
  When the driver or the opponent passes a checkpoint
  Then the server sends that racer's DNF deadline before that racer's progress in the same row
```

## 2. An opponent that has not finished gets no finish calls

OBSERVED: P finishes at 468.544 (`s5 m1`, `s68 m0`, both `[1737, 377]`; the score logic 1774 is
deleted in that row). The AI goes on: `s6 m0`, `s5 m2` `[1737, 1734]` at 470.046 and 473.245. No
`s5 m1` or `s68 m0` names the AI before the result row (477.848) or the mode's deletion.
DriftTrial_025_NAR: P finishes at 2115.868 (`s5 m1` `[2718, 377]`); neither opponent gets an
`s5 m1` before the mode's end call at 2126.467. So 3 of 3 opponents in the two runs get no finish
call.

Ours: P at 200.850; at 201.650, 0.800 s later, one row gives the AI `s5 m2`, `s6 m0`, `s5 m1`
and `s68 m0`. Where the server decides the opponent's finish was not read in this round.

Proposed scenario:

```gherkin
Scenario: A drift trial opponent still on its run when the driver finishes is not reported finished
  Given a drift trial with the driver and one opponent is running
  When the driver finishes and the opponent has not reached the end of its run before the result
  Then the server sends the driver's finish calls only
  And the opponent's progress continues until the result
```

## 3. The driver's participant release in the result row

OBSERVED result row 477.848, in this order: `s68 m1` `[1737, 377]` (argument 11111), `s16 m0`,
`s16 m1`, `s3 m0`, `s0 m3` `[1737, 377]`, `s0 m1` `[1737]`. The mode is deleted at 478.047.

Ours, rows 210.250 and 210.350: `s68 m1` (argument 00000), `s16 m0`, `s16 m1`, `s3 m0`, `s0 m1`.
There is no `s0 m3`.

READ `crates/server/src/net/players/events.rs` lines 3415 to 3432: a completed event never sends
the participant release (root method 3).

The official rows do not agree on when it is sent, so no rule and no scenario is proposed:

- DriftTrial_023_NAR (one opponent, not finished): `s0 m3` `[1737, 377]`, then `s0 m1` (477.848).
- DriftTrial_025_NAR (two opponents, neither finished): `s0 m1` `[2718]` only (2126.467), no
  `s0 m3` on the mode in its whole life.
- The narrative time trial 020 (no opponent): no `s0 m3` in its result row (3041.280).

So "the release is sent while an opponent is still running" fits the first row and is contradicted
by the second. The comment at lines 3415 to 3424 lists "no m3 once every AI has finished" among
three rules that fit the one official bust row; the second row above does not support reading it
the other way round. What decides the release at a completed drift trial is not known.

## 4. The score logic's drift calls

OBSERVED: the score logic 1774 (blueprint 1737, participant 377) is created at 373.042, one row
before the countdown-end row. Between 377.943 and 466.745 the host sends `s4 m1 a5` 22 times and
`s4 m2 a5` 19 times on it (first pair 377.943 / 378.543), and fires event 1 on its entity 3 five
times (396.743, 401.041, 405.643, 411.345, 443.944).

Ours: the logic is created in the countdown-end row (96.350) and deleted one row before P's
finish calls (200.600); it gets no call and no fire, while P's `s5 m2` values rise through the run.

Not known: whether the client's reports drive these calls or the host derives them from the
car. No scenario is proposed for this point until that is traced.

## Argument values in the calls both sides send

- `s61 m1 a5` `[mode, P]` in the countdown-end row: official 11111 (373.141), ours 00000 (96.350).
  The AI's is 00000 on both sides.
- `s5 m3 a37`: the last 5 bits are 11111 in both official calls (373.242) and 00000 in both of
  ours (96.450). The AI's 32 high bits agree.
- `s68 m1 a5` `[mode, P]` in the result row: official 11111, ours 00000.
- In the countdown-end rows the official host gives the AI its `s5 m0`, `s6 m0`, `s5 m3` before
  P's; ours gives P's first.
- The official `s5 m2 a133` argument is not decoded, so its fields are not compared.

## Not built

Points 2 to 4. Point 2 depends on how the server ends the opponent's run.
Point 3 has no rule yet (two official rows that differ). Point 4 needs a trace first.
