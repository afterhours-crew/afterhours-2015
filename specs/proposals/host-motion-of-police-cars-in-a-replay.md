# Host motion of police cars in a replay

Proposed for the owner's approval as additions to the draft
`specs/police/pursuit-cops-joining-and-dropping.feature` and to
`specs/police/police-patrol-and-dispatch.feature`. No spec file is changed.

Reason: the client's host simulates a police car itself whenever no client simulates it. A
recording of one client then holds no movement report for that car, only the host's own rows
of it. This server simulates no police car: a car is where its simulating client last reported
it. A replay of such a recording is therefore told where the recording's host had the car
(RECORDED INPUT, `pursuit::host_motion`, replay only), and the server's own rules then run on
that position. A live server has no such input and is unchanged.

The input is not a movement report. It reaches the server only through the world I/O of a
program that embeds it (`net::WorldIo::recorded_host_motion`, which the live socket answers
with `None`); no client message, command-line option or configuration file sets it. The server
counts each sample where it applies it and hands the count back
(`WorldIo::host_motion_account`), and the replay's case fails unless every row was taken.

## Proposed scenarios

    # Evidence [TRACED, OBSERVED]: TRACED - the ChaseInterface drop-off 0x144617a50 drops an
    #   excess-list cop beyond min(Excess, keep) (0x144617d99-0x144617dac); the excess list
    #   0x1446172e0 is worked out 2.0 s after a cop is added (0x1446099df) and at once on a
    #   removal (0x144609c9a). These are PUR-COP-EXC and PUR-COP-DROP rules; nothing is added to
    #   them. OBSERVED - drag ep4 (pose file poses-r14f1/drag-ep4.tsv): officer 5698's car 7185
    #   has the recording client's samples up to capture row 92237 (+343.835 s), hand-off rows to
    #   +344.807 s and 34 rows of the host's own motion (src=host, sim=host) from row 92298
    #   (+344.896 s) to row 92582 (+350.496 s). The car is 388 m from the racer at +345.0 s, 424 m
    #   at +347.3 s and 432 to 433 m from +348.3 s; Excess(heat 4) is 425 m. Officer 8146 joins at
    #   +346.999 s (row 92410, no CopJoin fine: two cops were chasing, the cop limit at heat 4 is
    #   2) and the host removes officer 5698 in its send at +349.095 s (row 92515). OBSERVED in
    #   the replay (lane host, round 20, server.log of `resume/run-final` with the input and of
    #   `resume/run-off-final` without it, line `chase drop-off operands`): with the host's rows
    #   as the car's pose the drop-off's operands at the drop are distance 433.2 m, excess list
    #   {the cop}, heat 4, limit 2, excess distance 425, keep radius 800, far time 0, and the
    #   join before it carries no fine; without them the cop is dropped at 3,104.8 m with an
    #   empty excess list, 2.1 s before the join, which is then fined.
    @PUR-COP-DROP-HOST-001
    Scenario: A cop whose car the recording's host simulates is measured where that host had the car
      Given the pursuit's heat is 4
      And cops A and B are the chasing cops
      And the client's last report has cop B's car 380 m from the pursued racer
      And a replay gives the server the recording host's own motion of cop B's car, 433 m from the racer
      When the excess list names cop B
      Then cop B is dropped from the chase
      And the drop is decided on the 433 m, not on the client's last report

    # Evidence [TRACED, OBSERVED]: as above; the same pursuit with the car 100 m away in the host's
    #   own motion keeps the cop (server test
    #   net::players::pursuits::tests::the_pursuit_keeps_a_cop_whose_car_has_recorded_host_motion).
    @PUR-COP-DROP-HOST-002
    Scenario: A cop whose recorded host motion is within the excess distance stays in the chase
      Given the pursuit's heat is 2
      And cops A and B are the chasing cops
      And the client's last report has cop B's car 401 m from the pursued racer
      And a replay gives the server the recording host's own motion of cop B's car, 100 m from the racer
      When the excess list names cop B
      Then cop B is still a chasing cop

    # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - the dispatch manager's despawn 0x144618920
    #   takes a released cop with no holds only at 400 m or more from EVERY human (PUR-DSP rules).
    #   OBSERVED - drag ep4 from +344.8 to +350.5 s: car 7185 is 385.9 to 442.9 m from the
    #   recorded racer (the racer's latest own client sample at each of the host's 34 rows) and
    #   110 to 121 m from racer 175's car 62 (pose rows of participant 175, the last one
    #   row 92566 at +350.197 s); the host's last row of car 7185 is row 92582 (+350.496 s), 1.4 s
    #   after it removed the officer from the chase. INFERRED - that racer 175 is why the host
    #   kept the car (the despawn call itself was not observed; the rows only show both cars).
    #   The recording's other humans are not in this world, so the outcome of the host's rule is
    #   taken with the input: a car the host still simulates is a car it had not despawned.
    @PUR-DSP-HOST-001
    Scenario: A cop whose car the recording's host still simulates is not despawned
      Given cop B was dropped from the chase and no pursuit holds it
      And cop B's car is 433 m from this world's only racer
      And a replay still gives the server the recording host's own motion of cop B's car
      When the dispatch manager looks for cops to despawn
      Then cop B is not despawned
      And once the replay no longer gives motion for cop B's car, cop B is despawned by the usual rule

