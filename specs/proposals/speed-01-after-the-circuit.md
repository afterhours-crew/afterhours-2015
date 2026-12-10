# Speed 01 after Spike's circuit: the won feedback, the Speed video and the sprint

Proposed for the owner's approval as a new feature file, `specs/story/speed-01-circuit-thread.feature`
(not written: a new feature is a DRAFT until approved, and this text is its proposed content). No
approved or draft file is changed.

Reason: the server stopped Speed 01 at Spike's circuit. Every save after the circuit held
`FMV01 Delay` active with nothing to run it and no feedback from Spike, so the Speed video and the
sprint after it were never offered. The thread now runs, after a won circuit, up to the sprint's
completion (server `messages/chapters/speed01.rs`, the sender kind `won_feedback`, lane
`speed`), and since round 26 past the sprint to Spike's next invitation (fork #9, lane `fork`).
What the server holds (after a lost circuit) is a build limit, not a rule, and is recorded under
"Not built" below.

Times: world seconds of the official spike-easy capture unless marked as telemetry (client
telemetry seconds since boot, about 19 s ahead of world time in that capture).

## Proposed scenarios

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - installed `gameplay/progression/missionchapters/speed01` (graph in project scratch
    #   `gap-grounding/briefs/slim-speed01.txt`): reporter #176's result -> Obj1 Complete (no
    #   filter); restrictor #149 groups the four Obj1 feedback senders, all attached to SpeedFMV01.
    #   Filter #193 (position == 1) on #176's result, CompareInt #88 (A = the chapter interface's
    #   total REP -249732689, B = 100,000, on property change) and CompareBool #83 (participant
    #   context reporter #166) feed EventAndGate #106 (A>=B) -> Bool #71 ->
    #   `speed_01_obj01_pho_feedback_won_highrep_01`, and EventAndGate #105 (A<B, reset by A>=B)
    #   -> Bool #70 -> Or #162 -> `speed_01_obj01_pho_feedback_won_lowrep_01`.
    #   OBSERVED - spike-easy row at 541.929 s: progression calls s25 m0 and s14 m2, then the
    #   message (s106 m2, flat 278, the high-REP member), then s81 m0; telemetry Obj1 completion
    #   at 561 s. INFERRED: the capture crossed REP level 7 about 6.5 s before its unlock row at
    #   531.529 s, and level 7 needs 119,090 REP (installed thresholds as quoted in the build
    #   briefs), so its total REP was above 100,000 at the result.
    #   RAN - story case `won-circuit-005-nar` (56,983 REP at the end of the case, below 100,000): Obj1
    #   completes and the low-REP member is stored with it; story case `won-circuit-005-nar-highrep`
    #   (from `won-time-trial-020-nar`, 128,044 REP before the race): Obj1 completes and the high-REP
    #   member, the one the official row shows, is stored with it; server tests
    #   `net::players::events::tests::installed::speed01` (CONSTRUCTED: the session test moves the
    #   installed completion rule and both won members' enable onto the test catalog's objective 30,
    #   then drives a win at 99,999 and 100,000 REP) and `messages::speed01_tests`.
    #   When the REP is read: the server chooses the member from the total REP after the race's own
    #   REP credit has committed (RAN, server.log of the round 23 speed review run: 'owned reputation
    #   credit committed ... total=46983' at 17:24:07.283, then 'won feedback chosen' at 17:24:07.642;
    #   a later credit batch of the same event commits total=56983 at 17:24:15.917, after the choice).
    #   No test asserts that order, and no official row shows whether the game compares the total
    #   before or after the race's credit (INFERRED: CompareInt #88 fires on property change, so a
    #   credit that crosses 100,000 would decide it).
    @SPD-THR-001
    Scenario Outline: Spike's feedback on a won circuit depends on the driver's REP
      Given Spike's circuit objective is active and his invitation is read
      And the driver's total REP is <rep>
      When the driver wins the circuit
      Then the circuit objective completes
      And Spike's <member> feedback arrives with that completion

      Examples:
        | rep            | member   |
        | below 100,000  | low-REP  |
        | 100,000 or more| high-REP |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - Obj1 COMPLETED -> FMV01 Delay Active; Delay #93 10 s -> FMV01 Delay Complete;
    #   FMV01 Delay COMPLETED -> SpeedFMV01 Active. syncedand #4 (SpeedFMV01 IsActive AND Or #155
    #   of the four feedback members read) -> fmvmission #32 enable (video asset b1586cd8...).
    #   OBSERVED - spike-easy 552.127 s (10.2 s after the result row): s23 m0 and s25 m2 on the
    #   progression object (telemetry FMV01_Delay 571 s); the feedback read (client s106 m3, flat
    #   278) at 556.957 s and the video's trigger created at 557.128 s; map travel to the
    #   NarrativeLocations place (selector 7) at 562.486 s; prompt 576.729 s, accept 579.655 s,
    #   the skip-and-finish pair at 603.622 s; SpeedFMV01 completed with s26 m0 and s23 m2 at
    #   603.926 s.
    #   RAN - story cases `won-circuit-005-nar` (FMV01 Delay completes, SpeedFMV01 active) and
    #   `won-speed-01-fmv01` (feedback read, video at the Speed place skipped, SpeedFMV01
    #   completes).
    @SPD-THR-002
    Scenario: Ten seconds after Spike's feedback his video is offered at the Speed place
      Given the driver has won Spike's circuit and his feedback has arrived
      When 10 seconds of world time pass and the driver reads the feedback
      Then the Speed video is offered at its map place
      When the driver accepts it and the video ends
      Then the video objective completes and the driver returns to free roam

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - SpeedFMV01 COMPLETED -> Obj02 Delay Active; Delay #97 20 s; Obj02 Delay COMPLETED
    #   -> Obj2 Active; Obj2 IsActive -> messagefork_recommended #28, whose NotRecommended output
    #   sends `speed_01_obj02_pho_invite_won_highrep_01` (restrictor #144).
    #   OBSERVED - spike-easy 625.426 s: s13 m0, the invitation (s106 m2, flat 355), s26 m2;
    #   21.5 s after the video's completion (telemetry Obj02_Delay 644 s, 21 s after SpeedFMV01
    #   at 623 s).
    #   Obj02 Delay is installed 20 s, observed 21.5 s world / 21 s telemetry; the 1.5 s is not
    #   explained (live-run watch list). Ours runs exactly 20.000 s (won-speed-01-fmv01 rows 3969 to
    #   4864, round 23 speed review run).
    #   RAN - story case `won-speed-01-fmv01`: Obj02 Delay completes, Obj2 is active and the
    #   invitation is stored.
    @SPD-THR-003
    Scenario: Twenty seconds after the Speed video Spike invites the driver to a sprint
      Given the driver has finished the Speed video
      When 20 seconds of world time pass
      Then the sprint objective becomes active
      And the driver receives Spike's sprint invitation with it

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - reporter #173's result -> Obj2 Complete, with no filter (its only link is the
    #   DetailsReferer #103); Obj2 COMPLETED -> Obj04 Delay Active.
    #   OBSERVED - spike-easy: the sprint ended 3rd of 7 with one racer unfinished (telemetry 998
    #   to 999 s; world ms: racegamemode 3628 holding entries s7 m1 in the order 3622 at 953430,
    #   3624 at 956832, the human 362 at 958031, 3623 at 960430, 3619 at 960630, 3625 at 965831;
    #   each is followed by s78 m0 (37 bits), whose leading 32 bits read as the place only by an
    #   INFERRED decode (not traced): 3622, 3624 and 3625 one value each, 1, 2 and 6 (tail 00001),
    #   the human one, 3 (tail 01010, line 19790); 3623 and 3619 two each with an s71 m0 between,
    #   3623 5 (00001) then 4 (01010), 3619 4 (00001) then 5 (01010) (lines 19841-19845,
    #   19854-19858); the 01010 values follow the holding order, the two 00001 values contradict
    #   it and are not explained. Registration: s0 m2, s51 m0, s52 m0/m1 and s59 m0 (800438 to
    #   800632) go to the six AI only (3619, 3620, 3622 to 3625); the human enters through s59 m1
    #   and s3 m0 at 811434 and s3 m1 and s7 m0 at 811833; s78 m0 is the running place (INFERRED),
    #   not a registration call. Racer 3620, one of the six AI, has its last s78 m0 at 814833 with
    #   a value of 7, had 32 of the holders' 35 s8 m0 calls and no holding entry before the result;
    #   the build-plan inventory's "3rd of 6" left it out); at 979.138 s s18 m0 and s13 m2 on the
    #   progression object, no message in that row.
    #   RAN - story cases `won-sprint-001-nar` (won), `won-sprint-001-nar-third` (third, the
    #   harness's `:place-3` with the official holding gaps above; the installed third tier, cash
    #   +1,500 and REP +7,500 plus the 1,000 driving-style awards) and `won-sprint-001-nar-lost`
    #   (last, behind the prepared event's 6 opponents: the harness's constructed `:lose` placing):
    #   Obj2 completes in all three and (round 25, before fork #9's sender) Obj04 Delay is active,
    #   no message stored; since round 26 the delay completes 5 s later with a member (SPD-THR-005,
    #   no message rides the result itself). The result rows'
    #   calls (selector, method, references, argument bits) are the same in the three runs. The
    #   official row's sub-level 222 calls, s95 m0 among them, are in ours 50 ms after the result
    #   row, in a split host row (346450; see "Sprint result" below); our s95 m0 carries 37 zero
    #   bits where the official one carries the 37-bit integer 3 (leading 32 bits 0, tail 00011;
    #   979138, line 19991), and whether it carries the place is not traced.
    @SPD-THR-004
    Scenario Outline: The sprint completes its objective whatever the driver's place
      Given the sprint objective is active and Spike's sprint invitation is read
      When the driver finishes the sprint <place>
      Then the sprint objective completes
      And no message arrives with that completion

      Examples:
        | place   |
        | first   |
        | third   |
        | last    |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - installed fork #9 (`missionprefabs/messagefork_wonorlostandrep`; scratch
    #   `gap-grounding/briefs/slim-speed01.txt` lines 10, 68, 250, 258, 283, 355, 368, 381-383,
    #   405-406, 418-421; `g2-speed01.txt` line 541; internals `prefabs.txt` lines 98-123): sprint
    #   reporter #173's result reaches filter #7 (position == 1), which opens PropertyGate #3 and
    #   closes #4, and filter #6 (position != 1), which opens #4 and closes #3; each gate passes
    #   Obj4's IsActive to one `messagefork_aboveorbelow`, which compares the total REP with Int
    #   #125 (100,000) when Obj4 turns active. Lost: below `speed_01_obj04_pho_invite_lost_lowrep_01`
    #   (#223), at or above `..._lost_highrep_01` (#219); won: below `..._won_lowrep_01` (#248), at
    #   or above `..._won_highrep_01` (#232). Obj2 COMPLETED -> Obj04 Delay Active; Delay #98 5 s;
    #   Obj04 Delay COMPLETED is exactly Obj4's Active input (the server's reader checks it).
    #   OBSERVED - spike-easy, after the 3rd place (result row 979.138 s): no progression call until
    #   984.132 s (4.994 s later), whose row holds s27 m0 and s18 m2 on the progression object and
    #   the add s106 m2 on sub-level 169 between them (lines 20166-20168); INFERRED, not traced: the
    #   add is flat 395 (`..._lost_highrep_01`), its bits holding 395, at REP level 7 (inferred, as
    #   above). No official recording shows the other three members.
    #   A decision was made (d8, round 26): the fork is built for every member the installed graph
    #   selects, as restrictor #149 was; the members no official row shows (won below, won at or
    #   above, lost below) are INSTALLED-ONLY wherever a test or case asserts them.
    #   RAN - server tests `net::players::events::tests::installed::speed01_fork_session` (a won
    #   sprint at 99,999 and 100,000 REP; a third place's branch recorded through the session's step
    #   function at 65,483 and 100,000 REP) and `messages::result_fork_tests`; story cases (round 26
    #   run on server ef339e7c): `won-sprint-001-nar-third-highrep` (third at 151,044 REP after the
    #   credit: the lost at-or-above member, the official one), `won-sprint-001-nar-third` (65,483:
    #   lost below), `won-sprint-001-nar-lost` (59,483: lost below) and `won-sprint-001-nar` (71,483:
    #   won below); each has Obj04 Delay completed and Obj4 active with that member stored.
    #   Round 26b: `won-sprint-001-nar-third-highrep` asserts the official result row's s18 m0 and
    #   s13 m2 and the expiry row's s27 m0, add (leading 33 bits) and s18 m2 in the official order
    #   (world_calls; the add 4,950..5,050 ms after s13 m2, a window on the official 4,994 ms).
    #   Session tests (server rules on the installed fork): the delay runs from the story commit's
    #   world tick, not the session's first tick; a result whose reporter `Enabled` does not hold
    #   records no branch; a stored fork member holds the delay. RAN probe (round 26b): the
    #   reporter's category 737385835 is carried by `sprint_race_001_nar` and not by the ordinary
    #   `sprint_race_001`; a drive of the story version on a save where the rule is not enabled
    #   ended with `advance_events ... Shape` at the finish (RAN, lane-fork/r26b receipts; READ
    #   `progression/results.rs` `active_result_rule` refuses a story version whose rule is not
    #   enabled; which line raised it was not isolated), so the not-enabled branch is reached in
    #   the session test through the session's step function, not a drive.
    @SPD-THR-005
    Scenario Outline: Five seconds after the sprint Spike's next invitation depends on the place and the REP
      Given the driver has finished the sprint <place>
      And the driver's total REP is <rep>
      When 5 seconds of world time pass
      Then Obj4 becomes active
      And the driver receives Spike's <member> invitation with it

      Examples:
        | place      | rep             | member          |
        | third      | 100,000 or more | lost high-REP   |
        | third      | below 100,000   | lost low-REP    |
        | first      | below 100,000   | won low-REP     |
        | first      | 100,000 or more | won high-REP    |

## Differences recorded, not built

Official rows are the spike-easy timeline (`families-evidence/tl-spike-easy-all.txt`, world ms);
ours are the decoded rows of the lane's run (`lane-speed/kitwork/run1`, server 607fba37). Every call
of each row is compared, arguments included. Object 408 officially and 185 in ours is the
progression object; selectors and methods agree on it in every row below.

- Circuit result. Official 541.929 s: s64 m1 `11111` and s54 m0 on the race object, s102 m0, s48
  m0 (37 bits), s103 m1 and s6 m1 on sub-level 226, s25 m0 `00000`, s14 m2 `00000`, the message,
  s81 m0 (29 bits, on the Player), s54 m1 `11111`, s5 m0. Ours (won-circuit-005-nar row 15968,
  351.600 s): s64 m1 `00000`, s54 m0, s25 m0 `00000`, s14 m2 `00000`, the message. Differences:
  the s64 m1 argument (`11111` against `00000`); the official row's sub-level 226 calls, s54 m1 and
  s5 m0 are not in our row; no s81 m0 in ours (the research vault names gameplay selector 81
  method 0, 29 bits, an `AchievementManagerEntityData` call, Post-Amy takeover appendix 36; not
  traced here); the message's trailing bits `0100` officially, `0000` in ours (as for every
  announcement, round 22). The lost circuit (won-circuit-005-nar-lost row 16031) has the same
  first four calls and no message.
  Round 23 case fixup (RAN, `won-circuit-005-nar-highrep`, lane `r23cases` run1, extract
  `lane-r23cases/notes/our-speed-highrep-result.txt`): the high-REP member's announcement carries the
  official flat 278 bits (`1000000000001000100010110000...`; tail `0000` against `0100`), in row
  16733 at 351.600 s after s64 m1 `00000`, s54 m0, s25 m0 and s14 m2. The sub-level calls, s54 m1
  and s5 m0 are sent by ours, but in other rows: row 16736 (351.650 s, +0.05 s) s103 m1, s102 m0,
  s6 m1 and s48 m0 (37 bits, value 0 against the official 3), in another order than the official
  s102 m0, s48 m0, s103 m1, s6 m1; row 16738 (351.700 s, +0.10 s) s54 m1 `00000` (official `11111`),
  s5 m0, s0 m1 and the 37-bit block (value 0); and a lone s9 m1 row 0.05 s before (16731). So the
  official single row is split over three of ours, as in the Crew 01 result rows.
