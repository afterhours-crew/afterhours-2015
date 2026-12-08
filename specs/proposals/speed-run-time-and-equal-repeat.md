# A speed run's time on the world clock, and a repeat in exactly the best time

Proposed for the owner's approval as two additions to the approved
`specs/activities/speed-runs.feature` (after `ACT-SPD-001`). The file is not changed.

Reason: `ACT-SPD-001` says a slower repeat earns nothing and a faster one improves the saved best.
It does not say what a repeat in exactly the saved time does, and it does not say what the
recorded time is. Both came up on 8 December 2026 in the story case `won-speed-run-repeat`
(SpeedRun_007 driven twice with the same constructed timing in one session, expected speed wall
1516539223 `Attempts 2`): the second pass was recorded 1 ms slower than the first and was not
counted.

## The recorded time (ACT-SPD-005)

The 1 ms was the server's arithmetic, not the driving. The world clock counts whole milliseconds
and the activity runs received its seconds (the count over 1000). A double holds such a quotient
only rounded, so the main state's lifetime, computed as the difference of two of them times 1000
and cut to a whole number, read 20,549 at one clock reading and 20,550 at another for the same
20,550 ms course (`crates/server/src/activities.rs`, the finish in `advance`, since commit
`0a0d20cf` of 7 November 2026). The second pass began 50 ms later on the clock than in the builds
up to 7 December, and that moved it from the first kind of reading to the second.

The server now takes the time from the clock's own count (`lifetime_ms` in
`crates/server/src/activities.rs`). Tests:
`a_speed_run_time_is_the_same_whole_milliseconds_at_any_clock_reading`
(`crates/server/src/net/players/activity_runs/tests.rs`, through the listener: before the change
13 of 64 clock readings 50 ms apart recorded 16,599 for a 16,600 ms course) and
`a_speed_run_on_a_millisecond_clock_records_the_difference_of_the_counts`
(`crates/server/src/activities/tests.rs`: 16,050 at 400 readings; with the count ignored it reads
16,049 at the first). The count is used whenever the countdown is a whole number of milliseconds;
the installed countdown is 4,000 ms for all ten speed runs
(`installed_speed_run_countdown_is_whole_milliseconds`).

## A repeat in exactly the saved best (ACT-SPD-006)

The first version of this proposal said such a repeat always counts. That is false for some
times. What decides it is the installed main state's own target arithmetic, which the server
reproduces (`target` and `passes` in `crates/server/src/activities.rs`); it is not arithmetic of
ours.

What the installed logic does, and how each part is known:

- OBSERVED (installed content, `gameplay/activities/speedrunmainstateplb`, dump
  `local/amy-story-e1278/batch-post-amy/collectibles-activities/content/compact/gameplay_activities_speedrunmainstateplb.named.txt`
  lines 218 to 233, programs in
  `local/post-amy-claude/design/activity-gaps/verify/math-speedrunmain.txt`; research appendix 40,
  rule G15): on a collected run the target is the own speed-wall value (ServerSpeedWallOutput 7)
  through Clamp 14 (0 to 214748368), Math 30 (`InputF`, `ConstF 1000.0`, `DivF`), Math 32, and
  Math 31 (`InputF`, `ConstF 1000.0`, `MulF`, function 2087826864, integer return) into the
  participant's integer target property. Every one of these objects is `Realm_Server`.
- TRACED: function 2087826864 is `intf`, which truncates a single-precision register toward zero
  (`cvttss2si`, callback 0x3765420, E995; `crates/world/src/scoring/math.rs`).
- OBSERVED (installed content, `gameplay/activities/speedrunoutrostateplb`, same dump folder,
  lines 334 to 345 and 427 to 430): the outro's CompareInt 27 and 28 have A = the run's time and
  B = the target (integer participant properties) and the event they send on is `A<=B`
  (2088725063; the name is resolved by its hash). 27 sends it to the REP (IntHub 37, Score 61), 28
  to the transition into the result state. CompareFloat 26 compares the time with the own wall
  best for the new best. All three are `Realm_Server`, and the connections of that event are
  server connections (lines 427 to 431: 27 to IntHub 37 and Score 61, 28 to the transition 54,
  each `EventConnectionTargetType_Server`): the REP and the result transition are decided on
  the server.
