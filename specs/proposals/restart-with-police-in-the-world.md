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
    #   in the frame that deletes its car, its participant alive (drag ep4 rows 77792-77796,
    #   PUR-DSP-GONE-006); every non-local vehicle is deleted within one host frame of a Restart
    #   choice (appendix 48 R7, 5 of 5 Restarts) and only the state Leave and the reset-volume
    #   leave name deleted participants after the teleport (E994 run-02 rows 7203, 7208).
    #   TRACED - the client takes the police-list removal without the cop's car or actor: the call
    #   is ParticipantRemoved of the police list's state entity (handler 0x144014940, registered
    #   as method 1 at 0x1440152b0; the class and the listings are under "What the client does
    #   with the removal" below); it only takes the participant out of the state's set and the
    #   state off the participant's own list, and is skipped altogether for a null participant
    #   (0x144722689). OBSERVED - the official host sends the removal after the cop's car, actor
    #   and participant are deleted (E1026 rows 47515, 47900, 47910; Manu rows 16757, 16859,
    #   16863) and with a null cop in 172 of 431 removals.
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
The question was whether the client needs the car when the removal arrives. It does not.

TRACED in the flat client image (virtual addresses; listings in the research workspace,
`cache/scratch/post-prologue/lane-rst/open/trace`):

- Cops selector 12 is the Cops sub-level's serializer 13 (the decoder's selectors are one less
  there): the cops instance prefab's `SimpleGameModeStateEntityData`
  (`gameplay/cops/copsinstanceprefab`, object 5; `AssetIndex::scene_bindings` on the installed
  game). The live state of every participant, STARTUP selector 1, is the same family
  (`ParticipantStateEntityData`, serializer 2).
- `ClientSimpleGameModeStateEntity` (type name 0x14214e160, class info 0x14300e970, vtable
  0x14214efa8 installed at 0x144045b55 after the base constructor 0x1440111e0) keeps the network
  interface of `ClientParticipantStateEntity` (interface vtable 0x14214ef20, slot 3 =
  0x1440152b0). That init registers the handlers of the host's two calls: `ParticipantAdded`
  0x144014730 as method 0 (0x144015393) and `ParticipantRemoved` 0x144014940 as method 1
  (0x1440153e6). The host side names them `ParticipantStateEntity::ParticipantAdded` and
  `::ParticipantRemoved` (0x14402881f, 0x144028834).
- The call's delegate (vtable 0x142202330, invoke 0x144722650) resolves the call's reference and
  does not call the handler when it resolves to null (0x144722689 to 0x14472268c).
- `ParticipantRemoved` 0x144014940: returns for a null participant; erases the participant from
  the state's own set (`state+0x178`, 0x14401496a) and returns when it was no member; otherwise
  takes the state off the participant's own list (`participant+0x1e8`, 0x14401498a, helper
  0x144015630), calls the class's virtual slot 0xc8, which is the empty stub 0x143293240 for
  `ClientSimpleGameModeStateEntity` (vtable slot at 0x14214f070), and calls each listener of the
  state with the state and the participant (`state+0x1b0`, 0x1440149bf, helper 0x1444b3500).
  Nothing in it reads the participant's vehicle or actor.

OBSERVED in the six decoded official captures (431 removals; `removal_order2.py` and
`order2-*.txt` beside the listings): 172 removals carry a null cop reference; in E1026 cop
3104's car 4072 is deleted at row 47515 (912.393 s), its participant and actor 3105 at row 47900
(919.795 s) and the removal `[222, 3104]` follows at row 47910 (919.994 s); in Manu cop 62's car
1774 goes at row 16757, participant and actor at row 16859, the removal at row 16863. The
ordinary removal the server models on (drag ep4 cop 4046) sends the call in the frame that
deletes the cop's actor and goal (row 77792) and deletes the car one frame later (row 77796), the
participant much later (row 146013). So an official removal after the car's deletion exists, and
the order of call, car and participant is not fixed officially.

NOT TRACED: which entities listen to the police list's state on the client (the listener list at
`state+0x1b0`), and so what a listener does with the participant it is handed.

## Not covered

- A Restart while the racer's pursuit is live: see `restart-during-a-pursuit.md`.
- The frame in which the official host sends the police-list removal at a Restart.
