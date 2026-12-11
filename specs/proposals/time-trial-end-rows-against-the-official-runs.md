# The time trial's end rows against the official runs

Proposed for the owner's approval as an addition to `specs/events/time-trials.feature` (APPROVED
2026-12-07), which is unchanged; its one scenario is about the target time and the rewards, and no
APPROVED scenario states the creations and calls below. Until a decision is made, no test cites a
scenario for them. Point 1 is built (a server rule from the official rows below; test
`net::players::events::tests::installed::time_trial_result_set` and, for the emitted frame,
`time_trial_result_frame`). Points 2 to 7 are not built; each says why and what would settle it.
Round 33 (lane prog) corrected points 1, 2, 3 and 5 after the round 32 review and added point 7.

Labels: TRACED (address), OBSERVED (capture, world time in seconds), READ (file and line, or
asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

Source of every OBSERVED row: the mro-easy capture (decode `ref-mro-.../world.json` of the chain
trial 3f39bf73-56722cea); P is participant 377. Its four time trial game modes, RAN
`scan7b.py` (every game mode's root calls, the client's leave and the deletion; scratch
`cache/scratch/post-prologue/r32/ttrow/`, output `rows/scan7b-mro.txt`):

| Mode | Event, how it ended | Root m1 | Client's leave | Root m7 | Deleted |
| --- | --- | --- | --- | --- | --- |
| 2246 | time_trial_027_nar, one AI racer, busted | 621.551 | 621.584 | none | 621.747 |
| 3640 | time_trial_027_nar, one AI racer, completed | 801.651 | 801.687 | none | 801.852 |
| 6535 | a solo time trial quit 3 s after its start (created 2834.187) | 2850.279 | 2850.294 | 2851.179 (after the deletion) | 2850.479 |
| 6766 | time_trial_020_nar, solo, completed inside its pursuit | 3041.280 | 3041.323 | 3041.381 (before the deletion) | 3041.482 |

Ours: the story case `won-time-trial-020-nar` on server 56722cea (game mode 321, P is 181, result
row 227.650). The other official decodes of the same trial were scanned for point 2 only
(`rows/scan7b-e994-run-02.txt`, `rows/scan7b-e1026.txt`, `rows/scan7-career.txt`).

## 1. The result row replaces the results set logic (built)

OBSERVED, both completed runs. Mode 6766: `addsetparticipantnoevent` 7421 (blueprint 6766,
participant 377, sub-ID 7) is created at 3041.280, the row of `s64 m1`, `s24 m0`, `s24 m1`,
`s5 m0` (each with [6766, 377]) and `s0 m1` [6766]; the same row deletes 7392 (the set logic the
finish row 3032.180 created), 7393 (`raceeventawardsselectionparticipantlogic`) and 7394
(`timetrialeventresultanalysislogic`) with the outro 7395 and its two goals; 7421 is deleted with
the mode and its telemetry logic at 3041.482. Mode 3640: 4445 (sub-ID 7) is created at 801.651
in the row of the same five calls, and 4331 (set logic), 4332 (awards) and 4333 (result analysis)
are deleted there.

READ, installed content (RAN a throwaway installed-catalog test that printed
`Event::game_mode_logics`): every time trial's game mode authors three spawners of
`gameplay/addsetparticipantnoevent`, all sub-ID 7, bound to three consecutive channels of the
mode (serializers 79, 80 and 81 in time_trial_027_nar); sprints and drift trials author three as
well (84, 85, 86). The server used the first at the countdown and the second at the finish.

Ours before this change: 503 (the finish row's set logic), 504 and 505 stay until the mode's
deletion (228.350) and the result row creates nothing.

Built: when a time trial's result reporting starts (the step that sends the outro's m1 and result
reporting m0), the server creates the mode's third set logic and deletes the finish row's set
logic, result analysis logic and awards logic; the new set logic goes with the mode at the
departure. OBSERVED: the creation record names its spawner, in the `target_selector` of its
reference to the mode. The ten time trial set logics of mro-easy carry 79 at the countdown (2298
at 511.347, 3702 at 713.549, 6577 at 2847.279, 6819 at 2912.383), 80 at the finish (4331 at
784.456, 7392 at 3032.180) and 81 in the result or exit row (4445 at 801.651, 7421 at 3041.280,
3166 at 621.348, 6606 at 2850.279); ours carries 81 (the frame test pins it). A mode that authors
no third spawner keeps its results logics to the departure, as before. The third set logic is the
time trial's only: the drift trial's result row creates none (DriftTrial_023_NAR 477.747 and
477.848), nor do the four completed sprints of E1026 (modes 649, 2115, 3349, 4301; `s0 m1` rows
269.798, 564.895, 809.698, 1041.996). Those sprint rows and the drift trial 2718's (mro-easy
2126.467) do delete the results set logic, the outro logic and the awards logic: see point 7.

