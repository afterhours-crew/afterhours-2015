# An event's own patrol car goes back to its patrol route when the racer escapes it

Proposed for the owner's approval as an addition to the draft
`specs/police/pursuit-inside-events.feature` (after `PUR-EVT-COP-008`). That file is
unchanged; its closing note already lists "when a patrol car of the event is removed" as
not specified.

Reason: no scenario says what an event's patrol car is told when its pursuit ends. The server
gave it the free-roam list of the escape (a WanderGoal and a LookForLawbreakersGoal, as the
official free-roam escape E1026 episode 3 shows for a district cop). The official story run
of Time Trial 020 shows another list for the event's own three patrol cars, all three times.

Round 33 correction: the rule is not an event patrol car's alone. The same capture and E1026
show it for cars outside any event (mro-easy actors 1478 and 1904, E1026 1221, 1229, 1119, 1733),
and a car that wandered at the outcome still gets new wander orders when its pursuit is removed
(E1026 1221). The rule for all police cars, its evidence and the trace are in
`police-goal-lists-at-a-pursuits-outcome.md`; the scenarios below are its event examples.

## Evidence

OBSERVED, official capture mro-easy (decode `ref-mro`, the keyed MRO reference; times are the
capture's world times in seconds; the event's instance game mode is ghost 6773, the racer is
participant 377). The goal lists are the Actor's first reference list (`references_a`), the
goals are named by their creations in the same row.

| Patrol car (participant, actor, car) | Route goal at its creation | Pursuit's code 3 (escape mode entity 5, events `[3]`) | List in that row | Later |
|---|---|---|---|---|
| 6866, 6867, 6868 (patrol 2) | `[6869 TrafficGoal (68, 5373, 2) of 3, 6870 LookForLawbreakers {0, true}]` at 2937.780 | 2970.082 (mode 6892) | `[7043 TrafficGoal (68, 5373, 2) of 3, 7044 LookForLawbreakers {0, true}]`; the search triple 6955, 6956, 6957 deleted in the row | car 6868 and both goals deleted 2972.381 (+2.299 s), list `[0, 0]`; `[7065 TrafficGoal (68, 5373, 2), 7066 LookForLawbreakers]` at 2972.582; both deleted 2972.981; actor deleted 2973.683, participant 2973.782 (+3.700 s); mode deleted 2974.080 |
| 7067, 7068, 7069 (patrol 1) | `[7071 TrafficGoal (68, 5373, 1) of 3, 7072 LookForLawbreakers {0, true}]` at 2972.881 | 3008.882 (mode 7108) | `[7256 TrafficGoal (68, 5373, 1) of 3, 7257 LookForLawbreakers {0, true}]`; the search triple 7141, 7142, 7143 deleted in the row | at 3012.581 (+3.699 s) the actor's `flag_a` is set and its list is `[7274 WanderGoal [false, false, true], 7275 LookForLawbreakers {0, true}]`, 7256 and 7257 deleted; participant, actor, both goals and the mode deleted 3012.780 (+3.898 s); car 7069 deleted 3012.881 |
| 7287, 7288, 7289 (patrol 0) | `[7290 TrafficGoal (68, 5373, 0) of 3, 7291 LookForLawbreakers {0, true}]` at 3016.381 | 3049.681 (mode 7315) | `[]`; the search triple 7386, 7387, 7388 deleted in the row | `[7430 TrafficGoal (68, 5373, 0) of 3, 7431 LookForLawbreakers {0, true}]` at 3049.781, one row later; car 7289 and both goals deleted 3049.980 (+0.299 s), list `[0, 0]`; participant and actor deleted 3053.381 (+3.700 s); mode deleted 3053.580 |

So, 3 of 3: the event's patrol car is given its own patrol route and the look-for-lawbreakers
task again at the escape, in the row of the code 3 (two cars) or the next row after an emptied
list (one car). None is given a WanderGoal there.