- `FMV01 Delay`. Official 552.127 s: s23 m0 `00000`, s25 m2 `00000`, 10.198 s after the result row.
  Ours row 16488, 361.650 s: the same two calls and arguments, 10.050 s after the result row.
- Feedback read. Official: the client's read (s106 m3, flat 278) at 556.957 s; the video's trigger
  sub-level is created at 557.128 s with s6 m0 on the NarrativeLocations sub-level 189. Ours: the
  read of flat 628 (the low-REP member) at 76.600 s in won-speed-01-fmv01; the trigger phases pass
  (case phases); the creation row was not compared call by call.
- Video end. Official 603.926 s: s6 m1 on sub-level 189, s26 m0 `00000`, s23 m2 `00000`, s55 m1
  `11111` and s56 m0 on sub-level 177. Ours row 3969, 91.050 s: s26 m0 `00000`, s23 m2 `00000`;
  the marker and sub-level 177 calls are not in that row (not compared further).
  Round 23 case fixup (RAN, `won-speed-01-fmv01`, lane `r23cases` run rows1, extract
  `lane-r23cases/notes/our-speed-video-end.txt`): ours sends them in neighbouring rows. s6 m1 on the
  trigger's sub-level comes 0.05 s before (row 3967, 91.000 s); s55 m1 and s56 m0 on object 10 come
  0.05 s after (row 3972, 91.100 s), and our s55 m1 carries `00000` where the official one carries
  `11111` (participant 362). So the official single row is split over three of ours, and s55 m1's
  argument differs.
