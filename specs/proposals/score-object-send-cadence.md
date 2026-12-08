# A score object's change leaves with the host's next state send

Proposed for the owner's approval as two additions to the approved
`specs/world/send-order-and-pacing.feature` (after `SES-QUE-001`). The approved file is unchanged.

Reason: on the official host a half-second award flag of the driving score object is on for
500 ms on the wire in every pulse read. On the server the same flag, driven by the same installed
half-second Delay, is on for 300 ms and for 700 ms in the story case `won-speed-run-repeat`
(8 December 2026). No scenario says when a changed score-object property must leave.

The server does not do what the scenarios say yet. This proposal carries the measurement and no
code change, because the measurement shows that the scoring flush cannot be moved to the official
cadence on its own: the wait that delays it is the bound added for the replication backlog of
E923, and a trial without that wait brought the backlog back (below).

## Proposed scenarios

    # Evidence [OBSERVED]: official recording E1285 (decoded world
    #   `local/amy-story-e1278/batch-post-amy/collectibles-e1285/world-h2/world-9.json`, rows with
    #   `t_ms` 2,600,000 to 3,400,000): 7,986 host rows carry object state; 7,885 of the 7,985
    #   gaps between them are 100 ms (to 10 ms). 6,777 of them update a driving score object
    #   (type 3404, 117 fields); consecutive rows of one score object are 100 ms apart 6,654 times.
    #   In 6,774 of the 6,777 the row also updates four or more other objects (ten or more in
    #   5,382); one row carries the score object alone.
    #   Second recording, "Outlaw missions & Drag races" (decode
    #   `cache/scratch/post-prologue/grounding/police/decodes/outlaw-drag/world.json`, whole
    #   capture): 2,120 score-object rows, 2,076 gaps of 100 ms, ten or more other objects in
    #   2,113 of them; two rows carry the score object alone.
    #   The host's 100 ms sends with three 1/30 s frames per send are already recorded in the
    #   pursuit specification (research vault, "2026-12-03 - Pursuit specification", host send
    #   paragraph). NOT TRACED: the host code that schedules the state send was not read for this
    #   proposal.
    @SES-QUE-002
    Scenario: A changed score-object property leaves in the next state send, together with the other objects' updates
      Given the host sends object state every 100 ms, three scoring walks per send
      And a driver's score object changed a synchronized property in a scoring walk
      And updates of other objects are waiting for the same send
      When the next state send is due
      Then that send carries the score object's change
      And it carries the other objects' updates as well

    # Evidence [OBSERVED]: the boolean fields of the score object named here are on for 495 to
    #   504 ms between their two rows in every pulse of both recordings: E1285 (window above) fields 14 (6 pulses), 33 (33), 35 (7), 46 (7), 53 (16),
    #   74 (1), 75 (23), 76 (2), 95 pulses; the Outlaw and drag recording fields 33 (9), 35 (1),
    #   46 (3), 53 (2), 74 (1), 75 (7), 76 (1), 78 (19), 43 pulses. None is 400 or 600 ms, so in
    #   138 pulses neither edge was held back by one send.
    #   Installed logic `gameplay/scoring/speedcategoryscoringlogic`, as the speed-run lane read
    #   it on 8 December (not read again here): Bool 23 is the flag of field 33, Delay 29 (0.5 s
    #   of world time) clears it; the server's interpreter follows it in 15 walks (test
    #   `the_speed_award_flag_stays_on_for_the_installed_half_second`).
    #   Only field 33 was tied to its installed nodes; that the other eight fields are cleared by
    #   a 0.5 s Delay is INFERRED from their on-times.
    @SES-QUE-003
    Scenario: A half-second award flag is on for five state sends
      Given the installed Speed category logic sets its award flag in one scoring walk and clears it 15 walks later
      When both changes have been sent to the driver
      Then the row that clears the flag is 500 ms after the row that sets it

## What the server does today (measured)

Story case `won-speed-run-repeat` on server `5dcbf199` with temporary log lines in
`crates/server/src/net/players/scoring.rs` (never committed; the diff, the logs and the scripts
are in the lane's work folder `cache/scratch/post-prologue/lane-flush/m1`, table
`edges-won-speed-run-repeat.txt`). The case passed and its flag rows are the ones the receipt
run's review reported (79,350 / 79,650 / 96,950 / 97,650). Times are world ms.

| Change of score object 251 | Walk that made it | World tick that ran the walk | Flush queued it | Host row | Flush tick minus walk (ms) | Cause of the wait |
| --- | --- | --- | --- | --- | --- | --- |
| 33 on, 37 off, 38 on, 58 = 1 | 79,100.0 | 79,100 | 79,300 | 79,350 | 200 | session backlog 1 on four ticks |
| 33 off, 37 on | 79,600.0 | 79,600 | 79,600 | 79,650 | 0 | none |
| 33 on, 38 on, 58 = 1 | 96,866.7 | 96,900 | 96,900 | 96,950 | 33 | none (the tick after the walk) |
| 33 off, 37 on | 97,366.7 | 97,400 | 97,600 | 97,650 | 233 | session backlog 1 on four ticks |
| 37 off, 38 off, 58 = 0, 112 = 166 | 84,633.3 | 84,650 | with the credit commit | 84,900 | - | held for the bank's commit, not the periodic flush |
| 37 off, 38 off, 58 = 0 | 102,533.3 | 102,550 | with the credit commit | 102,600 | - | held for the bank's commit |

