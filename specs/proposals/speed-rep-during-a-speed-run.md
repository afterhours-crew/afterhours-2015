# Speed REP earned and banked while a speed run is running

Proposed for the owner's approval as one addition to the approved
`specs/rep/speed-and-outlaw-rep.feature`, after `REP-SPD-001`. The approved file is unchanged.

Reason: `REP-SPD-001` says that staying above a road's posted limit by more than the scoring
margin for longer than the scoring delay earns Speed REP in free roam. No scenario says whether
that still holds while a free-roam activity runs. The question came up on 8 December 2026: since
the server asks the road network through the native lane query (server `27e08357`, 6 December),
the story case `won-speed-run-repeat` banks a Speed credit of 166 during the main state of its
first speed run, where the builds before it banked none there, and the case's REP moved from
33,649 to 33,815.

The commit is shown by running: with the road query of `27e08357` taken out of the current head
(the six files of the lane query reverse-applied in the working tree, then restored) the case
ends with 33,649 again and banks no credit during the main state. The two queries answer
different road segments on that stretch of SpeedRun_007: at 864.31, 98.90, -437.46 the older one
answered limit 55 and wrong direction, the native one limit 35 at 43.1 m (the `scoring vehicle
sample` rows of the two server logs). That the older answer kept the time above the limit short of
the scoring delay is INFERRED from those samples and the rule in `crates/world/src/scoring/road.rs`;
the rule's counters are not logged. The inference is weaker than it reads, because the cited
sample lies after the stretch where the credit was earned: in the server log of the `a9d547ed`
run (the build with the native query; kept copy `cache/scratch/post-prologue/lane-spd/log-diag-a9d547ed.txt`
in the research workspace) the Speed award flag goes on at row 3047 and off at row 3068, and the
sample at 864.3125, 98.89844, -437.46094 is row 3083 (limit 35.0 at 43.09 m there). The older
build's row for that position (limit 55, wrong direction) is the lane's reading and was not
opened for this correction; why a wrong-direction answer matters to the rule was not looked
at. What is proven is the experiment above (33,649 with the older query, 33,815 with the native
one), not the mechanism by which the older query withheld the credit.

The official host does the same. In the official recording E1285 (decoded world
`local/amy-story-e1278/batch-post-amy/collectibles-e1285/world-h2/world-9.json`; times are the
rows' `t_ms`):

- OBSERVED: the free-roam driving score object of the player
  (`gameplay/scoring/drivingstylescoringparticipantlogic`) is not deleted when a speed run
  launches, counts down or runs. In the first three of the four speed runs it lives from before
  the launch to the end of the outro, where it is deleted and created again (deleted 2,705,833,
  2,991,733 and 3,095,135 with the outro state; main states 2,682,733 to 2,700,735, 2,969,233 to
  2,986,733 and 3,070,337 to 3,090,135). In the fourth it is replaced in the row that creates the
  game mode (3,284,845) and lives through the main state (3,288,937 to 3,311,738).
- OBSERVED: in each of the four main states the object's Speed award flag turns on and off
  (field 33: 2,690,336; 2,976,635 and 2,986,434; 3,077,934 and 3,088,434; 3,294,637, 3,306,339 and
  3,310,939), each time followed 500 ms later by the same two flags as in our own decoded run
  (field 33 off, field 37 on) and, where no new award comes first, about 5 s after that by fields
  37 and 38 going off.
- OBSERVED: in the third speed run the chain ends and banks during the main state: row 3,083,435
  has fields 37 and 38 off, the count of running categories (field 58) at 0 and the banked credit
  (field 112) at 1,189; the main state ends at 3,090,135.
- OBSERVED (corroboration found in review): in the same row (t_ms 3,083,435; `world-9.json`
  lines 14,142,211 and 14,142,212, the row's `t_ms` at line 14,142,984) ghost 376, asset bundle
  1, type 3404, index 55, changes three integer fields: field 4 to 81,018, field 7 to 193,750
  and field 9 to 995,627. That this object is the player's REP level object is the reviewer's
  reading; its fields were not named for this proposal, so the row shows only that this object
  changes three integers in the row of the banking, not which number is the saved REP.
- How the fields are named: by position. The same object in our own decoded story run changes
  field 33 with the log line of `speedcategoryscoringlogic` field 5, fields 37 and 38 with
  `drivingstylescoringlogic` fields 7 and 8, field 58 with the count and field 112 with the
  banked 166. The official object is the same asset (bundle 1, type 3404, index 67) with the same
  117-entry field layout. The meaning of the other fields
  that change in those rows (12, 35, 36, 39, 40, 46, 53, 59, 67, 74 to 80, 102) was not worked out.

Evidence kept in `cache/scratch/post-prologue/lane-spd/open/`:
`e1285-activity-scoring-lifetimes.txt` (creation and deletion rows of the activity and scoring
objects) and `e1285-scoring-fields.txt` (the non-float field changes of the four scoring
objects), with the scripts that made them.

## Proposed scenario

    # Evidence [OBSERVED]: E1285, four official speed runs. The player's free-roam driving score
    #   object lives through every main state, its Speed award flag turns on in each, and in the
    #   third run the chain banks 1,189 during the main state (row 3,083,435; main state
    #   3,070,337 to 3,090,135). E1285's rows show no posted limit; the scenario names none (the
    #   35 mph of the story case `won-speed-run-repeat` is CONSTRUCTED, from our own drive).
    @REP-SPD-003
    Scenario: Speed REP is earned and banked while a speed run is running
      Given the driver is in a speed run's timed part on a road with a posted limit
      When the driver stays above the limit by more than the scoring margin for longer than the scoring delay
      And the driving score chain ends before the speed run does
      Then the Speed REP is banked to the driver's saved REP while the speed run is still running
      And the speed run goes on unchanged

## What is open

- Drift corners are not covered: E1285's drift corners were not read for this proposal.
- The amounts are not compared: the official chain of 1,189 holds other categories too, and the
  official drive is not the constructed drive of the story case.
- No test asserts the case's total REP, so a change of the road query can move it again
  unnoticed. The rule itself is covered by the tests that cite `REP-SPD-001`.