- Sprint invitation. Official 625.426 s: s13 m0 `00000`, the message (flat 355), s26 m2 `01000`,
  with s46 m3, s49 m0 and two driverdetails calls in the row. Ours row 4864, 111.050 s, 20.000 s
  after the video's completion row (official 21.5 s): s13 m0 `00000`, the message (flat 355),
  s26 m2 `00000`. Difference: the s26 m2 argument, `01000` officially, `00000` in ours, the same
  kind of difference the Style 01 rows show (`01100`, `01111`); what it means was not determined.
  Round 23 case fixup (RAN, rows1, extract `lane-r23cases/notes/our-speed-invite.txt`): the other
  calls of the official row are missing from ours: s46 m3 twice (on participants 64 and 2568), s49 m0,
  and the driverdetails calls s2 m0 and s3 m0 on the Player (37 bits each). No s46 m3 and no
  driverdetails call is in ours within 2 s of row 4864; our s49 m0 comes 0.15 s later (row 4871,
  111.200 s) on its own period (109.000, 110.100, 111.200, 112.300 s), not in the invitation's
  row.
- Sprint result. Official 979.138 s: s66 m1 `11111` and s56 m0 on the race object, s147 m0, s95 m0,
  s148 m1 and s30 m1 on sub-level 222 (the sprint events' sub-level), s18 m0 `00000`, s13 m2
  `00000`, s56 m1 `11111`, s5 m0, s0 m1, s1 m1. Ours (won-sprint-001-nar row 16330, 346.400 s):
  s66 m1 `00000`, s56 m0, s18 m0 `00000`, s13 m2 `00000`. No message in either row.
  Round 25 fixup (RAN, lane `outcomes` run1, extracts
  `lane-outcomes/r25/probes/rows-result-won-sprint-001-nar*.txt`, the same in the won, third and
  lost runs from 346.400 s on; official lines 19979 to 20036, re-read in round 25c): every call of
  the official result row is sent by ours, split over three host rows. Row 346.450 s (+0.05 s)
  holds s148 m1, s147 m0, s95 m0 and s30 m1 on our object 55 (official sub-level 222), in another
  order than the official s147 m0, s95 m0, s148 m1, s30 m1; row 346.500 s (+0.10 s) holds s56 m1
  `00000` (official `11111`), s5 m0, s0 m1, s1 m1 on our sub-level 12 (official s1 m1 on 179 at
  979.138 s, line 19999), then s9 m1 [12] and s1 m1 [13], the counterparts of the official s9 m1
  on 179 and s1 m1 on 180 at 979.230 s (lines 20003-20004, in the same order), and starts the
  37-bit block. Differences: the s66 m1 and s56 m1 arguments (`11111` officially, `00000` in
  ours); the s95 m0 argument (officially the 37-bit integer 3 (leading 32 bits 0, tail `00011`)
  at 979.138 s, line 19991; 37 zero bits in ours); the 37-bit block on sub-levels 273 to 279,
  where every official call carries the 37-bit integer 3 (leading 32 bits 0, tail `00011`) and
  every call of ours carries 0 (346.500 to 346.600 s). The block's selectors, OBSERVED (official
  lines 20005-20036, rows 979.230, 979.332 and 979.432 s): s9, s19, s29, s39 and s49 m0 on 273;
  s8, s18 and s28 m0 on 274; s8, s18, s28 and s38 m0 on 275 and on 276; s8, s18, s28, s38 and
  s48 m0 on 277; s8, s18 and s28 m0 on 278; s4, s16, s28 and s40 m0 on 279 at 979.332 s and s52
  m0 on 279 at 979.432 s (line 20036). So s8 m0 is sent officially on 274, 275, 276, 277 and 278
  (lines 20010, 20013, 20017, 20024 and 20029). Laid side by side in order, the selector set of
  each of our sub-levels 106 to 112 equals the official one of 273 to 279: 106 = 273, 107 = 274,
  108 = 275, 109 = 276, 110 = 277, 111 = 278 and 112 = 279 (s4, s16, s28, s40 and s52 m0, all at
  346.600 s in ours), in the same order within each sub-level; the pairing is by order and
  selector set (which object stands for which is not traced). The host rows split the block at
  other places (officially inside 276 and 279, ours inside 108). The block goes on past these:
  officially from 280 at 979.432 s (line 20037 on), ours with 113 and 114 at 346.600 s, where the
  extract ends; past 279 / 112 the sub-levels were not compared. Not compared at all: the official result row's 9 deletions (3629 participantingamemodelogic, 3630
  gamemodesoundplb, 3631 eventtelemetrylogic, 4625 WanderGoal, 4626 SpeedLimitGoal, 4627, 4628,
  4629 raceeventawardsselectionparticipantlogic, 4630), the creation of 4686
  drivingstylescoringparticipantlogic at 979.230 s, and the deletion of racegamemode 3628 at
  979.332 s.