OBSERVED, ours before this change (story case `won-time-trial-020-nar`, server `56722cea`, the
chain trial's decode): each of the three patrol cars is given a WanderGoal in the row of its
code 3 (goals 417 at 156.400, 446 at 195.150, 519 at 235.850); the first two are deleted with
their cars 4.200 and 4.100 s later (160.600, 199.250).

OBSERVED, ours with this change (the same case, server `75c06d7f`): TrafficGoal of route 2, 1
and 0 in the row of the code 3 (417 at 156.400, 448 at 195.150, 523 at 235.850), the third
after the time trial's own game mode is gone; a WanderGoal one row before each mode's
deletion (424 at 160.350, 461 at 199.050, 529 at 239.700).

Not a second capture: no other decoded official capture holds an event patrol car to its
pursuit's end (the instance game mode of outlaw-medium-long's race, ghost 2347, is decoded
only to 1699.4 s, before its patrol cars' pursuit ends).

## Proposed scenario

    # Evidence [OBSERVED]: the table above (mro-easy, Time Trial 020 story run, patrol cars
    #   6866, 7067 and 7287 at 2970.082, 3008.882 and 3049.681 / 3049.781).
    @PUR-EVT-COP-009
    Scenario Outline: An escaped event patrol car is told to drive its patrol route again (<cop>)
      Given the police car of the event's patrol with route index <route> is chasing or searching for the racer
      When that pursuit ends as escaped (outcome code 3)
      Then the car is given the route of patrol <route> of the event's 3 patrols (TrafficGoal)
      And the car is given the task of looking for lawbreakers (LookForLawbreakersGoal, no target)
      And the car is not told to wander

      Examples:
        | cop      | route |
        | cop 6866 | 2     |
        | cop 7067 | 1     |
        | cop 7287 | 0     |

    # Evidence [TRACED, OBSERVED]: TRACED (round 33, `r33/cops/TRACE.md`; round 32 had only
    #   READ it in the draft PUR-DSP-HOLD-002) - the game-mode remove 0x144609e30 takes one hold
    #   off (`dec dword [entry+0x24]`, 0x144609eb4) and, at 0, builds the wander (0x143fbd610) and
    #   look-for-lawbreakers (0x14463a9f0) orders and sets them (0x143fcf300). OBSERVED - mro-easy,
    #   patrol car 7067: at 3012.581, 3.699 s after its code 3 and one row before its pursuit
    #   (mode 7108) is deleted, its list becomes [WanderGoal 7274 [false, false, true],
    #   LookForLawbreakers 7275 {0, true}] and its patrol pair 7256, 7257 is deleted. The other
    #   two patrol cars have no vehicle on the recording client by then (6868 deleted 2.299 s,
    #   7289 0.299 s after their code 3) and no goal is created for them.
    @PUR-EVT-COP-010
    Scenario: An event patrol car is told to wander when its escaped pursuit is removed
      Given an event patrol car went back to its patrol route when the racer escaped it
      When that pursuit is removed
      Then the car is told to wander and to look for lawbreakers with no target
      And its patrol route order is removed

## Built

Round 33 (replaces round 32's `evaded`, `Population::resume_instance_patrol` and
`Lane::patrolling`): `PoliceGoals::Restore` gives every chaser, at an escape or a surrender, the
list it had outside the pursuit (an event patrol car: the route of its creation, kept by the
world's AI record, so also after the event's own game mode is gone: official cop 7287, code 3 at
3049.681, the time trial mode deleted 3041.482, the instance game mode 3054.580). At the
pursuit's end row (the illegal-activity ghost's deletion, 3.6 s after an escape and 1.0 s after a
surrender; server c6bf72e9), while the mode still lives, the mode lets each such cop go: its hold
count goes down, and a cop whose count reaches 0 takes the wander pair in that row's update. A cop
with another hold left keeps its orders (TRACED 0x144609e30, draft PUR-DSP-HOLD-003; corrected in
round 33c, where the pair had been given whatever the count). Tests:
`net::players::pursuits::tests::instance_patrol_resume` (an instance cop's chase pair, search
triple, route pair at the code 3 and wander pair at the end row, each with the emitted Actor
record; a cop held twice that keeps its orders at the end row; a cop outside an instance; a bust
and a surrender with an instance cop) and `traffic_content::population::tests::instance_resume`.
(Round 33b's text here said the pair came "when the pursuit's mode is deleted" and that the tests
covered the "wander pair at the mode's end"; both were stale after c6bf72e9.)

