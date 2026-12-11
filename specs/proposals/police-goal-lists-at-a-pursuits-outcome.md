# A police car's orders at a pursuit's outcome and when the pursuit is removed

Proposed for the owner's approval as an addition to the drafts
`specs/police/police-patrol-and-dispatch.feature` (beside `PUR-DSP-HOLD-002`) and
`specs/police/pursuit-inside-events.feature`. Neither file is changed. This proposal replaces the
scope of `instance-patrol-cops-after-an-escape.md` ("only an event's own patrol cars take their
patrol orders again; no second wander order"): the same captures contradict both halves.

## Evidence

OBSERVED: every list change of every police car that chases or searches in the decodes `ref-mro`
(mro-easy), `ref-e1026` and `ref-career` of chain `3f39bf73-56722cea` (times are world times in
seconds; a list change is an Actor record with `references_a` and no `references_b`; `flag` is
that record's `flag_a`). The reader and its output are in the round's scratch
(`r33/cops/copgoals.py`, `copgoals-*.txt`), never committed.

Cars still in the pursuit at its outcome, 9 of 9, the Actor record's `flag` absent in all 9:

| Capture | Actor | Orders before the pursuit took it | Orders in the outcome's row | When its hold ends |
|---|---|---|---|---|
| mro-easy | 6867 | route (68, 5373, 2) and look for lawbreakers, 2937.780 | the same kinds, new goals 7043, 7044, 2970.082 (escaped) | car off the client 2972.381 |
| mro-easy | 7068 | route (68, 5373, 1) and look, 2972.881 | new goals 7256, 7257, 3008.882 (escaped) | wander 7274 and look 7275, `flag` true, 3012.581; mode deleted 3012.780 |
| mro-easy | 7288 | route (68, 5373, 0) and look, 3016.381 | empty 3049.681, new goals 7430, 7431 3049.781 (escaped) | car off the client 3049.980 |
| mro-easy | 1478 | look for lawbreakers alone (5813), 2605.468 | look alone (6218), 2760.577 (escaped, code in the next row 2760.676) | wander 6223 and look 6224, `flag` true, 2764.276; mode deleted 2764.476 |
| mro-easy | 1904 | look alone, 529.449 | look alone (2696), 554.949 (escaped) | actor deleted 558.651 |
| E1026 | 1221 | wander 4161 and look 4165, 881.493 | wander 4236 and look 4237, 900.894 | NEW wander 4256 and look 4257, `flag` true, 904.594 |
| E1026 | 1229 | look alone (1598), 290.692 | look alone (1719), 301.793 (surrendered: entity 5 `[2]` in the row) | wander 1726 and look 1727, `flag` true, 302.794; mode deleted 302.993 |
| E1026 | 1119 | tailing racer 2100 since 432.693 | wander 2537 and look 2538, 476.894 (escaped) | not in the decode |
| E1026 | 1733 | tailing racer 2104 since 556.296 | wander 3078 and look 3079, 582.695 (surrendered) | empty with `flag` true 583.598, wander 3086 and look 3087 583.696 |

E1026 actor 1221's pursued (participant 127) is another player; that pursuit's outcome code is
not in the recording client's stream and is INFERRED from the 10.001 s search before it.

Not samples: mro-easy 1105 and E1026 1219 were dropped by the chase during the cooldown and took
the wander order with `flag` true then (2748.777, 469.792): a hold's end, no outcome list.
mro-easy 1695 busted the racer: the halt (ScriptedInputGoal, 608.949), an empty list with `flag`
true at 620.948, wander and look at 621.047, mode deleted 621.348; one wander order, none at the
mode's deletion. E1026 actor 62's orders before its chase never reached the recording client
(two references of 0): its outcome list is wander and look (194.789), which neither fits nor
contradicts the rule. `ref-career` has no chasing police car.

TRACED (client image, base 0x140000000, round 33 `r33/cops/TRACE.md`): the dispatch's game-mode
remove `0x144609e30` finds the car's entry, lowers its hold count (`dec dword [entry+0x24]` at
`0x144609eb4`) and, at 0 only, builds a WanderGoal (`0x143fbd610`) and a LookForLawbreakersGoal
(`0x14463a9f0`: target 0, flag 1) and sets them as the car's orders (`0x143fcf300`). Nothing
there reads which orders the car has, so a car that already wanders gets new wander orders
(E1026 1221).

NOT TRACED: what gives the car its orders in the outcome's row. The LookForLawbreakersGoal is
built in four places in the image: the three dispatch builders (each with a WanderGoal) and a
per-class factory at `0x14463d490` whose callers are virtual and were not resolved. The rule
below rests on the 9 rows alone (decision d14 of round 33).

More samples (round 33 review, chain `08328954-ebabd6fc`: `ref-manu`, `ref-e1285`,
`ref-spike-circuit`, review scratch `r33/review-cops/copgoals-old-*.txt`): the rule fits 12 more
outcome lists with no counter-example (manu 74, 673 twice, 472, 3517, 4578, 41; e1285 2069, 6338,
7821; spike-circuit 1681, 142).

The Actor record: `flag_a` is true on a tail's start (1119, 1219, 1733) and on the chase orders of
a pursuit that takes a tailing car (1119 447.294, 1219 462.793, 1733 580.496), and absent on 10
chase starts of cars that were not tailing, every search, the bust's halt and the 9 outcome lists.
The wander orders of a hold's end or of a bust's release (corrected in round 33c; round 33b said
they were always one record with `flag` true, which the review refuted):

- ONE record with `flag` true in 17 of 22: mro-easy 7068 3012.581, 1478 2764.276, 1105 2748.777;
  E1026 1221 904.594, 1229 302.794, 1219 469.792; manu 54, 42, 65 at 792.186, 673 at 806.387 and
  838.088, 472, 3510, 3517, 4578; e1285 2069, 6338.
- SPLIT in 5: an empty list with `flag` true, then the wander orders with `flag` absent one row
  later: mro-easy 1695 620.948 (row 31558) / 621.047 (row 31563), the bust's release at the fine
  display's close; E1026 1733 583.598 (row 30221) / 583.696 (rows 30226 / 30227), a surrender's
  end row; manu 65 816.989 / 817.089; manu 4252 1156.291 / 1156.390; e1285 7821 4068.041 /
  4068.137.

What makes the host split them is not traced and the samples do not tell (a hold's end and a
bust's release appear on both sides). The emptied list of 7288 at 3049.681 is likewise a row of
its own, one row before its outcome list.

## Proposed scenarios

    # Evidence [OBSERVED]: 9 of 9 police cars still in a pursuit at its outcome, mro-easy and
    #   E1026 (table above). NOT TRACED in the client.
    @PUR-DSP-OUT-001
    Scenario Outline: At an escape or a surrender a police car takes the orders it had before the pursuit (<before>)
      Given a police car whose orders were <before> when a pursuit took it
      When that pursuit ends as escaped or surrendered
      Then the car is given <after>, as new orders
      And the car's other orders are removed in the same update

      Examples:
        | before                                         | after                                          |
        | its patrol route and to look for lawbreakers  | its patrol route and to look for lawbreakers  |
        | to look for lawbreakers only                   | to look for lawbreakers only                   |
        | to wander and to look for lawbreakers          | to wander and to look for lawbreakers          |
        | to tail a racer                                | to wander and to look for lawbreakers          |

    # Evidence [TRACED, OBSERVED]: TRACED - 0x144609e30 (above). OBSERVED - mro-easy 7068
    #   3012.581 and 1478 2764.276, E1026 1221 904.594 (it wandered already) and 1229 302.794.
    @PUR-DSP-OUT-002
    Scenario: A police car whose pursuit is removed is told to wander, whatever its orders were
      Given a police car that took its earlier orders again at its pursuit's outcome
      And no other game mode holds the car
      When the pursuit's game mode lets the car go, at its end row before the mode is deleted
      Then the car is given new orders to wander and to look for lawbreakers with no target
      And its earlier orders are removed

## Built

`nfs_world::replication::players::ai`: `PoliceGoals::Restore` builds the list the cop had
outside a pursuit (`PoliceBase`: the route pair of `start_ai_patrol_goals`, the lone goal of
`start_ai_police_goal`, the wander pair after `Resume` or a tail). `net::players::pursuits`
(`goal_steps`): the evaded and surrendered outcomes give every chaser `Restore`; the pursuit's
end row (the illegal-activity ghost's deletion, 3.6 s after an escape and 1.0 s after a
surrender) takes every chaser that took `Restore` out of the mode's set, which ends its hold, and
gives it the wander pair in that row's update (server commit c6bf72e9), only when that ends the
cop's last hold: a cop with another hold keeps its orders (TRACED `0x144609e30`, draft
`PUR-DSP-HOLD-003`; round 33c, test `a_cop_held_twice_keeps_its_orders_at_the_end_row`).
Round 35: the same rule at the ChaseInterface drop-off. TRACED: `0x144609e30` has no direct
caller; its only reference is slot 1 of the dispatch's set-listener vtable `0x1422b9590` (slot 0
is the add, `0x144609a80`, `inc dword [rdi+0x24]` at `0x144609b5a`), so every removal of a cop
from a mode's set, the drop-off's (the host's selector 46 method 1) included, goes through the
hold count. Built: a dropped cop another mode still holds leaves the chasers with its orders
(`Chasers::Kept`; test `a_dropped_cop_held_twice_keeps_its_orders`). No capture holds a cop twice
at a drop. OPEN DIFFERENCE: a cop another racer's pursuit takes (recorded input
`pursuit::others`) always has that pursuit's hold when this mode removes it, so the client builds
no wander pair there either; its official orders are the other pursuit's chase, which this server
cannot give, and it keeps the CONSTRUCTED wander pair. A police
list change is one Actor record: `references_a`, and `flag_a` true only on the dispatch's lists.
Tests: `net::players::pursuits::tests::instance_patrol_resume`,
`traffic_content::population::tests::instance_resume`,
`replication::players::ai` (`a_police_list_change_is_one_actor_record`).

