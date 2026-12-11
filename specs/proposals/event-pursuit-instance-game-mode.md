# An event's pursuit instance game mode

Proposed for the owner's approval as a new feature file (`specs/police/event-instance-game-mode.feature`).
No APPROVED or DRAFT scenario states this object; the DRAFT `specs/police/pursuit-inside-events.feature`
names the instance only as content. Until a decision is made no test cites a scenario for it. Built by
round 33, lane inst (server modules `nfs_content::events::instance_mode`,
`event_logic::instance_mode`, `net::players::events::instance_mode`; tests
`net::players::events::tests::installed::pursuit_instance_mode`).

Labels: TRACED (client image address), OBSERVED (capture, world seconds), READ (file or asset and
node), RAN (script and output), INFERRED, CONSTRUCTED.

## Evidence

READ, installed content. An event scene's `gameplay/gamemodes/instancegamemodelauncher` prefab
reference links its InstanceGameModeManager (field 363429567) to a start area (field `0x192280e2`).
Its `SimpleGameModeLauncherEntityData` (prefab object 6) launches
`gameplay/gamemodes/instancegamemode`. That blueprint (dump
`cache/scratch/post-prologue/police/ebx/gameplay_gamemodes_instancegamemode.graph.txt`): the root's
link 408034029 names `BlockIfInExternalGameModeState` #5 (the entry state); `ParticipantTransition`
#16 leads from #5 to `BlockIfInPursuitGameModeState` #6, #17 from #6 to `GameModeState` #4 (root
link 2071658434, the end state); `TrafficManager` #18 feeds `ParticipantState` #3; the cops prefab
`gameplay/cops/copsinstanceprefab` holds the mode's own CopDispatchManager and a
`SimpleGameModeState`; `ParticipantInstanceAssignment` #14 (InstanceCreationMode_Private) is linked
to #3, #5, #6 and the cops prefab.