- No world-channel `ChallengeProgress` message is in any of the official rows above (the
  timeline prints host message kinds; the nearest is at 642.729 s, outside them).

- `Obj02 Delay` length: installed 20 s; observed 21.5 s world (603.926 to 625.426 s) and 21 s
  telemetry (623 to 644 s); ours exactly 20.000 s (rows 3969 to 4864). The 1.5 s is not explained.

- `Obj04 Delay`'s expiry (round 26, lane `fork`; RAN `won-sprint-001-nar-third-highrep`, server
  ef339e7c, decoded rows; official from line 19979, the result row 979138). Official 984.132 s
  (lines 20166-20168): s27 m0 (408, `00000`), s106 m2 (169, 37 bits
  `1000000000001000110001011000000000100`), s18 m2 (408, `00000`), 4,994 ms after the result row,
  with no creation or deletion within 100 ms (the next host row is 984.446 s, a driverdetails s2 m0).
  Ours row 16304 at 351.400 s, 5,000 ms after our result row (346.400 s): s27 m0 [185] `00000`, s106
  m2 [2] 37 bits `1000000000001000110001011000000000000`, s18 m2 [185] `00000`, the same calls in the
  same order, alone, with no creation or deletion within 100 ms. Differences: the add's last four
  bits (`0000` against `0100`, as every announcement); 5,000 ms against 4,994 ms. Between the two
  rows the official host rows hold s46 m4 at 981.232 s (participant 4609), not in ours (our first
  s46 m4 is at 362.250 s), and two LOGIC entries on the progression object at 980.131 s (events [2]
  and [86]), not compared. The won, lost and third cases below 100,000 send the same three calls at
  351.400 s with their own member's bits.