## Not built

- The split wander orders. Ours are always one Actor record with `flag_a` true; officially 5 of
  22 are an empty list with `flag` true and the orders one row later with `flag` absent (above),
  among them the only official bust release (mro-easy 1695, rows 31558 / 31563) and E1026 1733's
  surrender end row (rows 30221 / 30226-30227). Ours differs from those 5 (before round 33 the
  server sent a third shape, an emptying record and the list with `flag_a` true in one update).

- The row. The server sends the outcome list in the outcome's update for every car; officially
  7288 and 1733 have an emptied list first and the list one row later (2 of 9), and 1478 takes its
  list one row BEFORE the code 3. What decides either is not known.
- The hold's end comes in the end row's update, 3.6 s after an escape and 1.0 s after a
  surrender; officially one host row after the end row (mro-easy 7068: end row 3012.482, wander
  pair 3012.581, +3.699 s after its code 3) and 0.2 s before the mode's deletion. The pursuit's
  mode is then deleted in a later pass (the client's GameModeRoot method 0 answer).
- A held cop's car after its outcome. MEASURED mro-easy (`r33/cops/carpos-mro.txt`): car 6868
  deleted 2972.381 at 801.0 m from the racer, 2.299 s after its code 3; car 7289 deleted 3049.980
  at 984.9 m, 0.299 s after its code 3 (it had searched beyond 800 m with its car on the client);
  car 7069 kept at 420.4 m until its participant went. The participant view's `MaxDistance` 800 m
  is TRACED (round police-r13, `traffic_content::population` module docs). Officially only the car
  and its goals leave the client; the actor and the participant stay in the mode until the hold
  ends (actor 6867 deleted 2973.683, participant 2973.782). A first build (lane cops, round 33)
  let such a cop depart through the population's `depart`, which takes the participant out of the
  mode too: the story case won-time-trial-020-nar then FAILED on the pursuit wire rows
  "participants leaving the mode (GameModeRoot method 3) of cops before the end row: official 0,
  ours 1" and "field 14 counts: official [], ours [0]" for episodes ep4 and ep6, so it was taken
  out. Needed: a per-client removal of the car and its goal ghosts that keeps the participant and
  the actor in the mode. Until then all three cops keep their car and take the wander pair at the
  end row (the time trial row's `wandergoal` class: officially only 7068 does).
- An instance patrol car's bust or surrender is in no capture; the rule of the other cars is
  applied (the route order again at a surrender, the halt at a bust). SERVER RULE.
- A cop's creation still names its first list with the event AI's two records (an emptying
  record, then the list with `flag_a` true); officially one record with `references_a` and an
  empty `references_b` (6867 at 2937.780). The event AI's own list changes were not compared.
- A pursuit that takes a tailing cop: the tail's end and the chase orders are one update here,
  with `flag_a` true as in the 3 official rows; a cop's orders after such a pursuit's bust were
  not read.

## Restated expectations (round 33)

Each unit-test expectation the round changed, with the official rows that show the old value was
wrong. Rows are 0-based indices in the decode's `rows` (chain `3f39bf73-56722cea`), host rows.

1. `pursuit::session::tests::creation_sends_the_plb_the_mode_and_its_three_plbs`: the creation's
   carriers gain two `logic(Mode, 1, [3])` after the three plbs. Old: none. Official: two entity 1
   `[3]` before any other event on the mode in 11 of 11 creations, e.g. mro-easy mode 6892,
   2941.179, row 152852; mode 7108, 2978.081, row 154839; E1026 mode 2386, 447.495, rows 23027 /
   23028; E994 run 02 mode 2149, 350.595, rows 18021 / 18022 (full table in
   `escape-state-events-at-a-pursuits-creation.md`).
2. `pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call`: the
   active creation's LOGIC events become `created[5..9]` = `[3]`, `[3]`, entity 2 `[36]`, entity
   1 `[60, 61, 63, 64]`, and the fine moves from `created[7]` to `created[9]`. Old: `[36]` and
   `[60, 61, 63, 64]` alone. Official: mro-easy 2941.179, row 152852 (mode 6892, created active):
   the four in that order; the same in modes 2517 (536.149, row 26965), 7108 (row 154839) and
   7315 (3019.581, row 157056).
3. `net::players::pursuits::tests::the_goal_steps_follow_the_official_carriers`: step 4 (the
   escape's code 3) goes from `Resume` (the wander pair) to `Restore` (the cop's own list), and a
   step 8 (the illegal-activity ghost's deletion, `Restored`, `Resume`) is added. Old: the wander
   pair at the code 3 and nothing at the end row. Official: at the code 3 the cop takes its own
   list, not the wander pair: mro-easy 6867 route pair 2970.082 (row 154408), 7068 route pair
   3008.882 (row 156489), 1904 lone goal 554.949 (row 27991), each with an entity 5 `[3]` fire.
   Label corrected (round 35): two rows cited here as code 3 are not. E1026 1229 lone goal 301.793
   (row 15443) is at the surrender: the row fires `[2]` on mode 1692 entity 5, not `[3]`. mro-easy
   1478 lone LookForLawbreakers 2760.577 (row 143214) has no logic fire in its row, and no outcome
   code fire on its mode 5418. Both still show the cop taking its creation's lone
   LookForLawbreakers goal at a non-bust outcome, and `goal_steps` maps every non-bust code to
   `Restore`, so the restatement stands on 6867, 7068 and 1904 (round 33c review, row reads of
   the chain decodes). The wander pair comes at the end
   row instead: mro-easy end row 3012.482 (row 156672), 7068's pair 3012.581 (row 156679); 1478
   2764.276 (rows 143409 / 143410); E1026 1221 904.594 (row 47112), 1229 302.794 (rows 15496 /
   15497).
4. `traffic_content::population::tests::instance_resume`:
   `only_an_instance_patrol_cop_takes_its_patrol_pair_also_after_the_events_end` asserted that a
   cop outside an event instance gets no list at the outcome (`resume_instance_patrol` None; it
   then took the wander pair). Replaced by
   `a_cop_takes_the_list_of_its_creation_again_also_after_the_events_end`: such a cop takes the
   list of its creation again. Official: mro-easy 1478 (no instance cop) `[5813 LFL {0}]` before
   its chase, `[6218 LFL {0}]` at 2760.577 (row 143214); 1904 `[2696 LFL {0}]` at 554.949 (row
   27991); E1026 1229 `[1719 LFL {0}]` at 301.793 (row 15443). The other half of the old test (a
   participant that is no cop gets nothing) is kept as `p.cop_key(racer).is_none()` (round 33c):
   the goal steps skip a participant with no cop key.
5. `replication::players::ai::a_police_list_change_is_one_actor_record` (new in round 33; no
   earlier test pinned a police list's record shape): one Actor record per list change, `flag_a`
   absent on the chase, search and outcome lists and true on the hold's-end wander pair, a tail and
   a chase out of a tail. Official: mro-easy 6867 chase 2940.979 (rows 152840 / 152841), search 2950.080
   (row 153323), outcome 2970.082 (row 154408), all one record with `flag` absent; 7068's wander pair 3012.581 (row
   156679) one record with `flag` true; E1026 1119's tail 432.693 (rows 22255 / 22256) and its chase
   out of the tail 447.294 (rows 23013 / 23014) with `flag` true. Five official wander pairs are split instead (Evidence above);
   the test's sequence (a hold's end after an escape) is the one-record kind (7068, 1478, 1221).
6. `net::players::pursuits::tests::instance_patrol_resume`:
   `an_instance_patrol_cop_takes_the_wander_pair_when_its_mode_ends` became
   `an_instance_patrol_cop_takes_the_wander_pair_at_the_end_row` (declared in round 33b): the pair
   3.55 to 3.70 s after the code 3, not at the mode's deletion. Official: mro-easy 7068, code 3
   3008.882 (row 156489), end row 3012.482 (row 156672), pair 3012.581 (row 156679), mode 7108
   deleted 3012.780.

