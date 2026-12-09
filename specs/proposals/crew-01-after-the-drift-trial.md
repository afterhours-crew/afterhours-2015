# Crew 01 after the drift trial: the time trial, the touge and the Crew video

Proposed for the owner's approval as a new feature file, `specs/story/crew-01-thread.feature`
(not written: a new feature is a DRAFT until approved, and this text is its proposed content). No
approved or draft file is changed. The approved `specs/story/crew-01-chapter-start.feature`
(CRW-01-001) covers the chapter's start up to Drift Trial 023 and is unchanged.

Reason: the server held Crew 01's three 10 s timers after the drift trial (`Obj02 Delay`,
`Obj03 Delay`, `FMV Delay`) because it could not send the invitations their objectives' activation
carries. The thread now runs to the Crew video (server `messages/chapters/crew01.rs`, round 23
lane `crew`): the Obj02 counter fork is sent by the session
(`net::players::active_invitations::counter_fork`), `time_trial_027_nar` and `touge_014_nar` are
prepared, the touge's retry message and the video's message are sent. What follows the video
(Crew 02) is not built: see "Not built".

Labels: READ (installed graph, `gap-grounding/briefs/slim-crew01.txt` in project scratch), OBSERVED
(official mro-easy capture, world time in seconds and decoded row; telemetry times are client
seconds since boot and run about 2 to 3 s later), RAN (server tests and story cases named).

