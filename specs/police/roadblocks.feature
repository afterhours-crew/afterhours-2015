# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "roadblocks trace" = the police-r13 roadblocks trace notes, and "its verification" = the
#   second pass that re-read the same code and corrected the trace (both summarised in spec note 11.38);
#   client addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names (MRO ep3, drag ep4);
#   MRO ep3 times are seconds from the pursuit's creation (capture clock 2462.069) unless a capture
#   clock is given; rows are capture row numbers.
# TRACED in this file means the spec note or the roadblocks trace records the behaviour as traced in
# the client; the draft's author read those notes, not the disassembly.
# Official row times are the client capture's times, a network trip after the host's decision, so a
# row time is evidence for a host time, never the host time itself.

Feature: Police pursuit - roadblocks
  The world holds 210 roadblocks placed by the game's makers, all of them put away at first. While a
  racer is pursued, the host looks every half second for roadblocks ahead of the racer, between 100 m
  and 600 m away, and deploys some of them by a roll of its random sequence, more often at higher
  heat. A racer is fined once for each roadblock deployed for it and once for each breakable roadblock
  it drives through. A deployed roadblock is put away again once no pursued racer is within 600 m and
  no player is within 100 m of it.

  Background:
    Given these installed values: scan period 0.5 s (UpdatePeriod 5.0 times 0.1), least distance 100 m (MinDistanceToPlayer), greatest distance 600 m (MaxDistanceToPlayer), despawn time 15 s (DespawnTimeout)
    And every roadblock is of one kind: Smashable (type 1), Static (type 2), SuperStatic (type 3), Staggered (type 4) or Spikestrip (type 5)
    And a roadblock's state is one of: put away (at first, and state 1 once removed), deployed (state 2) or hit (state 3)
    And "a deployed roadblock" is a roadblock in state 2 or 3
    And "a record" is what the host keeps for one pursued racer: the car's position in this frame and in the frame before, a heat index, a teleport time, the roadblocks deployed for it and the roadblocks it has smashed
    And "a player" is the car of any human in the session, pursued or not
    And "the host frame" is one run of the roadblock manager's update with its frame time dt
    And "a scan" is the part of a host frame that deploys roadblocks and queues their removal

  # ----------------------------------------------------------------------------------------------
  # The installed roadblocks and the installed chances
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: EBX - each levels/genesis01/D?_Cops sub-world links its roadblock prefabs to
  #   the RoadblockManager (source fields D1 1979916195, D2 555723104, D3 -978418143, D4 -11996954);
  #   counts re-read by the verification. Spec note 11.38.
  @PUR-RBL-CFG-001
  Scenario Outline: District <district> has <count> roadblocks
    When the host reads the installed roadblocks of district <district>
    Then it knows <count> roadblocks there

    Examples:
      | district | count |
      | D1       | 52    |
      | D2       | 67    |
      | D3       | 50    |
      | D4       | 41    |

  # Evidence [TRACED]: EBX RoadblockEntityData.RoadBlockType of the 210 roadblocks (1 Smashable,
  #   2 Static, 3 SuperStatic, 4 Staggered, 5 Spikestrip) and UseFacingAngle. Spec note 11.38.
  @PUR-RBL-CFG-002
  Scenario: The 210 installed roadblocks by kind
    When the host reads the installed roadblocks of the four districts
    Then 51 are Smashable, 69 Static, 9 SuperStatic, 13 Staggered and 68 Spikestrip
    And 146 of them deploy only towards a racer in front of them (UseFacingAngle)

  # Evidence [TRACED]: EBX gameplay/cops/copsinstanceprefab object #4 (RoadblockManagerEntityData):
  #   one spawn probability array per kind over heat indexes 0 to 10, re-read by the verification.
  #   The manager's constructor 0x1447471a0 keeps the five arrays (+0x140 to +0x160). Spec note 11.38.
  @PUR-RBL-CFG-003
  Scenario Outline: The installed chance of each kind at heat index <heat>
    When the host reads the installed chances at heat index <heat>
    Then the chance of a Smashable is <smashable>
    And the chance of a Static is <static>
    And the chance of a Spikestrip is <spikestrip>
    And the chance of a Staggered is <staggered>
    And the chance of a SuperStatic is <superstatic>

    Examples:
      | heat | smashable | static | spikestrip | staggered | superstatic |
      | 0    | 0.0       | 0.0    | 0.0        | 0.0       | 0.0         |
      | 1    | 0.0       | 0.0    | 0.0        | 0.0       | 0.0         |
      | 2    | 0.0       | 0.0    | 0.0        | 0.0       | 0.0         |
      | 3    | 0.0       | 0.0    | 0.0        | 0.0       | 0.0         |
      | 4    | 0.4       | 0.0    | 0.0        | 0.0       | 0.0         |
      | 5    | 0.5       | 0.2    | 0.0        | 0.0       | 0.0         |
      | 6    | 0.6       | 0.4    | 0.0        | 0.0       | 0.0         |
      | 7    | 0.8       | 0.6    | 0.3        | 0.0       | 0.0         |
      | 8    | 1.0       | 0.8    | 0.6        | 0.9       | 1.0         |
      | 9    | 1.0       | 1.0    | 1.0        | 1.0       | 1.0         |
      | 10   | 1.0       | 1.0    | 1.0        | 1.0       | 1.0         |

  # Evidence [TRACED]: roadblock geometry 0x14453d630 (called from 0x144711c40): entity+0x190 is the
  #   linked box's (OBBData, field 0x5d67851f) centre; +0x1a0 the plane (the entity's forward, row 2
  #   of its world transform, with d = -forward . centre); +0x1b0 the square of max(hx, hz), the
  #   larger of the box's half width and half depth, times 10.0 (0x141f2d5d0) for a Spikestrip.
  #   Spec note 11.38.
  @PUR-RBL-CFG-004
  Scenario Outline: A <kind> roadblock's line and reach come from its installed box
    Given a <kind> roadblock whose installed box has a half width of 3.0 m, a half height of 9.0 m and a half depth of 4.0 m
    When the host reads that roadblock
    Then the roadblock's centre is the centre of the box
    And the roadblock's line is the plane through that centre, square to the roadblock's forward
    And the roadblock's reach is <reach> m

    Examples:
      | kind       | reach |
      | Smashable  | 4.0   |
      | Spikestrip | 40.0  |

  # ----------------------------------------------------------------------------------------------
  # The records of the pursued racers
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, INFERRED]: TRACED - a record is added by 0x1447523b0 -> 0x144752bf0 from the
  #   manager's participant-added interface (+0x30, 0x144750480) and its handler of event 0x91c65904;
  #   the escape mode removes it (0x144752a30, called at 0x14466393f, 0x14466aedb and 0x14466be39).
  #   Which group or event adds the pursued racer is not resolved. INFERRED - "from the pursuit's
  #   creation to its outcome", from MRO ep3: the outcome frame (row 143214, +298.508) is a scan
  #   frame and the next row (143220, +298.607) carries the last two removals, which is what a record
  #   gone at the outcome gives. Spec note 11.38, 11.49.
  @PUR-RBL-REC-001
  Scenario: A pursued racer has a record at the pursuit's creation
    When a pursuit of a racer is created
    Then the host keeps a record for that racer

  # Evidence [TRACED, INFERRED]: the escape mode's outcome paths call the roadblock
  #   manager's record removal (0x144752a30); the last two removals in MRO ep3 are consistent
  #   with the record gone at the outcome (spec note 11.38, 11.49).
  @PUR-RBL-REC-007
  Scenario: A racer's record ends with the pursuit
    Given the host has a roadblock record for the pursued racer
    When that pursuit reaches its outcome
    Then the manager drops the racer's record

  # Evidence [TRACED, INFERRED]: TRACED - the record's heat index (rec+8) is written only by
  #   0x144752e70 (callers 0x1446676ef and 0x14460ebd2), which changes records that already exist.
  #   INFERRED - that the value is the pursuit's heat (the mode's field 16): the verification calls
  #   it plausible, not proven; MRO ep3's deploys fit it (PUR-RBL-ROLL-009). Spec note 11.38, 11.49.
  @PUR-RBL-REC-002
  Scenario: A record's heat index is the pursuit's heat
    Given a pursued racer has a record
    When the pursuit's heat becomes 5
    Then the record's heat index is 5

  # Evidence [TRACED]: per-frame record update 0x1447538d0 (records at mgr+0x100): the record's
  #   position (rec+0x10) is moved to the previous position (rec+0x20) and replaced by the vehicle's
  #   position (row 3 of its transform). Spec note 11.38.
  @PUR-RBL-REC-003
  Scenario: Each frame a record takes the car's position and remembers the one before
    Given a record whose position is A
    And the racer's car is now at B
    When a host frame runs
    Then the record's position is B
    And the record's position in the frame before is A

  # Evidence [TRACED]: 0x1447538d0: a move of more than 100.0 m (0x141f26bf8) in one frame sets the
  #   teleport time (rec+0x30) to 3.0. Spec note 11.38.
  @PUR-RBL-REC-004
  Scenario: A jump of more than 100 m in one frame starts the 3.0 s teleport time
    Given a record whose position is A
    And the racer's car is now 150.0 m from A
    When a host frame runs
    Then the record's teleport time is 3.0 s

  # Evidence [TRACED]: 0x1447538d0: without such a move the teleport time counts down by the frame
  #   time. Spec note 11.38.
  @PUR-RBL-REC-005
  Scenario: Without a jump the teleport time counts down
    Given a record whose teleport time is 3.0 s
    And the racer's car is 5.0 m from the record's position
    When a host frame of 0.25 s runs
    Then the record's teleport time is 2.75 s

  # Evidence [TRACED, INFERRED]: TRACED - the update 0x144753340 returns at once (0x144753374), with
  #   the records, the queued removals and the scan's accumulated time untouched, while the list at
  #   mgr+0x80 (link 0x4012c55a) is empty. INFERRED - that this list is the session's players with a
  #   vehicle (its meaning is not traced; MRO ep3's removals in row 143220 need the update to run
  #   once the record is gone). Spec note 11.38, 11.49.
  @PUR-RBL-REC-006
  Scenario: With no player in the session nothing is updated
    Given a deployed roadblock whose removal is queued
    And the session has no player with a car
    When host frames run for 2.0 s
    Then no roadblock changes state
    And no fine is charged
    And the time counted towards the next scan does not grow

  # ----------------------------------------------------------------------------------------------
  # Driving through a roadblock (RoadblockSmash)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - smash check 0x144746240, run for every record in every
  #   frame after the record's position update: the entry's type is Smashable (1), its state 2 or
  #   3, and the crossing test 0x14470ea30 holds (the record's two positions lie on different sides
  #   of the plane and the meeting point is within the reach of the centre); then fine 14
  #   (RoadblockSmash) through the fine limiter 0x1446305c0 at 0x14474635c. OBSERVED - the six
  #   official smash fines each come 0.08 to 0.17 s after the racer's path crosses a deployed
  #   Smashable within its reach: MRO ep3 crossing +252.122, fine row 140755 at +252.200; crossing
  #   +266.588, fine row 141537 at +266.701; drag ep4 fine rows 111963, 118826, 122206 and 141268.
  #   The fine's amount (300) is the installed RoadblockSmash amount (spec note 1.5). Spec note 11.38.
  @PUR-RBL-SMASH-001
  Scenario: Driving through a deployed Smashable roadblock is fined
    Given a deployed Smashable roadblock with a reach of 10.0 m
    And a pursued racer's car was 2.0 m before the roadblock's line in the last frame
    When a host frame finds the car 2.0 m beyond the line, having crossed it 3.0 m from the roadblock's centre
    Then the RoadblockSmash offence is put to that racer's fine limiter in that frame

  # Evidence [TRACED]: crossing test 0x14470ea30 compares the signs of the two positions against
  #   the plane; the direction does not matter (verification, upheld, crossing direction). Spec note 11.38.
  @PUR-RBL-SMASH-002
  Scenario: The direction of the crossing does not matter
    Given a deployed Smashable roadblock with a reach of 10.0 m
    And a pursued racer's car was 2.0 m beyond the roadblock's line in the last frame
    When a host frame finds the car 2.0 m before the line, having crossed it 3.0 m from the roadblock's centre
    Then the RoadblockSmash offence is put to that racer's fine limiter in that frame

  # Evidence [TRACED]: 0x14470ea30: the point where the path meets the plane must lie within the
  #   reach (the square root of entity+0x1b0) of the centre (entity+0x190). Spec note 11.38.
  @PUR-RBL-SMASH-003
  Scenario: Crossing the line beyond the roadblock's reach is not a smash
    Given a deployed Smashable roadblock with a reach of 10.0 m
    And a pursued racer's car was 2.0 m before the roadblock's line in the last frame
    When a host frame finds the car 2.0 m beyond the line, having crossed it 11.0 m from the roadblock's centre
    Then no RoadblockSmash offence is put to the fine limiter

  # Evidence [TRACED]: 0x14470ea30 needs the two positions on different sides of the plane.
  #   Spec note 11.38.
  @PUR-RBL-SMASH-004
  Scenario: A car that stays on one side of the line has not smashed the roadblock
    Given a deployed Smashable roadblock with a reach of 10.0 m
    And a pursued racer's car was 2.0 m before the roadblock's line in the last frame
    When a host frame finds the car 1.0 m before the line
    Then no RoadblockSmash offence is put to the fine limiter

  # Evidence [TRACED]: 0x144746240 takes only entries whose type (0x14470dd50) is 1, Smashable.
  #   Spec note 11.38.
  @PUR-RBL-SMASH-005
  Scenario Outline: Driving through a deployed <kind> roadblock is not a smash
    Given a deployed <kind> roadblock
    When a pursued racer's car crosses the roadblock's line within its reach
    Then no RoadblockSmash offence is put to the fine limiter

    Examples:
      | kind        |
      | Static      |
      | SuperStatic |
      | Staggered   |
      | Spikestrip  |

  # Evidence [TRACED, OBSERVED]: TRACED - 0x144746240 takes only entries in state 2 or 3.
  #   OBSERVED - MRO ep3: the racer crosses the D2 roadblock of wire selector 86 within its reach at
  #   +146.890, before that roadblock's deploy at +224.999, and no RoadblockSmash fine follows; the
  #   crossing of the same roadblock at +252.122, after the deploy, is fined.
  #   Roadblocks trace verification (refuted items 2 and 5). Spec note 11.38.
  @PUR-RBL-SMASH-006
  Scenario: Driving through a roadblock that is not deployed is not a smash
    Given a Smashable roadblock that is put away
    When a pursued racer's car crosses the roadblock's line within its reach
    Then no RoadblockSmash offence is put to the fine limiter

  # Evidence [TRACED, OBSERVED]: TRACED - the smash is charged only if the entry is not in the
  #   record's smashed set (rec+0x78), which then takes it. OBSERVED - drag ep4: the D2 roadblock of
  #   wire selector 84, smashed at capture time 2194.802 (fine row 111963), is crossed again within
  #   its reach at 2343.063 with no second fine; the verification puts that down to the smashed set
  #   (refuted item 2).
  #   Spec note 11.38.
  @PUR-RBL-SMASH-007
  Scenario: A racer is fined once for smashing the same roadblock
    Given a pursued racer was fined for driving through a deployed Smashable roadblock
    And that roadblock is still deployed
    When the racer's car crosses that roadblock's line within its reach again
    Then no RoadblockSmash offence is put to the fine limiter

  # Evidence [TRACED]: 0x144746361 onward: the record's smashed set takes the entry after the fine
  #   call whatever the fine limiter decided (verification, weak, record lifetime). Spec note 11.38.
  @PUR-RBL-SMASH-008
  Scenario: A smash whose fine was refused still counts as that roadblock's smash
    Given a pursued racer drove through a deployed Smashable roadblock
    And fines were off at that crossing, so no RoadblockSmash fine was charged
    When fines are on again and the racer's car crosses that roadblock's line within its reach again
    Then no RoadblockSmash offence is put to the fine limiter

  # Evidence [TRACED]: the smash check runs from the record update 0x1447538d0, once per record; a
  #   player without a record has no positions to cross with. Spec note 11.38.
  @PUR-RBL-SMASH-009
  Scenario: A player who is not pursued is not fined for driving through a roadblock
    Given a deployed Smashable roadblock
    And a player who is not pursued and has no record
    When that player's car crosses the roadblock's line within its reach
    Then no RoadblockSmash offence is put to any fine limiter

  # ----------------------------------------------------------------------------------------------
  # The scan and its order in the frame
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - update 0x144753340 adds the frame time to an accumulator
  #   (mgr+0x168, zero at construction) and, once it is at or above UpdatePeriod times 0.1
  #   (0x141f26ba4) = 0.5 s, takes 0.5 s off and scans the roadblocks. OBSERVED - MRO ep3's deploy
  #   rows lie on a 0.5 s grid (capture clock 2665.566, 2666.067, 2666.567; nine of the eleven at
  #   x.067 to x.070 or x.566 to x.570; the other two, rows 135987 and 140538, 0.1 s later).
  #   Spec note 11.38, 11.49.
  @PUR-RBL-SCAN-001
  Scenario: The roadblocks are scanned once every 0.5 s of frame time
    Given the session has a player with a car
    And the time counted towards the next scan is 0 s
    When the host runs eight frames of 0.25 s each
    Then a scan runs in the second, fourth, sixth and eighth frame
    And no scan runs in the other four frames

  # Evidence [TRACED]: update 0x144753340 in its order: the records and their smash checks
  #   (0x1447538d0, 0x144746240), then the queued removals (0x144753780), then the accumulator and
  #   the scan. Spec note 11.38.
  @PUR-RBL-SCAN-002
  Scenario: A scan can queue a removal only for a later frame
    Given a deployed roadblock whose removal a scan queues in this frame
    When that host frame ends
    Then the roadblock is still deployed
    And it is removed in the next host frame at the earliest

  # Evidence [TRACED]: the manager updates each racer's crossing before handling pending
  #   removals or scanning for deploys (0x144753340, spec note 11.38).
  @PUR-RBL-SCAN-004
  Scenario: A crossing is checked before a pending hit roadblock is put away
    Given a hit Smashable roadblock has passed its removal deadline
    And fines are on and the nearby racer's record has no smash for that roadblock
    When the racer's car crosses its line through its centre in the next update
    Then the manager reports the racer's RoadblockSmash offence before removing the roadblock

  # Evidence [TRACED]: the scan's first test for an entry that is not deployed, 0x14474d5f0, rejects
  #   it while any player is within MinDistanceToPlayer (100 m) of its centre. Spec note 11.38. The
  #   comparison at exactly 100.0 m is not recorded.
  @PUR-RBL-SCAN-003
  Scenario Outline: A roadblock with a player <distance> m away <outcome>
    Given a Smashable roadblock that is put away, 300.0 m straight ahead of a pursued racer whose heat index is 10
    And another player's car is <distance> m from the roadblock's centre
    When a scan runs
    Then the roadblock <outcome>

    Examples:
      | distance | outcome                             |
      | 99.0     | is not rolled for and stays put away |
      | 101.0    | is rolled for                        |

  # Evidence [TRACED, OBSERVED]: 0x14474d5f0 excludes any player's car inside 100 m,
  #   including the record's racer; all 49 official own deploys are beyond it (11.49 item 1).
  @PUR-RBL-SCAN-005
  Scenario: The pursued racer's own car near the roadblock prevents a roll
    Given a roadblock is put away 99 m directly ahead of the only pursued racer
    When a scan runs
    Then the roadblock stays put away without taking a random draw

  # ----------------------------------------------------------------------------------------------
  # Which roadblocks a scan may deploy for a racer (the deploy check)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - deploy check 0x144752540: the squared distance from the
  #   racer's car to the roadblock's centre must be at most MaxDistanceToPlayer squared (d^2 <=
  #   600^2). OBSERVED - all 49 of the pursued racers' own official deploys (drag ep4 38, MRO ep3
  #   11) lie between 100 m and 600 m at the host's latest view of the car in the deploy's row.
  #   Spec note 11.38, 11.49 item 1.
  @PUR-RBL-DEP-001
  Scenario Outline: A roadblock <distance> m ahead <outcome>
    Given a Smashable roadblock that is put away, <distance> m straight ahead of a pursued racer
    And no player is within 100 m of the roadblock
    When a scan runs
    Then the roadblock <outcome> for that racer's record

    Examples:
      | distance | outcome       |
      | 300.0    | is rolled     |
      | 600.0    | is rolled     |
      | 601.0    | is not rolled |

  # Evidence [TRACED, OBSERVED]: TRACED - 0x144752540: the racer's forward (row 2 of the car's
  #   transform) dotted with the unit direction to the roadblock's centre must be at least
  #   cosf(4.18879) (0x40860a92; 240 degrees, cosine -0.5), so the roadblock lies within 120 degrees
  #   of the car's heading. OBSERVED - all 49 own official deploys pass (as PUR-RBL-DEP-001).
  #   Spec note 11.38, 11.49 item 1.
  @PUR-RBL-DEP-002
  Scenario Outline: A roadblock <angle> degrees off the car's heading <outcome>
    Given a Smashable roadblock that is put away, 300.0 m from a pursued racer
    And the direction from the car to the roadblock's centre is <angle> degrees off the car's heading
    And no player is within 100 m of the roadblock
    When a scan runs
    Then the roadblock <outcome> for that racer's record

    Examples:
      | angle | outcome       |
      | 0     | is rolled     |
      | 90    | is rolled     |
      | 119   | is rolled     |
      | 121   | is not rolled |
      | 180   | is not rolled |

  # Evidence [TRACED, OBSERVED]: TRACED - 0x144752540 calls the facing test 0x14470ec30 when the
  #   roadblock's data byte +0x64 (UseFacingAngle) is set: it passes when the roadblock's forward
  #   (row 2 of the entity's world transform, 0x1437a3730) dotted with (centre - racer) is below 0,
  #   that is when the racer is on the side the roadblock faces. OBSERVED - the six Statics MRO ep3
  #   deployed, the only facing roadblocks among the 49 own deploys, all pass (forward dotted with
  #   the unit direction -0.98 to -0.31). Spec note 11.49 item 1.
  @PUR-RBL-DEP-003
  Scenario: A facing roadblock is not deployed towards a racer behind it
    Given a Static roadblock that is put away and deploys only towards a racer in front of it (UseFacingAngle)
    And a pursued racer is 300.0 m from it, on the side the roadblock's back is turned to, driving towards it
    And no player is within 100 m of the roadblock
    When a scan runs
    Then the roadblock is not rolled for that racer's record

  # Evidence [TRACED, OBSERVED]: as PUR-RBL-DEP-003 (the passing side of the facing test).
  @PUR-RBL-DEP-004
  Scenario: A facing roadblock may be deployed towards a racer in front of it
    Given a Static roadblock that is put away and deploys only towards a racer in front of it (UseFacingAngle)
    And a pursued racer is 300.0 m from it, on the side the roadblock faces, driving towards it
    And no player is within 100 m of the roadblock
    When a scan runs
    Then the roadblock is rolled for that racer's record

  # Evidence [TRACED, OBSERVED]: TRACED - the facing test is skipped when UseFacingAngle is not set.
  #   OBSERVED - the five Smashables MRO ep3 deployed (flag not set) have both signs of that dot
  #   product (+0.25, +0.10, -0.97, -0.54, -0.28). Spec note 11.49 item 1.
  @PUR-RBL-DEP-005
  Scenario: A roadblock that does not use the facing test may be deployed from either side
    Given a Smashable roadblock that is put away and does not use the facing test
    And a pursued racer is 300.0 m from it, on the side the roadblock's back is turned to, driving towards it
    And no player is within 100 m of the roadblock
    When a scan runs
    Then the roadblock is rolled for that racer's record

  # ----------------------------------------------------------------------------------------------
  # The roll
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: roll 0x144752450: for types 1, 2 and 5 the chance compared with the draw is
  #   1 - powf(1 - p, 0.1) (powf thunk 0x1448540dc), for types 3 and 4 it is p itself, p being the
  #   installed chance of the kind at the record's heat index (verification, upheld, roll comparison). Ten
  #   scans at 1 - (1 - p)^0.1 give the chance p over UpdatePeriod, 5.0 s. Spec note 11.38. The
  #   thresholds below are rounded to four decimal places. A draw of exactly 1 fails even at a
  #   threshold of 1 because deployment requires a strictly smaller draw.
  @PUR-RBL-ROLL-001
  Scenario Outline: The chance of one roll for a <kind> with an installed chance of <installed>
    Given a <kind> roadblock passes the deploy check for a record
    And the installed chance of a <kind> at the record's heat index is <installed>
    When the scan rolls for that roadblock and record
    Then the threshold compared strictly against the random draw is <chance> (rounded to four decimal places)

    Examples:
      | kind        | installed | chance |
      | Smashable   | 0.4       | 0.0498 |
      | Smashable   | 0.5       | 0.0670 |
      | Static      | 0.2       | 0.0221 |
      | Spikestrip  | 0.3       | 0.0350 |
      | Smashable   | 1.0       | 1.0    |
      | Static      | 0.0       | 0.0    |
      | Staggered   | 0.9       | 0.9    |
      | SuperStatic | 1.0       | 1.0    |

  # Evidence [TRACED]: roll 0x144752450 deploys when the chance is greater than the draw (p > u,
  #   verification, upheld, roll comparison); the draw conversion in PUR-RBL-ROLL-003 gives 0 < u <= 1. Spec note 11.38.
  @PUR-RBL-ROLL-002
  Scenario: A roll with a chance of zero never succeeds
    Given a Smashable roadblock passes the deploy check for a record whose heat index is 3
    And the installed chance of a Smashable at heat index 3 is 0.0
    When scans run for 60 s
    Then the roadblock is never deployed

  # Evidence [TRACED, INFERRED]: the manager's constructor 0x1447471a0 seeds its generator (+0x174) through
  #   0x1433f5330 in mode 0 with the constant 0x759dc150 (0x1447472f5); the generator 0x143400140
  #   steps s = s * 630360016 mod (2^31 - 1), in two 16-bit-split multiplications (24112, 26143),
  #   and the draw is (((s | 0x80) >> 7) + 1) * 2^-24. Spec note 11.38 item 5, 11.42 item 2. The
  #   verification confirmed the seed and the two multiplications; it did not re-derive the draw's
  #   conversion. The three draws below are worked out from that formula by this draft; no capture
  #   shows a draw.
  @PUR-RBL-ROLL-003
  Scenario: The random sequence starts from the same seed in every session
    When the roadblock manager is created
    Then the first draw of its random sequence is 0.4005280 (to seven decimal places)
    And the second draw is 0.6135855
    And the third draw is 0.4335971

  # Evidence [TRACED, OBSERVED]: TRACED - the only seeding is in the constructor; the manager is
  #   instanced with the Cops sub-level at the session's level load (drag capture: created at 24.171
  #   s, row 1109); the roll at 0x144752481 is the only reader of the generator in the manager.
  #   OBSERVED - other racers' pursuits draw from the same sequence: 32 of the MRO capture's 43
  #   deploy calls fall in other racers' pursuits before MRO ep3, and 64 of the 102 in drag ep4's
  #   window are other racers'. Spec note 11.42 item 2, 11.49 item 2.
  @PUR-RBL-ROLL-004
  Scenario: A new pursuit does not restart the random sequence
    Given the roadblock manager has taken 100 draws during earlier pursuits of the session
    When a new pursuit is created and its first roll is made
    Then that roll uses the 101st draw of the sequence

  # Evidence [TRACED]: roll 0x144752450 takes its draw (0x144752481) before it reads the kind, so
  #   every roadblock that passes the deploy check for an active record costs one draw whatever its
  #   chance. Spec note 11.49 item 2.
  @PUR-RBL-ROLL-005
  Scenario: A roll with a chance of zero still takes a draw
    Given a Static roadblock passes the deploy check for a record whose heat index is 4
    And the installed chance of a Static at heat index 4 is 0.0
    When a scan runs
    Then one draw is taken from the random sequence for that roadblock and record
    And the roadblock is not deployed

  # Evidence [TRACED]: scan loop 0x1447535c1 to 0x1447535cf, then jmp 0x144753741: after the first
  #   successful roll for an entry the loop over the records ends, so later records take no draw for
  #   that entry in that scan (verification, weak, first-success break). Spec note 11.38.
  @PUR-RBL-ROLL-006
  Scenario: The first successful roll ends the scan's rolls for that roadblock
    Given a roadblock that is put away passes the deploy check for the records of two pursued racers, A before B
    When a scan runs and the roll for A's record succeeds
    Then the roadblock is deployed
    And no draw is taken for B's record and that roadblock in that scan

  # Evidence [TRACED]: as PUR-RBL-ROLL-006: a failed roll goes on to the next record.
  @PUR-RBL-ROLL-007
  Scenario: After a failed roll the next record is rolled for the same roadblock
    Given a roadblock that is put away passes the deploy check for the records of two pursued racers, A before B
    When a scan runs and the roll for A's record fails
    Then one draw is taken for B's record and that roadblock in that scan

  # Evidence [TRACED]: the scan checks and rolls only active records (byte rec+0xc equal to 0). The
  #   byte is set to 1, and never cleared, by 0x144752d90, called only at 0x14466740a in the escape
  #   mode's participant-added handler when the participant equals the mode's +0x2e8 link's entity.
  #   What that link names is not resolved, so when a record becomes inactive is not known.
  #   Spec note 11.49 item 2.
  @PUR-RBL-ROLL-008
  Scenario: A record marked inactive is not rolled for
    Given a roadblock that is put away, 300.0 m straight ahead of a pursued racer
    And that racer's record is marked inactive
    When a scan runs
    Then no draw is taken for that record
    And the roadblock is not deployed for it

  # Evidence [OBSERVED, TRACED]: OBSERVED - MRO ep3 (heat 4 from +131.199, heat 5 from +193.198):
  #   the three deploys at heat 4 (+134.499, +144.501, +162.099) are Smashables; the first Static is
  #   deployed at +200.999, after heat 5. TRACED - the installed chances at heat index 4 are 0.4
  #   for a Smashable and 0.0 for every other kind (PUR-RBL-CFG-003). The fit here uses only the eleven
  #   MRO ep3 deploys; it does not identify the generator's position in drag ep4. Roadblocks trace and its verification (weak, types by heat). Spec note 11.38.
  @PUR-RBL-ROLL-009
  Scenario: At heat 4 only Smashable roadblocks are deployed
    Given a pursued racer whose record's heat index is 4
    And roadblocks of all five kinds pass the deploy check for that record
    When scans run for 60 s
    Then every roadblock deployed in that time is a Smashable

  # ----------------------------------------------------------------------------------------------
  # The deploy and its fine (RoadblockDeploy)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - after a successful roll the scan sets the entry's state
  #   to 2 (0x144752f50, constant 0xc347a20f + 0x3cb85df3) and tells it to the players
  #   (0x144715a90, sent through 0x1446d7850). OBSERVED - 49 official state-2 calls for the pursued
  #   racers' own deploys (MRO ep3 11, drag ep4 38), each on the roadblock's district sub-level.
  #   Spec note 11.38, 11.49.
  @PUR-RBL-DPL-001
  Scenario: A successful roll deploys the roadblock and tells the clients
    Given a roadblock that is put away passes the deploy check for a record
    When a scan's roll for it succeeds
    Then the roadblock is deployed (state 2) in that frame
    And the host tells the clients, in that frame, that the roadblock's state is 2

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the state calls go to the SubLevel object of the
  #   roadblock's district (levels/Genesis01/D?_Cops), with the state as a 32-bit word.
  #   INFERRED - the call's selector is the RoadblockEntity's serializer less 1 (the generic
  #   sub-level rule): fitted, not traced - with it all 49 own deploys pass the deploy check, all
  #   six facing flags pass, and the six official smash fines follow crossings of deployed
  #   roadblocks with none to spare; with the trace's first map (the roadblock of the prefab whose
  #   last serializer is the selector) 25 of the 49 fail. MRO ep3's
  #   first deploy (row 134499, +134.499) is D2 selector 88, the Smashable whose serializer is 89.
  #   Roadblocks trace verification (refuted item 1, corrected recommendation 1). Spec note 11.38, 11.49.
  @PUR-RBL-DPL-002
  Scenario: A roadblock's state is told on its own district's police sub-level
    Given a roadblock of district D2 whose own number in that sub-level is 89 (its entity serializer)
    When the host tells the clients that the roadblock's state is 2
    Then the call goes to the D2 police sub-level (D2_Cops)
    And the call is addressed one below the roadblock's own number (selector 88)
    And the call carries the state 2

  # Evidence [TRACED, OBSERVED]: TRACED - at the deploy, if the entry is not in the record's
  #   deployed set (rec+0x40), fine 13 (RoadblockDeploy) goes through the fine limiter 0x1446305c0
  #   at 0x144753668, the set takes the entry and the record's deploy count (rec+0x60) grows by one.
  #   OBSERVED - every official RoadblockDeploy fine shares its capture row with exactly one state-2
  #   call: MRO ep3 11 of 11, drag ep4 38 of 38. The fine's amount (50) is the installed
  #   RoadblockDeploy amount (spec note 1.5). Spec note 11.38, 11.49 item 1.
  @PUR-RBL-FINE-001
  Scenario: The racer a roadblock is deployed for is fined in the same frame
    Given a roadblock that is put away and has not been deployed for a pursued racer's record before
    When a scan's roll for that record deploys the roadblock
    Then the RoadblockDeploy offence is put to that racer's fine limiter in that frame
    And the record's count of deployed roadblocks grows by 1

  # Evidence [TRACED]: the deploy fine is charged only if the entry is not yet in the record's
  #   deployed set (rec+0x40). Spec note 11.38.
  @PUR-RBL-FINE-002
  Scenario: A roadblock deployed a second time for the same racer is not fined again
    Given a roadblock was deployed for a pursued racer's record and has been removed since
    When a scan's roll for that record deploys the roadblock again
    Then the roadblock is deployed (state 2)
    And no RoadblockDeploy offence is put to the fine limiter

  # Evidence [OBSERVED, INFERRED]: the manager calls its fine tracker at 0x144753668; the
  #   identity for that call is inferred from which racer gets the fine, not traced. OBSERVED - drag ep4: 64 of the window's 102 state-2 calls are deploys
  #   for other racers and bring no fine to the captured racer. Spec note 11.49.
  @PUR-RBL-FINE-003
  Scenario: A roadblock deployed for another racer brings no fine
    Given two pursued racers, A and B, each with a record
    When a scan's roll for A's record deploys a roadblock
    Then the RoadblockDeploy offence is put to A's fine limiter
    And no RoadblockDeploy offence is put to B's fine limiter

  # ----------------------------------------------------------------------------------------------
  # Keeping and removing a deployed roadblock
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - at a scan a deployed entry stays while the keep check
  #   0x14474d2c0 finds a record whose teleport time is at or below 0 and whose car is nearer than
  #   MaxDistanceToPlayer (d^2 < 600^2; verification, upheld, update and keep check); otherwise 0x14474a520 queues
  #   its removal with no deadline. OBSERVED - nine of MRO ep3's eleven removals come 0.22 to 0.55
  #   s after the racer first passes 600 m from the roadblock (verification, refuted item 5); the
  #   other two are PUR-RBL-REM-006. Spec note 11.38.
  @PUR-RBL-REM-001
  Scenario Outline: A deployed roadblock <distance> m from the only pursued racer <outcome>
    Given a deployed roadblock
    And the only record's car is <distance> m from the roadblock's centre and its teleport time is 0 s
    When a scan runs
    Then the roadblock <outcome>

    Examples:
      | distance | outcome                        |
      | 599.0    | stays, with no removal queued  |
      | 600.0    | has its removal queued         |
      | 601.0    | has its removal queued         |

  # Evidence [TRACED]: keep check 0x14474d2c0 counts only a record whose teleport time (rec+0x30)
  #   is at or below 0. Spec note 11.38.
  @PUR-RBL-REM-002
  Scenario: A racer who has just jumped does not keep a roadblock
    Given a deployed roadblock
    And the only record's car is 300.0 m from the roadblock's centre and its teleport time is 2.0 s
    When a scan runs
    Then the roadblock has its removal queued

  # Evidence [TRACED, OBSERVED]: TRACED - queued removals 0x144753780, run every frame: an entry
  #   is removed when 0x14474a6d0 holds (no player with a vehicle within MinDistanceToPlayer of its
  #   centre) or the time is past its deadline; the state told is 1 (0xc34f050f + 0x3cb0faf2).
  #   OBSERVED - the removals are state-1 calls on the roadblock's district sub-level (MRO ep3:
  #   eleven, +264.001 to +298.607). Spec note 11.38.
  @PUR-RBL-REM-003
  Scenario: A queued removal is carried out once no player is within 100 m
    Given a deployed roadblock whose removal is queued with no deadline
    And no player is within 100 m of the roadblock's centre
    When a host frame runs
    Then the roadblock is put away (state 1) in that frame
    And the host tells the clients, in that frame, that the roadblock's state is 1

  # Evidence [TRACED]: 0x144753780 leaves the entry queued while a player with a vehicle is within
  #   MinDistanceToPlayer and no deadline has passed; any player counts, pursued or not
  #   (0x14474a6d0). Spec note 11.38. The comparison at exactly 100.0 m is not recorded.
  @PUR-RBL-REM-004
  Scenario: A queued removal waits while a player is within 100 m
    Given a deployed roadblock whose removal is queued with no deadline
    And a player who is not pursued is 50.0 m from the roadblock's centre
    When host frames run for 2.0 s
    Then the roadblock is still deployed
    And it is put away in the first frame in which no player is within 100 m of it

  # Evidence [TRACED, OBSERVED]: TRACED - the scan treats every entry that is not in state 2 or 3
  #   as not deployed, so a removed entry (state 1) is checked and rolled again. OBSERVED - drag
  #   ep4: the first roadblock of D2 (selector 0) is deployed twice, rows 81678 (capture time
  #   1602.688) and 125222 (2446.498). Roadblocks trace verification (refuted item 1). Spec note 11.38.
  @PUR-RBL-REM-005
  Scenario: A removed roadblock can be deployed again
    Given a roadblock that was deployed and has been removed (state 1)
    And it passes the deploy check for a record
    When a scan's roll for it succeeds
    Then the roadblock is deployed (state 2) again

  # Evidence [OBSERVED, INFERRED]: OBSERVED - MRO ep3: the outcome frame is row 143214 (+298.508);
  #   the next row, 143220 (+298.607), carries the escape (outcome code 3) and the removals of the
  #   last two deployed roadblocks, which were 598 m and 577 m from the racer, inside the 600 m that
  #   would keep them. INFERRED - the racer's record goes at the outcome (PUR-RBL-REC-007), so the
  #   outcome frame's scan finds no record to keep them and the next frame removes them. Spec note
  #   11.38; roadblocks trace verification (refuted item 5).
  @PUR-RBL-REM-006
  Scenario: The roadblocks still deployed when the pursuit ends are removed
    Given the only pursued racer has two deployed roadblocks within 600 m
    And no player is within 100 m of either roadblock
    When the pursuit reaches its outcome
    Then the first scan after the outcome queues the removal of both roadblocks
    And both are put away (state 1) in the frame after that scan

  # ----------------------------------------------------------------------------------------------
  # A roadblock hit by a player's car (the collision handler)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: collision handler 0x144750ce0(manager, roadblock, vehicle): for a player's
  #   vehicle it sets the entry's state to 3 (0x144750e56, constant 0xc346a20f + 0x3cb95df4). What
  #   calls the handler is not traced, and no capture shows state 3 (the states on the district
  #   sub-levels are 1, 2 and 4 in all six indexed captures). Spec note 11.38.
  @PUR-RBL-COL-001
  Scenario: A roadblock the collision handler reports as hit by a player's car is in state 3
    Given a deployed roadblock (state 2)
    When the roadblock collision handler reports a player's car and that roadblock
    Then the roadblock's state is 3 (hit)

  # Evidence [TRACED]: 0x144750ce0 then queues the entry's removal (0x14474a520 with argument 1)
  #   with the deadline now + DespawnTimeout (15 s); the queued removal goes once the time is past
  #   its deadline, whoever is near (0x144753780). Spec note 11.38. As PUR-RBL-COL-001, never seen
  #   in a capture.
  @PUR-RBL-COL-002
  Scenario: A hit roadblock is removed 15 s later even with a player beside it
    Given the roadblock collision handler reported a roadblock as hit
    And a player stays 50.0 m from the roadblock's centre
    When 15.0 s have passed since the report
    Then the roadblock is put away (state 1) in the first host frame later than that
    And it was not put away before

  # Evidence [TRACED]: the pending-removal pass 0x144753780 tests for no player within
  #   the minimum distance OR expiry of the deadline (11.38, roadblocks trace, Pending removal).
  @PUR-RBL-COL-003
  Scenario: A hit roadblock can be put away before its 15-second deadline
    Given a hit roadblock is pending removal with 10 s remaining on its deadline
    And every player's car is more than 100 m away
    When the manager next handles pending removals
    Then the roadblock is put away in that update

  # Evidence [TRACED]: the smash check 0x144746240 accepts both deployed states 2 and 3;
  #   the crossing check precedes the pending-removal pass (11.38).
  @PUR-RBL-SMASH-010
  Scenario: A hit Smashable roadblock can still register the racer's first crossing
    Given a Smashable roadblock is in state 3 and the racer's record has no smash for it
    When the racer first crosses its line through its centre before it is put away
    Then the manager reports a RoadblockSmash offence for the racer