## Not built

- The list comes in the code 3's own update for every car. Officially car 7287's list is
  empty in that row and the patrol pair follows one row (0.100 s) later; what decides the
  emptied row is not known (1 of 3).
- The wander pair comes in the end row's update (server c6bf72e9: the end row ends the car's
  hold, 3.6 s after the code 3). Officially (car 7067) the wander pair comes one row after the
  end row (3012.482), 0.199 s before the mode's deletion, and the patrol pair is deleted in the
  wander pair's own row. The story case (run3, round 33b): actor 380's pair at 160.050 in the
  end row's update, mode 388 deleted 160.350.
- The Actor record (corrected in round 33; round 32's sentence here had it the wrong way round).
  Officially every list change is ONE Actor record with `references_a` alone; `flag_a` is absent
  at the code 3 (2970.082, 3008.882, 3049.781) and true only with the wander pair (3012.581).
  Before round 33 the server sent TWO Actor records for every list change of a cop: an emptying
  record (`references_a` and `references_b` empty), then the list with `flag_a` true, at the
  code 3, the wander pair, the chase and the search alike. Since round 33 it sends the one
  record, `flag_a` true only on the dispatch's lists. A cop's creation still sends the two
  records. Officially one, 0.1 s after the actor's creation: `flag_b` true, `references_a` the
  list, `references_b` empty (6867 2937.780, 7068 2972.881, 7288 3016.381; mro-easy only). The
  same whole-state shape recurs for unchanged lists when an actor comes into a client's scope
  (E1026 12 times, mro-easy 5275/5280 nine times), so it is not read as a creation rule; not
  built (scratch `r33/cops/OPEN.md` section 4).
- Which patrol cars still have a vehicle on a client when their pursuit is removed. The
  official host had taken cars 6868 and 7289 off the recording client 2.299 and 0.299 s after
  their code 3, before their participants (3.700 s after it), and car 6866 got its patrol pair
  once more (2972.582) after its vehicle was gone. MEASURED (round 33, scratch
  `r33/cops/carpos-mro.txt`): 801.0 m and 984.9 m from the racer's car when they went, car 7069
  420.4 m; the client's participant view (800 m, TRACED round police-r13). In the story case all
  three cars stay on the client and all three take the wander pair: the time trial row's
  `wandergoal` class keeps 2 extra tokens. A departure at 800 m was built and taken out in round
  33 (server 685b20e6): it took the participant out of the mode before the end row, which the
  story case's pursuit wire rows refuted; see `police-goal-lists-at-a-pursuits-outcome.md`.
- The removal's own times. Officially the participant goes 3.700, 3.898 and 3.700 s after the
  code 3, in the row of the mode's deletion or 0.2 to 0.3 s before it. The server deletes the
  car, the actor and the participant together after the mode's deletion.
- The surrendered and busted outcomes of an event patrol car are in no capture. Since round 33
  the rule of the other cars is applied (SERVER RULE): the route pair again at a surrender, the
  halt at a bust, one wander pair at the fine display's close.

## Round 32 grounding of the instance game mode, corrected (review)

The round 32 grounding of the event's instance game mode 6773 (scratch `r32/ttinst/GROUNDING.md`
1.2) said "64 calls name 6773, selector = component index in every call". Corrected count: the
host sends 63 calls naming it, 62 on the object and the launcher's `s3 m4` `[253, 6773]`, whose
component index is 4. The 64th call is the CLIENT's GameModeRoot `s0 m0` `[6773, 377]`, 7
argument bits `0000000`, at 3054.426: 0.045 s after the end row (3054.381) and 0.154 s before
the instance mode's deletion (3054.580). It is the call the deletion answers on the other game
modes; a build of the instance game mode has to wait for it, not delete 0.2 s after the end row.
