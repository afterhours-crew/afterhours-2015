# A replay of a recorded drive may be given the roaming rival cars the official host held

Proposed for the owner's review. No spec file is edited by this proposal. It asks for a new rule beside `specs/rivals/roaming-rivals.feature`, `specs/rivals/hand-over-and-map-dots.feature` and `specs/police/police-patrol-and-dispatch.feature`, and it changes nothing those files say about a server that is played on.

The first form of this input (a held car from its creation row to its deletion row, server commits `9040990a`, `14c024b4`, `183801b5`) was built on 2026-12-08 without a proposal, because no client can reach it. This file states that rule and the two additions of the same day: the recorded creation position for a racer that already has a car, and the car's recorded samples.

## Why

Which roaming racers the official host had active, where their cars were created and how those cars moved depended on things a replay of one recorded driver does not have: the racers the host had activated before that driver joined, the other players of the session, and the host's own random draws. A recorded driver's game asked officers to tail such cars (Cops selector 11 method 0). Whether the tail lasts, and whether the officer's next report of the pursued driver joins the pursuit, depends on where the racer's car is (the dispatch rules S2 to S4 of `crates/server/src/pursuit/dispatch.rs`).

OBSERVED in Outlaw 01's final chase (`won-outlaw-01-stage`, drag ep4): without the input this server's own car of the racer stood 800.283 m from the officer's stand-in, the 800 m rule ended the tail, and the officer's next report joined the pursuit. The official host never added that officer: 18 joins and leaves against 17.

A decision was made on 2026-12-08 to give such data to the replay as recorded input, labelled as such, taken from named capture rows, never invented and never tuned.

## Proposed rule

1. A server that is started to be played on never reads recorded rival cars. Nothing a game client sends, and no start option or configuration file, can supply them. Its roaming racers are activated, given cars and retired exactly as the rivals specs say.
2. Only a program that drives the server's world loop itself (the replay harness) can supply them: at every pass, the cars the recording's host holds at that recorded moment, each with the racer's actor words, the recorded creation position and, where the recording holds the car's motion, the car's newest recorded sample (position, orientation, velocity, angular velocity).
3. While a car is supplied:
   - its racer is active with the recorded persona, outside the chosen racer count, and is neither retired nor handed back;
   - the car is created at the recorded creation position by the ordinary hand-over; a racer that was not active is activated there; a racer that was active continues from there; a car that racer already had is handed back first and the new one is created on the next world tick, because the recording's row is the creation of a car; when no road is near the recorded position, a racer the server already had stays as it was;
   - when a sample is supplied, the car's state on the server is that sample: it is written at every world tick, after the rival stage and before the scoring, event and pursuit stages read the car, over whatever the client reported for the car since the tick before. Nothing is sent for the write.
4. When the car is no longer supplied (the recorded deletion row), the car is removed at the server's next rival advance and nothing is created for the racer on that tick, so a cop's tail on it ends by the ordinary rule (its racer has no car). A racer the server activated for the car is retired once no chase preserves it. A racer the server already had is under the ordinary rules again from the next tick.
   What the build does today (server `b31537e5`, READ `crates/server/src/net/players/rivals.rs` `advance_rivals` and `advance_own_rivals`, `crates/server/src/net/players/traffic.rs` `ai_busy`): the rival advance does not run on a world tick on which the session has entries, sections or calls queued, content pending or a backlog above one, while the samples of rule 3 are written on every tick. So the removal waits for the first tick with nothing queued. Until then the car is still on the server, no sample is written to it, and a tail on it is not ended by this rule. OBSERVED (see Evidence): one tick for car 6799, six ticks for car 1213.
5. The dispatch rules, the join rule and every pursuit rule are unchanged.
6. The server itself counts, per supplied car: the roster racer, whether it activated or moved the racer, the racer's participant and car, the world ticks in which it wrote a supplied sample and the ticks in which it was given one and had no car to write to. The harness puts those counts in its report.
7. A car whose actor words name no single installed racer holds nothing and is reported back as unknown.

