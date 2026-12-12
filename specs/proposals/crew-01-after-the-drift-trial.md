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
    #   (flat 394 stored), `won-drift-trial-023-nar` (the replayed official MRO drive, target met,
    #   flat 394 stored) and `won-drift-trial-023-nar-missed` (target missed, flat 556 stored);
    #   see "Amendment 2026-12-12".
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
    #   RAN - story case `won-crew-01-highrep`. The case depends on the server's timer restore rule
    #   (READ `net/players/objective_timers.rs`; untraced in the game): its starting save holds
    #   Obj01 Delay (840 s) active, the server restarts it from its full length at load, and it runs
    #   out 840 s into the case (860.9 s of the decode in the round 23 review run), where officially
    #   it ran out 840 s after StyleFMV01's completion in the same session (OBSERVED manu-easy
    #   telemetry: StyleFMV01 125 s, Obj01 Delay 965 s). The Style contest completed in earlier
    #   cases, not inside this timer.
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
  (Round 23 fixup: ours sends s16 m1 0.10 s later, in its third row; see the next item.)

### Result rows and invitation-read rows, every call (round 23 case fixup)

Official rows: mro-easy decoded rows (OBSERVED, `police-r4-trace/cop-rows/redecode/mro-easy/rows.jsonl`
in project scratch; extract `lane-r23cases/notes/official-rows.txt`), world seconds. Ours (RAN): the
decoded rows of lane `r23cases` runs `rows1` (won-drift-trial-023-nar-met, won-time-trial-027-nar)
and `run1` (won-touge-014-nar, won-crew-01-fmv), case seconds (extracts
`lane-r23cases/notes/our-crew-rows-a.txt` and `-b.txt`). Object numbers differ between the
captures (progression 416 / 185; the player's sub-level 186 / 2; the event's scoring object 264,
254, 274 / 80, 70, 90); selectors are compared on the matching object. Telemetry times are not used
here. The first row named for ours is the one holding the chapter-logic calls.

- One official row, three of ours. Every official result row is one host row; ours spreads the same
  result over three host rows 0.05 s apart (+0.00, +0.05, +0.10 s): drift trial rows 9766, 9768,
  9771 (210.30 to 210.40 s); time trial rows 11455, 11457, 11460 (251.80 to 251.90 s); touge rows
  12278, 12280, 12283 (260.50 to 260.60 s). The time trial and the touge also send a lone s9 m1 row
  0.05 s before (11452 at 251.75 s, 12274 at 260.45 s), which no official row has.
- Drift trial, official row 23948 (477.848 s): s24 m0 on 186, s68 m1 `11111`, s16 m0, s11 m0
  `10010`, s59 m0 (37 bits, value 3), s12 m1, s32 m1 `11111`, s145 m0, s140 m2, s81 m0, s16 m1,
  s3 m0, s0 m3, s0 m1, s1 m1 on 196. Ours: row 9766 s9 m1, s68 m1 `00000`, s16 m0, s145 m0, s140 m2;
  row 9768 s12 m1, s11 m0 `00000`, s32 m1 `00000`, s59 m0 (value 0); row 9771 s16 m1, s3 m0, s0 m1,
  s1 m1, s9 m1, s1 m1 and the 37-bit block. Differences: s11 m0 `10010` against `00000`; s32 m1
  `11111` against `00000`; s68 m1 `11111` against `00000` (named above); s59 m0 3 against 0; no
  s24 m0 on the player's sub-level and no s0 m3 in ours; s11 and s12 in the other order, and the
  scoring-object calls after the chapter-logic calls in ours, before them officially. The official
  37-bit block (s9/s19/... m0 on objects 290 to 293, every value 3) comes in row 23954, 0.100 s
  later, with s9 m1 on 196 and s1 m1 on 197; ours has the same block in rows 9771 and 9773 with every
  value 0.
