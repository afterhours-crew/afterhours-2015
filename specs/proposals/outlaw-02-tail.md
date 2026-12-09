# Outlaw 02 after the time trial: the drift trial, the second video and the chapter end

Proposed for the owner's approval as an addition to the story specs (`specs/story/`). No
approved or draft file is changed. Lane outlaw2, round 22, issue #409.

Reason: after the Outlaw 02 time trial the server sent the invitation to
`drifttrial_007_nar` (`EVENT: Obj05 Drift trial`) but did not prepare the event, so the map
showed a story marker with no start prompt (observed in a review case of round 21) and the
chapter could not end. The server now prepares the event and lists the chapter's two latched
result messages and two event reminders; the rest of the chapter was already built (the two
timers, the invitations, the video missions).

## Proposed scenarios

    # Evidence [OBSERVED, READ, RAN]: OBSERVED outlaw-medium-long re-decode (police-r4 re-decode,
    #   0 decode failures) - result row 24536 at 473.395 s completes `EVENT: Obj05 Drift trial`
    #   (telemetry OBJS at 481, obid 0x27c87ec9ca89f569) and carries flat 670,
    #   `outlaw_02_obj05_msg_feedback_goodresult_highrep_01`; `outlaw_02_pho_invitefmv_01` follows
    #   at 503.393 s (row 26263), 30 s later (`FMV Delay`). READ installed outlaw02: filter #75
    #   `position == 1` wired straight to Complete, and through Bool #32 to sender #97.
    #   RAN story case `won-drift-trial-007-nar` and the session test
    #   `the_outlaw_02_drift_trial_completes_and_sends_its_good_result_only_at_its_target`.
    @OUT-TAIL-001
    Scenario: Meeting the Outlaw 02 drift trial's target completes it and sends the good result
      Given Outlaw 02's drift-trial objective is active and its invitation is read
      When the driver finishes DriftTrial_007_NAR at or above its target score
      Then the drift-trial objective completes
      And the good-result message arrives with the result
      And the invitation to the second Outlaw video arrives 30 seconds later

    # Evidence [READ, RAN]: READ installed filter #75 `position == 1`; a missed trial reports 0
    #   (proposal `trial-position-in-result-filters.md`, STY-OBJ-007). No official missed run of
    #   this event is recorded. RAN story case `won-drift-trial-007-nar-missed`.
    @OUT-TAIL-002
    Scenario: Missing the Outlaw 02 drift trial's target leaves it open
      Given Outlaw 02's drift-trial objective is active and its invitation is read
      When the driver finishes DriftTrial_007_NAR below its target score
      Then the drift-trial objective stays active
      And no good-result message arrives
      And no video invitation follows

    # Evidence [OBSERVED, RAN]: OBSERVED mro-easy 3,041.280 s, flat 749,
    #   `outlaw_02_obj02_msg_feedback_won_01` with the time trial's result (reporter #61, any
    #   reported result). RAN `won-time-trial-020-nar`.
    @OUT-TAIL-003
    Scenario: The Outlaw 02 time trial's result brings its feedback message
      Given Outlaw 02's time-trial objective is active and its invitation is read
      When the driver finishes TimeTrial_020_NAR
      Then the feedback message arrives with the result

    # Evidence [OBSERVED, RAN]: OBSERVED outlaw-medium-long - the video invitation is read at
    #   564.631 s (row 29659), the trigger is created at 564.793 s (row 29668), the intro sequence
    #   at 582.599 s (row 30676; its spline goal is deleted at 588.892 s with no client
    #   completion), the outro at 663.694 s (row 35212); outlaw03 `Obj01 Delay` (120 s) completes
    #   (telemetry OBJS at 791) and `outlaw_03_obj01_msg_invite_01` arrives at world 783.597 s. RAN
    #   `won-outlaw-02-fmv02` (outlaw03 `Obj01 Delay` active after the video).
    @OUT-TAIL-004
    Scenario: Watching the second Outlaw video ends Outlaw 02
      Given the second Outlaw video's invitation is read
      When the driver accepts the prompt at the Diner and the video plays to its end
      Then the video objective completes
      And Outlaw 03's first timer becomes active

## The edge of what is built (not a game rule)

Outlaw 03 is not built. Its first timer becomes active but is in no list the server runs, so
`outlaw_03_obj01_msg_invite_01` is not sent: the game would send it 120 s after the video. The
story case waits 150 s after the outro and asserts that no message is added.

## The event's police

READ installed `levels/genesis01/district02_drifttrials/layer2_drift_trial_007_content_schematic`:
two PursuitHeatInstanceEntityData (heat 5 to 6) and three CopSpawnPatrolEntityData
(RequiredHeat 0, AutoSpawn false), the shape of `time_trial_020_nar`'s instance. Those patrols
appear only on a client's patrol request, which the server already serves for any prepared
event with an instance. OBSERVED: both official story runs had a pursuit inside the event
(outlaw-medium-long episodes 1 and 2, created at 169.0 s and 421.7 s, heat 5). The story cases
send no patrol request, so no case plays a pursuit inside this event.

## Not covered

- A bust inside the event (`bustedinevent`, senders #96 and #98): not built.
- Quitting the event by phone while a pursuit runs (official episode 1, the pursuit ran on to
  228.588 s): no harness step and no pursuit fixture for that episode.
- The installed `position != 1` output #73 (the chapter's failed presentation): not built.
- The reminders of the three Outlaw pursuit objectives (outlaw01 Obj02 and Obj03, outlaw02
  Obj01): the reminder reader takes only objectives with an event result rule.
- Wire order, recorded and not tuned: officially the result row holds a gameplay selector-81
  call (method 0, 29 bits; the research vault names it an `AchievementManagerEntityData` call,
  Post-Amy takeover appendix 36; not traced here), the map marker switch on
  District02_DriftTrials (selectors 104 on, 47 on, 105 off, 4 off) and then the message; ours
  sends the message in the result row and the four marker calls 50 ms later (order 105, 104, 4,
  47) and no selector-81 call.
- The official result row 24536 also carries a world-channel ChallengeProgress message; ours has
  none in the event's decode. Ours adds a selector 9 method 1 call (ref 470) the official row
  does not have.
- At the invitation read, official mro-easy row 161587 (3,105.480 s) sends selector 104 m1,
  47 m1, 105 m0 and 4 m0; ours (89.0 s) sends 104 m1, 105 m0 and 4 m0, with no 47 m1.
- The TT020 result row against official mro-easy row 158220: the message sits in the same place
  (selector 106 method 2, flat 749, right after selector 184 method 2). Ours sends the marker
  calls (15 m1, 14 m0, 79 m0, 47 m1) after the message where the official row sends them before
  selector 187, adds selector 84 m0, 87 m0 and 9 m1, and has no selector-81 call.

## Evidence held with the change

- Tests: `nfs-server` `messages::outlaw02_tail_tests` (latches, reminders, the hold, message
  names) and `net::players::events::tests::installed::outlaw02_tail` (the event's instance,
  its result against filter #75 and #97).
- Story cases: `won-drift-trial-007-nar`, `won-drift-trial-007-nar-missed`,
  `won-outlaw-02-fmv02` (research `tools/conformance/story-cases.json`).