## Not proposed

- Any change to the drop-off, the excess list or the despawn rule. They read the car's pose as
  before; only where the pose comes from differs, and only in a replay.
- Simulating police cars on the server. A live server goes on reading each car where its
  client reported it.
- Motion of a car the recording's client never simulated before (a car the host created
  itself, or an officer that only the host ever simulated). The replay has no server car
  standing for such a car, so its rows are left out and counted by reason in the report. In
  drag ep4 that leaves out all rows of the other racers 103, 108, 175 and 188, 397 of officer
  7564's 740 rows (cars 3412, 3528 and part of 3790), officer 7634's 18 (car 1367), officer
  2860's 2, 2 of officer 2859's 37 and officer 6275's single row (car 5681, before its first
  client sample).

## What the input is, by one rule for every officer

A pose row with `src=host` and `sim=host` is taken when its vehicle is the one of the officer's
latest client sample before it and that sample is more than 1 s old. A row stands until the
officer's next row, for at most 1 s (CONSTRUCTED: the grounding's hand-off tolerance; officer
5698's rows have one gap of 1.002 s, rows 92425 to 92475). In drag ep4 the rule takes 876 rows:

| Officer | Car | Rows | Capture rows | From the mode's creation | The officer's leave in the replay, without and with the input |
| --- | --- | --- | --- | --- | --- |
| 5698 | 7185 | 34 | 92298 to 92582 | +344.896 to +350.496 s | +344.95 s (3,104.8 m: the keep-radius branch, on the place the server created the car at) to +349.15 s (433.2 m: the excess branch); official +349.095 s |
| 33 | 797 | 341 | 96497 to 98235 | +426.297 to +460.696 s | not in the chase then (racer 103's pursuit holds it) |
| 7564 | 3276, 3790 | 343 | 111958 to 118739 | +729.699 to +750.502 s and +845.303 to +859.202 s | not in the chase then |
| 1632 | 3320 | 55 | 115924 to 128228 | +805.403 to +809.800 s and +1037.604 to +1038.803 s | +1037.7 s to +1039.0 s (801.1 m against the keep radius of 800 m); official +1038.905 s |
| 1947 | 2973 | 68 | 122210 to 125760 | +924.504 to +929.003 s and +989.802 to +991.904 s | unchanged (+1368.9 s) |
| 2859 | 6401 | 35 | 138258 to 138453 | +1225.106 to +1228.505 s | +1300.85 s to +1300.7 s; official +1300.713 s |

### Where the rule holds: rows inside the mode's life, shown for drag ep4 only

"One rule for every officer" is shown for drag ep4 and for no other episode. The replay hands
a row over only while the episode's game mode lives: a server officer stands for an official
one only between the mode's creation and its deletion (READ, research
`tools/refplay/src/reactive_story/pursuit.rs`, `mapped_cop`). In drag ep4 every row the rule
takes lies inside that life, and 876 of 876 were handed over and taken.

