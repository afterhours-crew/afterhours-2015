# Style 01 after the Diner video: the drift contest, the drift trial and its feedback

Proposed for the owner's approval as a new feature file, `specs/story/style-01-drift-thread.feature`
(not written: a new feature is a DRAFT until approved, and this text is its proposed content). No
approved or draft file is changed.

Reason: the server stopped Style 01 at the Diner video. Every save after the video held
`Obj01 Delay` active with nothing to run it, so the Style thread never reached its drift contest,
and Crew 01's alternate invitation (whose gate is the contest's completion) could never open. The
thread is now run up to the drift trial's feedback (server `messages/chapters/style01.rs`, round 22
lane `style`). The step after it, `Rep lull Delay`, is held by the server for now; that hold is a
build limit, not a rule, and is recorded under "Not built" below.

## Proposed scenarios

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - installed `gameplay/progression/missionchapters/style01` (graph in project scratch
    #   `gap-grounding/briefs/slim-style01.txt`): StyleFMV01 COMPLETED -> Obj01 Delay Active; Delay #57
    #   360 s -> Obj01 Delay Complete; Obj01 Delay COMPLETED -> Obj01 Drift Contest Active; the
    #   contest's IsActive drives `messagefork_recommended` #21, whose NotRecommended output sends
    #   `style_01_obj01_pho_invite_shortinto_speed_01`.
    #   OBSERVED - official Manu Easy: StyleFMV01 completed at telemetry 125 s, Obj01_Delay completed
    #   at telemetry 485 s (360 s later); the invitation (flat 830) at world 482.883 s, row 23868, in
    #   the same row as two calls on object 391 (ours: object 185) (selector 2 method 0 before the
    #   message, selector 10 method 2 after it).
    #   RAN - story case `won-style-01-contest-stage` (lane `style`, run `lane-style/story/run1`):
    #   Obj01 Delay active to complete, Obj01 Drift Contest inactive to active, the invitation stored
    #   (hash 2113576954); its row has the same three calls in the same order (selector, method and
    #   order only: the selector 10 call's 5-bit argument differs, see "Differences recorded").
    @STY-THR-001
    Scenario: Six minutes after the Diner video Manu invites the driver to a drift contest
      Given the driver has finished the Style Diner video
      When 360 seconds of world time pass
      Then the drift contest objective becomes active
      And the driver receives Manu's drift contest invitation with it

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - reporter #87 result -> Obj01 Drift Contest Complete (no filter); Obj01 Drift Contest
    #   COMPLETED -> Obj02 Delay Active; Delay #61 15 s; Obj02 Delay COMPLETED -> Obj02 Drift Trial
    #   Active; fork #8 NotRecommended -> `style_01_obj02_pho_invite02_01`.
    #   OBSERVED - Manu Easy telemetry: Obj01_Drift_Contest completed at 668 s, Obj02_Delay at 684 s;
    #   the invitation (flat 702) at world 681.385 s, row 33988, with selector 3 method 0 on
    #   object 391 before it and selector 9 method 2 after it.
    #   RAN - story case `won-style-01-drift-contest-nar` (driftcontest_027_nar, top two): the contest
    #   completes, Obj02 Delay completes, Obj02 Drift Trial is active and its invitation (960215790)
    #   stored; the row carries the same three calls in that order (selector, method and order
    #   only: the selector 9 call's 5-bit argument differs, see "Differences recorded").
    @STY-THR-002
    Scenario: Fifteen seconds after the drift contest Manu invites the driver to a drift trial
      Given the drift contest objective is active and its invitation is read
      When the driver finishes the drift contest
      Then the drift contest objective completes
      And 15 seconds later the drift trial objective becomes active with Manu's drift trial invitation

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - reporter #88 result -> Obj02 Drift Trial Complete and -> Bool #50, the SendMessage of
    #   `style_01_obj02_pho_feedback_01`; no ScoreResultFilter on either path. Obj02 Drift Trial
    #   COMPLETED -> Rep lull Delay Active (held by the server).
    #   OBSERVED - Manu Easy: the drift trial ended rslt=1&plce=1 (telemetry 864 s), Obj02_Drift_Trial
    #   completed (863 s); the feedback (flat 712) at world 860.487 s, row 43270, the last call of
    #   that row, after selector 6 method 0 and selector 3 method 2 on object 391.
    #   RAN - story cases `won-style-01-drift-trial-nar` (target met) and
    #   `won-style-01-drift-trial-nar-missed` (no slide, position 0): both complete the objective
    #   and store the feedback (511758623); in the met case the result row ends with the same three
    #   calls in the same order. Server test
    #   `net::players::events::tests::installed::style01` drives the installed trial one point under
    #   and at its target.
    #   Not recorded officially: a missed target on this trial. The row below for a missed target is
    #   the installed wiring only.
    @STY-THR-003
    Scenario Outline: The drift trial's feedback arrives with its completion on any reported result
      Given the drift trial objective is active and its invitation is read
      When the driver finishes the drift trial and <result> its target
      Then the drift trial objective completes
      And Manu's drift trial feedback arrives with that completion

      Examples:
        | result |
        | meets  |
        | misses |

## Differences recorded, not built

- The official host sends two selector-81 calls on the sub-level object 99 ms after the drift
  trial's result row (row 43276, 860.586 s) and one in the contest's result row (row 33232,
  666.287 s). Our server sends none in these cases. The research vault names gameplay selector 81
  method 0 (29 argument bits) as an `AchievementManagerEntityData` call (Post-Amy takeover
  appendix 36); this lane did not trace it.
- The objective-completion call that follows each invitation on object 391 carries a 5-bit
  argument. Official: `01100` (row 23868, selector 10 method 2, contest invitation), `01111` (row
  33988, selector 9 method 2, trial invitation), `01100` (row 43541, 865.487 s, selector 6 method 2,
  `Rep lull Delay`). Ours: `00000` in each (`won-crew-01-stage` row 19200, `won-style-01-contest-stage`
  row 18869, `won-style-01-drift-contest-nar` row 11244). Official Crew 01's delay completion
  (selector 143 method 2, 963.094 s) is `00000`, as ours is. What the argument means was not
  determined; it is on the live-run watch list.
- Every official phone announcement (selector 106 method 2) in these rows ends with the bits
  `0100` after the flat and attachment length; ours ends with `0000`. This is the same for messages
  this lane did not add (Crew 01's invitation in `won-crew-01-stage`), so it is not from this change.
- The official trial invitation row (681.385 s) also carries calls on objects 3405 and 3406, which
  are not in ours; they belong to objects that row creates and are not read here.

## Not built

- `Rep lull Delay` is held: the server activates it on the trial's completion but runs nothing
  after it, so no later Style 01 step is offered. Official Manu Easy (OBSERVED, telemetry):
  `Rep_lull_Delay` completes 5 s after `Obj02_Drift_Trial` (world 860 to 865), `Rep lull` completes
  at 1045, and the touge invitation `style_01_obj05_pho_invite_highrep_outlaw_01` arrives at
  1045.390 s. Building that step is later work; it is not part of the scenarios above.
- A missed target on this drift trial has no official recording. The `misses` row of STY-THR-003
  follows the installed wiring (reporter #88 straight to Complete and to Bool #50); it is on the
  live-run watch list.
