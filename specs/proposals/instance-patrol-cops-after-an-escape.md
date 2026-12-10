# An event's own patrol car goes back to its patrol route when the racer escapes it

Proposed for the owner's approval as an addition to the draft
`specs/police/pursuit-inside-events.feature` (after `PUR-EVT-COP-008`). That file is
unchanged; its closing note already lists "when a patrol car of the event is removed" as
not specified.

Reason: no scenario says what an event's patrol car is told when its pursuit ends. The server
gave it the free-roam list of the escape (a WanderGoal and a LookForLawbreakersGoal, as the
official free-roam escape E1026 episode 3 shows for a district cop). The official story run
of Time Trial 020 shows another list for the event's own three patrol cars, all three times.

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

    # Evidence [TRACED, OBSERVED]: TRACED - the game-mode remove 0x144609e30 takes one hold off
    #   and, at 0, builds the wander and look-for-lawbreakers orders (dispatch trace, rule S5; the
    #   draft PUR-DSP-HOLD-002 of police-patrol-and-dispatch.feature). OBSERVED - mro-easy,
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

`net::players::pursuits` (`evaded`): at the code 3 a cop of the event instance's own patrols
takes its patrol pair (`Population::resume_instance_patrol`,
`Players::resume_ai_patrol_goals`); every other cop keeps the wander pair. When the pursuit's
mode is deleted and the cop's hold ends, a cop that took its patrol pair there takes the wander
pair (`Lane::patrolling`); a cop that took the wander pair at the code 3 gets no second one.
The cop carries the route of its creation, so it takes it again also when its pursuit's code
3 comes after the event's own game mode is gone (official cop 7287: code 3 at 3049.681, the
time trial mode deleted 3041.482, the instance game mode 3054.580).
Tests: `net::players::pursuits::tests::instance_patrol_resume` (the listener: an instance cop
at the code 3 and at the mode's end, and a district cop at both) and
`traffic_content::population::tests::instance_resume`.

## Not built

- The list comes in the code 3's own update for every car. Officially car 7287's list is
  empty in that row and the patrol pair follows one row (0.100 s) later; what decides the
  emptied row is not known (1 of 3).
- The wander pair is queued in the pass that deletes the pursuit's mode. In the story case
  `won-time-trial-020-nar` (server 75c06d7f) its creation reaches the client one row (0.050 s)
  before the row that deletes the mode and the patrol pair (160.350 / 160.400, 199.050 /
  199.100, 239.700 / 239.750). Officially (car 7067) the wander pair comes 0.199 s before the
  mode's deletion, in the row after the escape's REP award (3012.482), the patrol pair is
  deleted in the wander pair's own row, and the same Actor update sends `flag_a` as true, the
  value it has had since the car's creation; the server's update does not resend that flag.
- Which patrol cars still have a vehicle on a client when their pursuit is removed. The
  official host had taken cars 6868 and 7289 off the recording client 2.299 and 0.299 s after
  their code 3, before their participants (3.700 s after it), and car 6866 got its patrol pair
  once more (2972.582) after its vehicle was gone. INFERRED: the client's participant view
  (800 m); the distances were not measured. In the story case all three cars stand where the
  recording last had them, stay on the client, and all three take the wander pair: three
  WanderGoals against the official one.
- The removal's own times. Officially the participant goes 3.700, 3.898 and 3.700 s after the
  code 3, in the row of the mode's deletion or 0.2 to 0.3 s before it. The server deletes the
  car, the actor and the participant together 0.55, 0.25 and 0.20 s after the mode's deletion
  (4.55, 4.20 and 4.10 s after the code 3; the same story case, 160.950, 199.350, 239.950).
  Before this change (server 56722cea) the first two went 4.200 and 4.100 s after their code 3
  (160.600, 199.250): the change moved them by 0.350 and 0.100 s. Why is not looked into.
- The surrendered and busted outcomes of an event patrol car: in no capture; unchanged.
