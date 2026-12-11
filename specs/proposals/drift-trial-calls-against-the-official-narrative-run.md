# The drift trial's game-mode calls against the official narrative run

Proposed for the owner's approval as an addition to `specs/events/drift-trials-and-contests.feature`
(APPROVED 2026-12-07), which is unchanged; no APPROVED scenario states the order or presence of
these calls today (its two scenarios are about the reward tier and the contest placing). Until a
decision is made, no test cites a scenario for it. Point 1 is built (a server rule from the
official rows below; test `net::players::events::tests::installed::drift_trial_order`), and so is
point 5 (round 32; test `net::players::events::tests::installed::drift_trial_start_order`). Points
2 to 4 are not built, and the keyed MRO comparison row `drifttrial-023-nar` reports them as
failing classes. Round 32 (lane drift) read two more official drift trials, those of the manu-easy
capture (DriftTrial_024_NAR, game mode 3604, 735.893 to 860.687, and the ordinary DriftTrial_024,
game mode 5586, 1104.590 to 1208.391; the driver is participant 355 and neither has an opponent),
and the client's rows of all four; what that adds is under "Round 32" in each point. RAN
`cache/scratch/post-prologue/r32/drift/win.py` (outputs `off-023.tsv`, `off-025.tsv`,
`off-manu.tsv`, `ours-023.tsv` beside it).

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
and `s68 m0`.

Round 32: the difference is in the story case's constructed client, not in a server rule that was
found wrong. OBSERVED official client rows (direction client, the event scene 264, `m2 a71`
crossing reports): the client reports the crossings of both cars, its own (vehicle 574, 19
reports, the last, `s27`, at 467.888) and the opponent's (vehicle 1745, created 363.342 with the
event; 18 reports from `s54` at 376.922 to `s26` at 473.089), and the host's pairs follow them (19
for the driver, 18 for the opponent; for example the opponent's report `s51 m2` at 378.822 and
its pair at 378.943). The opponent's car reports the last checkpoint `s27` at 478.587, after the
mode's deletion (478.047), so the official host is not told that the opponent finished while the
mode lives. OBSERVED ours (`ours-023.tsv`): the constructed client reports
19 crossings for each car, the opponent's exactly 1.000 s after the driver's at every checkpoint
(102.350 / 103.350 to 200.550 / 201.550), so the opponent crosses the last checkpoint 1 s after
the driver and the server reports its finish. What the official host sends when an opponent does
reach the end of a drift trial is not in any capture read (0 of 3 opponents did).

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

Round 32, the two manu-easy runs: DriftTrial_024_NAR (no opponent) sends `s0 m3` `[3604, 355]`
and then `s0 m1` (860.586), and one row later `s0 m7 a5` `[3604]` (861.486); the ordinary
DriftTrial_024 (no opponent) sends `s0 m1` `[5586]` only (1208.189) and `s0 m7` one row later
(1209.091). So of four official drift trials two send the release (023_NAR, one opponent;
024_NAR, none) and two do not (025_NAR, two opponents; 024, none): the number of opponents does
not decide it, and neither does being a narrative variant. One thing does differ between the
three narrative rows, and is written here as a lead only (three samples, the field not decoded,
nothing traced): in the same result row the narrative start volume's release names the driver
with the 5-bit argument 11111 where the mode release follows (477.848 `s32 m1`; 860.487 `s4 m1`)
and 00000 where it does not (2126.467 `s101 m1`). `s0 m7` is in both manu-easy runs and in
neither mro-easy drift trial. RAN `cache/scratch/post-prologue/r32/drift/m3scan.py` over both
whole decodes for the same lead in other families' completed narrative events: the release's
argument is 00000 and there is no `s0 m3` at mro-easy 257.250 (touge), 801.651 and 3041.280
(time trials) and manu-easy 666.287 (drift contest); it is 00000 and there is an `s0 m3` at
mro-easy 1805.559 (touge 014, won). So 11111 goes with the release in 2 of 2 rows and 00000
goes without it in 5 of 6, the exception being a touge.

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

Round 32, what the rows show (nothing traced in the client yet):