TRACED, client image (listings in `cache/scratch/post-prologue/r33/inst/trace/`, summary
`TRACE.md` beside it). The client classes of the two block states (vtables 0x14221a278 and
0x14221a3d0) add nothing to the plain participant list state: their own slots are the type, the
creator (0x14444d300, 0x14444d340) and the destructor (0x14444cac0, base 0x144048190). The
blocking is host logic: `ServerBlockIfInExternalGameModeStateEntity`'s update 0x14466ac50 walks
the state's participants (0x14465df50) and releases one (0x14402c800) when the linked external
game mode does not hold it (0x144060220); `ServerBlockIfInPursuitGameModeStateEntity`'s update
0x14466ad30 (walk 0x14465de10) releases one the pursuit manager does not list as pursued
(0x14462d720, a find in the manager's vector `+0x218`). Root method 1 (leaving, 0x14404d1e0) and
method 7 (end event, 0x14404a170): READ vault appendix 16. TRACED again (round 33c, `d.sh`):
0x14404a170 passes the entity's event field `+0x650` to the generic event dispatcher 0x1440204b0
(a lookup in the entity's event map, an optional named callback, then 0x1440249a0 fires the
connections); method 1 (0x14404d1e0) does the same with `+0x3c8` through 0x144024940. Neither
reads a participant or an outcome: the client only raises the mode's end event. Which ends get it
is decided by the host (rows below). Not traced: the launcher's method 4 receiver for an instance
launcher, and what paces the two updates.

OBSERVED, mro-easy (decode `ref-mro-.../world.json`; RAN `scan2.py` and `rows.py`, outputs
`cache/scratch/post-prologue/r33/inst/scan/ref-mro.txt`, `mro-rows.txt`), time_trial_020_nar, the
racer is participant 377, the time trial mode 6766, the instance mode 6773:

| World s | Row |
| --- | --- |
| 2899.198 | 6766 created with its logics |
| 2899.277 | 6773 created, first record of the next host row: asset (68, 3399, 1), sub-ID 2, root value 1, bindings (186, 5), (186, 4), (186, 0), participants [377]; serializer 10 holds [377], serializers 2, 6 and 9 are empty; references (233, 10), (186, 47), (253, 4), (253, 5), (186, 118), (186, 117) |
| 2900.077 | `s3 m4` [253, 6773] on the instance launcher, then `s60 m4` [253, 6766] on the event's launcher, then the checkpoints' enables |
| 3041.280 | the result row, root `m1` on 6766 |
| 3041.323 | the client's root `m0` [6766, 377] |
| 3041.381 | `s10 m1` [6773, 377] (alignment bits 11111), `s2 m0` [6773, 377], `s0 m7` [6766] (11111) |
| 3041.482 | 6766 deleted |
| 3053.381 | the racer's pursuit ends (escape mode 7315: root `m1`); 7315 deleted 3053.580 |
| 3054.381 | `s6 m1` [6773, cop 7287], `s2 m1` [6773, 377], `s9 m0` [6773, 377], `s0 m1` [6773], `s0 m7` [6773], two `s14 m1` |
| 3054.426 | the client's root `m0` [6773, 377] |
| 3054.580 | 6773 deleted |

Between 2900.478 and 3054.381 the host also sends 25 `s14 m0` and 25 `s14 m1` [6773, AI
participant] (serializer 14, the mode's traffic list) and three `s6 m0` / three `s6 m1` [6773,
cop] (serializer 6, the cops prefab's state) for the event's three patrol cops.

OBSERVED, outlaw-medium-long (a capture listed in `gap-grounding/recordings/INVENTORY.md`; rows
`cache/scratch/post-prologue/police-r4-trace/cop-rows/redecode/outlaw-medium-long/rows.jsonl`, RAN
the round 33 review's `r33/review-inst/oml2.py`, output `oml2.txt`; P is participant 291). Five
more `instancegamemode` objects with arguments, the events named by the capture's telemetry
(INVENTORY): drifttrial_007_nar twice (quit by phone, then won), sprint_race_004_nar, and
touge_002_nar twice (quit, then won). A pursuit of P was live at each event's end.

| Event mode / instance mode | Created | Event mode's end row (root `m1`) | Client's leave | Instance end |
| --- | --- | --- | --- | --- |
| drift trial 619 / 626, quit | 114.286, both in one row, 626 first | 181.387: `s0 m3` [619, P], `s0 m1`, `s10 m1` [626, P] (11111), `s2 m0` [626, P], `s0 m7` [619] (11111) | 181.402 | 229.290 `s2 m1`, `s9 m0`; 229.389 `s0 m1`, `s0 m7`; client 229.406; deleted 229.587 |
| drift trial 2210 / 2217, won | 2217 at 390.093, 2210 one host row later (390.191) | 473.497: `s0 m1`, `s10 m1` (11111), `s2 m0`, `s0 m7` [2210] (11111), `s0 m4` | 473.538 | 490.892 `s2 m1`; 490.996 `s9 m0`, `s0 m1`, `s0 m7`; deleted 491.194 |
| race 2339 / 2347, won, rival 2335 | 1630.611, one row | 1793.309: `s0 m3` [2339, P], `s0 m1`, `s10 m1` (11111), `s2 m0`, `s0 m4`; no `m7` | 1793.336 | 1800.907 `s2 m1`; 1801.007 `s9 m0`, `s0 m3` [2347, P], `s0 m1`; no `m7`; deleted 1801.206 |
| touge 6030 / 6038, quit, rival 6025 | 2105.430, one row | 2261.915 the rival leaves both modes (`s0 m3` [6030, 6025]; on 6038 `s10 m1`, `s2 m0`, `s2 m1`, `s9 m0`, `s0 m3`); 2262.115: `s0 m1`, `s10 m1` [6038, P] (11111), `s2 m0`, `s0 m7` [6030] (11111), `s0 m4` | 2262.134 | 2325.412 `s2 m1`, `s9 m0`, `s0 m1`, `s0 m7`; deleted 2325.612 |
| touge 7767 / 7777, won, rival 7763 | 2406.433, one row | 2587.420: `s0 m1`, `s10 m1` (11111), `s2 m0`, `s0 m4`; no `m7`; the rival leaves 7777 only at 2608.320 | 2587.467 | 2631.021 `s2 m1`; 2631.120 `s9 m0`, `s0 m3` [7777, P], `s0 m1`, `s0 m7`; deleted 2631.320 |

The race and touges also give their rival root `m2` and `s10 m0` on the instance mode in the
race's start row (1632.205, 2107.911, 2407.613 / 2407.712). The client sends `s5 m0` [mode, x, y]
to the instance mode's CopDispatchManager during the pursuits (225.206, 445.135, 1750.102,
2174.206, 2201.167 and later); the official answer is unknown, ours drops the call as unsupported.

OBSERVED, the other instance modes of the decodes at hand (RAN `scan2.py` on mro-easy, E1026,
career, E994 run 02, manu-easy, spike-circuit and E1285): no second `instancegamemode` in those
seven; two `nocopsinstancegamemode` objects (another blueprint, 12 serializers there):

| Capture | Mode | Created | Launcher calls | End |
| --- | --- | --- | --- | --- |
| spike-circuit | 1206 beside circuit mode 1198 | 373.528, the event mode's own row, ahead of it | 374.528: `s95 m4` [226, 1206] then `s19 m4` [226, 1198] | 1198 deleted 542.229; 542.826 `s6 m1` [1206, racer] (11111), `s9 m0`, `s9 m1` (11111); 542.929 `s5 m0`, `s0 m1`; client `m0` 542.957; deleted 543.129 |
| manu-easy | 2652 beside drift contest mode 2643 | 518.747, the event mode's own row, ahead of it | 519.484: `s122 m4` [222, 2652] then `s151 m4` [222, 2643] | 2643 deleted 666.488; 667.186 `s6 m1` (11111), `s9 m0`, `s9 m1` (11111), `s5 m0`, `s0 m1`; client `m0` 667.213; deleted 667.386 |

Both also get root `m2` and `s6 m0` [mode, AI racer] for each AI racer of the event 0.4 to 0.6 s
after the launcher calls (1 racer, 4 racers). READ `cache/scratch/post-prologue/r32/ttinst/GROUNDING.md`
section 3: an earlier timeline of outlaw-medium-long shows an `instancegamemode` beside a race mode
with `s0 m2` and `s10 m0` in the race's start row (arguments not in that timeline).

## The three rules, from all six cops-kind samples (round 33c)

Correction: round 33's first version of this proposal said that no second `instancegamemode` and no
cops-kind sample with arguments had been decoded. That was false: outlaw-medium-long (above) holds
five. The three rules below are re-derived from all six (mro-easy 1, outlaw-medium-long 5);
decision d14 needs a rule to hold in at least three occurrences across at least two captures.

1. The creation row. Same row as the event mode 4 times (outlaw-medium-long 114.286, 1630.611,
   2105.430, 2406.433), one host row before it once (390.093 against 390.191), one host row after
   it once (mro-easy 2899.277 against 2899.198). No placement holds in two captures; the rule that
   fits all six (6 occurrences, 2 captures) is: in the event start's pass, within one host row of
   the event mode. Built: the next row, inside that rule; the exact row is not traced. The
   instance launcher's `m4` right before the event launcher's is in mro-easy (2900.077) and the
   no-cops samples; outlaw-medium-long's redecode rows were not read for it.
2. The release from the external state (`s10 m1`, `s2 m0` for the racer). In the event mode's end
   row (its root `m1`) 5 times (181.387, 473.497, 1793.309, 2262.115, 2587.420; the client's leave
   follows 0.015 to 0.047 s later), one host row after it once (mro-easy: root `m1` 3041.280,
   client's leave 3041.323, release 3041.381). Rule (6 occurrences, 2 captures): with the event
   mode's end, at most one host row later, never waiting for the client's leave; it agrees with the
   trace (the external state's update releases a participant once the linked mode no longer holds
   it). Built: in the root `m1` row. The earlier build (at the client's leave, 0.400 s after it)
   was wrong in all six samples. The 'never waiting for the client's leave' half rests on the
   five outlaw-medium-long rows (one capture): in mro-easy the release (3041.381) comes after the
   client's leave (3041.323), so that sample cannot tell the two apart.
3. The event root's `m7` in the release row. Present: mro-easy time trial 6766 (completed), drift
   trial 619 (quit), drift trial 2210 (won), touge 6030 (quit; its rival left the mode 0.200 s
   earlier). Absent: race 2339 (won) and touge 7767 (won), whose rival was still in the mode (2339's
   rival never leaves it; 7767's leaves 21 s later). So quit against completed is not the cause:
   619 quit and 2210 won both have it, 7767 won lacks it. Rule (6 of 6 in 2 captures; present 4
   times in 2 captures, absent 2 times): `m7` when the racer was the mode's last participant.
   Correction (round 35): the two halves do not carry the same weight. The 'present' branch has 4
   occurrences in 2 captures; the 'absent while a rival is still in the mode' branch has only 2
   occurrences (race 2339 at 1793.309, touge 7767 at 2587.420), both in one capture
   (outlaw-medium-long). That branch is below decision d14 (3 occurrences in 2 captures) and is
   INFERRED from those two rows, not d14-qualified. The
   client side (TRACED above) only raises the end event. Built: a completed end without an AI racer
   still racing, or an abandon (our abandon removes every rival at the choice, as 6030's rival
   left before the racer). A restart or a timed-out end with an instance mode is in no capture:
   no `m7` in the release row (a timed-out departure keeps its own `m7`, `event_left`).
   CONSTRUCTED (round 35): on a Restart the Exiting path releases the racer from the external
   state in the root `m1` row (`s10 m1`, `s2 m0`), without `m7`. No capture has a restart with an
   instance mode, so that release is this server's rule, not an official row. RAN (round 35):
   `an_abandon_with_rivals_sends_their_departures_before_the_end_event` abandons every installed
   sprint and touge with an instance mode and rivals and checks each rival's root `m3`
   (`rival_departure_calls`) before the end row's `m7`, the order of touge 6030 (rival `m3`
   2261.915, `m7` 2262.115).

Not settled by the six samples:

- The instance mode's own end row. Root `m7` on it in 5 of 6 (not race 2347, whose rival never
  left it), consistent with the same "last participant" rule; built: always, because our instance
  mode never holds the AI racers. Root `m3` [mode, P] in 2347 and 7777 but not 6038, 626, 2217 or
  6773: not built, no rule found. `s2 m1` and the rest split over two rows in 626, 2217, 2347 and
  7777; built in one row.
- When the racer leaves the pursuit state: 0.8 s after the pursuit mode's deletion (outlaw-medium-long
  0.795, 0.799, 0.801, 0.702 s per the round 33 review; mro-easy 0.801 s). Built as one constant.
- The no-cops samples release 0.6 and 0.7 s after the event mode's deletion; they are another
  blueprint and are not built.

## Proposed scenarios

```gherkin
Feature: An event's pursuit instance game mode

  Scenario: PUR-INST-001 an event with an instance launcher creates its instance game mode
    Given an event whose start area is linked by a gameplay/gamemodes/instancegamemodelauncher
    When a racer starts the event
    Then the host creates a gameplay/gamemodes/instancegamemode within one host frame of the event's game mode
    And its root holds the event mode's three Gameplay bindings and the racer
    And the racer is in its BlockIfInExternalGameModeState and its other lists are empty
    And an event whose start area has no such launcher gets no instance game mode

  Scenario: PUR-INST-002 the instance launcher learns its game mode before the event launcher
    Given an event with an instance game mode
    When the host sends the event launcher's game-mode call
    Then the instance launcher's method 4 with the scene and the instance game mode precedes it in the same frame

  Scenario: PUR-INST-003 the racer leaves the external block state when the event's mode ends
    Given a racer in an event with an instance game mode
    When the event's game mode ends for the racer (its root method 1)
    Then in that frame, or the next one, the host removes the racer from the BlockIfInExternalGameModeState
    And adds it to the BlockIfInPursuitGameModeState
    And it does not wait for the client's leave of the event's game mode

  Scenario: PUR-INST-006 the event's root ends the event when the racer was its last participant
    Given a racer released from an instance game mode's BlockIfInExternalGameModeState at its event's end
    When no other participant is left in the event's game mode
    Then the event's root gets method 7 in the release's frame, before the event mode's deletion
    And when a rival is still racing in the event's game mode the root gets no method 7 there

  Scenario: PUR-INST-004 the racer stays in the pursuit block state while it is pursued
    Given a racer in the instance game mode's BlockIfInPursuitGameModeState
    When no pursuit of the racer is live any more
    Then the host removes the racer from the BlockIfInPursuitGameModeState
    And adds it to the mode's end state
    And sends root method 1 and root method 7 on the instance game mode

  Scenario: PUR-INST-005 the client's leave deletes the ended instance game mode
    Given an instance game mode whose root sent method 1
    When the client sends root method 0 with the racer
    Then the host deletes the instance game mode
```

Proposed scenarios for the racer's release (Not built, above; no test cites them until a decision
is made, the tests name the proposal):

```gherkin
  Scenario: PUR-REL-001 a racer whose event ends while pursued is released at the pursuit's end
    Given a racer is pursued when its event's result is reported (a finish, or a quit at the choice)
    When the pursuit's end deletes the racer's illegalactivityplb
    Then in that same host frame the host creates the racer's participantincooldownlogic
    And deletes the participantingamemodelogic created with the event
    And none of the three happens earlier, and the release is never after the escape mode's root method 1
    And the event's game mode itself is still deleted on the client's leave

  Scenario: PUR-REL-002 a racer whose event ends with no pursuit live is released at the result
    Given no pursuit of the racer is live when its event's result is reported
    Then the host creates the racer's participantincooldownlogic and deletes its participantingamemodelogic in that frame
    And the participantingamemodelogic is not kept until the game mode's deletion

  Scenario: PUR-REL-003 a pursuit that ends while the event runs does not release the racer
    Given a racer's pursuit ends while its event is still running
    Then the host deletes the illegalactivityplb
    And creates no participantincooldownlogic and keeps the participantingamemodelogic

  Scenario: PUR-REL-004 the result and the Speedwall do not wait for the pursuit
    Given a racer finishes an event while pursued
    Then the result, the result submission and the Speedwall progress go at the same times as in a finish with no pursuit
    And only the cooldown's creation and the presence logic's deletion wait for the pursuit's end
```

## Built

- Content: `Event::instance_mode` for every event whose start area is linked by an instance
  launcher that launches `gameplay/gamemodes/instancegamemode`: the launcher's scene serializer,
  the mode's layout with its six channel references bound through that launcher, and the three
  states' serializers. RAN test `every_family_resolves_its_instance_modes` on the installed
  catalog (11 December): 17 of 190 events of the sprint, circuit, time trial, drift trial, drift
  contest and touge families have one: sprint_race_004, 014, 016 and 024 (`_nar` and `_pres`),
  sprint_race_032_nar, circuitrace_008, time_trial_020, drifttrial_007 and touge_002 (`_nar` and
  `_pres`). sprint_race_032_nar's launcher links no patrols and no heat instance, so that event
  has the mode and no `pursuit_instance`.
- Three class rows of the participant-logic table (`crates/content/builds/nfs16-92aa6ff4b5f8d0f0.json`)
  for the cops prefab the mode holds: `CopDispatchManagerEntityData` `rpc`,
  `ParticipantSetRacerAdapterEntityData` and `RoadblockManagerEntityData` null. OBSERVED: the
  official creation of 6773 has 15 serializers, and serializer 5 is the prefab's CopDispatchManager
  (`Rpc`) while the prefab's racer adapter and roadblock manager have none (READ
  `cache/scratch/post-prologue/grounding/drag/serializers-instancegamemode-h3.txt` and
  `r32/ttinst/GROUNDING.md` 1.1). Without the rows the mode's blueprint has no profile and the
  whole event is refused ("unsupported event class RoadblockManagerEntityData"). The rows change
  no other installed input of the six families: the same test prepares all 190 events with none
  refused. `BUILDER_REVISION` 49 rebuilds cached content, which gains the field.