The set logic's lifetime, OBSERVED on both completed runs: 7421 of the solo mode 6766 is deleted
with the mode and its telemetry logic 6768 at 3041.482. 4445 of mode 3640 (one AI racer) is NOT
deleted with the mode: 3640 goes alone at 801.852, and 4445 with the mode's telemetry logic 3642
at 829.149, 27.3 s later (not built, (a) below).

Since round 33 the step's calls wait for the step's section (`Out::follow_from`, set when the
result set is produced): the outro's end, the result reporting and final state calls leave in the
frame of the creation and the three deletions or later, never ahead of it (test
`time_trial_result_frame`).

Ours after the change (RAN the story case `won-time-trial-020-nar` on server 29d174a5): the result
calls at 227.650 as before; 515 created and 503, 504 and 505 deleted at 227.800, three host rows
later and after the client's leave (227.700), because the section queues behind the replication
already waiting in that tick; 515 deleted with the mode at 228.200 (the mode's deletion was at
228.350 before). DIFFERENCE, named, not closed: officially the creation and the three deletions
are in the result calls' own row. RAN the keyed MRO row `timetrial-020-nar-pursuit-overlap` on
that decode: the class `entity gameplay/addsetparticipantnoevent` no longer fails (13 failing
classes to 12 with the round 31 comparison tools of research 872568f2f, 22 to 21 with the tools of
research cc52c6dc6); no class was added.