- Time trial, official row 41208 (801.651 s): s64 m1 `00000`, s24 m0, s75 m0, s48 m0 (37 bits,
  value 3), s76 m1, s6 m1, s146 m0, s141 m2, s81 m0 twice, s24 m1, s5 m0, s0 m1. Ours: row 11455
  s64 m1 `00000`, s24 m0, s146 m0, s141 m2; row 11457 s76 m1, s75 m0, s48 m0 (value 0), s6 m1;
  row 11460 s24 m1, s5 m0, s0 m1, s1 m1, s9 m1, s1 m1 and the 37-bit block. Differences: s48 m0 3
  against 0; the scoring-object calls (s75 m0, s48 m0, s76 m1, s6 m1) come before s146 m0 and s141 m2
  officially and after them in ours, with s75/s76 in the other order; no s81 m0 in ours (named
  above). The 37-bit block that ours sends in row 11460 is not in 41208: officially it is in row
  41215, 0.099 s later (801.750 s), with every value 3 where ours has 0.
- Touge, official row 93222 (1,805.559 s): s22 m0 on 186, s14 m1 `11111` (the event's own logic),
  s41 m0, s81 m0, s9 m0, s167 m0 (37 bits, value 3), s10 m1, s123 m1, s147 m0, s142 m2 `11111`,
  s41 m1, s5 m0, s0 m3, s0 m1, s1 m1 on 196. Ours: row 12278 s14 m1 `00000`, s41 m0, s147 m0,
  s142 m2 `00000`; row 12280 s10 m1, s9 m0, s167 m0 (value 0), s123 m1; row 12283 s41 m1, s5 m0,
  s0 m1, s1 m1, s9 m1, s1 m1 and the 37-bit block. Differences: the event-logic s14 m1 `11111`
  against `00000` (not named before this fixup); s142 m2 `11111` against `00000` (named above);
  s167 m0 3 against 0; no s22 m0 on the player's sub-level and no s0 m3 in ours; the scoring-object
  calls before the chapter-logic calls officially, after them in ours, with s10 m1 and s9 m0 in the
  other order.
- Video completion, official row 97452 (1,888.163 s): s22 m0 on 186, s14 m1 on 206, s149 m0,
  s144 m2, s81 m0, s49 m0. Ours: row 4125 (91.05 s) holds only s149 m0 and s144 m2; s14 m1 comes
  0.05 s earlier (row 4122, 91.00 s), s22 m0 0.10 s later (row 4130, 91.15 s), and no s49 m0 rides
  that row (ours sends s49 m0 on its own period). Officially s55 m1 `11111` and s56 m0 come 0.200 s
  before the completion (row 97444, 1,887.963 s); ours sends s55 m1 `00000` and s56 m0 0.05 s after
  it (row 4127, 91.10 s): an argument and an order difference.
- Time trial invitation read. Official: the client's read (s106 m3, flat 394) row 24716 at
  492.523 s, answered by host row 24723 at 492.647 s: s75 m1, s48 m1, s76 m0, s6 m0 (37 bits,
  value 3). Ours (won-time-trial-027-nar): read row 3317 at 76.60 s, answered by row 3322 at
  76.70 s: s75 m1, s76 m0, s48 m1, s6 m0 (value 0). Differences: s48 m1 and s76 m0 in the other
  order; s6 m0 3 against 0.
- Touge invitation read. Official: the read (flat 473) row 44326 at 860.490 s, answered by host row
  44338 at 860.750 s: s9 m1 `11001`, s167 m1, s10 m0, s123 m0 (37 bits, value 3), then s1 m0 and
  s22 m0 for the new participant. Ours (won-touge-014-nar): read row 3317 at 76.60 s, answered by row
  3322 at 76.70 s: s9 m1 `00000`, s10 m0, s123 m0 (value 0). Differences: no s167 m1 call in ours;
  s9 m1 `11001` against `00000`; s123 m0 3 against 0.
- What the 37-bit value 3 against 0, the 5-bit arguments and the missing s0 m3, s24 m0, s22 m0 and
  s167 m1 calls mean was not determined. None of them is a chapter-logic call, and every story case
  named in this proposal passes with them; they are on the live-run watch list below.
- Every official phone announcement (selector 106 method 2) ends with `0100` after the flat and
  attachment length; ours ends with `0000` (a difference present before this change).
- Official mro-easy row 41264 (802.552 s) adds `style_02_obj01_pho_invite_01` (flat 849): a Style 02
  step, outside Crew 01; not built.

## Not built

- A bust inside the time trial. Official mro-easy: the first attempt starts at telemetry 501 s,
  pursuit episode 2 starts at world 579.451 s inside it and ends busted at 608.949 s (row 30927,
  with `outlaw_02_obj01_msg_feedback_lost_busted_01`); no event end record follows and Obj02 Time
  trial completes only at the win (telemetry 804 s). Proposal STY-OBJ-004 states the rule. Since round 26b
  story case `won-time-trial-027-nar-busted` replays it (refplay `:mro-busted`: the official human
  and AI crossings, MRO ep2 on the race clock, the bust exit's leave; proposal
  `bust-inside-an-event.md`, "BUILT in the replay harness"). Its save is outlaw01-era, so ours
  adds outlaw01 rows there instead of the official `outlaw_02_obj01_msg_feedback_lost_busted_01`,
  which that case does not assert. The server ends the event of a
  busted racer through the leave path with no result (proposal `bust-inside-an-event.md`, tested
  on the installed time trial in `events::tests::installed::busted_in_event`). What the server does with an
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

## Live-run watch list

Items a live run of this thread must look at (round 23 lane `crew` report, extended by the round 23
case fixup):

- The selector-81 calls in the result rows and the video's completion row (none in ours).
- The 5-bit arguments: `11111` on the touge's completion (s142 m2) and the result rows' event-logic
  calls (s68 m1 on the drift trial, s14 m1 on the touge), `10011` on the FMV Delay's completion
  (s147 m2), `10010` on the drift trial's s11 m0, `11111` on its s32 m1, `11001` on the touge read
  reply's s9 m1, `11111` on s55 m1 before the video's completion; all `00000` in ours.
- The 37-bit scoring values: 3 officially, 0 in ours (s59 m0 drift trial, s48 m0 time trial, s167 m0
  touge, s6 m0 and s123 m0 in the invitation-read replies, and the 37-bit block 0.1 s after each
  result).
- The touge invitation-read reply without s167 m1.
- The split of each result row over three host rows (and the lone s9 m1 row 0.05 s before the time
  trial's and the touge's).
- The missing s24 m0 / s22 m0 on the player's sub-level and s0 m3 in the result rows, and the order
  of the scoring-object calls against the chapter-logic calls.
- The video's completion row: s14 m1 and s22 m0 0.05 s apart from it in ours, s55 m1/s56 m0 after it
  in ours and 0.2 s before it officially.
- The `0100` tail of every phone announcement (`0000` in ours).
- The reset of Int #47 when a session changes inside Obj02 Delay.
- The 840 s Obj01 Delay restored at load from its full length (the server's restore rule; the case
  `won-crew-01-highrep` depends on it).
- The ordinary `time_trial_027` or `touge_014` finished while its story objective is active (the
  round 23 review's probe found that neither carries the story rules' categories).
- crew02's `Delay` 2642045307665760833 after the video: active and held in ours (case
  `won-crew-01-fmv`), completed 120 s after Crew02FMV officially (telemetry 1890 to 2010 s).

