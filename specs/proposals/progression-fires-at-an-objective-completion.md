# The fires on the main progression root at an objective's completion

Proposed for the owner's approval as a new rule; no APPROVED or DRAFT scenario states it, so no
test cites a scenario for it. Built in round 33 (lane prog): `nfs_content::logic_events`
(`completion.rs`, `AssetIndex::progression_completion_fires`), attached at the server's start
(`cli.rs`, `progression::Content::with_completion_fires`) and sent with a committed completion's
calls (`net/players/prologue/story.rs`, `progression_call_lists`). Tests:
`net::players::events::tests::installed::completion_fires`.

Labels: TRACED (address), OBSERVED (capture, world time in seconds), READ (file, or asset and
node), RAN (script and output), INFERRED, CONSTRUCTED. Scratch of the round:
`cache/scratch/post-prologue/r33/prog/` (`TRACE.md`, `validate.py`, `validate.out`,
`probe-completion-fires.log`, `progscan-*.tsv`).

## What a fire names

- TRACED 0x1439148a0 and 0x14512ef50 (the client's parser of `NetworkLogicFireEventMessageBase`,
  registry index 86): the body is a 32-bit count and that many 32-bit event numbers, followed by
  one object reference (0x143a791a0). TRACED 0x1439781b0 to 0x1439783b1 (the builder in the same
  image): one message carries the event numbers of one target object. NOT TRACED: the builder's
  callers and the client's handler after the parse.
- READ `crates/content/src/logic_events.rs` (`extract`): the reference's index is the one-based
  occurrence of a registered event bus in the composition order of the ghost's root blueprint, and
  an event number is the zero-based row of that bus's `EventConnections` table. So "entity 107" of
  `gameplay/progression/progression` is the chapter `missionchapters/crew01` and "entity 141" is
  `missionchapters/outlaw02`; neither is a role index nor a Bool ordinal.

## The rule

