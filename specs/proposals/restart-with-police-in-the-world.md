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

    # Evidence [OBSERVED, INFERRED]: OBSERVED - ours: the four story cases above stop with
    #   `owned output rejected; world host stopped ... queue="RPC notification"
    #   error=Some(Replication(UnknownObject))` as the last server line, one line after `restart's
    #   world AI leaves queued after the teleport ... calls=32` (two calls more than two Leaves
    #   for each of the 15 cleared cars; 28 calls for 14 cars and no refusal on the build of 4
    #   December, which hosted no police). Official: a removed cop's police-list removal is sent
    #   in the frame that deletes its car, its participant alive (drag ep4 rows 77792-77796,
    #   PUR-DSP-GONE-006); every non-local vehicle is deleted within one host frame of a Restart
    #   choice (appendix 48 R7, 5 of 5 Restarts) and only the state Leave and the reset-volume
    #   leave name deleted participants after the teleport (E994 run-02 rows 7203, 7208).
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

## Not covered

- A Restart while a pursuit holds cops (a cop whose car has gone and whose participant a pursuit
  still lists) is not examined here.
- The frame in which the official host sends the police-list removal at a Restart.
