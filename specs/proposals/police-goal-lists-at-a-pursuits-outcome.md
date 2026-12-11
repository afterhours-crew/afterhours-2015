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

The Actor record: `flag_a` is true on the orders the dispatch builds (hold's end: 7068, 1478,
1105, 1221, 1229, 1219; a tail's start: 1119, 1219, 1733; the chase orders of a pursuit that takes
a tailing car: 1119 447.294, 1219 462.793, 1733 580.496) and absent on every other change (10
chase starts of cars that were not tailing, every search, the bust's halt, the 9 outcome lists).
No change is preceded by an emptying record; the two emptied lists (7288 at 3049.681, 1733 at
583.598, also 1695 at 620.948) are a row of their own, one row before the list.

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
gives it the wander pair in that row's update (server commit c6bf72e9). A police list change is one
Actor record: `references_a`, and `flag_a` true only on the dispatch's lists.
Tests: `net::players::pursuits::tests::instance_patrol_resume`,
`traffic_content::population::tests::instance_resume`,
`replication::players::ai` (`a_police_list_change_is_one_actor_record`).

## Not built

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
