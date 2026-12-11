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
- 29 completions without installed rows (Delays and gates): no fire within 0.3 s, 29 of 29.
- 1 different: manu-easy 1045.390 `Rep lull` (s12 m2) has the fire bus 8 [7] in its row. Bus 8 is
  the `missionprefabs/repmintimelull` prefab's own bus (row 7: `EventAndGateEntityData` #7 to
  `CompareBoolEntityData` #3), not the chapter's. See "Not built".

The row of the fires against the completion call's row varies: the same row (4: mro-easy
2640.569, manu-easy 122.981 and 458.784 and 1045.390), one row before (-0.101 s at 477.848, -0.2 s
at 681.947, 1805.559 and 1888.163), one row after (+0.1 s at 476.894, 2760.577, 3041.280), about
1 s after (257.250, 2126.467, 2358.069, and 269.798, 809.698, 1677.601 in E1026), +1.2 s, +1.5 s
and +2.0 s (666.287, 860.487, 801.651, the last behind 1 s of map calls). No client call stands
between. INFERRED: the fire is a message beside the row's calls and leaves when the host's
message path has room; the completion's own tick is the same. This server sends the fires in the
frame of the completion calls, after them (the official same-row placement).

## Not built

- The fire inside a `repmintimelull` prefab's own bus at a `Rep lull` completion: manu-easy
  1045.390 bus 8 [7], mro-easy 2640.569 bus 118 [7] beside `Rep Lull Delay`'s bus 112 [13]; career
  891.523 has bus 8 [7] with no completion call within 30 s. Three samples that do not share one
  rule; the prefab's inner rows are not read by `completion.rs` (it reads the chapter's bus only).
- Fires that no completion call explains (13 in the four captures, listed in `validate.out`):
  mro-easy 1335.853 bus 107 [27] (score filter #71's pass to the chapter interface event
  2909195786, the touge finished fifth) and E1026 1240.689 bus 63 [47]: a result that did not
  complete its objective; bus 2 [16] (mro-easy 622.845 and 3221.180, E1026 1954.096, career
  290.127 and 1119.627; the last two are the intro progression's return row this server already
  sends); career 137.226 bus 3 [7], 257.219 bus 3 [11], 1247.925 bus 11 [0].
- A gate that turns false while its objective stays active (its other input) would hide the
  controller too; no official row shows it and it is not built.
- The client's handling of the chapter interface event 694773675 is not traced.
- Known difference this rule adds (story case won-time-trial-020-nar, lane head 84f6f3fe): the
  time trial's result row now sends the mode's `s0 m1` one row late (227.850; the creation, the
  deletions and the 11 calls before it are at 227.800). With the fires removed alone the same row
  holds `s0 m1`. The session lets queued calls ride a section's frame and drops the last one while
  the frame is over its bit bound (`crates/world/src/session.rs`, replication send); the fires
  stand before `s0 m1` in the queue. Officially `s0 m1` closes the result row (mro-easy 3041.280,
  801.651) and the fires follow one row later (3041.381). Not built: the fires queued behind the
  result step's last call.