The same row rule takes rows in other pinned pose files (OBSERVED, a recount over
`poses-r14f1` with the round 20 review's `review-host/rule_all.py`: drag-ep2 0, drag-ep4 876,
e1026-ep1 39, manu-ep6 355, manu-ep7 204, mro-ep3 427), and for MRO ep3, the episode of
won-outlaw-02-stage, the input as built cannot be applied in full. There the rule takes all
427 `sim=host` rows of the file (officer 1106, car 5274, 171 rows; officer 1476, cars 5278 and
5812, 256 rows), from 27.8 s before the mode's creation to +308.3 s. OBSERVED (the review's
probe on the binaries of server 6fca0568, `--story-host-motion mro-ep3-roadblocks` added to
that case in a copy of the case file; `cache/scratch/post-prologue/r20/review-host/run-o2/`,
`check.log` and the case's `report.json`): the replay handed over 354 of 427 rows (officer
1106: 161 of 171, 10 due with no server officer standing for it; officer 1476: 193 of 256, 63
due with none), the server counted 354 taken, and the case failed its own recorded-input
check; the replay's mode was deleted 302.25 s after its creation in that run. The committed
case file names the option for won-outlaw-01-stage only.

So the input's domain today is: taken rows that fall inside the mode's life. Rows before the
creation or after the deletion have no server officer to go to. Whether such rows are to be
mapped, or the rule is to be defined as rows inside the mode's life, is not decided, and the
input is not to be called general before it is.

### What the runs of won-outlaw-01-stage show

Runs (lane host, round 20, binaries of server 6fca0568, under
`cache/scratch/post-prologue/lane-host/`): `resume/run-final` (the committed case file, option
on) against `resume/run-off-final` (the case file of research 71e5a7a9b, option off) and the
round 18 baseline `r18/run-final`. They supersede the first pair `run-on` and `run-off`, which
gave the same figures.

With the input the CopJoin fine at +347.05 s is gone (total fine 23,035 and fine RPC total
22,760, equal to the official ones); the cop count's entries 13 and 14 read 3, 2 as the
official ones do (1, 2 without the input); the server counted 876 of 876 rows taken. The same
eleven client steps are skipped as without the input.

89 other fine rows and one cooldown row keep their content and move in time by 0.05 to
0.25 s. Of these 90 rows 6 lie where a row of the input stands and 84 do not (OBSERVED,
`facts.json` of both runs against the stretches of the table above, each row standing 1 s at
most).