## Proposed scenarios

    Scenario: A recorded car is created where the recording's host created it
      Given a roster racer that is not active and has a road at 600 m east of every player
      And the replay supplies a car of that racer with that creation position
      When the next world ticks run
      Then the racer is active and has one car within 1 m of that position
      And the chosen racer count is unchanged for the other racers

    Scenario: A racer that already has a car gets the recorded car instead
      Given an active roster racer with a car of its own 300 m from the recorded creation position
      And the replay supplies a car of that racer
      When the next three world ticks run
      Then the car it had is removed and one new car is handed over within 1 m of the recorded position
      And the racer keeps its participant

    Scenario: A held car follows its recorded samples
      Given a car held for a recording
      And the client reported that car 900 m from a cop that tails it
      When the replay supplies a sample 100 m from the cop and a world tick runs
      Then the car's position, orientation and velocity on the server are the sample's
      And the cop's tail is not released
      And the server counts one more written sample for the car

    Scenario: The tail on a recorded car ends at the first rival advance after its recorded deletion
      Given a car held for a recording and a cop tailing its racer
      And nothing is queued for the session
      When the replay stops supplying the car and a world tick runs
      Then the car is removed and no car is created for the racer on that tick
      And the cop's tail is released because its racer has no car

    Scenario: The removal of a recorded car waits while entries are queued for the session
      Given a car held for a recording 100 m from a cop tailing its racer
      And entries are queued for the session
      When the replay stops supplying the car and a world tick runs
      Then the car is still on the server and no sample is written to it
      And the cop's tail is not released
      When the queue is empty and a world tick runs
      Then the car is removed and no car is created for the racer on that tick
      And the cop's tail is released because its racer has no car

The second of these two states what the build does today, not something the recording shows. No test covers it: the listener test `a_tail_on_a_recorded_car_lasts_to_its_recorded_deletion` empties the queued entries and the pending content before the advance that takes the deletion (READ `crates/server/src/net/players/rivals.rs`). The review of round 20 asked that the removal be applied on a waiting tick as the samples already are, with a test that leaves the queue in place; that is a code change for a later round, and if it is built rule 4 and these two scenarios become one again ("on the first world tick after the input drops the car").

    Scenario: A server that is played on has no recorded rival cars
      Given a server started from its own command line
      Then its roaming racers follow the rivals specs whatever a client sends

## Evidence

OBSERVED, capture `Outlaw missions & Drag races.ahcap` (mode 6328 created at 1465.094 s; times `+N` are seconds from that):

- Vehicle 6799: created in host row 141277 (+1281.106) with its sub-level 6802, both new objects of that row, at `[-2321.40625, 142.65625, 3275.71875]` (the row's packed origin plus the car's packed position); deleted in host row 143776 (+1327.509). The recording client's own samples of the car: 530 rows, 141283 to 143774 of the raw pose extract (`police-r7-trace/poses/raw/drag/raw-poses.tsv`, `src=client`), 56 to 111 ms apart.
- Vehicle 1213: created in host row 97125 (+438.798) at `[2420.8125, 107.65625, 1956.3125]`, deleted in host row 97683 (+449.797); 164 client rows, 97131 to 97679, 23 to 78 ms apart.
- The recording client asks officer 5147 to tail vehicle 6799 at +1291.534, +1296.711 and +1310.101 and reports the pursued driver eleven times from +1298.002 to +1306.006 (order fixture `pursuit-order-drag-ep4-escape.json`). The official host adds 5147 to no pursuit.
- On the officer's own client samples (pose folder `poses-r14f1/drag-ep4.tsv`) and the car's 530 samples, officer and car are 29.1 to 186.2 m apart on 50 ms ticks from the first request to the deletion row.

