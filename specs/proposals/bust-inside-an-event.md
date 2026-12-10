# A bust inside an event ends the event with no result

Proposed for the owner's approval as an addition to `specs/police/pursuit-inside-events.feature`
(DRAFT), which is unchanged. That file and `specs/police/pursuit-bust.feature` (DRAFT) list
"what a bust does to an event the racer is in" as not specified; proposal scenario STY-OBJ-004
(`result-filter-objectives-and-result-messages.md`) states the objective side. No APPROVED
scenario states what a bust does to an event. Until a decision is made, no test cites a scenario
of this file.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## Evidence

OBSERVED, official mro-easy, Crew 01's `time_trial_027_nar`, first attempt
(`local/amy-story-e1278/batch-post-amy/families-evidence/ph-mro-easy-tt027-fail.txt`, lines
16-57, 189, 211-212, 237-247 and 272-323; world time in seconds; telemetry runs about 8 s apart),
and for the whole rows the grounding's decoded `refs/mro/rows.jsonl` (rows 31572 to 31605):

- 498.438: the host creates timetrialgamemode 2246 with participantingamemodelogic 2247,
  eventtelemetrylogic, restarteventlogic 2250 and leaveeventlogic 2251 (498.646). Participant
  2243 is an AI racer (spawn-AI states s72/s73 at 499.446-499.548, its own Countdown and
  Waypoints at 511.449); it finishes at 594.947 (Waypoints m1, outro s64 m0).
- 579.451: escape mode 2926 (pursuit episode MRO ep2) starts inside the event.
- 608.949: the bust (mode entity 5 event [1]; s2 m0 on the cop; s1 m1 and s15 m0 on racer 377
  and on cop 1694).
- 620.948-621.147: the busted end row (s15 m1, s14 m0, s0 m3, s46 m1 on the cop; s15 m1, s14 m0
  on the racer; s0 m1, s0 m7); the client's s0 m0 on the escape mode at 621.195.
- 621.348, one row: the escape mode and its plbs deleted; the event's
  participantingamemodelogic 2247, restarteventlogic 2250 and leaveeventlogic 2251 deleted;
  participantincooldownlogic 3167 and addsetparticipantnoevent 3166 created; freeroamstatslogic,
  driverdetailslogic, isparticipantinfreedriveparticipantlogic, drivingdataacquisition,
  eventresultrep and alivestateplb deleted; waitingforgaragesequence 3173,
  garagestatslogic, suppressvoip, loading-screen presentation and lockvehicleinput created.
- 621.551, one row: GM s49 m0 (DNFTriggeredGameModeStateTransition), s7 m1 (Waypoints), s5 m0
  (final) on participant 377, then s0 m1 (no reference). No s0 m3 on the racer.
- 621.584: the client's GM s0 m0 [377]. 621.747: timetrialgamemode 2246 deleted.
- No event result follows; `Obj02 Time trial` stays active until the win at telemetry 804 s
  (gap-grounding PLAN.md correction 5; proposal STY-OBJ-004).

## Proposed scenarios (official behaviour)

```gherkin
  # Evidence [OBSERVED]: mro-easy 621.195 (client leave of the escape mode), 621.348 (escape mode
  #   and the event's in-game, restart and leave logics deleted, cooldown logic created),
  #   ph-mro-easy-tt027-fail.txt.
  Scenario: The event of a busted racer ends when the busted pursuit is removed
    Given a racer is racing in an event
    And the racer was busted and has finished the arrest results
    When the client leaves the busted pursuit and the host removes it
    Then in that update the host removes the racer's in-event, restart and leave logics
    And it starts the racer's event cooldown

  # Evidence [OBSERVED]: mro-easy 621.551 and 621.584, ph-mro-easy-tt027-fail.txt.
  Scenario: The busted racer leaves the event through the DNF-triggered transition
    Given the event of a busted racer has ended
    When the host sends the leave
    Then the racer gets the DNF-triggered transition, the end of its Waypoints state and the final state
    And the host releases the game mode without a separate release of the racer
    And no event result is reported
```

## What the server does

- `net::players::pursuits` (`advance_pursuit`): when a busted pursuit's mode is deleted (after the
  client's leave call) and the pursued racer is racing in an event, it queues
  `events::Input::Busted` for that racer.
