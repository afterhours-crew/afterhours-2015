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
method 7 (end event, 0x14404a170): READ vault appendix 16, not opened again. Not traced: the
launcher's method 4 receiver for an instance launcher, and what paces the two updates.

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

OBSERVED, the other instance modes of the decodes at hand (RAN `scan2.py` on mro-easy, E1026,
career, E994 run 02, manu-easy, spike-circuit and E1285): no second `instancegamemode`; two
`nocopsinstancegamemode` objects (another blueprint, 12 serializers there):

| Capture | Mode | Created | Launcher calls | End |
| --- | --- | --- | --- | --- |
| spike-circuit | 1206 beside circuit mode 1198 | 373.528, the event mode's own row, ahead of it | 374.528: `s95 m4` [226, 1206] then `s19 m4` [226, 1198] | 1198 deleted 542.229; 542.826 `s6 m1` [1206, racer] (11111), `s9 m0`, `s9 m1` (11111); 542.929 `s5 m0`, `s0 m1`; client `m0` 542.957; deleted 543.129 |
| manu-easy | 2652 beside drift contest mode 2643 | 518.747, the event mode's own row, ahead of it | 519.484: `s122 m4` [222, 2652] then `s151 m4` [222, 2643] | 2643 deleted 666.488; 667.186 `s6 m1` (11111), `s9 m0`, `s9 m1` (11111), `s5 m0`, `s0 m1`; client `m0` 667.213; deleted 667.386 |

Both also get root `m2` and `s6 m0` [mode, AI racer] for each AI racer of the event 0.4 to 0.6 s
after the launcher calls (1 racer, 4 racers). READ `cache/scratch/post-prologue/r32/ttinst/GROUNDING.md`
section 3: an earlier timeline of outlaw-medium-long shows an `instancegamemode` beside a race mode
with `s0 m2` and `s10 m0` in the race's start row (arguments not in that timeline).

What the three samples agree on: the instance launcher's `m4` [scene, instance mode] goes right
before the event launcher's `m4` [scene, event mode] in one row (3 of 3); the racer leaves the
entry state after it left the event's mode; the mode ends with root `m1`, the client answers with
root `m0`, and the mode is deleted 0.154 to 0.2 s later (3 of 3).

What they do not agree on, and what this proposal does not settle:

- The creation row: the event mode's own row (2 no-cops samples and the outlaw-medium-long
  timeline) or the next row (mro-easy, the one cops-kind sample with rows). Built: the next row,
  as the one sample of this blueprint shows.
- When the racer leaves the entry state: 0.058 s after the client's leave of the event mode and
  before that mode's deletion (mro-easy), or 0.6 and 0.7 s after the event mode's deletion (the
  no-cops samples). mro-easy's two releases (3041.381 and 3054.381) are exactly 13.000 s apart.
  INFERRED: the host runs the two updates on a 1 s period, so a release comes 0 to 1 s after its
  condition. Built: at the client's leave (the mro-easy row); the period is not built.
- Root `m7` on the instance mode in its end row: mro-easy has it, the no-cops samples do not.
- Root `m7` on the EVENT mode in the row of the racer's release: mro-easy has it for the completed
  time trial; no other official completion has it while its mode lives (READ proposal
  `time-trial-end-rows-against-the-official-runs.md`, point 2). The racer was also pursued at that
  moment, so the sample cannot tell "an instance mode exists" from "a pursuit is live". Built: for
  a completed event with an instance mode.

## Proposed scenarios

```gherkin
Feature: An event's pursuit instance game mode

  Scenario: PUR-INST-001 an event with an instance launcher creates its instance game mode
    Given an event whose start area is linked by a gameplay/gamemodes/instancegamemodelauncher
    When a racer starts the event
    Then the host creates a gameplay/gamemodes/instancegamemode one frame after the event's game mode
    And its root holds the event mode's three Gameplay bindings and the racer
    And the racer is in its BlockIfInExternalGameModeState and its other lists are empty
    And an event whose start area has no such launcher gets no instance game mode

  Scenario: PUR-INST-002 the instance launcher learns its game mode before the event launcher
    Given an event with an instance game mode
    When the host sends the event launcher's game-mode call
    Then the instance launcher's method 4 with the scene and the instance game mode precedes it in the same frame

  Scenario: PUR-INST-003 the racer leaves the external block state when it leaves the event's mode
    Given a racer in an event with an instance game mode
    When the client leaves the event's game mode
    Then the host removes the racer from the BlockIfInExternalGameModeState
    And adds it to the BlockIfInPursuitGameModeState
    And a completed event's root gets method 7 in that frame, before the event mode's deletion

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
- PUR-INST-001, 002, 003 and 005 as written. PUR-INST-004 with a server rule for its timing: the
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
- The AI racers of an event with opponents (root `m2` and the entry state's `m0` per racer in the
  no-cops samples; arguments unread for the one cops-kind race).
- The 1 s period of the host's two updates (INFERRED above) and the creation in the event mode's
  own row for a race.
- `nocopsinstancegamemode` and `dragraceinstancegamemode` (other blueprints, other launchers).
- For the 16 races, drift trials and touges above only one official sample of this blueprint with
  arguments exists (mro-easy's time trial). They get the same creation, launcher call, states and
  end as the time trial; the AI racers' calls are missing (above).
- The alignment bits `11111` of the external state's `m1` and of the event root's `m7` (ours
  `00000`; READ proposal `time-trial-end-rows-against-the-official-runs.md`, point 6).
- A host deletion 2 s after the end calls when the client never leaves the mode is local policy,
  not an official row.
- The client's root `m0` on the instance mode in the story cases: the replay client answers only the
  modes it knows, so in won-time-trial-020-nar (RAN on this branch, 11 December) the mode is deleted
  by that fallback 2.000 s after its end row (official: the client's leave 0.045 s and the deletion
  0.199 s after it). Decision d15's recorded input (the replay client sends the recorded call) is not
  built.
- The cooldown's place against a live pursuit. OBSERVED (mro-easy): the racer's
  `participantincooldownlogic` is created in the row of the pursuit mode's end (3053.381) and
  deleted 10 s later, so the instance mode's end row (3054.381) lies inside the event's comparison
  window. Ours creates the cooldown at the event's end while the pursuit lives (won-time-trial-020-nar:
  pursuit mode deleted 239.700, cooldown deleted 237.250), so our end row (240.500, 0.800 s after the
  pursuit mode's deletion as officially 0.801 s) falls after the window. What makes the host wait for
  the pursuit is not traced; the instance mode's end calls do not depend on it.
- The release row comes 0.400 s after the client's leave of the event mode and the event mode's
  deletion 0.500 s after it (official 0.058 s and 0.159 s); that pacing is the existing departure
  path's and is not changed here.
