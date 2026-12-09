# The position a drift trial or a time trial reports to the story's result filters

Proposed for the owner's approval as one addition to the approved
`specs/story/objectives-and-timed-steps.feature`, after the scenarios proposed in
`result-filter-objectives-and-result-messages.md` (`STY-OBJ-003` to `STY-OBJ-006`). No approved
or draft file is changed.

Reason: a trial has no placing. Its result still carries a position score, and the story's
position filters read it. The server handed those filters position 1 for every trial finish, so a
missed trial would have completed a "first place" objective and would never have sent a retry
message. No story event prepared today pairs a trial with a position filter (crew01's
`drifttrial_023_nar` and outlaw02's `time_trial_020_nar` complete on any reported result), so
nothing a running server does changes with this proposal; the rule is a precondition of the
objectives the result-filter proposal describes.

## Proposed scenario

    # Evidence [READ, OBSERVED, RAN]:
    #   READ, as cited in the round 21 results-and-levels trace and its review (dumps not opened
    #   again for this proposal) - installed drift trial: `drifttrialeventresultanalysislogic`
    #   CompareInt #13 (score >= target) sets ConditionalInt #15 to 1 or 0, written to the
    #   participant property that `drifttrialgamemode` Result #61 links as PositionScoreTag
    #   (property #28). Installed time trial: CompareInt #12, switch #46 (Gold 1.0, Failed 0.0)
    #   into the property Result #54 links as PositionScoreTag (property #29). The prefab
    #   `gameplay/progression/missionprefabs/messagefork_wonornot` holds ScoreResultFilter #4
    #   `positionscoretag == 1` (won) and #5 `!= 1` (failed or lost).
    #   OBSERVED, as cited there (captures not opened again) - spike-easy: the Speedwall row at
    #   2059.946 s holds position 0 for a missed time trial (127,293 ms) and
    #   `speed_01_obj05_pho_invite_retry_01` arrives at 2059.946 s; client telemetry has
    #   `rslt=0&plce=0` at that finish. Two narrative objectives stay open on a miss and complete
    #   on the later pass: manu-medium DriftTrial_026_NAR (missed at telemetry 2155 s, completed
    #   at 2432 s) and spike-medium Time_Trial_033_NAR (missed at 1680 s, completed at 1898 s).
    #   In all 23 telemetry files, none of 13 missed-target finishes is followed by an objective
    #   completion within -3 to +15 s.
    #   Both citations above were opened and verified by the second review of lane `ground`
    #   (9 December 2026, server 065c0aab): the entries "READ, installed grounding" and
    #   "OBSERVED, official grounding" of the groundwork-addendum review in the round 21 report
    #   `r21/results-b.txt`, evidence folder `r21/review2-ground/` (project scratch).
    #   RAN - server tests `net::players::events::tests::installed::trial_position` drive the
    #   installed `drifttrial_023_nar` (14,999 and 15,000 against its 15,000 target) and
    #   `time_trial_020_nar` (191.9 s and 160.1 s against its 162 s target) through the result
    #   report with the installed filter of outlaw02 #75 (position == 1), the installed filter
    #   of crew01 #69 (position <= 3, met target only) and the comparison of the prefab's #5
    #   (position != 1).
    #   RAN - the third test there drives `drifttrial_023_nar` at 14,999 and at 15,000 with a
    #   feedback message behind `== 1`, one behind `!= 1` and the installed outlaw02 good-result
    #   latched message (`== 1`), all re-homed on the test objective (CONSTRUCTED pairing): the
    #   miss sends only the `!= 1` message, the met target sends both `== 1` messages.
    @STY-OBJ-007
    Scenario Outline: A trial reports first place when its target is met and no place when it is missed
      Given a story event's objective completes on <rule>
      And the event is a <trial> with a target
      And that objective is active and its invitation is read
      When the driver finishes the trial and <result> the target
      Then the objective <outcome>

      Examples:
        | rule                  | trial       | result | outcome      |
        | first place           | drift trial | meets  | completes    |
        | first place           | drift trial | misses | stays active |
        | third place or better | drift trial | meets  | completes    |
        | first place           | time trial  | meets  | completes    |
        | first place           | time trial  | misses | stays active |
        | third place or better | time trial  | meets  | completes    |

## What the rule also decides

- A message sent by a filter on the same result reads the same value, a feedback message and a
  latched result message alike: a "not first" filter (`!= 1`) passes on a missed trial, a "fourth
  or worse" filter (`>= 4`) never passes on a trial.
- The value is the one the client already receives as the trial's Speedwall progress position
  (`event_logic::Content::speedwall_position`); the finish record, the payout and the Speedwall
  row are unchanged.
- A counter fed by a "won" filter on a trial (Crew 01's Int #47 through filter #70) must be fed
  this value when it is built; it does not exist yet.

## Not covered

- A missed trial against "third place or better" (`<= 3`). The installed filter is a plain
  comparison and the missed trial's value is 0, which passes `<= 3`; the server does the same.
  READ: six chapter briefs were read (build02, crew01, dragrace01, outlaw02, speed01, style01).
  They hold three `<= 3` position filters: crew01 #69 (the touge), speed01 #194 (the last
  sprint) and style01 #20, the prefab `messagefork_top3ornot`, whose ScoreResultFilter #7 is
  `positionscoretag <= 3`, wired to Obj05 Touge Complete. None of the three is on a trial. The
  other chapters were not read, so this is not a census of the installation. No recording shows
  a trial behind such a filter, so this proposal states no outcome for it.
  A decision was made (round 22, decision d4): a missed trial against a "third place or better"
  filter stays unasserted, because no installed trial sits behind one in the chapters read. A
  new decision is needed if a chapter is found that pairs the two.
- The driving-style award absent at the official missed finish (spike-easy 2050 s) stays the
  recorded divergence `failed_trial_award`; this proposal adds no gate.
- No test cites `STY-OBJ-007` until it is approved.