- PUR-INST-001 (the next frame), 002, 003 (in the root `m1` frame), 005 and 006 as written; 006's
  "no other participant" is our grid's racing rivals at a completed end, and every abandon. PUR-INST-004 with a server rule for its timing: the
  release goes 0.8 s after the last tick the racer's pursuit session was live (OBSERVED, one
  sample: 7315 deleted 3053.580, release 3054.381), and in the first event pass after the racer
  entered the state when it was never pursued there (CONSTRUCTED; the no-cops samples pass their
  second state in one row).

## Not built

- The traffic list (serializer 14: the cars of the instance's own TrafficManager; 25 `m0` and 25
  `m1` in mro-easy) and the cops list (serializer 6: three `m0`, three `m1`). The server has no
  instance TrafficManager: its traffic is the main world's, so no rule can say which cars the
  list holds. A client therefore sees an instance mode whose traffic and cops lists stay empty;
  what the client does with those lists (the private world instance of
  `ParticipantInstanceAssignment`) is not traced.
- The AI racers of an event with opponents: root `m2` and `s10 m0` [mode, racer] in the race's
  start row (outlaw-medium-long 1632.205, 2107.911, 2407.613), their release when they leave the
  race (2261.915, 2608.320: `s10 m1`, `s2 m0`, `s2 m1`, `s9 m0`, root `m3`, and `s9 m1` in 2608),
  and the instance end row's root `m3` and missing `m7` that follow from them. Which members the
  private world instance (`ParticipantInstanceAssignment`) separates on the client is not traced.
  No story case reaches the six races or touge_002.