- `net::world_ticks`: the world loop runs the event pass before the pursuit pass in each 50 ms
  tick, so after the pursuit pass it runs a second event pass that takes only the busts the
  pursuit pass queued (`PlayerListener::advance_event_busts`; nothing without a pending bust).
  The rest of the event step (discovery, world volumes, mode notifications, invitations,
  membership, other inputs, due steps, deadlines, AI, restarts, scene membership, held Alive)
  runs once per tick, in the first pass; an input other than a bust waits for the next tick's
  full pass. That ordering is a SERVER RULE, grounded in no official row: when the tick's first
  full pass deferred its inputs on capacity ("Retry the same inputs"), a bust taken by the second
  pass overtakes a client input queued before it, and by the next full pass the bust's exit may
  already have ended the race (the old full second pass kept arrival order). The event's logics
  then go in the output of the tick that deletes the escape mode.
  Only when that tick's first event pass left output that still waits (`event_barrier`) does
  the bust wait for a later tick.
- `net::players::events::event_busted`: the event's leave path (`Exit::Abandon`: the event logics
  go, the cooldown starts, `Step::Exiting` 100 ms later), with `Race::busted` set so the exit row
  has no s0 m3 on the racer. Nothing is reported to the story.
- Tests: `net::players::events::tests::installed::busted_in_event` (installed crew01
  `time_trial_027_nar`: exit row `[(49,0,p),(7,1,p),(5,0,p),(0,1,None)]`, no story request,
  `Obj02 Time trial` active) and `net::players::pursuits::tests::event_bust` (the mode's deletion
  queues the bust; a free-roam bust queues nothing; through `net::world_ticks` itself, the
  event's logics go in the tick that deletes the escape mode, and that tick and the next run one
  full event step each, on a constructed race; the second pass runs nothing without a pending
  bust and takes only the bust when one is pending, leaving another queued input);
  `net::players::events::tests::bust_pass` (the second pass writes no invitation and advances no
  restart, each failing when only its gate in `event_pass` is reverted); and
  `busted_in_event::a_bust_taken_by_the_second_event_pass_on_the_installed_time_trial` (the bust
  taken by `advance_event_busts` on the installed `time_trial_027_nar`).
- The leave calls without the racer's s0 m3 rest on a server rule (`Race::busted`, "a bust drops
  the m3"). The one official row (621.551) fits three rules alike, because the event's only AI
  (2243) had finished at 594.947, 14 s before the bust: (1) a bust drops the racer's m3; (2) no
  m3 once every AI has finished; (3) no m3 in a time trial. Rules 2 and 3 would also govern an
  ordinary abandon after the AI finished. The existing rule that an abandoned time trial with an
  AI racer sends the m3 cites no official time-trial row with an AI either. Which rule the game
  follows is not settled; the installed test asserts rule 1 on a CONSTRUCTED drive whose AI is
  still racing.

## Differences and holds (named, not built)

- Ours deletes the event's logics in the output of the tick that deletes the escape mode
  (`net::world_ticks`, tested through the world loop on a constructed race). Whether the session
  packs both into one frame, as the official row 31583 does, is not checked. The leave row goes
  100 ms after that tick (`FOLLOW_MS`, the leave choice's delay); officially 203 ms (621.348 to
  621.551).
- The official bust row 31583 keeps eventtelemetrylogic 2248; it goes at 624.946 together with
  addsetparticipantnoevent 3166 (fail.txt lines 317-318). Ours deletes our eventtelemetrylogic
  (`Logic::Telemetry`) in the bust tick with the in-game, restart and leave logics, as the
  leave path does.
- MATCH: the official bust row 31583 deletes the event's own logics addsetparticipantnoevent 2298,
  eventdrivingstylescoringparticipantlogic 2299 and timetrialeventresulttrackinglogic 2300 (all
  blueprint 2246; created at 511.347 and 511.449, decoded excerpt lines 503, 504 and 522). Ours
  deletes the same three in the bust tick (`Logic::AddSet(0)`, `Logic::DrivingStyle`,
  `Logic::ResultTracking`; RAN, the round-25b review's probe on the installed
  `time_trial_027_nar`: records 224, 226 and 225; RAN again in round 26b through the world
  tick's second pass, `advance_event_busts`, in
  `a_bust_taken_by_the_second_event_pass_on_the_installed_time_trial` with `--nocapture`: the bust
  tick deletes 228, 229, 227, 216, 217, 218, 225, 224, 226 and 215, kit log
  `lane-bust/kit-logs/test-115409.log`).
- The addset logic: the official bust row 31583 deletes the old addsetparticipantnoevent 2298 AND
  creates a new one, 3166 (blueprint 2246), in the same row; 3166 lives until 624.946. Ours
  deletes its `Logic::AddSet(0)` and creates none; at a bust it creates the cooldown logic only.