RUN, server test `pursuit::tracker::chase_fixtures::drag_ep4_the_tail_on_car_6799_lasts_to_its_recorded_deletion_and_joins_nothing` (the dispatch rules and the tracker's join on those official rows):

- with the car at its recorded samples: one grant at +1291.534, eleven reports refused (the pursued driver is behind the cop), release on the tick at +1327.550, the first after the deletion row, no join;
- with the car where this server's own population had it (`[-2542.89, 149.02, 3094.52]`): release at 800.283 m on the tick at +1305.250, and the reports at +1305.208 and +1306.006 join. The stage case's own log line of 2026-12-08 reads the same operands: `distance=Some(800.283) now_ms=1411850`, the mode created at world 106.600 s.

NOT OBSERVED: the official host's goal rows for officer 5147 after the tail (the decode loses host ghost sections after capture row 139888), so that the official host released the tail at row 143776 follows from the traced rule S4, not from a row. What the official host did with the racer after the deletion row is not read; the last client sample of 6799 (row 143774) has zero velocity after 95.8 m/s in the sample before.

The official host took the recording client's samples as the car's state. OBSERVED for vehicle 1213: of its 109 host rows in the raw pose extract, 108 repeat an earlier client row of the same revision in all 13 pose fields (position, orientation, velocity, angular velocity), 86 to 131 ms after that client row in the capture; the 109th is the creation row 97125 (`cache/scratch/post-prologue/r20/review-rival/check_host1213b.py`, run again for this text). INFERRED for vehicle 6799: the extract has no host row of it, so the same is assumed by analogy with 1213.

OBSERVED, the stage case `won-outlaw-01-stage` with the input forced on in a private case file (no committed case; runs `cache/scratch/post-prologue/lane-rival/r20/run7-on-head` and, with the same lines, `cache/scratch/post-prologue/r20/review-rival/run-stage-on`; `report.json` `script.recorded_rival_cars.handed` and `server.log`), when the tail on each car ended:

- Vehicle 6799: the replay's poll at +1327.550 (world 1,434,150 ms) is the first without the car; the tail is released with `racer_at=None` at `now_ms=1434200` (+1327.600), one world tick later and 91 ms after the deletion row.
- Vehicle 1213: the poll at +449.800 (world 556,400 ms) is the first without the car (deletion row +449.797). The log then has `cop stowed: outside every participant view cop=883` and that cop's entries leaving the queue (`Replication { ... remaining: 3 }`, then 2, then 1), and the tail is released with `racer_at=None` at `now_ms=556700` (+450.100): six world ticks after the poll's clock and 303 ms after the deletion row. The case's own fact for this car reads "12 passes after the release until the population dropped it" (1 pass for 6799). INFERRED from the code read under rule 4, not printed by the log: the queued entries are what the rival advance waited for.

CONSTRUCTED, and labelled so in the input file and the report: the lifetime of a racer the server activates for a recorded car; the car's road placement, heading and speed between its creation row and its first sample (103 ms for 6799, 113 ms for 1213); a sample standing until the next one; the racer's return to the server's own rules one tick after the deletion.

CONSTRUCTED as well, and not yet named in the input file's labels or the report's text: when a sample takes effect. The replay hands the newest client sample at the step clock and the server writes it as the car's state on its next world tick, with no delay. In the capture the host's row that repeats a sample of vehicle 1213 follows the client's row by 86 to 131 ms; when inside that span the official host applied it is not observed.

OBSERVED, round 25 (lane ostage, 10 December), the committed stage case `won-outlaw-01-stage` now names the input (`--story-recorded-rivals drag-ep4-escape`; runs `cache/scratch/post-prologue/lane-ostage/kw/run-s1` and `run-s2`, server `a499e9a7`): joins and leaves 17 / 17 and field 14's 32 counts equal the official ones; the case still fails on `pursuit inputs sent` (1,622 of 1,633 controls: eight Chassis calls on official traffic car 2157 from +580.476 to +602.043 whose server stand-in is gone, and three glass signals on official ghost 5681 at +1,098.709 with no server participant). The input touches these skips: without it (the round 24 regression, `r24/join/run/g5`) the Chassis calls on 2157 at +580.476 and +580.643 are delivered and the tail requests on car 1213 (+447.542) and car 6799 (+1310.101) are skipped as `rival_vehicle_unavailable`; with it those two Chassis calls are `mapped_gone` (6 to 8) and the two tail requests are delivered (2 to 0), so in round 25 11 controls were skipped either way (8 since round 26, at the end of this paragraph). A decision was made (d7, round 25b) to keep the input switched on for this case before the traffic stand-in rule (cause C) that the round 20 evidence set as the step before switching on: the input is the official host's own rival population and removes three failing rows the missing input caused; the two controls it costs are the 2157 Chassis calls at +580.476 and +580.643, and cause C was the next build step (built in round 26b, at the end of this paragraph). In the decoded wire 115 of the 661 fine rows move in time by at most 0.15 s with the same action and amount sequence (counted by the round 25 review). Cause C, grounded in round 25b (built in round 26b, below; research note 'Recorded rival cars as replay input', section 'Round 25b'): OBSERVED, the recording's client simulated official traffic car 2157 for its whole life (created with participant 2156, neither a cop nor a racer of the session, so a traffic driver (INFERRED), in row 103461 at +563.401, 1,526 client movement samples from +563.603 to +666.740, deleted in row 108702 at +666.798), and the car stood at most 226.3 m from the official racer at every one of its 14 calls; READ, the replay reports our stand-in oscillating at the chassis it was created with and this server retires a traffic car no focus retains within 450 m (`traffic_content/population.rs` 1001 to 1013, `population/policy.rs` 55 to 61), so the stand-in is removed once our racer has driven on (INFERRED in round 25b, when the retirement logged at debug level only; OBSERVED in round 26, below). The rule cause C needs is a further RECORDED INPUT named by the case: the stand-in of an official traffic car the recording's client simulated replays that client's samples, after which this server's retention rule runs unchanged. The case's saved state differs from the round 23 receipt only in the stored time of 18 `batch` rows (and in the session identities of `AfterhoursDrivingDistance`, which differ between any two runs). The saves of `won-outlaw-02-stage` (against the round 23 receipt) and `won-time-trial-020-nar` (against the stored end point of the round 24 regression, server `a499e9a7`), which start from it, differ only in the stored time of the same rows that are still in the save (16 and 14 of them, same shifts); their decoded wire, control records and world flow are equal to the round 23 receipt. The four cases that start from `won-time-trial-020-nar` (`won-drift-trial-007-nar`, its missed variant, `won-outlaw-02-fmv02`, `won-circuit-005-nar-highrep`) pass and differ from the round 24 regression the same way, in the stored time of those rows only (run `lane-ostage/kw/run-s4`). Round 26 (lane ostage): the three glass signals on ghost 5681 at +1,098.709 are delivered. OBSERVED (police-r7-trace/poses/raw/drag/bindings.tsv): officer 6275 was bound to car 5681 in row 131427 (+1,098.703), 5681 was deleted in row 131434 (+1,098.805) and 5696 took its place, created and bound in row 131477 (+1,099.605, its handoff row at the same position), with client samples from +1,099.806. CONSTRUCTED replay rule (refplay pursuit_poses.rs, Poses::initial_handoff): a car of the same cop whose first row is the host's own and that has no client sample, replaced by a car whose initial handoff follows within 1 s, is identified by its own host row until the successor's first client sample, so the signals go to the server car of the cop that stands for 6275 (server cop 1831, the same one as without the rule). Named difference, not compared by any row of this case: the official host sent no Fire answer to 5681's signals (the car was deleted 96 ms after them; why none is INFERRED) and answered 5696's in row 131488 (+1,099.804, Fire 11, 9, 7); this server answers both sets on its one car (Fire 11, 9, 7 at +1,098.776 and at +1,099.676), one triple more than the official host. The stand-in's removal is OBSERVED since round 26 (server.log `traffic car retired: outside every focus's retention`, deleted [1160, 1159, 1158, 1157], stand-in 1159 for 2157, at +579.426, 1.05 s before the first skipped call). In round 26 the case skipped only the 8 Chassis calls on 2157 (mapped_gone); cause C was not built then. Round 26b (lane ostage): cause C is built in the replay only, as a further RECORDED INPUT named by the case (`--story-recorded-traffic drag-ep4-escape`, research `b710eb959`/`f89083a5b`, refplay `reactive_story::recorded_traffic`, fixture `tools/conformance/fixtures/recorded-traffic-cars-drag-ep4-escape.json` from the raw pose extract's src=client rows): the replay reports the server car standing for each official traffic vehicle the episode's steps name at the recording client's own sample of that vehicle, placed relative to our racer, while a sample stands (at most 1 s), from the first to the last step naming it (2157: +571.367 to +602.043). This server's rules, its retention among them, run unchanged; no server code changed and a live server never reads the input. RAN (`lane-ostage/r26b/kw/run-c` and `run-d`): the case passes, 1,633 of 1,633 controls sent, none skipped; 2157's stand-in is server car 1133 and officer 6275's server cop is 1793. Disclosed: a first form that reported every recorded sample after a vehicle's mapping, with no end at its last naming step, delivered the 2157 calls but left this server's traffic population full from world 1,194.5 to 1,206.45 s, so the server cop for 6275 spawned after both glass signal sets (6 skipped as no_server_participant); the span form was chosen after that run. Whether a free server cop exists at +1,098.709 depends on this server's population then, which the case does not pin.
