# A created free-roam scoring logic carries its collision queries' state

Proposed for the owner's approval as an addition to the free-roam driving-style scoring spec; no
APPROVED scenario states this today and no `.feature` file is changed. Until a decision is made,
the test cites this proposal.

Labels: TRACED (address in the client image, base 0x140000000), OBSERVED (capture, world time in
seconds), READ (file and line, or asset and object), RAN, INFERRED.

## Proposed rule (official behaviour)

```gherkin
  Scenario: A free-roam scoring logic is created with each collision query's state after the host's next update
    Given the free-roam driving-style or data acquisition logic starts for a player's car
    When the server creates its entity
    Then each collision query's Boolean in the creation is whether the query is querying after the host's next update
    And the server sends no Begin call for a query the creation already shows querying
```

## Evidence

- TRACED `0x14433c9b0` (client `Client_CollisionQueryEntity` network init): the creation bit read
  by `0x143410e40` is stored at `this+0x160` (`0x14433c9fe`). The receivers of methods 1 and 2 are
  bound to `this-0x40` (`0x14433ca0b`, `0x14433ca60`); Begin `0x144337540` writes `[rcx+0x1a0]=1`
  and Terminate `0x14433dca0` writes `[rcx+0x1a0]=0`, that is `this+0x160`. The creation bit is
  the query's querying byte.
- READ installed content (probe receipt `r33/score/probe-free-roam-queries.txt`): the driving-style
  logic's collision queries are, in serializer order, `cleandrivingscoringlogic` #14 (selector 4,
  Begin and Terminate from CompareFloat #2), `nosscoringlogic` #18 (selector 6, from the NOS query's
  events) and `slamcopscoringlogic` #5 (selector 9); the acquisition logic's only one is
  `slamcopscoringlogic` #5 (selector 3). The slam query's Begin comes from Delay #1, `Delay 0.0,
  AutoStart, RunOnce` (EBX dump `r19/open3/ebx/gameplay_scoring_slamcopscoringlogic.json`), which
  the startup schedules and the next update fires.
- OBSERVED, mro-easy (receipt `r33/score/initstate-mro.txt`): 28 creations of
  `gameplay/scoring/drivingstylescoringparticipantlogic`: 25 read 4 false, 6 false, 9 true, and 3
  read 4 true, 6 false, 9 true; none is followed by an `s9 m1`. 19 creations of
  `gameplay/drivingdataacquisition`: 3 true in all. Object 7422 (3,041.28 s, after time trial
  020): first host call `s4 m1` +0.899 s.
- OBSERVED ours before the change (`initstate-ours-tt020.txt`, `initstate-ours-drift023.txt`,
  `r32/drift/ours-023.tsv`): every driving-style creation 4 true, 6 true, 9 true, and an `s9 m1` in
  the next host row (object 358: created 210.150, `s9 m1` 210.200).

## Not built

- The redundant Begin. The official host sends no Begin for the slam query after the creation
  (28 of 28 driving-style creations, no `s9 m1`); ours still sends `s9 m1` in the host row after
  the creation (Delay #1 fires at the next walk while the server's query is not yet querying).
  The fold (drop the first Begin of a query the creation already shows querying) was written but
  not committed: no unit test could drive a free-roam walk in the installed harness in time
  (`r33/score/OPEN.md` F).

## Not covered

- The 3 of 28 official creations with 4 true: by this rule the clean-driving compare held at the
  host's next update; the server takes the state after the startup and Begins query 4 later by a
  call. Not changed (INFERRED, one input of the compare not read).
- Event-owned logics (created by the game mode) keep their Booleans from `event_logic.rs`; ours
  still sends `s11 m1` on `eventdrivingstylescoringparticipantlogic` in its creation's step, which
  no official row shows. That belongs to the game-mode lanes.
