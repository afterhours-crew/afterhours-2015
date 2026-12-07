# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "wrong-way trace" and "hooning trace" = the police-r13 trace notes of those names, "hooning
#   verifier" = the check run on the hooning trace, "racing trace" = the police-r6 trace of the
#   Racing and Hooning inputs;
#   "speed fit" = the police-r5 fines trace's replay of the traced speed rule on the official
#   racer's speeds (its results list); "E904" = the research record of the road query's branches;
#   addresses are virtual addresses in the game client image;
#   EBX = installed game content; "#34" and the like are object numbers in the EBX of
#   gameplay/cops/illegalactivityplb; captures are named by their research names (drag ep1 to
#   ep4, E1026 ep1/ep3, Manu, MRO ep1/ep2/ep3, TT020 ep4/ep5/ep6); capture times are the
#   capture's clock in seconds, "+" times are seconds from the pursuit's creation.
# TRACED in this file means the spec note or a trace note records the behaviour as traced in the
# client or read in its content; the draft's author read the notes, not the disassembly.
# Official row times are the client capture's times, on the host's 100 ms sends. They come after
# the host's decision, so a row time is evidence for a host time, never the host time itself.

Feature: Police pursuit - offences the police fine
  While a cop is watching a racer, and through the pursuit that follows, the host looks for
  offences: speeding, driving the wrong way, street racing, drifting, donuts, burnouts, and the
  collisions and near misses the racer's game reports. This file says when each offence is
  raised and when it is raised again. What a raised offence costs, when its limit time refuses it
  and when it starts a pursuit are in the features on fines and on how a pursuit starts.

  Background:
    Given a racer with its offence logic (illegalactivityplb), which exists from the first sighting by a cop and through the pursuit
    And "raised" means: the offence is handed to the racer's fine limiter, once per raising
    And the offence queries in these scenarios run at an interval of one host update, using the fixed 32-bit delta of 1/30 s
    And "a rested road query" is a road query with no speed offence in the last 10.0 s, its counted times at 0 and its immediate check off
    And these installed values of the road query: speed limit 70 mph (SpeedLimitOverride), speeding time 0.25 s (SpeedingMinTime), speeding margin 0 mph (SpeedingOverLimit), excessive margin 30 mph (ExcessiveSpeedingOverLimit), speed pause 10.0 s (SpeedingDebounceTime), road distance 10 m (MaxDistToSegment), wrong-way begin 75 m (WrongWayBeginDistance), wrong-way end 30 m (WrongWayEndDistance), wrong-way speed 20 mph (WrongWayMinSpeed)
    And these installed values of the other chains: wrong-way stopwatch 2.0 s, racing poll 0.5 s, drift, donut and burnout delays 2.0 s, donut time 6.0 s, burnout time 2.5 s

  # ----------------------------------------------------------------------------------------------
  # Which events are offences, and when the queries run
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the offence logic's server entity (vtable 0x1422be590) builds an event-id
  #   to FineableAction map (0x1446313e0) and its event handler 0x14462d090 calls onActionDetected
  #   0x144630170 with the mapped action (0x14462d1d6). The keys are the IllegalActivityInterface
  #   events the EBX connects: 1200299389 -> 4, 1223397999 -> 5, 1712874787 -> 7, 328387521 -> 8,
  #   -489209502 -> 9, -155080573 -> 10, 217938054 -> 11, -848996320 -> 12, 1119205172 -> 15,
  #   -996389099 -> 16, 1932898115 -> 17. Spec note 11.15.
  @PUR-OFF-GEN-001
  Scenario Outline: Each event of the offence logic is one offence
    When the offence logic fires its <event> event
    Then the offence <offence> (action <action>) is raised once

    Examples:
      | event             | offence           | action |
      | CopSmash          | CopSmash          | 4      |
      | CopGrind          | CopGrind          | 5      |
      | VehicleCollision  | VehicleCollision  | 7      |
      | VehicleNearMiss   | VehicleNearMiss   | 8      |
      | Speeding          | Speeding          | 9      |
      | ExcessiveSpeeding | ExcessiveSpeeding | 10     |
      | ObeyingSpeedLimit | ObeyingSpeedLimit | 11     |
      | WrongWayDriving   | WrongWayDriving   | 12     |
      | ObjectSmash       | ObjectSmash       | 15     |
      | Racing            | Racing            | 16     |
      | Hooning           | Hooning           | 17     |

  # Evidence [TRACED, INFERRED]: TRACED - the query manager's update 0x14469fb90 calls each query
  #   with a copy of the UpdateInfo whose delta is replaced by f32(interval) x f32(1/30)
  #   (0x14469fc14-0x14469fc23): fixed, not the frame's measured time; the road query adds that
  #   delta to its durations and |v| x delta to its wrong-way distance (0x1446a0d99). Spec note
  #   11.48 item 1. INFERRED - that the manager's update runs once per 1/30 s host frame (the
  #   update pass is not traced, spec note 11.53).
  @PUR-OFF-GEN-002
  Scenario: A query's times advance by 1/30 s per update, whatever the frame took
    Given the road query runs at an interval of one update
    And the racer has been above the speed limit for 0.100 s of counted time
    When one host update runs in a frame that took 0.050 s
    Then the counted time advances by 1/30 s (approximately 0.133 s in total)

  # ----------------------------------------------------------------------------------------------
  # Speed: Speeding, ExcessiveSpeeding and ObeyingSpeedLimit (road query #34)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: road query update 0x1446a0b10: speed = |v| in three dimensions
  #   (0x1446a0d90), mph = speed x 2.23694 (constant 0x142122e08, 0x1446a0dae). Wrong-way trace 1.1.
  @PUR-OFF-SPD-001
  Scenario: The speed is the car's speed in three dimensions, in mph
    Given the racer's velocity is (30.0, 0.0, 40.0) m/s
    When the road query reads the speed
    Then the speed is 111.847 mph

  # Evidence [TRACED, OBSERVED]: TRACED - 0x1446a0b10: while the speed is above the limit plus
  #   SpeedingOverLimit (0) a duration grows by the update's delta; Speeding is raised when it is
  #   above SpeedingMinTime 0.25 s (strict); eight deltas of f32(1/30) are 0.267 s, seven 0.233 s.
  #   Spec note 11.12; E904; speed fit (which takes a new query as rested). OBSERVED - drag ep1:
  #   the offence logic's row at 789.180, the pursuit created on Speeding in the row at 789.482;
  #   213 of 245 official speed fines within -0.2 to +0.6 s of the rule (spec note 11.12).
  @PUR-OFF-SPD-002
  Scenario: Speeding is raised on the eighth update above the limit
    Given a rested road query and the racer on a road at 80.0 mph
    When the racer stays at 80.0 mph for eight host updates
    Then Speeding is raised on the eighth update
    And nothing was raised on the first seven

  # Evidence [TRACED]: the comparison with the limit is strict (speed > limit + 0). E904; speed fit.
  @PUR-OFF-SPD-003
  Scenario: Exactly 70.0 mph is not speeding
    Given the racer is on a road at exactly 70.0 mph
    When 30 host updates run
    Then Speeding is not raised

  # Evidence [TRACED, OBSERVED]: TRACED - 0x1446a0b10: a second duration grows while the speed is
  #   above the limit plus ExcessiveSpeedingOverLimit (30); above 0.25 s ExcessiveSpeeding is raised
  #   with the integer k = trunc((mph - 100) x 0.1) (constant 0x141f26ba4). Spec note 11.12. What
  #   the step adds to the fine (75 + 20k) is PUR-FIN-AMT-002. OBSERVED - drag ep2: amounts 195 at
  #   823.681, 75 at 856.281, 95 at 931.483, 155 at 963.181 and 235 at 973.480, which are steps 6,
  #   0, 1, 4 and 8; the speed fit has 165.1, 105.2, 115.4, 140.6 and 185.6 mph at those rows.
  @PUR-OFF-SPD-004
  Scenario Outline: ExcessiveSpeeding is raised above 100 mph, with a step for every full 10 mph over
    Given a rested road query, and the racer on a road above 100 mph for seven host updates since
    When the eighth update finds the racer at <mph> mph
    Then ExcessiveSpeeding is raised on that update with step <step>

    Examples:
      | mph   | step |
      | 100.5 | 0    |
      | 105.2 | 0    |
      | 115.4 | 1    |
      | 140.6 | 4    |
      | 165.1 | 6    |
      | 185.6 | 8    |

  # Evidence [TRACED]: 0x1446a0b10 tests the excessive duration first; when it has passed, only
  #   ExcessiveSpeeding is raised and all three durations are cleared. E904 ("excessive ... with
  #   precedence"); speed fit.
  @PUR-OFF-SPD-005
  Scenario: Above 100 mph only ExcessiveSpeeding is raised, not Speeding as well
    Given a rested road query and the racer on a road at 120.0 mph
    When the racer stays at 120.0 mph for eight host updates
    Then ExcessiveSpeeding is raised on the eighth update
    And Speeding is not raised

  # Evidence [TRACED, OBSERVED]: TRACED - a Speeding or ExcessiveSpeeding stores the time in both
  #   pause slots and clears the durations; while no more than SpeedingDebounceTime 10.0 s has
  #   passed since a slot's time (strict, compared in double precision) the durations of that slot
  #   are not counted. E904; speed fit. With updates on a grid of exactly 1/30 s the 301st update
  #   is the first past 10.0 s and the 308th raises: 10.267 s. OBSERVED - drag ep2 Speeding rows
  #   890.383, 900.780, 910.982, 921.484 (10.2 to 10.5 s apart, on the 100 ms sends). The official
  #   host's clock values are not known, so the tie at exactly 10.0 s is not shown by a capture.
  @PUR-OFF-SPD-006
  Scenario: After a speeding offence nothing about speed is raised for 10.0 s
    Given Speeding was raised by a host update and the racer stays on a road at 80.0 mph
    And the host updates are exactly 1/30 s apart
    When 308 more host updates run
    Then no Speeding, ExcessiveSpeeding or ObeyingSpeedLimit is raised in the first 307
    And Speeding is raised on the 308th, 10.267 s after the first

  # Evidence [TRACED, OBSERVED]: TRACED - 0x1446a0b10: while the speed is not above the limit and
  #   more than 10.0 s have passed since the second pause slot's time, a third duration grows;
  #   above 0.25 s ObeyingSpeedLimit is raised and only the second slot takes the time. E904; speed
  #   fit. OBSERVED - drag ep2 ObeyingSpeedLimit 50 at 834.083 (42.4 mph) and 941.679 (63.7 mph);
  #   MRO ep2's creation snapshot holds an ObeyingSpeedLimit 50 from before its Racing trigger
  #   (spec note 11.13).
  @PUR-OFF-SPD-007
  Scenario: ObeyingSpeedLimit is raised on the eighth update at or below the limit
    Given a rested road query and the racer on a road at 42.0 mph
    When the racer stays at 42.0 mph for eight host updates
    Then ObeyingSpeedLimit is raised on the eighth update
    And nothing was raised on the first seven

  # Evidence [TRACED, OBSERVED]: TRACED - a Speeding stores its time in the second pause slot too
  #   (as PUR-OFF-SPD-006). OBSERVED - drag ep3: Speeding at 1164.984, the next ObeyingSpeedLimit
  #   at 1175.183 (10.2 s), at 65.4 mph in the speed fit.
  @PUR-OFF-SPD-008
  Scenario: Slowing down after a Speeding brings no ObeyingSpeedLimit for 10.0 s
    Given Speeding was raised and the racer slows to 40.0 mph at once
    When 9.9 s of host updates have run since the Speeding
    Then ObeyingSpeedLimit has not been raised

  # Evidence [TRACED, OBSERVED]: TRACED - an ObeyingSpeedLimit stores its time in the second pause
  #   slot only, so the speeding durations go on counting. E904 ("End notification updates its own
  #   debounce timestamp, not start's"). OBSERVED - drag ep2: ObeyingSpeedLimit at 941.679, Speeding
  #   at 942.682; drag ep3: 1175.183 then 1176.783, and 1218.185 then 1221.587.
  @PUR-OFF-SPD-009
  Scenario: An ObeyingSpeedLimit does not pause Speeding
    Given ObeyingSpeedLimit was raised by a host update, and no speeding offence in the 10.0 s before it
    When the racer then drives at 80.0 mph for eight host updates
    Then Speeding is raised on the eighth of them

  # Evidence [TRACED]: the EBX connects Float #20 (70.0) to the road query's SpeedLimitOverride
  #   (property 0x6fb04a23); a strictly positive override replaces the lane's own SpeedLimit
  #   (E904). Spec note 11.12, 11.16.
  @PUR-OFF-SPD-010
  Scenario: The limit is 70 mph on every road, whatever the road's own limit
    Given a rested road query and the racer on a road whose own speed limit is 35 mph
    When the racer drives at 60.0 mph for 30 host updates
    Then Speeding is not raised
    And ObeyingSpeedLimit is raised on the eighth update

  # Evidence [TRACED, OBSERVED]: TRACED - with the road query's immediate-check flag (+0x1b4) set, the
  #   update raises ExcessiveSpeeding or Speeding from the speed alone, without the 0.25 s, and
  #   the flag is cleared after an on-road pass (0x1446a10cd). E904; spec note 11.50. Where the
  #   flag is set is not found. OBSERVED - TT020 ep5: the pursuit's ExcessiveSpeeding entry is 95
  #   (step 1), the racer at 116.7 mph at the offence logic's creation 0.203 s before (spec note 11.50).
  @PUR-OFF-SPD-011
  Scenario: With the immediate check on, a speeding racer is raised on the first update
    Given the road query's immediate check is on and it has no speed offence in the last 10.0 s
    And the racer is on a road at 116.7 mph
    When one host update runs
    Then ExcessiveSpeeding is raised on that update with step 1
    And the immediate check is off after it

  # ----------------------------------------------------------------------------------------------
  # On the road or off it (the road query's lane)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the lane search 0x14410d2b0 takes the lanes of the 3 x 3 cells of 100 m
  #   around the car (cell = clamp(trunc((trunc(x) + 10000) / 100), 0, 200), no radius); the
  #   closure 0x14410f750 keeps the lane whose curve point Q has the smallest distance with the
  #   height difference weighted five times (constant 0x141f28a9c). Wrong-way trace 1.2.
  @PUR-OFF-ROAD-001
  Scenario: The racer's lane is the nearest one, with height counting five times
    Given lane A's nearest point is 6.0 m beside the racer at the racer's height
    And lane B's nearest point is 2.0 m below the racer and 1.0 m beside it
    When the road query looks for the racer's lane
    Then the racer's lane is lane A

  # Evidence [TRACED]: 0x144111810 gives the plain three-dimensional distance from the car to the
  #   lane's curve point; at or above MaxDistToSegment 10 the off-road branch 0x1446a12a4 runs
  #   (0x1446a0d48-0x1446a0d5e): it clears the three durations and the wrong-way distance and ends
  #   a wrong-way state. Wrong-way trace 1.3; E904.
  @PUR-OFF-ROAD-002
  Scenario: Ten metres or more from the lane is off the road, and the counts start again
    Given a rested road query, and the racer on a road at 80.0 mph for seven host updates since
    When an update finds the racer exactly 10.0 m from its lane's nearest point
    And the racer is back within 10 m, still at 80.0 mph, on the next update
    Then Speeding is not raised on either of those updates
    And Speeding is raised on the eighth update back on the road, counting the first one back as the first

  # Evidence [TRACED]: as PUR-OFF-ROAD-002: the off-road branch raises nothing but the wrong-way
  #   end. Wrong-way trace 1.3.
  @PUR-OFF-ROAD-003
  Scenario: Nothing about speed or direction is raised off the road
    Given the racer drives at 150 mph and stays 10 m or more from its lane's nearest point
    When 300 host updates run
    Then no Speeding, ExcessiveSpeeding, ObeyingSpeedLimit or WrongWayDriving is raised

  # Evidence [TRACED]: with no candidate lane in the 3 x 3 cells the update returns before any
  #   state change (0x1446a0c8b, 0x1446a0ccb). Wrong-way trace 1.3; E904 ("Missing road preserves
  #   state").
  @PUR-OFF-ROAD-004
  Scenario: With no lane in reach the road query keeps its counts
    Given a rested road query, and the racer on a road at 80.0 mph for seven host updates since
    When one update finds no lane in the nine cells around the racer
    And the next update finds the racer on a road at 80.0 mph
    Then nothing is raised on the update without a lane
    And Speeding is raised on the next update

  # ----------------------------------------------------------------------------------------------
  # Driving the wrong way (road query #34 and StopWatch #35)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: 0x1446a111e reads the lane's direction; for a Forward lane (1) the racer is
  #   wrong when the lane's unit tangent at the lane point dotted with the unit velocity is below
  #   -0.8 (constant 0x142033880), for a Backward lane (2) the same with the tangent negated.
  #   Wrong-way trace 1.4.
  @PUR-OFF-WW-001
  Scenario Outline: On a one-way lane the racer is wrong when it drives against the lane
    Given the racer is on a <lane> lane at 50 mph
    And the cosine between its direction of travel and the direction the lane's curve runs (its tangent) is <cosine>
    When the road query tests the direction
    Then the racer is <result>

    Examples:
      | lane     | cosine | result                  |
      | Forward  | -1.0   | going the wrong way     |
      | Forward  | -0.81  | going the wrong way     |
      | Forward  | -0.8   | not going the wrong way |
      | Forward  | 1.0    | not going the wrong way |
      | Backward | 1.0    | going the wrong way     |
      | Backward | 0.8    | not going the wrong way |
      | Backward | -1.0   | not going the wrong way |

  # Evidence [TRACED]: for an Any lane (3) the racer is wrong when the car's side axis (transform
  #   row 0) dotted with the unit vector from the car to the lane point is below -0.4 (constant
  #   0x141f7c81c) and the car's forward axis (row 2) dotted with the unit velocity is not
  #   negative. Wrong-way trace 1.4. Which side that is in the world is not worked out in the
  #   trace notes, so the steps keep the trace's terms.
  @PUR-OFF-WW-002
  Scenario Outline: On a two-way lane the racer is wrong on the far side of it, moving forward
    Given the racer is on a two-way (Any) lane at 50 mph
    And the car's side axis has cosine <side> with the direction from the car to the lane point
    And the car's forward axis has cosine <forward> with its direction of travel
    When the road query tests the direction
    Then the racer is <result>

    Examples:
      | side  | forward | result                  |
      | -0.5  | 1.0     | going the wrong way     |
      | -0.4  | 1.0     | not going the wrong way |
      | 0.5   | 1.0     | not going the wrong way |
      | -0.5  | 0.0     | going the wrong way     |
      | -0.5  | -0.5    | not going the wrong way |

  # Evidence [TRACED]: the direction test runs only when mph > WrongWayMinSpeed 20 (0x1446a10da,
  #   jbe). Wrong-way trace 1.4.
  @PUR-OFF-WW-003
  Scenario: At 20 mph or less nothing counts as going the wrong way
    Given the racer drives against a Forward lane at exactly 20.0 mph
    When 600 host updates run
    Then WrongWayDriving is not raised

  # Evidence [TRACED, OBSERVED]: TRACED - every on-road update adds speed x delta to the wrong-way
  #   distance (0x1446a0d99); while the wrong-way state is off, an update not going the wrong way
  #   sets it to 0, and one going the wrong way with the distance above WrongWayBeginDistance 75
  #   (strict) fires the begin event 0x25a281e7 and sets it to 0 (0x1446a126a-0x1446a1286); the
  #   EBX connects the begin to WrongWayDriving. Wrong-way trace 1.5; E904. At 24.0 m/s the 93rd
  #   update reaches 74.4 m and the 94th 75.2 m. OBSERVED - 127 of the 129 official WrongWay fines
  #   fit the rule within 1.0 s (wrong-way trace 3).
  @PUR-OFF-WW-004
  Scenario: WrongWayDriving is raised after more than 75 m against the traffic
    Given the racer starts driving against a Forward lane at a steady 24.0 m/s (53.7 mph)
    When 94 host updates have run
    Then WrongWayDriving is raised on the 94th update
    And WrongWayDriving was not raised on the first 93

  # Evidence [TRACED]: as PUR-OFF-WW-004: an update not going the wrong way sets the distance to 0
  #   while the state is off. Wrong-way trace 1.5.
  @PUR-OFF-WW-005
  Scenario: One update the right way starts the 75 m again
    Given the racer has driven 74.4 m against a Forward lane in 93 host updates
    When one update finds it not going the wrong way
    And it then drives against the lane again at 24.0 m/s
    Then WrongWayDriving is not raised before the 94th update of the new stretch

  # Evidence [TRACED]: while the wrong-way state is on, an update going the wrong way sets the
  #   distance to 0; otherwise the end event 0xb27589ef fires when the distance is above
  #   WrongWayEndDistance 30 (strict) or mph is below WrongWayMinSpeed (strict)
  #   (0x1446a1237-0x1446a1254). Wrong-way trace 1.5; E904. At 24.0 m/s the 37th update reaches
  #   29.6 m and the 38th 30.4 m.
  @PUR-OFF-WW-006
  Scenario: The wrong-way state ends after more than 30 m the right way
    Given the racer is in the wrong-way state and the last update found it going the wrong way
    When it then drives the right way at a steady 24.0 m/s
    Then the wrong-way state ends on the 38th update of driving the right way
    And it has not ended on the 37th

  # Evidence [TRACED]: as PUR-OFF-WW-006 (mph below WrongWayMinSpeed, strict). E904 ("low speed
  #   ends wrong-way with minimum equality preserved").
  @PUR-OFF-WW-007
  Scenario Outline: Slowing below 20 mph ends the wrong-way state
    Given the racer is in the wrong-way state and has gone 5.0 m since its last wrong-way update
    When an update finds it on the road at <mph> mph
    Then the wrong-way state <result>

    Examples:
      | mph  | result       |
      | 19.9 | ends         |
      | 20.0 | does not end |

  # Evidence [TRACED]: the off-road branch 0x1446a12a4 sends the end event if the wrong-way state
  #   was on. Wrong-way trace 1.3.
  @PUR-OFF-WW-008
  Scenario: Leaving the road ends the wrong-way state
    Given the racer is in the wrong-way state
    When an update finds it 10.0 m or more from its lane's nearest point
    Then the wrong-way state ends on that update

  # Evidence [TRACED, OBSERVED]: TRACED - EBX: the begin event starts StopWatch #35 (TriggerOnTime
  #   2.0); its trigger raises WrongWayDriving and resets it. The stopwatch adds each update's
  #   delta in 32-bit floats and triggers past 2.0 (strict): 60 deltas of f32(1/30) are no more
  #   than 2.0, so it triggers on the 61st update (2.033 s). Spec note 11.48 item 1; wrong-way
  #   trace 1.6. OBSERVED - with WrongWayDriving's 3 s limit time every second raising is fined:
  #   the official gaps between 3.95 and 4.15 s are 4.0 s (9) and 4.1 s (12) on the 100 ms sends,
  #   which 122 updates (4.067 s) give and 120 updates do not. Spec note 11.48.
  @PUR-OFF-WW-009
  Scenario: While the wrong-way state lasts, WrongWayDriving is raised again every 61 updates
    Given WrongWayDriving was raised when the wrong-way state began
    And the racer keeps going the wrong way
    When 122 more host updates run
    Then WrongWayDriving is raised again on the 61st and on the 122nd of them
    And on no other of them

  # Evidence [TRACED]: EBX: the end event stops and resets StopWatch #35. Spec note 11.16;
  #   wrong-way trace 1.6.
  @PUR-OFF-WW-010
  Scenario: After the wrong-way state ends, WrongWayDriving is not raised again
    Given the wrong-way state began 40 host updates ago
    When the wrong-way state ends
    And 200 more host updates run with the racer going the right way
    Then WrongWayDriving is not raised in them

  # ----------------------------------------------------------------------------------------------
  # Street racing (CompareBool #6 and Delay #11)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, INFERRED]: TRACED - EBX: Or #23 over two ParticipantContextReporters (#25
  #   and #24, categories "authoredevent" and "spontaneousevent" in the installed content) feeds
  #   CompareBool #6, whose OnTrue raises Racing; Delay #11 (0.5 s) re-polls it, re-armed on either
  #   result. Spec note 11.16. INFERRED - when the racer's participant counts as in such a
  #   context: taken as "in an event's race, after the countdown and before its own finish" from
  #   official offence logics inside races that started no pursuit during the intro or after the
  #   finish (Manu plb 1142 and 4319, E1026 plb 2943); the reporter itself is not traced.
  @PUR-OFF-RACE-001
  Scenario: A racer in a race is raised Racing at a poll
    Given the racer is racing in an event, after its countdown and before its finish
    When the offence logic polls the racing state
    Then Racing is raised

  # Evidence [TRACED]: EBX: only CompareBool #6's OnTrue goes to Racing; OnFalse only re-arms the
  #   Delay. Spec note 11.16.
  @PUR-OFF-RACE-002
  Scenario: A racer that is not in a race is never raised Racing
    Given the racer is in free roam, in no event
    When the offence logic polls the racing state for 20.0 s
    Then Racing is not raised

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026 ep1: the offence logic's row at 175.690, its
  #   first Racing fine's row at 176.190 (0.500 s); MRO ep1: 535.647 and 536.241 (0.594 s, on the
  #   100 ms sends); no official first Racing comes in the logic's creation row (racing trace; the
  #   "+0.5 s fit" of spec note 11.16); E1026 ep3's creation at 447.294 fits the tenth poll of the
  #   logic created at 442.294 only if no Racing is raised at the creation (spec note 11.30). INFERRED -
  #   the rule "none at the creation, the first at the first re-poll": it contradicts the plain
  #   reading of the EBX (the logic's enable drives CompareBool #6 directly) and why the client
  #   does not raise there is not traced. Spec note 11.16, 11.17.
  @PUR-OFF-RACE-003
  Scenario: The first Racing offence is raised on the first poll after creation
    Given the racer is racing in an event
    When a cop's first sighting creates the racer's offence logic
    Then Racing is not raised at the creation
    And Racing is raised when the 0.5 s delay first polls the racing state

  # Evidence [TRACED, OBSERVED]: TRACED - EBX: Delay #11's Out goes to CompareBool #6's In, and
  #   both of its results go to the Delay's In, so the poll repeats for as long as the logic
  #   lives. Spec note 11.16. OBSERVED - with Racing's 10 s limit time the eleven official
  #   in-pursuit Racing fines are 10.2 to 10.8 s apart (E1026 913.891 -> 924.094 -> 934.587 ->
  #   945.187 -> 955.601; MRO 590.049 -> 600.449). Spec note 11.43. Those gaps are on no fixed
  #   0.5 s grid; which update each poll falls on is not traced (see the closing list).
  @PUR-OFF-RACE-004
  Scenario: While the racer races, Racing is raised again at every later poll
    Given the racer is racing in an event and Racing was raised at a poll
    When the racer is still racing at the next poll
    Then Racing is raised again at that poll

  # ----------------------------------------------------------------------------------------------
  # Drifting (CompareBool #5, Delays #12 and #13)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: EBX: the offence logic's own SimpleDriftScoringLogic gives IsDrifting =
  #   (speed >= 10.0 m/s) and (curve of the drift angle > 0), the curve being 0 up to 0.15 rad;
  #   the drift angle is atan(sideways speed / |forward speed|) in the car's axes. Hooning trace 1.
  @PUR-OFF-DRIFT-001
  Scenario Outline: The racer drifts at 10 m/s or more with a drift angle above 0.15 rad
    Given the racer's speed is <speed> m/s and its drift angle is <angle> rad
    When the offence logic reads whether the racer drifts
    Then the racer <result>

    Examples:
      | speed | angle | result         |
      | 10.0  | 0.20  | drifts         |
      | 9.9   | 0.20  | does not drift |
      | 20.0  | 0.15  | does not drift |
      | 20.0  | 0.16  | drifts         |
      | 20.0  | -0.20 | drifts         |

  # Evidence [TRACED, OBSERVED]: TRACED - EBX: IsDrifting turning true starts Delay #12 (2.0 s),
  #   whose Out raises Hooning. The delay counts down in 32-bit floats: 2.0 less f32(1/30) is at
  #   or below 0 on the 61st decrement, and the update of the start makes the first. Spec note
  #   11.39; hooning trace 1. OBSERVED - drag ep4: a drift worked out from the official poses as
  #   2441.908 to 2443.941 (2.033 s, one update over) is fined at 2443.997 (hooning verifier); all
  #   62 official Hooning fines with poses fit the drift chain alone (hooning trace).
  @PUR-OFF-DRIFT-002
  Scenario: A drift is raised Hooning on its 61st update, 2.0 s after it started
    Given the racer starts drifting on a host update
    When the racer is still drifting on the 60th update after that one
    Then Hooning is raised once on that update, 2.0 s after the start
    And nothing was raised before it

  # Evidence [TRACED, OBSERVED]: TRACED - in one update the query pass (priority 1, sorted insert
  #   0x37ab9a0) runs before the delay pass (priority 11), and CompareBool #5's OnFalse resets
  #   Delay #12 inside the query pass, so a delay due on the update where the drift ends is
  #   cancelled. Spec note 11.39. OBSERVED - drag ep2: a drift worked out from the official poses
  #   as 868.441 to 870.408 (1.967 s, one update under) has no fine (hooning verifier); no capture
  #   holds a drift of exactly 60 updates, so the order of the two passes rests on the trace alone.
  @PUR-OFF-DRIFT-003
  Scenario: A drift that ends on the update its 2.0 s come due is not raised
    Given the racer starts drifting on a host update and drifts for exactly 60 updates
    When the 61st update finds the racer no longer drifting
    Then Hooning is not raised on that update or after it

  # Evidence [TRACED, INFERRED, OBSERVED]: TRACED - EBX: Delay #12's Out starts Delay #13 (2.0 s),
  #   whose Out raises Hooning and restarts #13. INFERRED - the period of 60 updates: #13 is
  #   restarted inside the delay pass and visited again on the same update; that needs the
  #   acquisition's 0.1 s drift loops, not traced. Spec note 11.39. OBSERVED - drag ep3 Hooning
  #   rows 1191.283, 1193.482, 1195.283 and 1246.585, 1248.386 (hooning trace 3).
  @PUR-OFF-DRIFT-004
  Scenario: While the drift lasts, Hooning is raised again every 60 updates
    Given Hooning was raised on a drift's 61st update
    When the racer keeps drifting for 120 more updates
    Then Hooning is raised once on the 60th and once on the 120th of them
    And on no other of them

  # Evidence [TRACED]: EBX: CompareBool #5's OnFalse resets Delays #12 and #13. Spec note 11.39;
  #   hooning trace 1.
  @PUR-OFF-DRIFT-005
  Scenario: A new drift needs its own 61 updates
    Given Hooning was raised for a drift and the drift then ended
    When the racer starts a new drift 10 updates later
    Then Hooning is not raised before the 61st update of the new drift

  # Evidence [TRACED, OBSERVED]: TRACED - the offence logic's drift instance starts false at the logic's
  #   creation, so the chain starts there. Spec note 11.39; hooning trace 1 and 2. OBSERVED - no drift Hooning
  #   between an offence logic's creation and its pursuit's creation on the 22 pose episodes.
  @PUR-OFF-DRIFT-006
  Scenario: A drift already under way when the offence logic is created counts from the creation
    Given the racer has been drifting for 3.0 s
    When a cop's first sighting creates the racer's offence logic
    Then Hooning is not raised in the first 60 updates after the creation

  # ----------------------------------------------------------------------------------------------
  # Donuts and burnouts (CompareFloat #7 and #8, Delays #9 and #10, the splitters)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: EBX: donut query #30's TimeInDonut feeds CompareFloat #7 (B 6.0), burnout
  #   query #29's time feeds #8 (B 2.5), both on property change; #7's "A>B" impulses four
  #   EventSplitters (#14, #16, #17, #19), #8's two (#15, #18), each into Hooning. The compare's
  #   handler 0x1437a74e0 fires only predicates newly true, so "A>B" fires once at the crossing;
  #   the splitter's handler 0x143962090 fires one OnImpulse per impulse (RunOnce false on all
  #   six). Spec note 11.44 item 3; hooning trace 1. No official capture shows a donut or burnout
  #   fine.
  @PUR-OFF-HOON-001
  Scenario Outline: A <stunt> held past <seconds> s is raised Hooning <count> times at once
    Given the racer's <stunt> time was at or below <seconds> s on the last host update
    When a host update finds it above <seconds> s
    Then Hooning is raised <count> times on that update

    Examples:
      | stunt   | seconds | count |
      | donut   | 6.0     | 4     |
      | burnout | 2.5     | 2     |

  # Evidence [TRACED]: 0x1437a74e0: relation 1 (A > B) is strict; an A equal to B is relation 2,
  #   which is not "A>B". Spec note 11.44 item 3.
  @PUR-OFF-HOON-002
  Scenario Outline: A <stunt> of exactly <seconds> s is not raised
    Given the racer's <stunt> time rises to exactly <seconds> s and the <stunt> then ends
    When the host updates run
    Then Hooning is not raised

    Examples:
      | stunt   | seconds |
      | donut   | 6.0     |
      | burnout | 2.5     |

  # Evidence [TRACED]: 0x1437a74e0 fires "A>B" only when the stored relation was not already
  #   "A > B". Spec note 11.44 item 3 (the earlier reading "on every change above B" is corrected
  #   there).
  @PUR-OFF-HOON-003
  Scenario: A donut time that keeps rising above 6.0 s raises nothing more between the repeats
    Given Hooning was raised four times when the donut time passed 6.0 s
    When the donut time rises further in each of the next 59 host updates
    Then Hooning is not raised in them

  # Evidence [TRACED, INFERRED]: TRACED - EBX: "A>B" starts Delay #9 (donut) or #10 (burnout),
  #   2.0 s; the Delay's Out restarts it and impulses the same splitters. Spec note 11.44 item 3.
  #   INFERRED - the period of 60 updates, the drift chain's same-update restart (as
  #   PUR-OFF-DRIFT-004).
  @PUR-OFF-HOON-004
  Scenario Outline: A <stunt> that goes on is raised Hooning <count> times again every 2.0 s
    Given Hooning was raised <count> times when the <stunt> time passed <seconds> s
    When the <stunt> goes on for 120 more host updates
    Then Hooning is raised <count> times on the 60th and <count> times on the 120th of them
    And on no other of them

    Examples:
      | stunt   | seconds | count |
      | donut   | 6.0     | 4     |
      | burnout | 2.5     | 2     |

  # Evidence [TRACED]: EBX: #7's and #8's "A<=B" resets Delay #9 and #10; 0x1437a74e0 fires
  #   "A<=B" when the relation leaves "A > B". Spec note 11.44 item 3.
  @PUR-OFF-HOON-005
  Scenario Outline: The end of a <stunt> stops its repeats
    Given Hooning was raised when the <stunt> time passed <seconds> s
    When the <stunt> ends 30 host updates later and its time goes back to 0 s
    Then Hooning is not raised again until a <stunt> time passes <seconds> s anew

    Examples:
      | stunt   | seconds |
      | donut   | 6.0     |
      | burnout | 2.5     |

  # ----------------------------------------------------------------------------------------------
  # Collisions and near misses the racer's game reports
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - every official fine of these four kinds follows a
  #   call of the racer's client on the offence logic: call 4 before 40 of 40 CopSmash fines
  #   (0.08 to 0.54 s, median 0.16), call 8 before 36 of 36 VehicleCollision fines, call 1 before
  #   60 of 60 ObjectSmash fines (spec note 11.2); call 2 (ten of ten read as selector 2, method
  #   0) before drag ep4's five VehicleNearMiss fines, by 0.158, 0.130, 0.300, 0.099 and 0.129 s
  #   (spec note 11.24, 11.25). INFERRED - that the call raises the corresponding offence. The host's
  #   receipt time and the step from that call to the server event are not traced (spec note 11.15).
  @PUR-OFF-RPT-001
  Scenario Outline: A <report> report from the racer's game is raised as <offence>
    Given the racer is pursued and the chase is on
    When the racer's game reports a <report> on the offence logic (call <call>)
    Then the host raises <offence> for that racer

    Examples:
      | report                         | call | offence          |
      | hit on a cop                   | 4    | CopSmash         |
      | hit on another vehicle         | 8    | VehicleCollision |
      | smashed object                 | 1    | ObjectSmash      |
      | near miss                      | 2    | VehicleNearMiss  |

  # Evidence [OBSERVED]: in the nine official fixtures the collision and near-miss fines have a
  #   corresponding report before them (spec note 11.2; near-miss selector in 11.24 and 11.25).
  #   The recordings show charged fines, not internal offences that were refused.
  @PUR-OFF-RPT-002
  Scenario: Each recorded collision or near-miss fine follows a matching report
    Given the nine recorded pursuit fixtures used for the fine comparison
    When a CopSmash, VehicleCollision, ObjectSmash or VehicleNearMiss fine is charged
    Then a matching client report precedes the fine

