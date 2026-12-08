# A score object's change leaves with the host's next state send

Proposed for the owner's approval as two additions to the approved
`specs/world/send-order-and-pacing.feature` (after `SES-QUE-001`). The approved file is unchanged.

**Status after the review of 8 December 2026: `SES-QUE-002` is not ready for approval as
written.** Its "next state send" and its "three scoring walks per send" are INFERRED, not read
(labelled in its evidence below; the gaps are under "Open questions"). **A fix must not start
from the second trial below as it stands:** both trial variants fail the story cases `amy-won`
and `won-outlaw-01-chases` with the session queue full at 32 of 32 ("Both trials on two more
cases").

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
    #   "Every 100 ms" in the Given is wider than the scans. OBSERVED is a 100 ms grid: in E1285
    #   `t_ms` mod 100 is 30 to 39 on 7,874 of the 7,986 state rows. In the Outlaw and drag
    #   recording the 23,943 gaps between rows with object state are 100 ms 18,754 times, 200 ms
    #   2,166 times, 300 ms 1,187 times, 400 ms 510 times, 500 ms 259 times, 600 ms 114 times and
    #   700 ms 51 times (each rounded to 10 ms). That a grid point without a row had nothing to
    #   send is INFERRED.
    # INFERRED, not read: "the next state send". Neither recording holds the official host's walk
    #   times, so the delay from the walk that changed a property to the row that carries it was
    #   not measured; equal on-times (SES-QUE-003) show that both edges of a pulse take the same
    #   number of sends, not that either leaves in the next one.
    # INFERRED, not read: "three scoring walks per send". It rests on the recorded 100 ms sends
    #   with three 1/30 s frames; which walks' changes one send carries was not read.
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
    #   138 pulses the two edges took the same number of sends (the earlier wording "neither edge
    #   was held back by one send" claimed more: an equal delay of both edges is not excluded).
    #   The 138 depends on a selection: the nine fields were chosen by their on-times, and field
    #   13 of E1285, whose one pulse is 600 ms (object 2013, on in the row at `t_ms` 2,916,232,
    #   off at 2,916,832, state rows 100 ms apart around it), was left out. The count that does
    #   not depend on the selection is field 33's, the one field tied to its installed Delay:
    #   33 + 9 = 42 pulses, on for 497 to 504 ms (E1285) and 498 to 503 ms (Outlaw and drag).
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
The table file holds the rows only. The counts below (206 = 182 + 24 waiting ticks, 174 deferred
advances, 1,637 of 1,736 advances) are the summary lines that
`tools/score-send-cadence/edges.py` (research) prints for `m1/run-instr/lane.log` and
`m1/ours-host.jsonl`; they were printed again for this correction and are the same. For the two
credit-commit rows that script sets the flush time to the row time minus 50 ms, so those rows
show no measured flush tick.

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

So the two rules differ in kind. INFERRED: the official host puts every object's changes of the
last three walks into one send per 100 ms (OBSERVED is only that a score row shares its host row
with other objects' updates and that state rows lie on a 100 ms grid; which walks a send covers
was not read). READ: the server gives each producer's section a send of its own, one per 50 ms,
and lets the score section in only when nothing else is queued.

## Why the flush alone is not changed

The wait on the session backlog is the fix of E923 (research vault, "2026-10-16 - Free-roam REP
and unlocks", entries of 2026-10-17 18:55Z to 19:48Z): the session queue stood at 31 of 32
sections for a whole session, a garage return left 2.75 s late, and after the fix (validated
live as E925) the queue stood at 0 to 1.

Trial (never committed, run `m1/run-trial-y`, table `edges-trial-y.txt`): the periodic flush on
the absolute 100 ms world grid, without the backlog wait. This one case,
`won-speed-run-repeat` started from a stored `amy-won` point, still passed with the same cash and
REP, but:

- the session backlog at the moment of a periodic flush was 5 or more sections on 95 of the 140
  periodic flushes and reached 8 (today it is 0 on all 50 periodic flushes; each run has two
  more flushes that are structural, which the earlier figures "95 of 142" and "50 of 52"
  counted in);
- the flag's rows left 350 to 400 ms after their walks (79,450 / 80,000 and 97,250 / 97,750), on
  for 550 ms and 500 ms: later than today and still not a steady 500 ms.

So a score section queued on the official cadence behind the other producers' sections grows the
queue and arrives late.

Second trial (never committed, run `m1/run-trial-z`, table `edges-trial-z.txt`): the first trial,
and in the session a plain update of the score object joins the session's waiting last section,
the way car snapshots and pursuit HUD readings already do (`motion::combine_with_progress`). The
one case passed with the same cash and REP:

- 122 of the 132 score rows share their host row with a car's update, and consecutive score
  rows are 100 ms apart 92 times;
- the flag's rows are 79,200 / 79,650 and 96,950 / 97,450: on for 450 ms and 500 ms, 50 to
  100 ms after their walks;
- the session backlog at a periodic flush was 0 on 73 of the 139 periodic flushes, 1 on 28 and
  2 to 4 on 38 (the earlier figures "73 of 141, 1 on 29, 2 to 4 on 39" counted the two
  structural flushes in).

In this one case, `won-speed-run-repeat`, sharing a send brings the cadence close to the official
one. Nothing wider was measured by the lane, and it does not hold in the two cases of the next
section. It is not the fix as it stands: the first pulse is still one send short (the section its
first change joined had sections ahead of it, backlog 3 at that flush; its second change left in
the next send).

The earlier text said the second trial does not hold the E923 bound, judged by the backlog at a
flush. That measure is unfair: today the backlog at a periodic flush is 0 by construction. At
every scoring tick with a change waiting, the session queue in this case is 0 to 4 today (50 /
111 / 62 / 29 / 6 of 258 ticks at 0 / 1 / 2 / 3 / 4) and 0 to 4 in the second trial (73 / 75 /
23 / 21 / 6 of 198); in the first trial it is 0 to 9 (205 ticks). In this case the second trial
is no worse than today. The bound fails in the wider cases below.

### Both trials on two more cases (review, 8 December 2026)

The lane ran its trials on `won-speed-run-repeat` only. The review applied the lane's two diffs
unchanged to `baa33221` in a throwaway worktree and ran `amy-won` and `won-outlaw-01-chases`
(run folders `cache/scratch/post-prologue/r19/review-flush/run-y` and `run-z`; the head's run of
the same cases is `run-head` beside them). The receipts were opened and recounted for this
correction. OBSERVED:

| Case | Head | First trial (flush on the grid, no backlog wait) | Second trial (first, plus the session merge) |
| --- | --- | --- | --- |
| `amy-won` | pass, cash 8,000, REP 32,483, no fallback line | FAIL: outcome `degraded` (world reported unhealthy input/output while waiting for the first race's checkpoint sequence and results), one `crash sequence fallback Stop queued sequence=376` WARN at `server.log` line 33944 | FAIL, the same failures and the same line |
| `won-outlaw-01-chases` | pass, cash 10,000, REP 51,612, two pursuits | FAIL: REP 49,920, cash 10,000, one pursuit created where two are expected, first pursuit timer start on walk 47,593 where 47,549 is expected | FAIL, the same failures and figures |
| Session queue at scoring ticks with a change waiting | - | 32 of 32 on 598 of 772 ticks (`amy-won`) and on 4,350 of 4,918 (`won-outlaw-01-chases`) | the same counts |

- 32 is the queue's limit (`MAX_REPLICATION_QUEUE`, `crates/world/src/session.rs`).
- The trial log lines of the two variants are byte-identical in both cases, and the four output
  digests of `won-outlaw-01-chases` (decoded rows, control records, wire, save) are equal between
  the variants. INFERRED: the session merge of the second trial never took effect in these two
  cases. Why was not examined.
- `won-activity-pass` and `won-speed-run-repeat` did not run in those two folders: they start
  from the end state of the `amy-won` run there, which failed. The passing trial runs of
  `won-speed-run-repeat` (the lane's and the review's single-case repeat `run-z1`) all started
  from a stored `amy-won` point (the "Starts" lines of their `results.md`), not from an `amy-won`
  run on the trial build.
- READ, not named before: three more places wait on the session backlog,
  `crates/server/src/net/players/crashing.rs` (crash arrival notifications are queued only at
  backlog 0), `crates/server/src/net/players/traffic.rs` (`ai_busy` is true above 1) and
  `crates/server/src/net/players.rs` (a command of a participant whose crash relocation is
  running is not passed on while the backlog is not 0). Whether they are the path from the full
  queue to the crash fallback and to the missing pursuit was not examined.

So "the case still passed", "reached 8" and "sharing a send comes close" are statements about
`won-speed-run-repeat` alone. Without the backlog wait the queue fills to its limit in both
wider cases, with or without the merge, and both cases fail. The decision not to change the
flush stands, and what a later fix moves is wider than the one case's rows.

In both trials the save digest of the case's `outputs.json` differs from the receipt run's, and
`facts.json` differs only in the harness's timing markers (`acknowledged_ms`,
`mode_deleted_ms`, `finish_hold_ms`, `outro_to_release_ms`, `datagram_order/examined`). What
moved in the save was not looked at by the lane. The review compared the saves (its report,
section `aa11` of `cache/scratch/post-prologue/r19/results.txt`; not run again for this
correction): 22 batch rows have `applied_at` 50 ms later, and the last value of persistent table
1054689936 and of the driving-distance journal are each one unit lower. The cause of the
one-unit changes was not traced.

INFERRED (a direction, not a measured fix): the official cadence needs the change in the output
path, one state send that carries every waiting plain update (the score object's with the
cars'), so that a score change adds no queue entry and every change waits the same time. That is
the same output path the proposal `traffic-and-dispatch-update-cadence.md` asks for ("an output
path that keeps up with it").

That path has a record against it, which the first version of this proposal left out. READ,
research vault "2026-10-16 - Free-roam REP and unlocks":

- entry `2026-10-17T18:55Z - E923 recorded owned session`: the first E923 fix was "plain update
  sections coalesce into one frame per send (session.rs, test added, gated)";
- entry `2026-10-17T19:22Z - E923 fix revised and E925 prepared`: "The session-level merge was
  withdrawn before any run (merged scoring sections would repeat ghost ids); the fix is at the
  producer".

So a session-level merge of plain updates is what E923 first built and withdrew, and the wait in
the flush replaced it. The second trial is a merge of the same kind. READ
(`crates/world/src/session/motion.rs`, `combine_with_progress`): it replaces or folds a record
with the same id instead of adding a second one. Whether that answers the repeat-ghost-id
concern was not examined; the withdrawn E923 code was not read, and the trial was never run
against the game. Any output-path fix has to answer the concern first.

## What a decision is needed on

- `SES-QUE-002` is not ready for approval as written (status at the top). `SES-QUE-003` rests on
  the 42 pulses of field 33 and on 96 more of fields chosen by their on-times.
- Whether the two scenarios are the rule. `SES-QUE-001` (approved) speaks of a 50 ms send
  interval; the official state sends are 100 ms apart. The scenarios above name the 100 ms send
  and do not change `SES-QUE-001`.
- The E923 bound as a scenario of its own was not written: its evidence is a live session of the
  server (CONSTRUCTED rule), not official behaviour. The unit test
  `periodic_flush_waits_for_the_session_queue_and_a_fired_event_does_not` keeps it today.

## Open questions

- The official host's delay from a scoring walk to the row that carries its change is not
  measured, and the host's send scheduling is not traced. Whether a change leaves in the next
  send is therefore open (`SES-QUE-002`).
- Field 13 of the score object has one pulse in the E1285 window, on for 600 ms (object 2013,
  rows at 2,916,232 and 2,916,832, with state rows 100 ms apart around it). Which installed node
  drives it, and whether a 0.5 s Delay clears it, was not looked at.
- The official flags with a 5 s on-time (fields 36, 37, 40, 79) read 5,000 ms 87 times and
  5,100 ms 62 times over both recordings (exact values 4,996 to 5,104 ms); why two values was
  not looked at.
- Why the second trial's session merge never engages in `amy-won` and `won-outlaw-01-chases`,
  and whether a session merge can be made without the repeat ghost ids of E923.
- No test drives the E923 shape through the listener and the session. Only the unit test
  `periodic_flush_waits_for_the_session_queue_and_a_fired_event_does_not` guards the clause.
- Flush waits were measured in one case only (`won-speed-run-repeat`); the other six cases of
  the lane's run were compared for equality, not measured.
- The cause of the one-unit changes in the two persisted driving values under the trials.
- The Outlaw and drag recording's state-row gaps of 200 to 700 ms (list in the evidence of
  `SES-QUE-002`): which grid points carry no row there, and why, was not looked at (its
  score-object rows have 3 gaps of 200 ms).
- No capture other than these two was scanned.