- The official bust row 31583 carries 15 host calls (1 + 2 + 6 + 4 + 2), all with refs [target, 377] except 186 s18:
  194 s1 m1; 186 s45 m4 and 186 s18 m1 [186] (both forwarded); 206 s3, s8, s12, s16, s20 and s24
  m1, each with the 5-bit argument 11111 (the row before, 31569 at 621.147, has the matching 206
  m0 calls with the 37-bit argument ...011); 202 s56, s57, s58 and s59 m1 (forwarded); 324 s9 m1
  and 325 s9 m1 (forwarded). Ours sends none of these 15 calls in the bust tick. In a race with no
  AI racer our bust tick sends no RPC at all (RAN, the round-25c review's probe through
  `net::world_ticks` on the constructed `running_race(false, false)`). With an AI still racing it
  sends nine GameMode calls on each AI, in this order: s5 m1, s10 m0 (EventPosition), s12 m0, s12
  m1, s3 m0, s0 m3, s3 m1, s2 m0 and s0 m4 (RAN, the round-26 review's probe of the narrowed
  `advance_event_busts` on the constructed `running_race(true, false)` at 338798ec,
  `r26/review-bust/probe2-run.log`: 18 calls on two AI racers).
- Ours also deletes, in the bust tick, a scene ghost of the event (record 215 in the round-25b
  review's probe) and the event's AiPacingGroup, which the tick's first event pass updates and
  the second pass deletes (record 59 in the round-25c review's probe, constructed race). The
  official row 31583 also deletes an AiPacingGroup, 3164, but that one was created at 621.147
  (row 31569, with GotoWaypointGoal 3163, also deleted in 31583), after the bust; which ghost of
  the official event matches our scene ghost is not settled.
- The official bust row 31583 deletes Vehicle 2255, created at 498.438 with the event (INFERRED
  to be the AI racer's car: the human crosses on car 574, which goes at 621.449), and also
  creates Vehicle 3168. Of its 47 deletions, those created in 498-622 s are: the event's 2247,
  2250, 2251, 2255 and 2298-2300; the escape mode 2926 with PursuitInfo 2924 and plbs 2927 and
  2928; the post-bust goals 3161-3164; and traffic and cop participants, actors, vehicles and
  goals (2636, 2637, 2811, 2880, 2881, 2886, 2887, 2905, 2906, 2916, 2917, 2964, 2965, 2973,
  2974, 3020, 3021, 3036, 3037, 3096, 3097, 3131, 3156-3159). 573, 1531, 1532 and 1534-1536 were created
  before 498 s (not printed here). The rows around it are
  not built either: 621.246 (row 31576) creates illegalactivityplb 3165; 621.449 (row 31589)
  deletes the human's car 574, 1755 (the parent of 2255) and 11 other ghosts and sends 15
  host-forwarded m1 calls on 326 to 334 with refs [.., 377]. What ours does with a FINISHED AI at a bust is not built or checked. In our
  constructed drive, where the AI is still racing, the bust tick sends GameMode calls on the AI:
  s7 m1, s5 m0, s0 m3, s5 m1, s0 m4, and gives it a WanderGoal (RAN, the round-25b review's probe
  on the installed `time_trial_027_nar`; the same five calls on the AI's participant 206, in this
  order, RAN again in round 26b through `advance_event_busts`, kit log
  `lane-bust/kit-logs/test-115409.log`); no capture shows a bust with an AI still racing. The
  constructed `running_race(true, false)` sends nine other calls on each AI (above): which calls
  a bust gives a still-racing AI differs between the two drives (INFERRED: with the event's
  content); both are server rules, no official row shows either.
- The official leave row 31594 (621.551) also carries, between GM s7 m1 and s5 m0 on 2246, six
  69-bit host calls on sublevel 186: s58, s66, s67, s65, s63 and s64, each m0 with refs [186,
  377]; before the GM calls, s21 m1 on 334 and s9 m1 and s21 m1 on 335 (refs with 377); after
  them 196 s1 m1 and 196 s9 m1; and two Participants (3174, 3175) with their Actors are created
  and 2970 deleted. Row 31599 (621.646) then has 197 s1 m1, 203 s1 m1, 213 s0 m1, the 194
  s61/s63 calls and eight 37-bit calls on 322, and deletes 2602, 2610, 2611, 2619 and 2969:
  Participants 2602 and 2610 with their Actors 2611 and 2619 (created at 544.350-544.849, rows
  27417-27446) and Participant 2969 (created at 584.248, row 29564); what ours deletes then is not
  compared.
  Between the bust row and the leave row, the client's row 31584 (621.359) carries three logic
  events on the new Vehicle 3168 (entity 2, index 82, events 21578436, 14703462 and 28404286);
  the client sends the same three on earlier new vehicles (2255, 2314 and 2349; decoded excerpt
  lines 39-41, 608-610 and 764-765). Not built or checked: ours creates no Vehicle 3168. Ours sends the four GM calls plus 12 s1 m1, 12 s9
  m1 and 13 s1 m1 (the leave path's), and none of the 186, 334/335 or 322 calls. The installed
  test asserts only the calls on the game mode.
- The client's row 31572 (621.195) carries tgt=194 s9 m0 refs=[194, 377] (194 is the world-role
  startup sublevel) beside its s0 m0 on the escape mode. It is the only such call in 498-622 s,
  and the next host row starts the garage return and the event's exit. It is the candidate
  trigger of the garage return (not traced). Ours ignores it.
- NOT BUILT: the garage return that the official host starts in the 621.348 row
  (waitingforgaragesequence 3173 and the loading screen; the client's completion s0 m1 at
  630.059). `pursuit-bust.feature` ("Not specified here") names the same return in the rows of
  both of its official busts, MRO ep2 row 31583 (this bust inside the event) and drag ep3 row
  66286 (whose event context is not checked here). The server builds it for neither. What starts
  it is not traced.
- NOT BUILT in the replay harness: a race anchor for MRO ep2 on `time_trial_027_nar`'s official
  race clock, its crossings and a race driver that stops on a bust, and so no story case plays
  this bust. The refplay race driver answers the host's root release with the mode leave only
  after a client exit (`exit_sent`, an abandon or a Restart; READ research
  `tools/refplay/src/reactive_story/race.rs` lines 2723-2771 at 5d30d5261). Not run on a bust:
  the same driver answers the racer's Final m0 `[mode, racer]` without a client exit with the mode
  leave 24 ms later ("first race final leave", lines 2773-2801), and the bust's leave row carries
  that Final m0 (s5 m0 on 377 at 621.551; the official client's s0 m0 came 33 ms after the row,
  at 621.584), so a bust exit may already be answered by that path; whether the rest of the
  driver accepts the row's s49 m0 and s7 m1 is not checked. The race's `completed_races` entry
  marks `abandoned` only for `:abandon-after-<n>` with a client exit (line 3392), so a busted
  race would not be marked abandoned today.

## Grounding for the replay harness (not built)

OBSERVED, official mro-easy rows (the grounding's decoded `refs/mro/rows.jsonl`, world seconds):

- The race clock: countdownsequence 2304 created at 511.347 (row 25670), in the row that deletes
  the intro sequence 2252 (the client's intro completion at 511.191).
- MRO ep2's escape mode 2926 created at 579.451 (row 29293): 68.104 s on that clock. The
  attempt's first pursuit, escape mode 2517, was created at 535.853 (row 26949) and escaped
  (deleted 558.950), also inside the event.
- No client patrol request (`[253, player]` method 0) in 498-622 s: both pursuits came from the
  district's own cops (LookForLawbreakersGoal targets), unlike TT020's patrols.
- The client's checkpoint crossings on District scene ghost 254 by car 574 (INFERRED to be the
  racer's car: it is the car crossing s24 2.344 s after the countdown and then s25 to s39 in
  route order), ms after the countdown with the last 7 bits of the 71-bit argument: s24 2,344
  (127), s25 9,975, s26 12,441, s27 14,443, s28 16,077, s41 18,743, s29 20,676, s30 23,774, s31
  26,141, s32 34,208, s33 37,443, s34 39,943, s35 41,910, s36 45,509, s37 54,476, s66 63,011
  (127), s38 68,812 (127), s39 77,179 (rows 25791 to 29807; 0 where no tail is named). s41 and
  s66 also appear between route checkpoints in the winning attempt (from 715.790 s). INFERRED from
  a count: our replay of `time_trial_027_nar` crosses 19 course checkpoints
  (r24/join/run/g7/won-time-trial-027-nar report, `human_crossings` 19, READ), and s24 to s41 with
  s66 are 19 selectors, so s41 and s66 are course checkpoints and the racer was busted with one
  checkpoint left (s40 is crossed in the winning attempt's window; by which car is not settled).
- The event's AI racer (participant 2243, its car most likely 2255, which crosses s24 at 514.125)
  finished at 594.947 (INFERRED from its Waypoints m1 and outro s64 m0).
- The story case a busted attempt starts from: the official drift trial before it ended
  rslt=1&plce=1 (telemetry) and the good-result invitation flat 394 followed at 487.849 s (row
  24478), so the official session follows `won-drift-trial-023-nar-met`, not
  `won-drift-trial-023-nar` (READ: the case notes in `tools/conformance/story-cases.json`,
  research), as `won-time-trial-027-nar-left` already does.

## History

- Round 26 (server 95e2da64): first named the bust row's host calls. The count there, and in that
  commit's title ("the bust row's 16 host calls"), is wrong: row 31583 carries 15 host calls
  (recounted in round 26b from the decoded excerpt `lane-bust/probes/mro-498-622.txt`, the R lines
  of row 31583: 1 + 2 + 6 + 4 + 2). The commit title is not rewritten; this file says 15.