- The read of the member (RAN `won-speed-01-obj04-read-highrep`). Official: the client's s106 m3 at
  1,007.218 s (31 bits `1000000000001000110001011110000`) and the host row 1,007.330 s (lines
  20304-20307): s104 m1 (224, `00000`), s53 m1 (224, participant 362, `00000`), s105 m0 (224,
  `00000`), s6 m0 (224, participant 362, 37 bits `...00011`). Ours: the client's read carries the
  same 31 bits (76.650 s); our host row 100 ms later holds s104 m1 [57] `00000`, s105 m0 [57]
  `00000` and s53 m1 [57, participant] `00000`. Differences: the order (s53 m1 before s105 m0
  officially) and the missing s6 m0 with the 37-bit integer 3: no s6 m0 on our object 57 anywhere
  in the case. Which event sub-level 224 is (reporter #174, category `speed_01_obj04`, is the
  INFERRED candidate) and what the 3 carries are not traced; the Obj4 event itself is not in
  speed01's story events, so the server plays nothing from this read.

## Live-run watch list

Items a live run of this thread must look at (round 23 lane `speed` report, extended by the round 23
case fixup and the round 25 fixup):

- The 5-bit arguments `11111` on the result rows' s64 m1 (circuit) and s66 m1 (sprint), on s54 m1
  (circuit) and on s55 m1 at the video's end; `01000` on Obj02 Delay's completion (s26 m2); all
  `00000` in ours.