- The fire answers a client report. OBSERVED: the client sends `s4 m0 a39` with the references
  `[1774, 0]` (the score logic itself) at 396.618, 400.918, 405.519, 411.184 and 443.824, each
  together with an `s6 m0 a39` `[1773, 0]` on the driving-style logic; the host's `logic Fire [1]`
  on entity 3 of 1774 follows 0.120 to 0.161 s later (396.743, 401.041, 405.643, 411.345,
  443.944). RAN `s4.py` over all four official drift trials (`s4-four-runs.txt`): 9 of 9 fires
  follow such a client call by 0.109 to 0.211 s (5 in 023_NAR, 2 in 025_NAR, 2 in 024_NAR; the
  ordinary 024 has neither a client call nor a fire), and no client `s4 m0` goes without a fire.
  The first 32 bits of the client's argument are the value 1 in all 9 calls; its last 7 bits
  differ between runs (1001101 in all five calls of DriftTrial_023_NAR; 0000000, 0100011,
  0110000, 1110010 in the four of the other two runs). The constructed client
  of the story case sends no call on the score logic at all (RAN the call census of
  `ours-023.tsv`: crossing reports, `s49 m1`, `s32 m3` and the sequence completions only).
- `s4 m1` and `s4 m2` are not answers to a client call (RAN `s4.py`: the nearest earlier client
  call, other than the `s49` ping, is up to 1.684 s before in 023_NAR, 2.906 s in 025_NAR and
  3.340 s in 024_NAR). Counts: 22 `m1` and 19 `m2` (023_NAR), 53 and 50 (025_NAR), 41 and 40
  (024_NAR), 42 and 42 (024). In 023_NAR they mostly alternate, and three `m1` are followed by a
  fire and no `m2` (396.040 / 396.743, 399.940 / 401.041, 409.241 / 411.345). In the other three
  runs two `m1` often stand before two `m2` (`m1 m1 m2 m2`), so the pair is not simply one thing
  opening and closing. INFERRED only: the host derives them from the car's motion. What the
  client does with either call is not traced, so nothing is built.
- A few `s4` calls carry a non-zero 5-bit argument: `m1` 11111 at 412.242 (023_NAR), `m2` 10001
  at 2006.667, `m1` 11111 at 2043.268 and 2053.565, `m2` 00001 at 2075.465 (025_NAR), `m1` 11111
  at 839.087 (024_NAR). Each of the four 11111 values is the first `m1` after a fire.
- The rows of the logic's creation and deletion do not follow one rule in the official runs:
  created one row before the countdown block (023_NAR, 373.042 / 373.141), two rows before
  (025_NAR, 1999.166 / 1999.365) or in its row (024_NAR 746.586, 024 1115.391); deleted in the
  driver's finish row (023_NAR 468.544, 024_NAR 844.890) or one or two rows before it (025_NAR
  2115.770 / 2115.868, 024 1197.489 / 1197.689). Ours (created in the countdown block's row,
  deleted one row before the finish calls) is inside that spread, so no change is proposed for
  the rows.

Not known: what the client does with `s4 m1`, `s4 m2` and the fire, and what the client's `s4 m0`
argument carries. No scenario is proposed for this point until that is traced.

## Argument values in the calls both sides send

- `s61 m1 a5` `[mode, P]` in the countdown-end row: official 11111 (373.141), ours 00000 (96.350).
  The AI's is 00000 on both sides.
- `s5 m3 a37`: the last 5 bits are 11111 in both official calls (373.242) and 00000 in both of
  ours (96.450). The AI's 32 high bits agree.
- `s68 m1 a5` `[mode, P]` in the result row: official 11111, ours 00000.
- In the countdown-end rows the official host gives the AI its `s5 m0`, `s6 m0`, `s5 m3` before
  P's; ours gave P's first. Built in round 32, see point 5.
