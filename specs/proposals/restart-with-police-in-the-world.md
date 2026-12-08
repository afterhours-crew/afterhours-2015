# A Restart with police cars in the world

Proposed for the owner's approval as one addition to the approved
`specs/events/restart.feature`, after `EVT-RST-001`. The approved file is unchanged.

Reason: `EVT-RST-001` says a Restart returns the player to the start of the race. Since the
traffic hosts police cars (server `11d4446e`, 4 December) that stopped being true whenever a
police car was in the world at the Restart, and no scenario named the case. The full story
regression of 8 December found it: `restart-007`, `won-restart-007`,
`won-restart-007-withhold-leave` and `won-restart-007-withhold-arrival`, all passing on
2 December, ended with the world host stopped right after the Restart teleport and the player
disconnected.

Cause: a Restart clears the world's other AI cars at the choice and sends their participants'
two Leaves (state Leave, reset-volume leave) after the teleport, when those participants are
already deleted, as the official host does (E994 run-02 rows 7203 and 7208). A removed police
car also takes a third call, its removal from the police list (Cops selector 12 method 1
`[Cops, cop]`, `PUR-DSP-GONE-006`). That call was held with the Leaves, reached the session
after the cop's participant was deleted, and was refused; a refused call stops the world host.
The server now sends the police-list removal before the cop's participant is deleted and before
the teleport (`net::players::events::restart::clear_world_ai`), and holds only the two Leaves.

## Proposed scenario

    # Evidence [TRACED, OBSERVED, INFERRED]: OBSERVED - ours: the four story cases above stop with
    #   `owned output rejected; world host stopped ... queue="RPC notification"
    #   error=Some(Replication(UnknownObject))` as the last server line, one line after `restart's
    #   world AI leaves queued after the teleport ... calls=32` (two calls more than two Leaves
    #   for each of the 15 cleared cars; 28 calls for 14 cars and no refusal on the build of 4
    #   December, which hosted no police). Official: a removed cop's police-list removal is sent
    #   in the frame that deletes its actor and goal, its participant alive, and its car is
    #   deleted one frame later (drag ep4 row 77792: the call `[252, 4046]` with the deletion of
    #   ghosts 4054, 6535 and 6536; row 77796: ghost 6059; the rows show ids only, 4054 as the
    #   actor and 6059 as the car rest on the older record in pursuits.rs and the 3 December
    #   Pursuit specification; PUR-DSP-GONE-006); every non-local vehicle
    #   is deleted within one host frame of a Restart choice (appendix 48 R7, 5 of 5 Restarts)
    #   and only the state Leave and the reset-volume leave name deleted participants after the
    #   teleport (E994 run-02 rows 7203, 7208).
    #   TRACED - the handler of the police-list removal reads neither the cop's car nor its
    #   actor; the trace covers that handler only. The call is ParticipantRemoved of the police
    #   list's state entity (handler 0x144014940, registered as method 1 at 0x1440152b0; the
    #   class and the listings are under "What the client does with the removal" below); it takes
    #   the participant out of the state's set and the state off the participant's own list, is
    #   skipped altogether for a null participant (0x144722689), and hands the state and the
    #   participant to every listener of the state (state+0x1b0, 0x1440149bf). NOT TRACED - those
    #   listeners; that the client as a whole takes the removal with the car gone therefore
    #   rests on the official rows, not on the trace.
    #   OBSERVED - the official host sends the removal after the car is deleted and with the
    #   participant not deleted before the call's row: E1026 participant 2560 (car 3473 deleted
    #   row 36305, removal `[222, 2560]` in row 41643 with the deletion of 2560 and its actor
    #   2561), E1026 1218 (car 1595 row 15235, removal and participant deletion row 15658),
    #   E1026 26 (actor 62 row 9979, car 984 row 9987, removal row 9993, participant deleted row
    #   10812), Manu 37 (actor 69 row 13933, car 1330 row 13939, removal `[198, 37]` row 13945,
    #   participant deleted row 15238). In E1026 3104 (rows 47515, 47900, 47910) and Manu 62
    #   (rows 16757, 16859, 16863) the participant is deleted before the call. TRACED: a null
    #   reference skips the handler. INFERRED: the deleted participant resolves to null, so
    #   those rows show a no-op (the resolver 0x143a92300 and the decoding of the reference into
    #   its slot are not traced). 172 of 431 removals carry a null
    #   reference.
    #   INFERRED - that a police car in the world at a Restart follows both rules; no official
    #   Restart with a police car in the world is decoded, so the frame of the police-list removal
    #   relative to the choice is not known.
    @EVT-RST-002
    Scenario: Restart works with police cars in the world
      Given a restartable road race is in progress
      And police cars that chase nobody are in the world
      When the player chooses Restart
      Then the police cars are removed with the world's other cars before the player is moved
      And each police car is taken off the police list before its participant is deleted
      And the player returns to the start of the same race
      And the player stays connected