Not built, named: (a) with an AI racer still in the world the official set logic outlives the mode:
3166 (created 621.348 in the bust row) is deleted at 624.946 with the racer's participant 2243 and
actor 2242, not at 621.747 with mode 2246; 4445 and the telemetry logic 3642 of the completed mode
3640 are deleted at 829.149, 27.3 s after the mode (801.852); ours deletes the set logic and the
telemetry logic with the mode in both cases. OBSERVED at the completed run: the racer's wander
goal 4449 and speed limit goal 4450, created in the result row 801.651, are deleted at 829.051,
one row before 3642 and 4445; the racer's participant stays. INFERRED: the two logics wait for
the mode's last AI racer to leave its post-race wander (or the world, at the bust). Two samples
of one capture (decision d14: not built). (b) An exit without a
result creates one too: 6606 at 2850.279 in the quit row of mode 6535 (`s49 m0`, `s7 m1`, `s5 m0`,
`s0 m1`), deleted with the mode at 2850.479; 3166 in the bust row. Ours creates none on a quit or a
bust (`bust-inside-an-event.md` names the bust's). (c) The official result row is also the outro's
end row (the outro and its goals are deleted in it, and in 801.651 the cooldown logic is created
in it); ours ends the outro 250 ms before the result row.

## 2. Root method 7 (`s0 m7`) on the time trial's mode: not a time-trial rule (not built)

TRACED earlier (READ vault, "Post-Amy change specification appendix 16", client grounding table;
not traced again in this round): `ClientGameModeEntity` registers root method 1 at `0x14404d1e0`
(leaving) and method 7 at `0x14404a170` (end event).

OBSERVED (table above): of the capture's four time trial modes only 6766 gets `s0 m7` while it
lives: at 3041.381, the first host row after the client's leave (3041.323), with the 5-bit
remainder `11111`, one row before the deletion. In that row the host also sends
`instancegamemode` 6773 `s10 m1` [6773, 377] (remainder `11111`) and `s2 m0` [6773, 377]: 6773 is
the pursuit instance game mode the event launched (created 2899.277), and the capture holds no
other instance game mode. The two completed or busted runs of time_trial_027_nar get no `s0 m7`.
The quit mode 6535 gets it 0.7 s after its deletion, as the modes a driver restarted or quit get
it in the other decodes (RAN `scan7b.py`: E994 run 02 race modes 697 and 963 at 0.8 s after their
deletion; mro-easy touge 5113 and drift corner 1454 at 0.7 and 0.6 s), the queue tail the server
does not send because its target is gone. No other race, drift contest, drift trial, drift train,
touge or time trial mode of the three decodes gets `s0 m7` before its deletion (0 of 23; 6766 is
the 24th).

So `s0 m7` before the deletion is not what a time trial's completion sends: it goes with the
instance game mode's own calls in the row after the driver's leave. Sending it for every time
trial would be wrong in 2 of 3 official completions and busts. It is left to the work that
replicates the instance game mode (`s10 m1`, `s2 m0` and this call form one row); the cause in the
host is not traced.

Also OBSERVED: the mode is deleted 0.202 s after `s0 m1` (0.159 s after the client's leave) in
this run, 0.196 to 0.201 s in the other three. Ours deleted it 0.700 s after `s0 m1` (0.650 s
after the leave, 228.350) on server 56722cea, behind the map calls still queued from the result,
and 0.550 s after `s0 m1` (0.500 s after the leave, 228.200) on server 29d174a5, the build with
point 1. Why the result row's section moved the deletion 150 ms earlier was not examined. Still
later than the official host; not changed.

## 3. The route goal's row at the countdown: the official rows differ among themselves (not built)

OBSERVED, the four countdown rows of the capture (same call order in all four: `s57 m1`, `s3 m0`,
`s3 m2`, `s3 m1`, `s7 m0`, `s8 m0`, `s7 m3` for the driver):

| Mode | Countdown created | Route goal and pacing group created | Driver's calls |
| --- | --- | --- | --- |
| 2246 | 511.347 | 511.347 (same row) | `s57 m1` to `s8 m0` at 511.449, `s7 m3` at 511.548 |
| 3640 | 713.549 | 713.549 (same row) | all seven at 713.549 |
| 6535 | 2847.279 | 2847.279 (same row) | all at 2847.478 |
| 6766 | 2912.383 | 2912.481 (one row later) | `s57 m1` to `s3 m1` at 2912.383, `s7 m0`, `s8 m0`, `s7 m3` at 2912.481 |

Ours creates the route goal and the pacing group in the countdown's row (98.500), as three of the
four official runs do, and sends `s57 m1`, `s3 m0`, `s3 m2` there and `s3 m1`, `s7 m0`, `s8 m0`,
`s7 m3` one host row later (98.600). The keyed row of the busted run (mode 2246) passes on this
class for that reason. Mode 6766's rows 2912.280 to 2912.578 also create the actors 6817, 6818
and 6823 of participants 6813 to 6815 (other cars entering the world). INFERRED: the split is the official
host's own row packing, which differs in every one of the four runs; no rule of the event gives
it. The server is not changed to copy one of four. What would settle it: a decision that the
comparison may treat the goal's creation and the first deletion as unordered inside the two
countdown rows, with these four runs as its evidence.

What the keyed row counts (RAN round 33, READ `tools/conformance/keyed_order.py`, `collapse`): the
class `gotowaypointgoal` holds P's two goals on both sides (official 6774 and 6824, ours 330 and
340; `ambient_identity.kept_candidates`), four tokens each. Equal neighbouring tokens of a class
count once. Official order: create 6774 (2899.198), delete 6774 (2912.383), create 6824
(2912.481), delete 6824 (3032.180): four. Ours: create 330 (85.700), then in the one row 98.500
create 340 and delete 330 (a row's creations stand before its deletions), delete 340 (217.750):
create, create, delete, delete, which counts as two. The "missing create and delete" are therefore
no missing object: they are the one-row gap between the intro goal's deletion and the route
goal's creation in mode 6766's countdown, which the other three official countdowns (2246, 3640,
6535, each printed whole) do not have. One sample against three (decision d14): not built.

## 4. The eligibility pair of the ordinary time trial in the result row: the installed rule (not a defect)

Ours sends district05_timetrials `eventlogic(set)#70` `s84 m0` and `#72` `s87 m0` in the result
row (227.650); the official host sends that pair once, at 35.039, at the session's start.

READ, installed map availability (prepared product `map-availability-v2`, RAN `avail.py`): the
two notifications of `gameplay/gamemodes/time_trial_020` (scene key 1280497529, serializers 87
and 90, `layer2_time_trial_020_content` instance 24 of `eventlogic(set)` index 22) have one
membership program: the REP level in 10 to 99 (integer range on `layer8_repscore_schematic`
index 36), united with `mission_outlaw_02_02_complete` less `prestigemode_active`. The narrative
variant's pair (serializers 54 and 57) has the range 0 to 99.

The scene's three pairs agree with that reading on both sides (INFERRED: serializers 54/57, 87/90
and 112/115 are the wire selectors 52/55, 84/87 and 108/111, by their order in the scene): the
official host sends all three pairs at 35.039; ours sends 52/55 and 108/111 (both ranges 0 to 99)
when free roam is presented (70.150) and 84/87 only in the result row.

So the pair turns on at REP level 10, or when Outlaw 02's time trial mission is completed. The
official account is at level 20 (pair at 35.039 with the scene's two other pairs, no change at
the result). Our case's account is at level 7 (READ its server.log: level 6 to 7 at the event's
credit), so the pair turns on when the mission completes, in the result row. The `m1` calls at
255.300 and 255.350 come with the same call for the scene's two other pairs, in the rows of the
participant's leave of free roam at the case's end (254.500 on). The server follows the installed rule; nothing
is changed. This is an account difference (decision d12): to close the two classes the comparison
needs a companion that evaluates this program on both accounts, or a case whose account is at
level 10 or above.