- The 37-bit scoring values (s48 m0 in the circuit's result: 3 officially, 0 in ours).
- The sprint result (round 25 fixup): s56 m1 `11111` officially, `00000` in ours; the s95 m0
  argument on sub-level 222 (the 37-bit integer 3 (leading 32 bits 0, tail `00011`) at 979.138 s
  officially; 37 zero bits in ours at 346.450 s), and whether it carries the place (not traced);
  the 37-bit block on sub-levels 273 to 279 (rows 979.230, 979.332 and 979.432 s: the 37-bit
  integer 3 (leading 32 bits 0, tail `00011`) in every call officially, 0 in ours at 346.500 to
  346.600 s; the selector sets of our 106 to 112 equal the official 273 to 279); not compared
  yet: the block past sub-level 279 / 112, the result row's 9 deletions, the creation of
  drivingstylescoringparticipantlogic at 979.230 s and the deletion of racegamemode 3628 at
  979.332 s.
- The holding entries' s78 m0 values: 3623 and 3619 each get two (5 then 4, 4 then 5; tails
  `00001` then `01010`), the `00001` values against the holding order; the decode of the leading
  32 bits as the place is INFERRED.
- The missing s81 m0 and the result rows' marker calls; the split of each official result row and of
  the video-end row over three of ours.