## Evidence held with the change

- Failing runs: research workspace `cache/scratch/post-prologue/step3/regression/run/g1/restart-007`,
  `g2/won-restart-007`, `g4/won-restart-007-withhold-leave`, `g4/won-restart-007-withhold-arrival`
  (`server.log`, last two lines). Passing build of 4 December:
  `run/diag-merge-r4-061f55ca/won-restart-007/server.log` (`calls=28`, no refusal).
- Test: `net::players::events::tests::departures::restart_with_cops_in_the_world_is_accepted_by_the_session_through_the_teleport`
  drives the choice, the teleport and the Leaves through the world loop's queueing into a real
  session; it is cited under `EVT-RST-001` until this scenario is decided.

## What the client does with the removal (8 December, second pass)

At a Restart the server deletes the cop's car, actor and goals in the choice frame and sends the
police-list removal a few frames later, in one entry with the deletion of the cop's participant.
The question was whether the client needs the car when the removal arrives. The handler of the
call does not (TRACED below). The handler passes the participant on to the state's listeners,
which are NOT TRACED, so the trace alone does not answer the question for the client as a
whole. The answer rests on the official rows below: the official host sends the same call with
the car already deleted.

TRACED in the flat client image (virtual addresses; listings in the research workspace,
`cache/scratch/post-prologue/lane-rst/open/trace`):

- Cops selector 12 is the Cops sub-level's serializer 13 (the decoder's selectors are one less
  there): the cops instance prefab's `SimpleGameModeStateEntityData`
  (`gameplay/cops/copsinstanceprefab`, object 5; `AssetIndex::scene_bindings` on the installed
  game). The live state of every participant, STARTUP selector 1, is the same family
  (`ParticipantStateEntityData`, serializer 2).
- `ClientSimpleGameModeStateEntity` (type name 0x14214e160, class info 0x14300e970, vtable
  0x14214efa8 installed at 0x144045b55 after the base constructor 0x1440111e0) installs its own
  network interface table 0x14214ef20 at `+0x30` (0x144045b5f to 0x144045b66). The table of the
  base `ClientParticipantStateEntity` is 0x142145348 (installed by the base constructor at
  0x1440111f9 to 0x144011200 in the reviewer's reading; that listing was not opened for this
  correction). Slot 3 of both is the same init, 0x1440152b0 (at 0x14214ef38 and 0x142145360).
  That init registers the handlers of the host's two calls: `ParticipantAdded` 0x144014730 as
  method 0 (0x144015393) and `ParticipantRemoved` 0x144014940 as method 1 (0x1440153e6). The
  host side names them `ParticipantStateEntity::ParticipantAdded` and `::ParticipantRemoved`
  (0x14402881f, 0x144028834).
- The call's delegate (vtable 0x142202330, invoke 0x144722650) resolves the call's reference and
  does not call the handler when it resolves to null (0x144722689 to 0x14472268c).
- `ParticipantRemoved` 0x144014940: returns for a null participant; erases the participant from
  the state's own set (`state+0x178`, 0x14401496a) and returns when it was no member; otherwise
  takes the state off the participant's own list (`participant+0x1e8`, 0x14401498a, helper
  0x144015630), calls the class's virtual slot 0xc8, which is the empty stub 0x143293240 for
  `ClientSimpleGameModeStateEntity` (vtable slot at 0x14214f070), and calls each listener of the
  state with the state and the participant (`state+0x1b0`, 0x1440149bf, helper 0x1444b3500,
  which calls slot 1 of each listener at 0x1444b3548).
  Nothing in the handler itself reads the participant's vehicle or actor. What the listeners
  read is not traced.