# Not specified here, for want of exact evidence (spec note 11.38, 11.42, 11.49):
#   - the traversal order of the roadblock entries, the racer's validity check at 0x14474cf20,
#     and how a new record's first position is initialised;
#   - the scheduler supplies accumulated frame time every configured number of frames
#     (11.49 item 2); the interval and phase in each recording are unknown;
#   - which roadblocks the official host deploys and when: the random sequence's position at a
#     pursuit is the session's history (other racers' records draw from it), no position of the
#     sequence fits MRO ep3's eleven deploys, and Smashables are offered about three times as often
#     as the official host deployed them, so part of the deploy check is still missing; the official
#     counts (MRO ep3 11 deploys and 2 smashes; drag ep4 38 and 4) are therefore not scenarios;
#   - roadblock groups: an entry with a list of its own is skipped by the scan and its removal is
#     told as state 4 instead of 1 (traced; state 4 is in the captures); what fills the list is not traced;
#   - the externally controlled roadblock (entity byte +0x1d8): deployed to each player that passes
#     the deploy check with no roll and no fine, and kept by another check (0x14474d450); its purpose
#     and its two other removal callers (0x14475134e, 0x144751993) are not traced;
#   - which contact calls the collision handler, what its fine-tracker call 0x144633ed0 does, and
#     whether state 3 is told to the clients;
#   - the per-player send filter (0x144031e10): which players are told a state, and that a removal
#     changes the state only for players that pass it;
#   - the five bits that follow the state in the call (constant per roadblock on deploys; several
#     values on removals): their source is not traced;
#   - what makes a record inactive (the +0x2e8 link), which group or event adds the pursued racer's
#     record, and the record's removal when the racer's handle dies;
#   - the comparisons at exactly 100.0 m (least distance, both uses), at exactly 100.0 m of a jump,
#     at a crossing exactly at the reach, and at exactly 120 degrees off the heading: not recorded;
#   - whether one long frame can give more than one scan: the notes record one subtraction of 0.5 s;
#   - a heat index above 10 (the installed chance arrays hold eleven values): not traced;
#   - what uses a Spikestrip's ten-times reach: the smash check takes Smashables only;
#   - the two MRO ep3 deploy rows 0.1 s off the 0.5 s grid (rows 135987 and 140538): send timing,
#     not explained;
#   - whether a refused RoadblockSmash fine counts towards the pursuit's smashed-roadblock count:
#     the reader of the per-action table is not traced (the count itself belongs to the pursuit
#     results and the outlaw objectives).