- The sprint invitation row's s46 m3 (twice), s49 m0 and driverdetails s2 m0 / s3 m0, missing from
  ours.
- Obj02 Delay: 20 s installed and in ours, 21.5 s world / 21 s telemetry officially.
- When the REP is read for Spike's won feedback: ours after the race's first credit commits (RAN);
  whether the game compares before or after that credit is not recorded, which matters only for a
  race whose credit crosses 100,000 (INFERRED).
- Whether a lost Spike circuit offers anything (official: a lost member via
  `ParticipantAgainstPersona`, then the video).
- The `0100` tail of every phone announcement (`0000` in ours).
- Fork #9 (round 26): `Obj04 Delay` 5,000 ms in ours, 4,994 ms officially; the official s46 m4 at
  981.232 s between the result and the expiry; the read reply row of Obj4's invitation (s53 m1 and
  s105 m0 in another order, and the s6 m0 with the 37-bit 3 missing from ours); the three members
  no official row shows (INSTALLED-ONLY, decision d8) and the hold of a delay restored without a
  branch.

## Not built

- After a lost circuit nothing is offered: the server sends no feedback and holds `FMV01 Delay`.
  Officially (READ) the game sends a lost member chosen by `ParticipantAgainstPersona` #164 (the
  driver's time against the persona's, in a range of 1 to 5,000), runs `FMV01 Delay` after any
  result, and its Or #162 sends the won low-REP member when SpeedFMV01 becomes active with no
  member stored. `ParticipantAgainstPersona` is not traced (build plan section 5 item 1), and the
  installed fallback would send a "won" message to a driver who lost, so the server runs
  `FMV01 Delay` only once a member of restrictor #149 is stored. No official recording of a lost
  Spike circuit exists. A save that holds `FMV01 Delay` active with no member stored (a lost
  circuit, or a save made before this change) stays there.