OBSERVED in the six decoded official captures (431 removals, 172 of them with a null second
reference; `removal_order2.py` and `order2-*.txt` beside the listings; rows opened again on
8 December in the decoded `rows.jsonl` of each capture). The rows are of three kinds.

Rows where the car is already deleted and the participant is not deleted before the call's row.
These are the rows of the Restart's shape, where the handler can run with the car gone:

| capture, participant | added to the list | car deleted | actor deleted | removal | participant deleted |
|---|---|---|---|---|---|
| E1026 2560 | `[222, 2560]` row 24812 | 3473, row 36305 (699.793 s) | 2561, row 41643 | `[222, 2560]` row 41643 (802.396 s) | row 41643, the removal's row |
| E1026 1218 | `[222, 1218]` row 10840 | 1595, row 15235 | not read | `[222, 1218]` row 15658 | row 15658, the removal's row |
| E1026 26 | no add decoded | 984, row 9987 | 62, row 9979 | `[222, 26]` row 9993 | row 10812 |
| Manu 37 | no add decoded | 1330, row 13939 | 69, row 13933 | `[198, 37]` row 13945 | row 15238 |

What each shows: for 2560 and 1218 the host sends the removal of a listed participant 102.6 s (2560)
and 7.8 s (1218) after its car went, in one row with the participant's deletion, which is the shape
the server sends at a Restart (removal and participant deletion in one entry). For 26 and 37 the
participant lives long after the call; its actor is deleted 14 rows (26) and 12 rows (37) before the
call and its car 6 rows before it. In which order the client applies a call and a deletion that
share a row was not read from these rows. Participants 26 and 37 are created at world start (rows
1040 and 1051) and no add of them to the list is decoded; that such members reach the client's set
in the state's creation stream is the reviewer's reading, INFERRED from the init's loop over a count
that calls `ParticipantAdded` (0x14401531c to 0x144015341), not traced further. If they are no
members on the client, the handler returns after the erase for them, also without reading a car.

Rows where the participant is deleted BEFORE the call. E1026 participant 3104: car 4072 deleted
at row 47515 (912.393 s), participant 3104 and actor 3105 at row 47900 (919.795 s), the removal
`[222, 3104]` at row 47910 (919.994 s). Manu participant 62: car 1774 at row 16757, participant
62 and actor 74 at row 16859, the removal `[198, 62]` at row 16863. TRACED: the delegate skips
the handler when the reference resolves to null (0x144722689 test, 0x14472268c je). INFERRED:
the reference to a participant deleted 4 to 10 rows earlier resolves to null; the resolver
0x143a92300 (null when the slot is cleared) is called at 0x14472267e, and how the slot is
filled from the wire reference is not traced. If so, these rows show a no-op on the client, not
a handler running without a car. An earlier version of this file cited them for the second.

The ordinary removal the server models on (drag ep4 cop 4046): the call `[252, 4046]` goes in
the frame that deletes ghosts 4054, 6535 and 6536 (row 77792; 4054 is the cop's actor by the
older record in pursuits.rs and the 3 December Pursuit specification, the rows show ids only;
6535 and 6536 are its goals, created in row 76498), ghost 6059, its car by the same record, is deleted
one frame later (row 77796), the participant much later (row 146013).

So an official removal after the car's deletion exists, and the order of call, car and
participant is not fixed officially.

"Cop" is not established for every participant named here. 3104, 2560 and 1218 are added to
the police list by a decoded call. For Manu 62 (created at row 1069, world start, with a named
identity), E1026 26 and Manu 37 no add is decoded: 77 of the 431 removals name a participant
created at world start with no decoded add (8, 13, 17, 15, 16 and 8 in the six captures; the
reviewer's script `members.py`, run again for this correction). That these are police cars and
not other AI participants on that list is not shown.

NOT TRACED: which entities listen to the police list's state on the client (the listener list at
`state+0x1b0`), and so what a listener does with the participant it is handed. The TRACED
statements above cover the handler 0x144014940 only.

## Not covered

- A Restart while the racer's pursuit is live: see `restart-during-a-pursuit.md`.
- The frame in which the official host sends the police-list removal at a Restart.
