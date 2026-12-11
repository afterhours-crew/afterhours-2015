# A high-heat chase starts one host packet late when the previous pursuit ended moments before

Proposed for the owner's approval as an addition to `specs/police/opening-fine-total.feature` and
`specs/police/fines-between-pursuits.feature` (both DRAFT, unchanged). It names when the
activation's ignored-surrender charge is made, which decides whether PUR-FIN-OPEN-001 (in the
announcement) or PUR-FIN-OPEN-002 (its own charge) applies to a pursuit created above the pull-over
heat. The threshold below is fitted to the official recordings; the cause behind it is not traced.

Labels: TRACED (client image `amy-story-e1278/e1280/nfs16-flat-image.bin`, address), OBSERVED
(official decode, world seconds, row), RAN, INFERRED, CONSTRUCTED.

## Scenario text as proposed

    @PUR-FIN-OPEN-003
    Scenario: A chase above the pull-over heat starts one packet late right after another pursuit
      Given the driver's previous pursuit was removed less than 5.65 seconds ago
      And the driver is above the pull-over heat
      When police announce a new pursuit
      Then the announcement shows the driving offence only
      And about 0.1 seconds later the chase becomes active
      And the ignored-surrender charge arrives once, as its own charge

    @PUR-FIN-OPEN-004
    Scenario: A chase above the pull-over heat starts on the first update otherwise
      Given the driver had no pursuit removed in the last 5.65 seconds
      And the driver is above the pull-over heat
      When police announce a new pursuit
      Then the chase becomes active on the first update after the pursuit was made

## Evidence

TRACED, the client's activation (the host logic is in the same binary):

- `activate` 0x14466a8d0 has one gate: the escape state's `+0x37c` is not 2 (surrender requested,
  written at 0x1446638d9) and not 4 (active) (0x14466a8e6-0x14466a8f4). It checks no cop, no chase
  goal and no target: it reports action 0 for the racer from 0x144664310 through 0x1446305c0
  (0x14466a9e0-0x14466a9ed).
- Its three callers: the escape state's message handler 0x14466b2c0 (vtable slot 0x1422c8028) on
  message 0x055615d0 when the bool property 0x142f69748 (BustingEnabled) reads true (0x14466b415-
  0x14466b42c); the participant entry 0x144667590 (slot 0x1422c80d8), only in state 3
  (0x14466772e), which the participant exit 0x1446694c0 sets when the pursued racer leaves in
  state 0 or 1 (0x14466966d); and updatePrompt's caps (0x14466cb9c; installed 25 s and 30 s).
- BustingEnabled is written by the HeatEscalation PreSim update 0x1446344a0 (manager registered
  as `ServerHeatEscalationEntity`, priority 200000, 0x144627cd3) only when the heat it reads
  (property 0x142f696a8) differs from the entity's stored `+0x30` (`je` at 0x14463451e); then
  `heat > [data+0x18]` (SurrenderHeatLevelThreshold, `setg` at 0x144634583) is written
  (0x1446345a1). HeatEscalation is escapegamemode #22, so each pursuit has a new one; the update
  first takes newly registered entities (0x14375e1f0 at 0x1446344ac); an entity registers at its
  init (0x144631350 -> 0x143760890, vtable slot 0x1422be510).
- So the charge is made on the first HeatEscalation pass after the new mode's entities start, and
  nothing about the pursuing cop gates it. INFERRED: the pursuing cop's ChaseTargetGoal follows the
  same start (EscapeChaseTargetProvider is part of the mode), which is why the goal and the charge
  are late together. Why the start is late is NOT TRACED.

OBSERVED, every escapegamemode creation in six official decodes (23 creations; round 37 census
`r37/precreation/judge/census-table.txt` for five decodes, and this round's decode of
`Career - Outlaw - Medium (max attack normal).ahcap`, 157,711 rows, 0 failures,
`r37/fold2/dec/outlaw-medium-long/census-table.txt`):

| creation | heat | action 0 in the announcement | chase goal | previous pursuit removed |
|---|---|---|---|---|
| mro 2977.884 (TT020 ep5) | 5 | no; 405 as its own charge at +0.197 | +0.099 | 3.804 s before |
| outlaw-medium 2245.218 | 4 | no; activation +0.197 | +0.097 | 4.604 s before |
| mro 3019.483 (TT020 ep6) | 5 | yes | 0.0 | 6.703 s before |
| outlaw-medium 2519.316 | 4 | yes | 0.0 | 8.698 s before |
| outlaw-medium 2210.614 | 4 | yes | 0.0 | 9.802 s before |
| 8 more creations at heat 2 or more | 2-6 | yes | -0.101 to 0.0 | 20.5 s or more, or none |

All 10 creations at heat 0 or 1 have no action 0 in the announcement (the heat gate above).
Of the 13 creations at heat 2 or more, the two without action 0 are exactly the two created less
than 6.703 s after the previous pursuit's mode was removed; the next shortest gap is 6.703 s
(folded). The racer's cop in 2245.218 (6943) was not bound to the previous pursuit (no call pairs
it with mode 6737 or plb 6729), so the round-37 candidate "the cop was already bound" does not
hold for the second case; the gap does.

Retired explanations (OBSERVED, outlaw-medium 2245.218 against the TT020 controls; rerun:
cache/scratch/post-prologue/r37/fold2/check-second-negative.py, 0.68 s):
- A prior binding of the pursuing cop: from cop 6943's creation (row 126087) to the mode's creation
  (row 126256) there are no host s9/s10 calls; the only s10 in either direction is the client's
  [6119]. The same decoder finds all four host s9/s10 calls on [6891, 7067] in TT020 ep5.
- Hard braking or the cop not closing: the racer accelerates from 26.23 to 35.89 m/s over the last
  second, closing at +31.36 m/s when the cop is sighted and +33.94 m/s just before the creation.
- The cop's age: on-time TT020 ages 3.204 s and 3.493 s lie between the late ages 2.902 s and 5.101 s.

What remains is the observed bracket: a gap of 4.604 s or less was late, 6.703 s or more was on time.
No official creation falls inside 4.604-6.703 s, and no game-data timer for it has been found.

CONSTRUCTED: the threshold 5.65 s, the midpoint of the largest late gap (4.604) and the smallest
on-time gap (6.703); it is fitted, not observed, and stays open until an independent high-heat creation
inside the bracket or a timer in the game data decides it. The delay of one host packet (0.1 s) is OBSERVED (chase goals +0.099 and
+0.097); the activation follows on the first update after it.

## What the server does under this proposal

`crates/server/src/net/players/pursuits.rs`: the lane remembers when its last pursuit's ghosts
were deleted; a creation less than 5.65 s later delays the mode's HeatEscalation activation
(`crates/server/src/pursuit/host.rs`, `Host::host_frame`) to the first walk one host packet
(0.1 s) after the creation. Nothing else changes: the creation cop's chase goal still rides on the
creation (a remaining difference, official +0.1 s), and a fine charged inside that 0.1 s still
activates at once through `Pursuit::fine` (not seen in any recording).

Tests: `crates/server/src/net/players/pursuits/tests/late_start.rs`.
