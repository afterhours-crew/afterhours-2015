# A Restart while the racer's pursuit is live

**Superseded on 13 December 2026.** Original Restart logic updates now show
the phone disabling Restart at pursuit entry and restoring it when the
pursuit root releases the driver. The Escape result precedes that release.
The [new draft](../police/voluntary-travel-and-restart.feature) covers the
eligibility rule. The December 8 observations below describe the old server.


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
2. The restarting racer is no AI focus from the first pass after the choice. When it is the
   world's only focus, as in the test, the next traffic advance that is not postponed finds no
   focus, abandons the pursuit (`abandon_pursuit`) and retires every car in one step. This holds
   only then: `abandon_pursuit` has one caller, the traffic advance
   (`crates/server/src/net/players/traffic.rs` lines 179 to 181), behind `focus.is_empty()`.
   With another focus left in the world the pursuit and the traffic outlive the Restart (see
   "Not shown or not pinned by the test" below). The path is that of a race Restart only:
   `restart_leaving` counts a Restart only when it owns an event
   (`crates/server/src/net/players/events/restart.rs` line 161, `event_id.is_some()`), so a
   time-trial or activity Restart is not this path. In the abandonment:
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
abandoned in the third (150 ms after the choice). The two advances before it were postponed by
`ai_busy` (output still waiting), not by the racer still counting as a focus. The reviewer's
probe reads, per pass: 5050 busy=true focus=0 leaving=[2]; 5100 busy=true focus=0; 5150
busy=false focus=0, and the pursuit abandoned in that pass. The racer is no focus from the first
pass after the choice. (That per-pass output is the reviewer's reading; it was not kept as a
file. The kept probe of the variant with the traffic content set before the choice's pass,
`cache/scratch/post-prologue/step3/confirm/review-rst/early-content-probe.out` in the research
workspace, was opened for this correction and agrees: 5000 busy=false focus=1; 5050 busy=true
focus=0 leaving=[2]; 5150 busy=false focus=0 with the pursuit still live before that pass's
advance and gone at the next pass.) With the abandonment taken out, the advance at 150 ms fails
(`advance_traffic at 5150: UnknownObject`, `mutation-M2.out` in the same folder) and the test
fails.

### Not shown or not pinned by the test

- A traffic advance that stays postponed (`ai_busy`: output still waiting or a session backlog)
  until after the relocation. The pursuit would then outlive the Restart until that advance runs.
- The bank and the REP are not read by the test; that no result, fine or REP is produced is read
  in `abandon_pursuit`, which reports nothing.
- The test passes whether the pursuit ends before or after the relocation begins. With the
  leaving racer kept a focus (the reviewer's mutation M1, `mutation-M1.out` and
  `mutation-M1-probe.out` in the same folder) the test still passes: the pursuit is then live
  through the passes at 5050 and 5150 and at the pass at 5300, where the stage is already
  Relocating, and gone at 5350. So the test does not assert that the restarting racer is no
  focus, nor the 150 ms, nor that the police cars go before the player is moved.
- The test does not assert that the choice's clearing is refused. In the probes the population
  stays 4 after the choice; nothing in the test checks it.
- A second focus in the world. CONSTRUCTED, shown by a mutation stand-in and not by a real
  second player: with `ai_focus` no longer skipping the leaving or relocating racer (the
  reviewer's mutation M3, `mutation-M3-focus-stays.out`) the focus stays 1 in every pass, the
  population stays 4 into the pass at 5300 (stage Relocating), the run reaches the test's
  comparison of the pursuit's state (`departures.rs` line 1259 there) with no pass refused
  before it, and that comparison finds the pursuit still live:
  `live: Some((2, [85, 86, 89, 90, 91])), referenced: [73, 77, 81], chasers: [73]`. The pursuit
  and the traffic then outlive the Restart.
- A time-trial or activity Restart during a pursuit (not this path, see step 2), and a Restart
  during a pursuit with a real second player, are untested.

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
  advance later through the focus rule;
- what a Restart during a pursuit should do when another player is still a focus in the world.
  Today the pursuit is abandoned only when the restarting racer is the world's only focus; with
  another focus left, the pursuit and the traffic outlive the Restart and the first Then of the
  scenario above does not hold. CONSTRUCTED: shown by the reviewer's mutation stand-in
  (`mutation-M3-focus-stays.out`), not by a real second player. It bears on the question
  before this one: an abandonment in the choice frame would not depend on the focus;
- whether a time-trial or activity Restart during a pursuit should follow the same rule. It
  does not take this path today (`restart_leaving` covers race Restarts only) and is untested.