# Not specified here, for want of exact evidence (spec note 11.15, 11.39, 11.43, 11.48, 11.53):
#   - which of the racer's reported positions and speeds the host holds on each update (the
#     host's receipt times are in no capture): the cause of the unreproduced official rows
#     drag ep3 WrongWay +79.800 and drag ep4 WrongWay +115.394 and ObeyingSpeedLimit +1,154.704;
#   - the road query's state in a newly created offence logic: where its immediate check is set
#     is not found (E904, spec note 11.50), so whether the first speed offence of a new logic
#     waits the 0.25 s is open (drag ep1 has 0.30 s between the logic's row and the pursuit's;
#     TT020 ep4 and ep5 look decided in the logic's creation frame);
#   - which update each Racing poll falls on: the 0.5 s Delay fires on its 16th 32-bit decrement
#     (0.533 s), the first Racing is observed 0.5 s after the creation, and the official in-pursuit
#     repeats are 10.2 to 10.8 s apart on no fixed grid; the Delay's re-arm and the compare's
#     evaluation are not traced;
#   - when a participant counts as racing (the two context reporters), beyond PUR-OFF-RACE-001's inference;
#   - CopGrind: mapped (PUR-OFF-GEN-001) but never seen in a capture, and no client call is known for it;
#   - the step from a client's report to the offence, and the content of the reports (the near
#     miss's 135-bit argument is not decoded); three official reports while the pursuit was
#     spotted were not fined (drag ep2 +3.081, MRO ep3 +5.783 and +6.050): unexplained;
#   - how the donut time and the burnout time are measured (the two queries' own rules: the style
#     scoring's), and how the host gets the car's sideways and forward speed for the drift angle;
#   - the order, within one host frame, of the offence logic's offences and the pursuit's own
#     update (not traced);
#   - MRO ep3's Hooning rows at 2641.771 and 2643.773, which hang on a one-update drift flicker.
# Elsewhere: amounts, the raise for near cops, limit times and the periodic fine (pursuit fines);
# the offence logic's lifetime, an offence nobody watches (PUR-TRG-MEM-001) and which offences
# start a pursuit (how a pursuit starts); no fines in a cooldown (PUR-COOL-010);
# Spotted (PUR-SPOT-011); CopJoin (cops joining); RoadblockDeploy and RoadblockSmash (roadblocks).