## 5. `externalsetfilter` inside the race: the client's reports are missing in the case (not built)

OBSERVED: the official client sends five start-volume reports (`m2 a103`) during the race (corrected in
round 33; this section said four). The
host answers four of them with two `externalsetfilter` creations for P and deletes them after
the client's leave report; the fifth, `s9 m2 a103` on scene 334 at 2961.420 with its `m3` at
2964.788, gets NO filter (what scene 334's selector 9 is, and why the host does not answer it,
is not read; it must be settled before the case's client replays the reports, or the server
would add a creation the official row lacks). The four: scene 276 (content key 4175278609: drifttrain_015, 018, 020) client
`s134 m2 a103` 2925.520, filters 6847 and 6848 (sub-IDs 12, 9) 2925.678, client `m3` 2926.553,
deleted 2926.678; scene 342 (key 597803450: circuitrace_019) `s6 m2` 2982.187, 7127 and 7128
(3, 6) 2982.606, `m3` 2983.287, deleted 2983.383; scene 276 `s47 m2` 2989.686, 7147 and 7148
(6, 3) 2989.782, `m3` 2990.652, deleted 2990.781; scene 273 (key 393745777: touge_010) `s71 m2`
3020.121, 7328 and 7329 (6, 3) 3020.280, `m3` 3020.354, deleted 3020.482.

The fifth, `s9 m2 a103` on scene 334 at 2961.420 with its `m3` at 2964.788, gets no filter.
Scene 334 is created at 29.339 with content key 3956768310, READ in the research tree
(`tools/conformance/test_activity_rows.py`) as `levels/genesis01/d5_driftcorners`: a drift-corner
activity's scene, not an event's. INFERRED: selector 9 is that activity's trigger volume, which
has no start-volume program and so no filter; the selector was not read from the selector map.