## Amendment 2026-12-12 (lane gymscore3, #409 round 37): the fixtures of CRW-THR-001

The scenario text is unchanged; only the RAN evidence of CRW-THR-001 names other story cases.

- `won-drift-trial-023-nar` replays the official MRO drive (recorded-client-drive `mro-drift023`,
  window 362.151 to 487.746 s of capture ref-mro-3f39bf73). That drive MET the trial (OBSERVED:
  mro-easy result row 23948, telemetry `rslt=1&plce=1`; flat 394 in row 24478, 487.849 s). The case
  stored flat 556 only because the server read the human's drift score as 0 (the zero-score
  defect, fixed in server dc85f07b: the human's score is read under its session key). Its
  expectation was restated to the good-result member 1249044559 (integrator decision 2026-12-12;
  research commit "Restated expectation"), as was `won-drift-trial-023-nar-mro-account`'s.
- The `misses` example is now covered by the new case `won-drift-trial-023-nar-missed`
  (RAN, 2026-12-12, server 75dfa687): from `won-crew-01-stage`, `drifttrial_023_nar` driven with the
  harness's plain run, whose car reports no drift (score 0, below the target; no pass slide, by
  its phase counts), with a 30 s dwell: Obj01 Drift trial completes, Obj02 Delay completes 10 s
  later and Obj02 Time trial becomes active with the bad-result member 1605950781 (flat 556,
  installed only: still in no recording).