READ, installed mission chapters (for example `missionchapters/crew01`): a
`RaceObjectiveEntityData` is completed by one server event row `source.event -> objective.Complete`
(crew01: reporter #59's reported event completes #63 `Obj01 Drift trial`). The chapter's bus has
networked rows (delivery client, or client and server) that belong to that completion:

1. the rows of the same source event (crew01 row 24: reporter #59 reported to the chapter
   interface #48, event 694773675; a score filter's pass, an event gate's output or a result
   prefab's output in other chapters);
2. for a video mission prefab (`fmvmission`), its row to a `TelemetryHookEntityData` (crew01 row
   20, prefab #5);
3. the Hide row (event 2089152613 to a `PropertyDebugEntityData`) of the
   `objectivedebugprintcontroller` prefab that the objective's `IsActive` drives, directly or
   through the objective's `syncedand` gate (crew01 row 0: controller #7, driven by gate #1,
   which reads #63's `IsActive`).

When an objective of the main progression completes, the host sends each of those rows as a
single-event fire on the participant's main progression root, in the order: telemetry row, Hide
row, same-event rows. An objective with more than one completing source, or with none of these
rows (every Delay), sends none.

The telemetry row goes once per video mission, as the player variant of the message carrying the
participant's player index; the Hide and same-event rows carry none. OBSERVED, every telemetry-row
fire in the official decodes (5 of 5, three captures, one fire each; review scan
`r33/review-prog/scan/*.tsv`): mro-easy 681.749 `Fire [29] player Some(3)` then `[11] None` on
bus 2, 1887.963 `[20] Some(3)` then `[9] None` on bus 107; manu-easy 122.981 `[38] Some(7)`,
458.784 `[31] Some(7)`; spike-circuit 603.728 `[96] Some(5)`. RAN (`r33/prog-fix/pl.py`, the
Player records of each decode): the recording account (persona 1010416473853) has runtime index 3
in mro-easy, 7 in manu-easy and 5 in spike-circuit, so the value is that participant's player
index. TRACED (lane `TRACE.md` section 2): the builder 0x143978160 makes the plain class (vtable
0x14201b778) without a source object, and a player variant (0x14201b818, 0x14201b7c8; a 32-bit
value at +0x50 / +0x54 from the source) with one.

This server already sends that row: the narrative fires the mission's `OnSkipVideo` rows
(`nfs_content::narrative::Mission::skip_rows`, the same row) with the participant's player index
at the client's VideoSkipped, which the client sends together with its VideoFinished, the event
that completes the objective (`crates/server/src/narrative.rs`, step 5). So a completion's own
fires leave the telemetry row out (`CompletionFire::telemetry`, `story.rs` `completion_fires`).
RAN, round 33c: with the row in the completion's fires as well, won-crew-01-fmv sent `[20] player
Some(3)` twice (91.000 from the narrative, 91.050 with the Hide `[9]` and the calls); the round 33
build sent the second one as `player None`, a second message of the wrong variant, in every video
mission's completion (won-crew-01-fmv, won-style-fmv01-skip and -watch, won-speed-01-fmv01,
won-outlaw-02-fmv02, won-build01-fmv-chapter). Officially the one telemetry fire and the Hide share
a row (1887.963) 0.2 s before the calls (1888.163); ours sends the telemetry fire one row before
the Hide and the calls (row placement: see below). Tests:
`only_a_video_missions_telemetry_row_carries_the_player` (every marked row is the completing
mission's `skip_rows` row) and the `CREW02_FMV` case of
`a_committed_completion_is_announced_with_its_fires_on_the_main_root` (the Hide alone).

INFERRED from the order: the host walks the completing event's connections depth first (a
reporter's `Complete` row stands before its interface row, so the Hide that the completion causes
comes first; a video prefab fires its telemetry output before its completing output). The order
is OBSERVED, not traced.

## Evidence: every completion call in four captures

RAN `validate.py` on `progscan.py`'s output of mro-easy, manu-easy, E1026 and career (decodes of
the chain trial 3f39bf73-56722cea and chain-08328954-ebabd6fc) against the installed table
(`probe-completion-fires.log`, 127 objectives with rows). Every `sN m2` call on the main
progression root after the session's start, 49 in all:

- 19 completions with installed rows: the official fires on that bus within 2.5 s are exactly the
  installed rows in the installed order, 19 of 19. mro-easy: 257.250 `Obj05 Touge` bus 2 [4], [34];
  477.848 `Obj01 Drift trial` bus 107 [0], [24]; 681.947 `StyleFMV02` bus 2 [29], [11]; 801.651
  `Obj02 Time trial` bus 107 [2], [25]; 1805.559 `Obj05 Touge` bus 107 [4], [26]; 1888.163
  `Crew02FMV` bus 107 [20], [9]; 2126.467 `Obj01` bus 18 [4], [17]; 2358.069 `Obj 1` bus 112 [5],
  [24]; 2640.569 `Rep Lull Delay` bus 112 [13]; 2760.577 `Obj01 2 Roadblocks escape` bus 141 [4],
  [38]; 3041.280 `EVENT: Obj02 Time trial` bus 141 [6], [39]. manu-easy: 122.981 `StyleFMV01` bus 2
  [38], [14]; 458.784 `OutlawFMV01` bus 137 [31], [9]; 666.287 `Obj01 Drift Contest` bus 2 [0],
  [37]; 860.487 `Obj02 Drift Trial` bus 2 [2], [31]. E1026: 269.798 `Obj01 Sprint race` bus 63 [0],
  [51]; 476.894 `1000 fines` bus 137 [0]; 809.698 `Obj02 Drag race` bus 63 [2], [46]; 1677.601
  `Obj04 Drift Contest` bus 63 [4], [48].
- 29 completions without installed rows (Delays, gates such as `FMVGate`, `TravisIntro`,
  `ThreadStartDelay`, and one objective without a name): no fire within 0.3 s, 29 of 29.
  `validate.py` searches 0.3 s around these and 2.5 s around the completions with rows; the
  round 33 review's own scans of eight decodes found no fire outside those windows that a
  completion without rows would explain.
- 1 different: manu-easy 1045.390 `Rep lull` (s12 m2) has the fire bus 8 [7] in its row. Bus 8 is
  the `missionprefabs/repmintimelull` prefab's own bus (row 7: `EventAndGateEntityData` #7 to
  `CompareBoolEntityData` #3), not the chapter's. See "Not built".

The row of the fires against the completion call's row varies: the same row (4: mro-easy
2640.569, manu-easy 122.981 and 458.784 and 1045.390), one row before (-0.101 s at 477.848, -0.2 s
at 681.947, 1805.559 and 1888.163), one row after (+0.1 s at 476.894, 2760.577, 3041.280), about
1 s after (257.250, 2126.467, 2358.069, and 269.798, 809.698, 1677.601 in E1026), +1.2 s, +1.5 s
and +2.0 s (666.287, 860.487, 801.651, the last behind 1 s of map calls). No client call stands
between. INFERRED: the fire is a message beside the row's calls and leaves when the host's
message path has room; the completion's own tick is the same. This server sends the fires after
the completion calls: in their frame for a completion outside an event, and for an event's result
behind the Ending pass's last call (the root's release and the in-event flags,
`events::State::hold_completion_fires`), which gives the official time trial placement (fires one
row after the result row) and not the drift trial's (one row before).

## Not built

- The fire inside a `repmintimelull` prefab's own bus (row 7) near a completion: manu-easy
  1045.390 bus 8 [7] in the row of `Rep lull` (s12 m2); mro-easy 2640.569 bus 118 [7] beside
  `Rep Lull Delay`'s bus 112 [13]; spike-circuit 1783.840 bus 17 [7] beside bus 9 [26], one row
  before s24 m2 (1784.039; found by the round 33 review, not in `validate.out`); career 891.523
  bus 8 [7] with no completion call within 30 s. Four samples, three at a completion in three
  captures; the prefab's inner rows are not read by `completion.rs` (it reads the chapter's bus
  only). Not built in round 33c: the rule for the fourth (career) sample is not known.
- Fires that no completion call explains: `validate.out` lists 13 such lines in the four
  captures (lines 24 to 62); three of them are the prefab-bus [7] fires above (mro-easy 2640.569,
  manu-easy 1045.390, career 891.523) and the other ten are: mro-easy 1335.853 bus 107 [27] (score filter #71's pass to the chapter interface event
  2909195786, the touge finished fifth) and E1026 1240.689 bus 63 [47]: a result that did not
  complete its objective; bus 2 [16] (mro-easy 622.845 and 3221.180, E1026 1954.096, career
  290.127 and 1119.627; the last two are the intro progression's return row this server already
  sends); career 137.226 bus 3 [7], 257.219 bus 3 [11], 1247.925 bus 11 [0].
- A gate that turns false while its objective stays active (its other input) would hide the
  controller too; no official row shows it and it is not built.
- The client's handling of the chapter interface event 694773675 is not traced.
- Fixed in round 33c (it was a difference the round 33 build added; story case
  won-time-trial-020-nar, lane head 84f6f3fe): the time trial's result row sent the mode's `s0 m1`
  one row late (227.850; the creation, the deletions and the 11 calls before it at 227.800),
  because the fires stood before `s0 m1` in the queue and the session drops the last queued call
  while a frame is over its bit bound (`crates/world/src/session.rs`, replication send).
  Officially `s0 m1` closes the result row (mro-easy 3041.280, 801.651) and the fires follow one
  row later (3041.381). An event result's fires are now held from the story commit to the Ending
  pass that releases the root and leave after its last call (test
  `a_held_result_fire_leaves_after_the_ending_passs_last_call`; story case rerun in round 33c).
- The fires of a race left before its Ending pass releases the root (a leave or disconnect
  between the result's commit and that pass) are dropped with the race. No official row shows
  that case.
