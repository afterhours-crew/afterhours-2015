# A Restart while the racer's pursuit is live

Proposed for the owner's decision. No file under `specs/` is changed by this proposal.

No scenario says what happens to a pursuit when its racer restarts the event.
`specs/events/restart.feature` (`EVT-RST-001`, APPROVED) says the player returns to the start of
the same race. `specs/police/pursuit-cut-short.feature` (DRAFT) lists the case among those not
specified: "a racer restarting an event during a pursuit: never observed, not traced".
`specs/police/pursuit-inside-events.feature` and `pursuit-results.feature` (both list it as never
observed) say the same. No official capture holds such a Restart.

## What the server does today (server `feature/lane-rst-20261208`, 8 December)

CONSTRUCTED behaviour, read from the code and shown by the test
`net::players::events::tests::departures::restart_during_a_live_pursuit_is_accepted_by_the_session_and_abandons_the_pursuit`
(a race with racers, two traffic cars and three cops; a pursuit at heat 2 with two chasing cops,
one of them with its car already departed and still listed by the pursuit):

1. At the Restart choice the pursuit is not touched. The choice's clearing of the traffic
   (`restart::clear_world_ai`, `Population::retire_all`) is refused whole: while the pursuit lives
   the world does not delete a cop participant that the pursuit's ghosts name
   (`UnknownObject` for each of the three cops; `nfs_world::replication::state::World::remove`
   refuses an object another object still references). The clearing is "left to the focus
   rule", with a warning in the log. The roaming racers' clearing does not depend on it (read in
   the code; the test's world holds none).
2. The restarting racer is no AI focus from the choice until its relocation begins. The next
   traffic advance therefore finds no focus, abandons the pursuit (`abandon_pursuit`) and retires
   every car in one step:
   - the pursuit's ghosts (escape game mode, watching objects, lock, busted sequence) are deleted
     with no outcome: no result, no fine taken from the bank, no REP;
   - the racer's tracked offences and remembered fines are dropped, the chase list and the cops'
     holds are emptied;
   - each cop that still has a car leaves the police list (Cops remove) and is deleted with the
     traffic; the cop whose car had departed loses its participant with no second Cops remove;
   - the Leaves of these cars go in their own frames, before the teleport, not after it as the
     Leaves of a Restart's own clearing do.
3. The teleport and the return to the start follow as in any Restart. The session accepts every
   pass (no refused call, no stopped world host).

In the test the pursuit is still live in the choice's pass and the two passes after it, and is
abandoned in the third (150 ms after the choice). Why the two advances before it changed
nothing was not separated (postponed by `ai_busy` while output was waiting, or the racer still
counted as a focus). With the abandonment taken out, the advance at 150 ms fails
(`UnknownObject`) and the test fails.

Not shown by the test: a traffic advance that stays postponed (`ai_busy`: output still waiting or
a session backlog) until after the relocation. The pursuit would then outlive the Restart until
that advance runs. Also not shown: the bank and the REP are not read by the test; that no result,
fine or REP is produced is read in `abandon_pursuit`, which reports nothing.

## What needs a decision

    # Evidence [CONSTRUCTED]: no official Restart during a pursuit is recorded and the client's
    #   handling of a pursuit whose racer is relocated is not traced. The behaviour below is the
    #   server's current one (the same abandonment it applies when a player leaves the world),
    #   kept so that the Restart completes and the player stays connected.
    @EVT-RST-003
    Scenario: Restart during a pursuit ends the pursuit without an outcome
      Given a restartable road race is in progress
      And the racer is being pursued by police cars
      When the player chooses Restart
      Then the pursuit is removed without a result, a fine or REP
      And the police cars are removed with the world's other cars before the player is moved
      And the player returns to the start of the same race
      And the player stays connected

Open questions for the decision, none answered by evidence:

- whether the game lets a racer restart an event during a pursuit at all (the event instance
  game mode holds `BlockIfInPursuitGameModeState`; what it blocks is not traced);
- whether the official host ends the pursuit at a Restart, and with which outcome;
- whether the pursuit should be abandoned in the choice frame itself, so that the traffic is
  cleared at the choice as in every recorded Restart (every non-local vehicle within one host
  frame of the choice, 5 of 5) and its Leaves follow the teleport, instead of one traffic
  advance later through the focus rule.