- `Obj04 Delay` and fork #9 (`messagefork_wonorlostandrep`, scenario SPD-THR-005). Officially
  (OBSERVED spike-easy) the delay completes 5 s after the sprint (984.132 s) with Obj4's
  activation and an add whose bits hold 395 (`speed_01_obj04_pho_invite_lost_highrep_01`,
  INFERRED) after the 3rd place. Round 25c (lane `fork`) added the reader
  (`nfs_content::messages::result_fork`); round 26 (lane `fork`) builds the session sender
  (`net::players::active_invitations::result_fork`): the sprint's reported result records the
  branch (won for position 1, lost otherwise) in the session, `Obj04 Delay` runs 5 s from the
  story commit that activates it, and its completion carries the member the branch and the
  committed total REP select (`CompleteAndInvite`; the worker accepts the four members as one
  conditional group of Obj4). A decision was made (d8): every member the installed graph selects
  is sent; won below, won at or above and lost below are INSTALLED-ONLY. Not built:
  - The hold without a branch. The session holds the branch in memory, as the game holds its
    gates; a session that starts with `Obj04 Delay` restored active (a session change inside the
    5 s) holds no branch and does not run the delay (CONSTRUCTED). The game runs it after any
    result; what it sends then, with both gates at their open default, is not traced.
  - The won at-or-above member's `delayedobjectiveisactive` fallback (#24 over Obj4): with a
    branch recorded a member is always sent at the expiry, so the fallback has nothing to send;
    without one the delay is held.
  - READ, installed fork #9 (scratch `gap-grounding/briefs/slim-speed01.txt` lines 10, 68, 250,
    258, 283, 355, 368, 381-383, 405-406, 418-421; `g2-speed01.txt` line 541; internals
    `prefabs.txt` lines 98-123): sprint reporter #173's result reaches filter #7 (position == 1),
    which opens PropertyGate #3 and closes #4, and filter #6 (position != 1), which opens #4 and
    closes #3; each gate (Default true, WritePropertyOnOpenGate) passes `Obj4`'s IsActive to one
    `messagefork_aboveorbelow` (#1 won, #2 lost), which compares the total REP with Int #125
    (100,000) when that turns true. Lost: below `speed_01_obj04_pho_invite_lost_lowrep_01` (#223),
    at or above `..._lost_highrep_01` (#219). Won: below `..._won_lowrep_01` (#248), at or above
    `..._won_highrep_01` (#232) through Or #156, whose other input is `delayedobjectiveisactive`
    #24 over `Obj4` (a fallback that sends the won member once `Obj4` has been active for that
    prefab's delay with no member stored).
  - OBSERVED, spike-easy (world ms; `families-evidence/tl-spike-easy-all.txt`, from the result row
    979138 to 990000): after the result row, no progression RPC until 984132; the progression
    object has two LOGIC entries at 980131 (events [2] and [86], not decoded). From 980131 to
    983459 the other host rows hold sub-level 169 s49 m0 (each answered by the client's s49 m1),
    s46 m4 at 981232 and object deletions. Row 984132 (lines 20166-20168) holds, in this order,
    s27 m0 (progression 408, `00000`), s106 m2 (sub-level 169, 37 bits
    `1000000000001000110001011000000000100`) and s18 m2 (progression 408, `00000`). INFERRED, not
    traced: the add is flat 395 (`..._lost_highrep_01`), because its bits hold `110001011` (395).
    No creation or deletion is in that row. The client reads the message at 1007218 (line 20303,
    s106 m3 on sub-level 169 with participant 362, 31 bits `1000000000001000110001011110000`).
    The host row 1007330 (lines 20304-20307) is, in this order: s104 m1 (sub-level 224,
    `00000`), s53 m1 (224, participant 362, `00000`), s105 m0 (224, `00000`) and s6 m0 (224,
    participant 362, 37 bits `0000000000000000000000000000000000011`).
  - The harness's Speed 01 saves reach the sprint below 100,000 total REP
    (`won-sprint-001-nar-third` commits a total of 65,483, server.log `owned reputation credit
    committed ... total=65483 level=4`, round 25 receipt). At that REP the installed fork picks
    the lost below member (`..._lost_lowrep_01`, INSTALLED-ONLY). INFERRED (as for the circuit
    above: the unlock row and the installed level thresholds): the official 984132 row was
    recorded at REP level 7, above 100,000; a case that reaches the sprint at or above 100,000
    shows the official member.
- Guards of fork #9 that no test exercises (round 26b review, written here in round 27):
  - The start's check (`cli.rs`, the `check_result_latches` chain at about lines 1250-1263) that
    the fork's lost latches (`result_forks[].lost`), with the won feedback latches, read only
    state the story catalog holds; the start fails with `ProfileConfig` otherwise. It is inline
    in the start, so a test needs it extracted into a function (a production refactor, not done).
  - The port and class parts of the content reader's activation check
    (`nfs_content::messages::result_fork`, about lines 196-201): the objective's Active input must
    come from the `Completed` port of a `RaceObjectiveEntityData` whose stable id is the delay
    objective. The installed graph meets them, and `result_fork_messages` takes no graph a test
    could edit; the stable-id part is reached only through the delay parameter. A test needs a
    constructed graph with editing helpers (not built).
  - `with_result_forks`' `persisted` part is tested since round 27
    (`messages::result_fork_tests::with_result_forks_refuses_a_known_member_that_is_not_persisted`):
    no installed message is unpersisted (RAN, a scan of every flat index), so the test rebuilds the
    installed catalog with the fork's first member marked not persisted (CONSTRUCTED) and expects
    the refusal.
- The 60 s reminder of the video (`speed_01_pho_invitefmv01_01`, `reminderswitch` #27 with Float
  #114 = 60 s) has no reader and no official send (build plan section 5 item 14).
- The sprint's reminder `reminderswitchgated` #15 forks on counted item tags and is not built.