## Proposed scenarios

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - Obj01 Drift trial COMPLETED -> Obj02 Delay Active; Delay #33 10 s; Obj02 Delay
    #   COMPLETED -> Obj02 Time trial Active; its IsActive drives `messagefork_aboveorbelow` #9,
    #   Current Int #47 (default 0, +1) against Target 1: below -> `crew_01_obj02_pho_invite_badresult_01`
    #   (flat 556), at or above -> `crew_01_obj02_pho_invite_goodresult_01` (flat 394). Int #47 is
    #   incremented by ScoreResultFilter #70 (position == 1) on reporter #59, the reporter that
    #   completes Obj01 Drift trial. A drift trial reports position 1 when its target is met and 0
    #   when it is missed (proposal `trial-position-in-result-filters.md`).
    #   OBSERVED - mro-easy: the drift trial's result row 23948 (477.848 s; telemetry `rslt=1&plce=1`)
    #   completes Obj01 Drift trial and activates Obj02 Delay; row 24478 (487.849 s, 10.001 s later)
    #   activates Obj02 Time trial, adds flat 394 and completes Obj02 Delay in one host frame. The
    #   bad-result member is in no recording.
    #   RAN - server tests `net::players::active_invitations::counter_fork::tests` and
    #   `net::players::events::tests::installed::crew01`; story cases `won-drift-trial-023-nar-met`
    #   (flat 394 stored) and `won-drift-trial-023-nar` (target missed, flat 556 stored).
    @CRW-THR-001
    Scenario Outline: Ten seconds after the Crew drift trial the time trial invitation follows the trial's result
      Given the Crew drift trial objective is active and its invitation is read
      When the driver finishes the drift trial and <result> its target
      Then the drift trial objective completes
      And 10 seconds later the time trial objective becomes active with the <member> time trial invitation

      Examples:
        | result | member      |
        | meets  | good-result |
        | misses | bad-result  |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - reporter #60 result -> Obj02 Time trial Complete (no filter); Obj02 Time trial
    #   COMPLETED -> Obj03 Delay Active; Delay #34 10 s; Obj03 Delay COMPLETED -> Obj05 Touge Active;
    #   `messagefork_recommended` #16 NotRecommended -> `crew_01_obj05_pho_invite_01` (flat 473).
    #   OBSERVED - mro-easy: the time trial's winning result row 41208 (801.651 s) completes Obj02
    #   Time trial and activates Obj03 Delay; row 41755 (811.549 s, 9.898 s later) activates Obj05
    #   Touge, adds flat 473 and completes Obj03 Delay.
    #   RAN - story case `won-time-trial-027-nar`.
    @CRW-THR-002
    Scenario: Ten seconds after the Crew time trial the touge invitation arrives
      Given the Crew time trial objective is active and its invitation is read
      When the driver finishes the time trial
      Then the time trial objective completes
      And 10 seconds later the touge objective becomes active with the Crew touge invitation

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - ScoreResultFilter #69 (position <= 3) -> Obj05 Touge Complete, the only source of its
    #   completion; ScoreResultFilter #71 (position >= 4) -> Bool #32, the SendMessage of
    #   `crew_01_obj05_pho_invite_retry_01` (flat 98). Obj05 Touge COMPLETED -> FMV Delay Active;
    #   Delay #36 10 s; FMV Delay COMPLETED -> Crew02FMV Active; sender #83 on Crew02FMV's IsActive
    #   -> `crew_01_obj06_pho_feedback_goodresult_01` (flat 643).
    #   OBSERVED - mro-easy: after a 5th place of 5 (telemetry 1,338 s) flat 98 alone at 1,334.855 s
    #   (row 69113), no completion; the touge win's result row 93222 (1,805.559 s) completes Obj05
    #   Touge and activates FMV Delay; row 93735 (1,815.258 s, 9.699 s later) activates Crew02FMV,
    #   adds flat 643 and completes FMV Delay.
    #   RAN - story case `won-touge-014-nar` (first place); server test
    #   `messages::crew01_tests`. The 5th place is not run: placing a touge by drift score is not
    #   exercised (gap 12), so no case can finish it below third today.
    @CRW-THR-003
    Scenario Outline: The Crew touge completes on third place or better and the video message follows
      Given the Crew touge objective is active and its invitation is read
      When the driver finishes the touge in position <position>
      Then the touge objective <outcome>

      Examples:
        | position | outcome                                                                      |
        | 1        | completes, and 10 seconds later the Crew video message arrives with its objective |
        | 5        | stays active, and the touge retry message arrives                            |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - `fmvmission` #5 at the Crew place (RiskyDevil), Enabled = the message read and
    #   Crew02FMV active; its finish completes Crew02FMV, which completes the chapter.
    #   OBSERVED - mro-easy: flat 643 read at 1,818.660 s (row 93914), the location trigger created
    #   1,818.758 s, accept 1,877.823 s (row 96913), video completion 1,887.963 s (row 97444),
    #   Crew02FMV completed in row 97452 (1,888.163 s).
    #   RAN - story case `won-crew-01-fmv`.
    @CRW-THR-004
    Scenario: The Crew video ends Crew 01
      Given the Crew video objective is active and its message is read
      When the driver plays the video at the Crew place
      Then the Crew video objective completes

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - restrictor #52 on Obj01 Drift trial: member #92 `crew_01_obj01_pho_invite_highrep_01`
    #   behind And(style01 Obj01 Drift Contest Completed, Obj01 Drift trial IsActive), before member
    #   #91 (`delayedobjectiveisactive`, 5 s).
    #   OBSERVED - Manu Easy row 48531 (963.094 s): Obj01 Drift trial activated, flat 223 and Obj01
    #   Delay completed in one host frame, after the Style drift contest had completed (telemetry
    #   668 s).
    #   RAN - story case `won-crew-01-highrep`.
    @CRW-THR-005
    Scenario: A driver who finished the Style drift contest gets the alternate Crew invitation
      Given the driver has finished the Style Diner mission and the Style drift contest
      When the Crew delay after the Diner mission runs out
      Then the Crew drift trial objective becomes active
      And the driver receives the alternate Crew invitation with it, and not the ordinary one

## Differences recorded, not built

- Selector-81 calls (gameplay selector 81 method 0, 29 argument bits; the research vault names it
  an `AchievementManagerEntityData` call, Post-Amy takeover appendix 36; not traced here). Official
  mro-easy: one in the drift trial's result row 23948, two in the time trial's result row 41208, one
  in the touge's result row 93222, one in the video's completion row 97452 (and four at 1,876.962 s,
  row 96870). Our server sends none.
