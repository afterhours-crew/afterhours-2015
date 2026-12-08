# A speed run's time on the world clock, and a repeat in exactly the best time

Proposed for the owner's approval as two additions to the approved
`specs/activities/speed-runs.feature` (after `ACT-SPD-001`). The file is not changed.

Reason: `ACT-SPD-001` says a slower repeat earns nothing and a faster one improves the saved best.
It does not say what a repeat in exactly the saved time does, and it does not say what the
recorded time is. Both came up on 8 December 2026 in the story case `won-speed-run-repeat`
(SpeedRun_007 driven twice with the same constructed timing in one session, expected speed wall
1516539223 `Attempts 2`): the second pass was recorded 1 ms slower than the first and was not
counted.

The 1 ms was the server's arithmetic, not the driving. The world clock counts whole milliseconds
and the activity runs received its seconds (the count over 1000). A double holds such a quotient
only rounded, so the main state's lifetime, computed as the difference of two of them times 1000
and cut to a whole number, read 20,549 at one clock reading and 20,550 at another for the same
20,550 ms course (`crates/server/src/activities.rs`, the finish in `advance`, since commit
`0a0d20cf` of 7 November 2026). The second pass began 50 ms later on the clock than in the builds
up to 7 December, and that moved it from the first kind of reading to the second.

The server now takes the time from the clock's own count (`lifetime_ms` in
`crates/server/src/activities.rs`; test
`a_speed_run_time_is_the_same_whole_milliseconds_at_any_clock_reading` in
`crates/server/src/net/players/activity_runs/tests.rs`: before the change 13 of 64 clock readings
50 ms apart recorded 16,599 for a 16,600 ms course). With it the case records 20,550 ms for both
passes and `Attempts 2`.

## Proposed scenarios

    # Evidence [CONSTRUCTED]: the server's world clock counts whole milliseconds; the run's time is
    #   the main state's lifetime on it (E1285: the main state's lifetime is the run's time). No
    #   official recording can show two runs with the same timing at two clock readings.
    @ACT-SPD-005
    Scenario: The recorded time does not depend on when the run starts
      Given the same speed run is driven with the same timing at two different moments of a session
      When each run finishes
      Then the server records the same time for both, in whole milliseconds of its clock

    # Evidence [INFERRED]: the outro's passing compare is CompareInt 28 LESS_EQUAL on the time
    #   against the target in ms, and on a collected activity the target is the own wall best
    #   (Math 32 and 31; `passes` and `target` in crates/server/src/activities.rs); the best is
    #   replaced only when the time is lower (CompareFloat 26 LESS, E1285: 7 of 7 passes match the
    #   own row). An official repeat in exactly the saved time is NOT OBSERVED.
    @ACT-SPD-006
    Scenario: A repeat in exactly the saved best time counts as an attempt and keeps the best
      Given the driver has completed a speed run and its best time is saved
      When the driver completes the same run again in exactly that time
      Then the server credits the event REP and records the attempt
      And the saved best time stays as it was
      And no new completion is announced

## What is open

- Whether the official host credits the event REP on a repeat in exactly the saved time is inferred
  from the compare's direction, not recorded.
- The checkpoint progress calls still take the client's crossing time (a float in seconds, not a
  reading of the server's clock) against the main state's start, cut to whole milliseconds
  (`Runs::checkpoint`). They are not part of the saved result and were left as they are.