Joins and leaves (OBSERVED, the root rows of the pursuit's wire episode in `facts.json` of
both runs; the round 20 review's run against `r18/run-final` gives the same list):

| Row | Without the input | With the input | Moves by | Official |
| --- | --- | --- | --- | --- |
| leave, stand-in of officer 5698 | +344.95 s | +349.15 s | 4.2 s | +349.095 s |
| leave, stand-in of officer 1632 | +1037.70 s | +1039.00 s | 1.3 s | +1038.905 s |
| join | +1131.25 s | +1131.20 s | 0.05 s | +1131.212 s |
| join | +1200.25 s | +1200.20 s | 0.05 s | +1200.305 s |
| join | +1241.75 s | +1241.70 s | 0.05 s | +1241.610 s |
| two leaves | +1270.25 s | +1270.35 s | 0.1 s | +1270.309 s |
| leave | +1300.85 s | +1300.70 s | 0.15 s | +1300.713 s |
| join (the one the official list does not have: 17 official joins, 18 ours) | +1305.40 s | +1304.65 s | 0.75 s | none |
| leave of that cop | +1322.70 s | +1322.60 s | 0.1 s | none |

So the joins move by up to 0.75 s and the leaves by up to 1.3 s beside officer 5698's own;
every other join and leave keeps its time. The join at +347.05 s keeps its time and loses its
fine. Which officer's rows move which of the rows above was not separated.

### What else the option changes

- On the server: while a sample stands for a cop's car the dispatch manager's despawn skips
  that cop (scenario PUR-DSP-HOST-001). The reason is INFERRED (racer 175 near the car; the
  host's despawn call is not in the recording). Without the skip a first build lost three
  officers while the input still named their cars and the case failed on the count (taken
  862, not taken 16, gone while named 3; `lane-host/run-on-1-no-s6-skip/check.log`).
- In the replay: the release of the officer mapping is delayed. READ (research
  `tools/refplay/src/reactive_story/pursuit_poses.rs`, `Track::ended`, and `pursuit.rs`,
  `Mapping::release_ended`): with the option the host's last row counts as the officer's last
  sample, so the server officer that stands for an official one (CONSTRUCTED mapping) is
  freed later. That this is what moves the 84 rows outside the input's stretches is INFERRED
  (the round 20 review), not shown. Against the official times the moved rows do not only
  improve: 49 nearer and 40 further by the lane's and the review's count
  (`lane-host/resume/closer.py`; not recomputed for this correction).

### The drop-off operands line and its log level

The operands cited in this proposal are read from the server's log line
`chase drop-off operands` (`crates/server/src/pursuit/chase.rs`, log target
`nfs_server::pursuit::chase`). The cited runs switched nothing on for it: on server 6fca0568
the line was at info level, and the replay writes `server.log` at info level by default
(research `tools/refplay/src/owned_world.rs`: default INFO, DEBUG for the one target
`nfs_server::net::players::driving_distance`).

The line also runs on the live server, and a decision was made that it is a diagnostic: with
this correction it is at debug level. It is shown at DEBUG only. The live server writes its
log at info level (`crates/server/src/cli.rs`: the subscriber's default, no option raises
it), so it does not write the line. A replay writes it again only when its log filter lets
DEBUG through for target `nfs_server::pursuit::chase`; with the filter as it stands a story
run on this head does not write it, and the operands above stay those of the runs on
6fca0568. No test and no story check reads the line (searched in both worktrees; its only
other mention is the research note).

The pinned pose file has no `sim=host` row after capture row 138453 (+1228.505 s), so the
input is empty for the last 140 s of the episode. If the pose folder is made again from a
repaired decode the rows, and with them this table, can change.

## Evidence held with the change

- Research worktree: `tools/refplay/src/reactive_story/host_motion.rs` and `pursuit_poses.rs`
  (`HostMotion`), option `--story-host-motion`, capability `recorded-host-motion`
  (`tools/conformance/story_cases.py`, `host_motion_failures`).
- Server tests `net::players::pursuits::tests::the_pursuit_keeps_a_cop_whose_car_has_recorded_host_motion`
  and `traffic_content::population::tests::a_recorded_host_sample_stands_for_a_cops_car_until_the_input_stops_naming_it`.
- Runs under `cache/scratch/post-prologue/lane-host/`: `resume/run-final` (the committed case
  file: won-outlaw-01-stage with the option and the cases chained after it),
  `resume/run-off-final` (the same binaries, the case file of research 71e5a7a9b without the
  option), `resume/rowdiff-off-vs-on-final.txt` (the row-by-row difference between the two),
  `run-on-1-no-s6-skip` (the first build without the despawn exception) and `evidence/` (the
  rows per officer, the other racers' distances to car 7185). The first pair `run-on` and
  `run-off` is superseded by the two final runs.
- The round 20 review's receipts under `cache/scratch/post-prologue/r20/review-host/`:
  `run-own` (its own run of the same cases; every `outputs.json` equals `resume/run-final`'s),
  `run-o2` (the MRO ep3 probe) and `rule_all.py` (the rule counted per pose file). The scripts
  of this correction are in `cache/scratch/post-prologue/r20/fixup-host/` (`joins.py`,
  `moved_in_stretch.py`, `dist7185.py`).
- The form was decided before the build: an earlier trial sent the host's rows as the replay
  client's own movement report (`lane-cast/evidence/host-motion-trial.patch`); that form is not
  used.