READ server `crates/server/src/net/players/events.rs` `event_area`: a start volume entered while
racing creates the area's external-set filter and its linked filters and no start-area logic,
and the leave deletes them (test `neighboring_filters_follow_owned_crossings_without_disturbing_the_race`).
READ installed start-volume programs (RAN `avail2.py`): none of the twelve start volumes of these
three scenes has a REP range in its program (they turn on story missions and the prestige mode),
so the account's level does not decide their subscription. READ the comparison's selector map
(`scene-selectors.json`, built from the installed scenes): the four reported selectors are each a
`VolumeParticipantSetFilterEntityData eventlogic(set)#81`, the class of an event's start volume,
in district05_drifttrains2 (134 and 47), district05_circuitraces_patch03 (6) and district05_touge
(71). Which event's volume each one is was not mapped (selector to serializer); INFERRED from the
nearest volume serializers (138, 49, 7, 73): the ordinary drifttrain_018, drifttrain_015,
circuitrace_019 and touge_010.

RAN `extract.py` on our decode: the case's client sends no start-volume report between the
countdown and the finish (its `:mro` race replays the 21 checkpoint crossings and three patrol
requests only). So the missing creations are first the replayed client's missing reports. Open
behind that: whether the server holds an area for each of the four start volumes (the drift train
family is not prepared as an owned event). Nothing is built, in round 33 either (the recorded
reports as the case's input, decision d15 of that round, were not added); the class stays failing.

## 6. The last bits of a call's argument are byte alignment, not a field (not built)

READ `crates/world/src/game_mode.rs` (`Call::encode`): a call's payload is the 9-bit selector,
the 10-bit serial, the 32-bit method and the arguments, aligned to a byte; the envelope carries
the payload's length in bytes. The header is 51 bits, so a call without arguments has 5 alignment
bits (the decode's `a5`), a 32-bit word leaves 5 (`a37`), and a message call (TRACED earlier,
readers `0x14445a8b0` and `0x14445a7d0`, READ the same file: asset reference 2 + 11 + 12 bits,
8-bit attachment length, 1-bit flag, 34 bits) leaves 3.

OBSERVED, RAN `tails.py` over the whole mro-easy decode and our case's: the result row's
MessageManager `#10` `s106 m2 a37` has the same 34 field bits on both sides
(`10000000000010010111011010000000`, length bit 0, flag 0); the official three alignment bits are
`100`, ours `000`. Every official message-manager call of the capture has `100` there (67 of 67:
`s106 m0` 37, `s106 m2` 18, `s107 m0` 11, `s107 m2` 1); ours has `000` (27 of 27). The official
5-bit remainders of calls without arguments are `00000` in 44,291 calls and non-zero in 705:
`11111` on 577 method 1 calls (567 of them with a participant reference), on 69 method 0 calls,
on one method 2 call and on the one `s0 m7` of point 2; fourteen other values on the remaining
57. The same call has different remainders
in one row (`s57 m1` at 511.449: `11111` for the driver, `00000` for the AI racer).

So one thing explains the three open values (this row's `00100`, and the objective completion
calls' `01101` and `00100` in `style-01-after-the-diner-video.md` and
`outlaw-fines-objective-after-the-intro.md`): they are the bits the official host leaves in the
last byte after the fields, and the installed content gives no value for them. INFERRED: the
client does not read them (the traced message readers end at the flag; a handler without
arguments reads nothing); the readers of the other calls were not traced in this round. Nothing is
sent differently. What would settle it: a client trace of the envelope reader showing the payload
is consumed by fields only, then a decision that the comparison compares field bits.

## 7. The result row of a sprint and of a drift trial deletes its results logics (not built)

OBSERVED, official E1026: the `s0 m1` rows of the four completed sprints (modes 649 at 269.798,
2115 at 564.895, 3349 at 809.698, 4301 at 1041.996) delete the results set logic, the
`raceeventoutrologic` and the awards logic with the outro's goals (2115's row printed whole:
2935 `addsetparticipantnoevent` and 2936 `raceeventoutrologic` among the deletions), and the mode
goes 0.196 to 0.198 s later; mro-easy drift trial 2718 does the same at 2126.467. None creates a
third set logic. Ours keeps a sprint's and a drift trial's results logics to the departure
(`finish::result_set` is the time trial's only). Not built in round 33: the change moves the
wire of every sprint and drift case (31 story cases hold sprint_race_007), which could not be
rerun inside the round; the sprint test asserts only that no third set logic is created.