- Round 32: the same three values in the other official runs. `s61 m1` `[mode, driver]` is 11111
  in 4 of 4 runs and 00000 for 3 of 3 opponents; `s5 m3 a37` ends 11111 for 4 of 4 drivers and 3
  of 3 opponents; `s68 m1` is 11111 in 4 of 4 runs; `s76 m1` `[mode, opponent]` is 11111 for 3 of
  3 opponents. This server sends 00000 in each. Whether the client reads these five bits is not
  traced for these state fields (`crates/world/src/game_mode.rs` writes them as alignment bits
  for every family), so they are not built. Round 33, TRACED for the game mode's root interface
  only (`cache/scratch/post-prologue/r33/drift2/TRACE.md`): the call dispatcher `0x14411c9a0`
  reads the target, the interface index, the sequence and the method index, and the two delegate
  classes of the root's methods (`0x14434c500` for methods 1 and 7, `0x14446ab30` for methods 2
  to 5) read no bit of the message, so the 5 bits after a root call (`s0 m3`, `s0 m4`, `s0 m7`)
  are read by nobody on the client.

## 5. The opponents leave the countdown before the driver

OBSERVED DriftTrial_023_NAR, 373.141 to 373.242: after the countdown block (`s61 m1`, `s58 m0` on
the driver, `s58 m2 a69`, then `s61 m1`, `s58 m0` on the opponent) the host sends `s58 m1`, `s5
m0`, `s6 m0 a69`, `s5 m3 a37` on the opponent 1734 and then the same four on the driver 377.
DriftTrial_025_NAR, 1999.365 to 1999.467: opponent 2715's four, opponent 2714's four, then the
driver's. 3 of 3 opponents in the 2 official drift trials that have opponents.

Ours before this change (96.450): the driver's four, then the opponent's.

Built: in a drift trial the race-start step sends the opponents' calls first
(`crates/server/src/net/players/events.rs`, `Step::Racing`). The installed-catalog test drives
drifttrial_023_nar to the race start and requires the opponent's four calls and then the
driver's, with the installed selectors 58, 5 and 6; it fails with the old order. Installed inputs
this changes: every installed drift trial with at least one opponent; a drift trial without
opponents sends what it sent before.

Round 33, what orders the racers is NOT settled, and "drift trial" is not shown to be what
decides it. In every other family this server still sends the driver's calls first; that is this
server's order, not the official host's. OBSERVED, every official race start with at least one
opponent in seven decodes (RAN `cache/scratch/post-prologue/r33/drift2/startorder.py`, output
`startorder-all.txt`: per countdown block, the racers in the order of their DNF-deadline call):
39 starts, the driver last in 21, in the middle in 15 and first in 3 (mro-easy 10 last, 2
middle; manu-easy 2 and 2; E1026 2 last, 5 middle; spike-circuit 6 and 1; E994 run 02 1 and 2;
E1285 3 first, 1 middle; career 2 middle). The time trials of mro-easy (511.449, 713.549), its
drift contest (1856.862), drift train (2201.169) and touges put the driver last as the two drift
trials do. No key read from the rows fits all 39: not the opponents' participant numbers (in
descending order in 21 of 39), not the car word of each racer's `m3 a37` call. The countdown
block of the same start names the driver first and then the opponents (mro-easy 99.339: driver,
643, 640, 642, 641; the race-start calls then go 643, 640, 642, driver, 641), so the race-start
order is not the countdown block's order either. Each racer's deadline argument is larger than
the one sent before it in every start (see below), so the host starts the racers one after
another within one step; what puts the driver where is not read from anything the client gets.
The client's receivers of these calls were not traced. Not built for the other families: the
samples disagree with every rule tried.