- Row order and arguments, compared call by call (ours: the decoded output of the lane's story
  run `lane-crew/story/run1`, case and world seconds; selectors are the chapter logic's, object 416
  officially and 185 ours). Every delay row matches the official order (objective activation,
  message, delay completion): `won-drift-trial-023-nar-met` 220.30 s (s141 m0, flat 394, s145 m2;
  10.000 s after its result row, official 10.001 s), `won-time-trial-027-nar` 261.80 s (s142 m0,
  flat 473, s146 m2; 10.000 s, official 9.898 s), `won-touge-014-nar` 270.50 s (s144 m0, flat 643,
  s147 m2; 10.000 s, official 9.699 s), `won-crew-01-highrep` 860.90 s (s140 m0, flat 223, s143 m2;
  official Manu Easy row 48531), the video's completion `won-crew-01-fmv` 91.05 s (s149 m0,
  s144 m2; official row 97452 adds the selector-81 call). The 5-bit argument of each call is `00000`
  in ours. Official: `00000` on the Obj02 Delay, Obj03 Delay and Obj01 Delay completions and every
  activation, but `11111` on the touge's completion (s142 m2, row 93222) and `10011` on the FMV
  Delay's completion (s147 m2, row 93735); and the result rows' first call on the event's own logic
  carries `11111` officially (s68 m1, row 23948) and `00000` in ours. What the argument means was
  not determined; it is on the live-run watch list.
- Our drift trial's result row starts with a selector 9 method 1 call that the official row 23948
  lacks; the official row ends with selector 16 method 1, which ours does not send in that row.
- Every official phone announcement (selector 106 method 2) ends with `0100` after the flat and
  attachment length; ours ends with `0000` (a difference present before this change).
- Official mro-easy row 41264 (802.552 s) adds `style_02_obj01_pho_invite_01` (flat 849): a Style 02
  step, outside Crew 01; not built.

## Not built

- A bust inside the time trial. Official mro-easy: the first attempt starts at telemetry 501 s,
  pursuit episode 2 starts at world 579.451 s inside it and ends busted at 608.949 s (row 30927,
  with `outlaw_02_obj01_msg_feedback_lost_busted_01`); no event end record follows and Obj02 Time
  trial completes only at the win (telemetry 804 s). Proposal STY-OBJ-004 states the rule. No story
  case drives a pursuit inside time_trial_027_nar: the replay anchors in-event pursuit episodes only
  to sprint_race_007 and time_trial_020_nar, holds no client patrol requests or official crossings
  for time_trial_027_nar, and has no event exit by a bust (lane G). What the server does with an
  event that reports no result is pinned by story case `won-time-trial-027-nar-left` (the client
  leaves after its first checkpoint): the objective stays active, no delay starts and no message is
  added.
- Watch item (INFERRED, as for the ordinary `driftcontest_027` in proposal
  `ordinary-event-sharing-a-story-category.md`): if the ordinary `time_trial_027` or `touge_014`
  carries every category of the story rule, finishing it while `Obj02 Time trial` or `Obj05 Touge`
  is active would complete that objective. Not checked against the event categories and not
  recorded officially.
- The touge's lost path below third (CRW-THR-003, position 5): built in the server, no case (gap 12).
- What follows the video. Crew01's completion enables crew02, whose timers are in no list the
  server runs: nothing more is sent. Official mro-easy: crew02's `Delay` completes at telemetry
  2010 s (120 s after Crew02FMV at 1890) and its drift trial (`drifttrial_025_nar`) follows. The
  chapter's completion also feeds Style 01's touge invitation cascade (restrictor #79), not built.
- Crew 01's reminders: `crew_01_obj02_pho_reminder_*` (#13 feeding fork #14; the reminder reader
  takes only unconnected overrides), the touge reminder (#15) and the video reminder
  `crew_01_pho_invitefmv_01` (`reminderswitchinvitefmv` #6, a kind with no reader). No official
  send of any of them is recorded.
- Int #47 is a server Int of the chapter graph with no persisted property (READ): a session that
  starts after the drift trial's result and before Obj02 Delay's expiry reads it at 0 and sends the
  bad-result member. INFERRED from the content and the server's timer restore at load (READ
  `net/players/objective_timers.rs`); no recording holds a session change inside this delay.