- OBSERVED: the interpreter set and cleared the flag exactly 15 walks apart both times
  (79,100.0 to 79,600.0 and 96,866.7 to 97,366.7). The wire shows 300 ms and 700 ms because one
  edge of each pulse waited 200 ms in the flush and the other did not.
- OBSERVED: every wait of the periodic flush in the case had the session backlog as a cause: 206
  waiting ticks, 182 for the backlog alone and 24 for the backlog and the 100 ms interval
  together; none for the interval alone and none for sections waiting in the listener.
- OBSERVED: the early return of `advance_scoring` while entries are queued delayed none of these
  six changes: each walk ran in the world tick at or right after its own time. The scoring
  advance was deferred on 174 ticks of the whole case; walks per advance were 1 or 2 on 1,637 of
  1,736 advances.
- OBSERVED: the server's score rows are 200 ms (24 times) and 300 ms (12 times) apart where the
  official ones are 100 ms apart, and 45 of the 52 score rows carry no other object's update.
- OBSERVED: between 79,000 and 79,700 every server host row with object state carries one
  object's update: one car (7 rows), the participant location map (2) or the score object (3).
  Over the scoring span 68,650 to 103,000, 369 of the 429 state rows carry a single update (281
  one car, 45 the score object, 43 the location map). The backlog the flush waits for is these
  one-object sections.
- READ `crates/world/src/session.rs`: the session sends one queued section per 50 ms send
  (`REPLICATION_INTERVAL_MS`), in queue order; only car snapshots and pursuit HUD readings are
  merged into the queue's last section (`motion::combine_with_progress`).
  READ `crates/server/src/net/players/scoring.rs` `flush_scoring`: the periodic flush queues a
  section only when no section waits in the listener, the session holds none and 100 ms have
  passed since the last flush.

So the two rules differ in kind. The official host puts every object's changes of the last three
walks into one send per 100 ms. The server gives each producer's section a send of its own, one
per 50 ms, and lets the score section in only when nothing else is queued.

## Why the flush alone is not changed

The wait on the session backlog is the fix of E923 (research vault, "2026-10-16 - Free-roam REP
and unlocks", entries of 2026-10-17 18:55Z to 19:48Z): the session queue stood at 31 of 32
sections for a whole session, a garage return left 2.75 s late, and after the fix (validated
live as E925) the queue stood at 0 to 1.

Trial (never committed, run `m1/run-trial-y`, table `edges-trial-y.txt`): the periodic flush on
the absolute 100 ms world grid, without the backlog wait. The case still passed with the same
cash and REP, but:

- the session backlog at the moment of a periodic flush was 5 or more sections on 95 of 142
  flushes and reached 8 (it is 0 on 50 of 52 flushes today);
- the flag's rows left 350 to 400 ms after their walks (79,450 / 80,000 and 97,250 / 97,750), on
  for 550 ms and 500 ms: later than today and still not a steady 500 ms.

So a score section queued on the official cadence behind the other producers' sections grows the
queue and arrives late.

Second trial (never committed, run `m1/run-trial-z`, table `edges-trial-z.txt`): the first trial,
and in the session a plain update of the score object joins the session's waiting last section,
the way car snapshots and pursuit HUD readings already do (`motion::combine_with_progress`). The
case passed with the same cash and REP:

- 122 of the 132 score rows share their host row with a car's update, and consecutive score
  rows are 100 ms apart 92 times;
- the flag's rows are 79,200 / 79,650 and 96,950 / 97,450: on for 450 ms and 500 ms, 50 to
  100 ms after their walks;
- the session backlog at a periodic flush was 0 on 73 of 141 flushes, 1 on 29 and 2 to 4 on 39.

Sharing a send brings the cadence close to the official one. It is not the fix as it stands: the
first pulse is still one send short (the section its first change joined had sections ahead of
it, backlog 3 at that flush; its second change left in the next send), and the trial kept the
first trial's flush, so the backlog is not held to the E923 bound.

In both trials the save digest of the case's `outputs.json` differs from the receipt run's, and
`facts.json` differs only in the harness's timing markers (`acknowledged_ms`,
`mode_deleted_ms`, `finish_hold_ms`, `outro_to_release_ms`, `datagram_order/examined`). What
moved in the save was not looked at.

The official cadence needs the change in the output path: one state send that carries every
waiting plain update (the score object's with the cars'), so that a score change adds no queue
entry and every change waits the same time. That is the same output path the proposal
`traffic-and-dispatch-update-cadence.md` asks for ("an output path that keeps up with it").

## What a decision is needed on

- Whether the two scenarios are the rule. `SES-QUE-001` (approved) speaks of a 50 ms send
  interval; the official state sends are 100 ms apart. The scenarios above name the 100 ms send
  and do not change `SES-QUE-001`.
- The E923 bound as a scenario of its own was not written: its evidence is a live session of the
  server (CONSTRUCTED rule), not official behaviour. The unit test
  `periodic_flush_waits_for_the_session_queue_and_a_fired_event_does_not` keeps it today.

## Not examined

- Field 13 of the score object has one pulse in the E1285 window, on for 600 ms. Which installed
  node drives it, and whether a 0.5 s Delay clears it, was not looked at.
- The official flags with a 5 s on-time (fields 36, 37, 40, 79) read 5,000 or 5,100 ms; why two
  values was not looked at.
- The Outlaw and drag recording has 2,166 state-row gaps of 200 ms beside 18,754 of 100 ms; which
  sends are missing there was not looked at (its score-object rows have 3 gaps of 200 ms).
- No capture other than these two was scanned.