The deadline argument. OBSERVED, the same 39 starts and 7 solo starts (RAN `deadline.py` and
`deadline_stats.py`, outputs `deadline-all.txt`, `deadline-stats.txt`): the `m0 a69` DNF
deadline of each racer minus the countdown-end argument of the block's one-reference `m2 a69`
call is 80.019 to 80.036 s in 43 of 46 starts (the others: manu-easy 223.379, 80.006 to 80.009;
E1285 4129.439, 80.005 to 80.006; career 585.125, where one opponent gets a second deadline
0.6 s later). It grows from racer to racer in call order in 45 of 46 starts (the values are
printed to 0.1 ms): by at most 0.5 ms to an opponent in 98 of 100 steps, and by 1.9 to 2.9 ms
to the driver in 32 of the 36 starts in which the driver is not first (0.3 to 1.8 ms in the
other 4). DriftTrial_023_NAR: opponent 12548.8700634, driver 12548.8726292, 80.0288 and
80.0313 s after the countdown end 12468.8412992. So the official deadline is the countdown's end
plus the event's DNF time plus about 0.03 s, read from the host's clock once per racer. This server sends
one value for every racer, the race-start step's time plus the DNF time: 79.835 s after its
countdown-end argument (the step runs 0.100 s after the countdown call, whose end argument lies
0.265 s after it), 0.195 s earlier than the official host. NOT CHANGED in round 33: the existing
test `net::players::events::tests` asserts the old value (`deadline == Some(3.2 + 80.)`,
`crates/server/src/net/players/events/tests.rs`), and no expected value of an existing test may
move without a decision. Proposed: the deadline is the countdown-end argument plus the DNF time
(the per-racer clock reads are the host's own timing and are not built).

Proposed scenario:

```gherkin
Scenario: A drift trial's opponents leave the countdown before the driver
  Given a drift trial with the driver and one opponent has finished its countdown
  When the race starts
  Then the server sends the opponent's race-start calls before the driver's
```
- The official `s5 m2 a133` argument is not decoded, so its fields are not compared.

## 6. The intro's scripted-input goals run on each car's own clock

OBSERVED (class `scriptedinputgoal` of the keyed row), two official runs, three opponents: the
driver's first goal is created in the mode's creation row and replaced 5.984 to 6.090 s later;
an opponent's first goal is created only after its vehicle exists and is replaced 5.999 to 6.098
s after its own creation.

| Run | Mode created | Driver's goal created / replaced | Opponent's vehicle created | Opponent's goal created / replaced |
| --- | --- | --- | --- | --- |
| 023_NAR | 362.151 | 1744: 362.151 / 368.241 | 1745: 363.342 | 1756: 363.443 / 369.541 |
| 025_NAR | 1988.280 | 2725: 1988.280 / 1994.264 | 2726: 1988.764, 2727: 1988.866 | 2730, 2731: 1989.064 / 1995.063 |

Ours: both first goals are created at 85.750, one row after the mode (85.700), and both are
replaced at 91.600. Not built: the official host creates an opponent's vehicle 0.48 to 1.19 s
after the mode and ours in the mode's rows, so the opponent's clock has no later start here; a
rule for it was not settled in round 32. The keyed class also lacks 10 tokens that belong to
other events' opponents, which the comparison's decoder cannot tell apart yet.

## Calls after the mode's deletion (round 32 review, defect 8)

OBSERVED in 4 of 4 official drift trials: about 0.7 s after the row that deletes the game mode's
ghost the host sends three more calls naming the deleted mode and the driver, `s3 m1 a5`,
`s19 m0 a5`, `s0 m4 a5` (mro-easy 478.745 after the deletion at 478.047, 2127.366 after
2126.668; manu-easy 861.486 after 860.687, 1209.091 after 1208.391; the decoder marks them
`unpublished_object`). The two official time trials read have none. This server sends nothing
after the deletion (story case `won-drift-trial-023-nar`, 210.550).

TRACED (`cache/scratch/post-prologue/r33/drift2/TRACE.md`, section 1): the client's call
dispatcher resolves the call's target first and leaves without calling any handler when the
target does not resolve (`0x14411ca85 test rbx,rbx`, `je 0x14411cb07`). INFERRED: a ghost the
client deleted 0.7 s earlier does not resolve, so the three calls do nothing on the client.
`s0 m4` on a live mode would insert the participant into the root's second member tree
(`0x144049c10`, TRACED). Not built: this server's call encoder cannot name a deleted object, and
by the trace nothing on the client depends on the calls.

## Not built

Points 2 to 4. Point 2 needs the story case's client to report the opponent's crossings as the
recorded client did (18, the last two after the driver's finish); the server then sends no finish
for it. Point 3 has no rule yet (four official rows, two with the release and two without).
Point 4 needs a trace first, and the story case's client must then send the recorded `s4 m0`
reports. Point 6 needs a rule for when an
opponent's vehicle and goal are created. The 5-bit argument values need a trace of the client's reader.