- OBSERVED (same file, lines 241, 367 to 376 and 440): the client is not compare-free. It
  receives the time and the target as two synchronized integers (SyncedInt 2 and 5, lines 373
  and 374) and Math 48 of the same object, `Realm_Client`, compares them itself. Its program
  (line 241) is `InputI` target, `InputI` channel -1682873706, `NotEqI`, `InputI` time, `LessI`,
  a constant and function 193418248. The channel input comes through PropertyCast 56 from the
  linked channel -1682873706 (lines 367 and 368), which the game mode feeds from a speed wall
  row value (`gameplay_activities_speedrungamemode.named.txt` in the same folder, lines 179 and
  180: SpeedWallRowOutput 35 into that channel of prefab references 3 and 5; that one of the
  two is the outro state is the reviewer's reading). The result goes
  to BoolPresentationDataCollector 20 (line 369), TelemetryHook 65 (line 370) and CompareBool 25
  (line 376), which plays Sound 12 (line 440, a client connection). So the client makes its own
  compare against a wall row value, for presentation, telemetry and a sound. Nothing of it
  reaches CompareInt 27 or 28. What function 193418248 does with the three registers was not
  worked out, and Math 49 and 50 were not read again for this correction.
- OBSERVED (E1285 official recording): the wall's Time values are milliseconds. The own rows are
  in `local/post-amy-claude/design/activity-gaps/verify/walls-e1285.txt`: line 1 wall 1516539217
  own Time 19965.0, line 3 wall 1516539223 own Time 16798.0, line 5 wall 1516539225 own Time
  15830.0, line 9 wall 1516539224 own Time 17867.0, each with Attempts 0. Four official speed
  runs, all uncollected, recorded 18,032, 17,465, 19,799 and 22,833 ms against targets 27,000,
  26,000, 30,000 and 28,000 with 500 REP each.
- INFERRED: each `DivF` and `MulF` is carried out in single precision. The Math interpreter of the
  scoring logic models the same entity that way and its trace of `intf` reads a single-precision
  register; the two arithmetic callbacks were not traced again for this proposal.
- INFERRED: the wall output gives the saved time unchanged (rule G11 of appendix 40 reads the row's
  value as one single-precision number).
- NOT OBSERVED: an official repeat of a collected speed run, in the saved time or any other. E1285
  holds none.

Computed from the above: the saved best divided by 1000 and multiplied by 1000 again in single
precision comes back either exactly or just below the whole number, and the truncation then gives
the best minus 1 ms. Of the 119,001 whole-millisecond times from 1 s to 120 s, 734 come back 1 ms
short, none further off, none between 20 s and 30 s. Examples: 16,050 gives 16,049; 16,300 gives
16,299; 8,150 gives 8,149; 32,100 gives 32,099; 20,549, 20,550 and 16,600 come back unchanged, and
so do the eight official times above. Test:
`an_equal_repeat_meets_the_target_only_where_the_wall_best_survives_its_round_trip`
(`crates/server/src/activities/tests.rs`). `won-speed-run-repeat` counts its second pass because
its 20,550 ms is one of the times that come back unchanged.

## Proposed scenarios

    # Evidence [CONSTRUCTED]: the server's world clock counts whole milliseconds; the run's time is
    #   the main state's lifetime on it (E1285: the main state's lifetime is the run's time). The
    #   official time is the installed timer's seconds times 1000.0 cast to an integer
    #   (speedrunmainstateplb: timer prefab 4, MathOp 33, PropertyCast 38; OBSERVED content); how
    #   that reads on the official clock is not traced. No official recording can show two runs
    #   with the same timing at two clock readings.
    @ACT-SPD-005
    Scenario: The recorded time does not depend on when the run starts
      Given the same speed run is driven with the same timing at two different moments of a session
      When each run finishes
      Then the server records the same time for both, in whole milliseconds of its clock

    # Evidence [OBSERVED]: installed content, the target chain of speedrunmainstateplb (Clamp 14,
    #   Math 30, 32, 31) and the outro's CompareInt 27 and 28 on `A<=B`, all in the server realm
    #   (the client's own Math 48 compare feeds presentation, telemetry and a sound only).
    #   [TRACED]: `intf` truncates (0x3765420). [INFERRED]: single precision at each step; the wall
    #   output gives the saved time unchanged. An official repeat of a collected run is NOT OBSERVED.
    @ACT-SPD-006
    Scenario Outline: A repeat in exactly the saved best time counts only where the target equals that time
      Given the driver has completed a speed run and its saved best time is <best> ms
      When the driver completes the same run again in exactly <best> ms
      Then the run's target is <target> ms
      And the server <outcome>
      And the saved best time stays <best> ms
      And no new completion is announced

      Examples:
        | best  | target | outcome                                        |
        | 20550 | 20550  | credits the event REP and records the attempt  |
        | 16600 | 16600  | credits the event REP and records the attempt  |
        | 16050 | 16049  | credits no event REP and records no attempt    |
        | 32100 | 32099  | credits no event REP and records no attempt    |

## What is open

- Whether the official host behaves as computed on a repeat in exactly the saved time. It follows
  from the installed logic as read, with the two inferences above; no recording shows it. An
  official recording of a collected speed run would settle it: the target the host sends (the
  outro's synchronized integer) against the own wall row. It need not be an equal repeat, only a
  saved best among the times that come back 1 ms short.
- The checkpoint progress calls still take the client's crossing time (a float in seconds, not a
  reading of the server's clock) against the main state's start, cut to whole milliseconds
  (`Runs::checkpoint`). For a crossing a whole number of milliseconds into the main state they
  read that number or 1 ms less with the clock reading. They are the time shown at a checkpoint,
  not part of the saved result, and were left as they are (test
  `a_checkpoint_progress_time_may_read_1_ms_short_and_the_recorded_time_does_not_move`).
