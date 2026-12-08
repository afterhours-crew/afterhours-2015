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
    #   the replay (lane host, run-on, server.log): with the host's rows as the car's pose the
    #   drop-off's operands at the drop are distance 433.2 m, excess list {the cop}, heat 4, limit
    #   2, excess distance 425, keep radius 800, far time 0, and the join before it carries no
    #   fine; without them the replay client's last report leaves the cop to be dropped 2.1 s
    #   before the join, which is then fined.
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
    #   OBSERVED - drag ep4 from +344.8 to +350.5 s: car 7185 is 383 to 442 m from the recorded
    #   racer and 110 to 121 m from racer 175's car 62 (pose rows of participant 175, the last one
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

What the replay of won-outlaw-01-stage shows with the input (lane host, `run-on` against `run-off`
and the round 18 receipt): the CopJoin fine at +347.05 s is gone (total fine 23,035 and fine
RPC total 22,760, equal to the official ones); the cop count's entries 13 and 14 read 3, 2 as
the official ones do (1, 2 without the input); the server counted 876 of 876 rows taken. 89
other fine rows and one cooldown row keep their content and move in time by 0.05 to 0.25 s, and
the later joins and leaves by 0.05 to 0.15 s (for example the join at +1131.25 s to +1131.20 s,
official +1131.212 s). Which officer's rows move which of them was not separated. The same
eleven client steps are skipped as without the input.

The pinned pose file has no `sim=host` row after capture row 138453 (+1228.505 s), so the
input is empty for the last 140 s of the episode. If the pose folder is made again from a
repaired decode the rows, and with them this table, can change.

## Evidence held with the change

- Research worktree: `tools/refplay/src/reactive_story/host_motion.rs` and `pursuit_poses.rs`
  (`HostMotion`), option `--story-host-motion`, capability `recorded-host-motion`
  (`tools/conformance/story_cases.py`, `host_motion_failures`).
- Server tests `net::players::pursuits::tests::the_pursuit_keeps_a_cop_whose_car_has_recorded_host_motion`
  and `traffic_content::population::tests::a_recorded_host_sample_stands_for_a_cops_car_until_the_input_stops_naming_it`.
- Runs under `cache/scratch/post-prologue/lane-host/`: `run-on` (won-outlaw-01-stage with the
  option), `run-off` (the same build without it), `evidence/` (the rows per officer, the other
  racers' distances to car 7185, the row-by-row difference between the two).
- The form was decided before the build: an earlier trial sent the host's rows as the replay
  client's own movement report (`lane-cast/evidence/host-motion-trial.patch`); that form is not
  used.
