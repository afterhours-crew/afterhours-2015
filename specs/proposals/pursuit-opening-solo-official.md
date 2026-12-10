# A pursuit's tracker comes only from a game's sighting report, and the solo opening walk

Proposed for the owner's approval as an addition to `specs/police/pursuit-start.feature` (DRAFT),
which is unchanged. It records a decision already made and the evidence behind it. The server's
behaviour is unchanged by this proposal: it already does what the scenarios below say. No test
cites these scenarios until a decision on this proposal is made.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and line, or
asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## 1. The decision (10 December 2026)

A decision was made (option (b) of the question in `cache/scratch/post-prologue/r29/DECISION.md`):
the opening walk of the Outlaw 02 roadblock pursuit (MRO ep3, mode 5418, story case
`won-outlaw-02-stage`) is compared with what the official server does when the recorded game is
its only connection, walks 436738..436739, not with the recorded 436733..436736. It covers that one
row and nothing else: no other fixture, row, window, count or case changes.

What changed for it (research `tools/conformance`):

- `fixtures/pursuit-wire-mro-ep3-roadblocks.json` `walk_anchor.opening` is [436738, 436739]. The
  recorded interval stays as `opening_recorded` [436733, 436736] and the decision as
  `opening_basis`.
- `pursuit_wire.py` `DECIDED_OPENINGS` holds the decision; `walk_anchor` (the `extract` command's
  anchor) applies it and refuses a clock file whose recorded interval is not the one it replaces;
  `recorded_walk_anchor` stays the recording alone. Tests in `test_pursuit_wire.py`.
- The case keeps no exclusion: its `input_limited_wire` kinds stay exactly `["walk_order"]`.

## 2. Why the recorded interval cannot be met by a one-connection server

- OBSERVED (round 28, `r28/sighting/DECISION.md`): the official host already held the racer's
  tracker (plb 5416) in its frame of walk 436730, which acknowledges client sequence 1016, while
  the recording client's sighting of the racer by cop 1106 is sequence 1018 (sent 2461.720 s). The
  recording client's whole world flow is decrypted (171,703 rows, no MAC failure, a continuous
  keystream cursor over 113,020 steps) and holds no earlier sighting.
- TRACED (round 28): the official server realm opens a racer's tracker only when it receives a
  "cop can see racer" call. The sighting handler 0x14462c2e0 has one reference, its registration
  in the tracker's call table (0x1446320fa, 0x144632151); the server's own send paths hand
  messages to connections and never back to its own listener (0x1439d13b0, 0x14411d5d0). The
  handler reads only the cop and the racer, nothing about the sending connection
  (`r19/review-open3/l-handler.txt`), so a sighting from any connection counts.
- OBSERVED (round 29, `r29/topology`): the world game was CLIENT_SERVER_DEDICATED; its host id
  925390692 holds no player slot and is in no user-session frame. TRACED in this client image: a
  Main with the server flag (+0x20) set never runs createClient, the only path that creates the
  realm-0 call manager the sighting stub sends through. INFERRED: that EA's own server binary,
  which is not in hand, does the same.
- TRACED (round 29, `r29/rule`): the client's sighting rule, LookForLawbreakersBehaviour
  0x14427d170, is the only path to the sighting call; neither it nor the sender (0x14426bdb0,
  0x144268f90) tests the local player, the simulated cars or the connection. It reports a racer with
  a registered participant that the client holds no plb for within 75 m (0x141fff6b4) with a clear
  ray (sight test 0x144278070); for a racer with a plb the range grows with heat, to 200 m at heat 8.
  READ: copslogic `ClientVisUpdateTime` 0.8 s.
- INFERRED: the early sighting came from one of the 7 other connected players' clients. Which one
  is not identified.

So the recorded opening needs a sighting from another connection, received by walk 436729
(436736 - 7), which is in no recording.

## 3. The solo official opening: S + 7

- Rule: opening = S + 7, S the walk the host receives the creating sighting on. RAN
  (`r29/solo-timing`, refuted and upheld in `r29/refute-solo-1`): drag 789's PursuitInfo bracket
  gives at least 7 whoever created the plb; the age-based opening of MRO 3019 and Manu 1144 gives at
  most 7. The opening walk O is taken from the escape mode's root age (O = W - round(age * 30));
  the clock that age is measured on is INFERRED, not traced. It agrees with every PursuitInfo
  bracket (13 of 13).
- S for sequence 1018: not in walk 436730's send (49 ms after sending; no acknowledgement under
  75 ms in any capture), in walk 436733's send. So S is 436731 or 436732 and the solo opening is
  436738 or 436739. The rows cannot tell the two apart (`r29/refute-solo-2`).
- The pose rule plays no part: by walk 436731 the host has the racer's revision 436702 (9.454 m from
  the lane), received by walk 436730, so the query's first update already sees the racer on the
  road (`specs/proposals/host-vehicle-pose-between-movement-samples.md`).
- This server opens on 436739: the replay delivers 1018 on walk 436732 (research
  `tools/conformance/pursuit_clock.py` `receipt()`, a CONSTRUCTED placement), and the server
  creates the tracker on the walk it handles the sighting (`crates/server/src/net/players/pursuits.rs`).
  If 1018 reached the official host on 436731, ours is one walk later; that placement is the
  replay's, and no row fixes it.

## Proposed scenarios (official behaviour)

    Scenario: A sighting report from any connected game starts the watching of the racer it names
      Given racer A and racer B are each in a different player's game, both connected
      And no cop is watching racer A
      When racer B's game reports that cop 7 sees racer A
      Then the host creates racer A's watching object in the host frame that handles the report

    Scenario: The host starts no watching without a sighting report
      Given a racer that no connected game has reported as seen
      When the racer drives within 75 m of a cop on any number of host frames
      Then the host creates no watching object for the racer

Evidence: section 2 (TRACED handler, OBSERVED E1026 row 8409, a report from a client that
simulated neither car, at 312.5 m). The 75 m in the second scenario is the client rule's range
for a racer without a plb (TRACED 0x141fff6b4, `r29/rule/NOTES.txt` step 7); the host side reads
no range at all (TRACED, section 2).

Not proposed as a scenario: the S + 7 count. It follows from the road query's eight updates
(`specs/police/pursuit-offences.feature` PUR-OFF-SPD-002, DRAFT) and the creation walk above; the
age clock it is measured with is INFERRED.

## Not built, and open

- Nothing is built for this: the server already takes sightings only from client reports, from any
  connection (`pursuits.rs`, `Claim::Sighting`).
- Open (`r29/DECISION.md`, "What would make this firmer"): an official capture with one connected
  player and a pursuit opening; what held the recording client's own ray for 353 ms; the
  full-flow continuity check and roster census for E1026 plb 1686 and Manu plb 4657; the clock of
  the GameModeRoot age.