- The host's update period (INFERRED above).
- `nocopsinstancegamemode` and `dragraceinstancegamemode` (other blueprints, other launchers).
- The 16 races, drift trials and touges get the time trial's creation, launcher call and states;
  outlaw-medium-long's five samples (drift trial, race, touge) agree with the three rules above;
  the AI racers' calls are missing (above).
- The alignment bits `11111` of the external state's `m1` and of the event root's `m7` (ours
  `00000`; READ proposal `time-trial-end-rows-against-the-official-runs.md`, point 6).
- A host deletion 2 s after the end calls when the client never leaves the mode is local policy,
  not an official row.
- The client's root `m0` on the instance mode in the story cases: the replay client answers only the
  modes it knows, so in won-time-trial-020-nar (RAN on this branch, 11 December) the mode is deleted
  by that fallback 2.000 s after its end row (official: the client's leave 0.045 s and the deletion
  0.199 s after it). Decision d15's recorded input (the replay client sends the recorded call) is not
  built.
- The racer's release while pursued (cooldown, presence and illegal-activity logic). OBSERVED, two
  recordings, seven rows: when an event ends with a pursuit of the racer still live, one host row
  creates the racer's `participantincooldownlogic` and deletes both its event-start
  `participantingamemodelogic` and the pursuit's `illegalactivityplb`. mro-easy row 158855
  (3053.381: creates 7434, deletes 6767 and 7309, time trial 020 won); outlaw-medium-long racer 291
  rows 11200 (228.389, drift trial quit), 25508 (489.897, drift trial won), 43117 (802.299, drift
  trial 4232 won), 100311 (1799.506, race won), 130656 (2324.410, touge quit), 147551 (2629.922,
  touge won). Drift trial 4232 has no instance game mode, so the instance mode does not hold the
  presence. The release row is never after the escape mode's root `m1`: the same row 4 times,
  402 ms (100311), 197 ms (43117) and 98 ms (147551) earlier 3 times. That call is therefore not
  the trigger, and what the host waits on is not traced. The event's result row (root `m1`) is
  6.2-62.3 s and the Speedwall submit (2053/8) 19.3-48.3 s before the release; the Speedwall
  progress (registry 93) stays in the result row (mro-easy 3041.280). Controls: 24 finishes with
  no pursuit live delete the presence and create the cooldown at or up to 498 ms before the
  result's root `m1`, in one row 22 times and with the cooldown one host row later 2 times
  (mro-easy 1805.360/.460, 2126.467/.568), never earlier; 11 pursuits that end while the event
  runs delete only their `illegalactivityplb`, create no cooldown and keep the presence. A bust
  inside an event (mro-easy row 31583) is another path. Before this change ours
  (won-time-trial-020-nar, account case, peers review runs-a) split the three: cooldown 227.550
  at the outro's end, presence 228.400 with the mode at the client's leave, plb 239.550 at the
  pursuit's end row; a quit released at the choice. Proposed scenarios PUR-REL-001 to 004 below;
  regression design in the research workspace `cache/scratch/post-prologue/r37/release/DESIGN.md`.
  BUILT on lane release (round 37c), pending a decision on the scenarios: for a finish (the
  outro's end) or a Leave choice of a non-drag event while the racer's pursuit is live, the
  cooldown and the presence wait, and our pursuit end row that deletes the plb also creates the
  cooldown and deletes the presence, in one host frame (the "same row" form, 4 of 7 official rows;
  the 98-402 ms early form has no traced trigger and is not built). Measured on the account case
  after the change: row 13278 at 239.550 creates cooldown 548 and deletes presence 327 and plb 491;
  the escape mode is deleted at 239.800 as before. A first build released from a second event pass
  as its own section and the plb went one host frame later (239.600), which is why the world-loop
  test checks that the three changes share one queued frame. The Speedwall progress is now handed over
  with the outro end's section itself, not found by the cooldown, so it stays at the outro's end.
  CONSTRUCTED, local policy: a held release whose pursuit ends without that end row (the lane
  disabled, the mode deleted first) goes in the next full event pass; a failed event state or a
  departure from free roam deletes the held presence. Not built: pursued drag finishes (no
  official sample; drags keep their frame), a Restart or a time-out while pursued (no sample), a
  bust inside an event (its own path, unchanged).
- The presence's place in a finish with no pursuit live (proposed separately, not built). The 24
  controls above delete the presence with the cooldown at the result, never with the game mode;
  ours deletes it at the client's leave with the mode (won-drift-trial-023-nar: cooldown 210.050,
  presence 210.550), except for drags, which already delete it at the outro's end. Moving it to the
  outro-end frame changes every non-drag finish and the tests `a_win_runs_the_official_order_and_pays_once`
  and the departures' leave sets, so it waits for its own decision (PUR-REL-002 below).
- RESTATED (round 33c): the tests expected the release and the event root's `m7` in the client
  leave's frame (round 33). The official rows put them in the root `m1` row (outlaw-medium-long
  181.387, 473.497, 1793.309, 2262.115, 2587.420) or one host row after it, before the deletion
  (mro-easy 3041.381). The test now expects them in the root `m1` frame, and the instance mode's
  end calls (never pursued) one pass earlier, in the leave's pass. CONSTRUCTED (round 35): that
  timing of the never-pursued racer's end calls (pursuit `m1`, end `m0`, root `m1`, root `m7`) is
  a consequence of this server's rule, not an official row: all six official samples were
  pursued, so no capture shows when an unpursued racer's end calls go.
