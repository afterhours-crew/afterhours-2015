# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "chase trace" = the cop-lifecycle trace record of the client's chase list (ChaseInterface),
#   which spec note 11.16 summarises; client addresses are in the game client image;
#   EBX = installed game content; captures are named by their research names (drag ep2/ep3/ep4,
#   E1026 ep3, Manu, MRO ep3, medium-long, medium-short, long); times are seconds from the
#   pursuit's creation unless a capture clock is given; rows are capture row numbers.
# TRACED in this file means the spec note or the chase trace records the behaviour as traced in the
# client; the draft's author read those records, not the disassembly, except the chase list
# update's call order and timer (PUR-COP-EXC-002, PUR-COP-EXC-007), read in the trace's listing.
# Official row times are the client capture's times, a little after the host's decision, so a row
# time is evidence for a host time, never the host time itself.

Feature: Police pursuit - cops joining and dropping out of a chase
  A cop that sights a racer who is already being pursued joins the chase. While the chase has
  fewer cops than its heat allows, each extra cop costs the racer a fine. The number of cops may exceed that limit. The host periodically marks
  the farthest surplus cops as "excess", and every frame it checks which cops to drop. A cop the chase holds
  keeps its car however far away it is, until the chase drops it.

  Background:
    Given a pursuit of one racer
    And "the chasing cops" are the cops on the pursuit's chase list; the racer is that list's target and is never counted or dropped
    And "the CopMap" is the list of chasing cops that the client is told
    And "the cop limit" is the number of chasing cops the pursuit's heat allows: 1, 1, 2, 2, 2, 3, 3, 4, 4, 4 for heat 1 to 10
    And these installed values: excess distance 300 m at heat 2 rising in a straight line to 800 m at heat 10 (ExcessCopDropOffDistance), inner radius 200 m at heat 2 rising in a straight line to 400 m at heat 10 (DropOffInnerRadius), outer radius 800 m (DropOffOuterRadius), shrinking time 5 s (DropOffShrinkingTime), wait before shrinking 0 s (TimeOutsideBeforeShrinking), CopJoin fine 50
    And "the host frame" is one run of the chase list's update with its frame time dt
    And "an excess cop" is a chasing cop on the excess list; every other chasing cop is "a kept cop"
    And "the far time" is how long no chasing cop has been nearer to the racer than the inner radius
    And "the keep radius" is the distance beyond which a kept cop is dropped
    And "a hold" is the pursuit's claim on a cop, which keeps that cop's car in the world
    And every distance is the cop's distance from the racer
    And the mode permits joins and distance-based drops unless the scenario states otherwise

  # ----------------------------------------------------------------------------------------------
  # Joining
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - a sighting report on a racer who is in a pursuit goes to
  #   the join function (sighting callback 0x14462c2e0 -> 0x144636a80 -> 0x144635710 -> join
  #   0x1446357d0). Spec note 11.16, 11.17. OBSERVED - drag ep4: each first report of a cop not on
  #   the CopMap (4355 at +18.776, 5391 +53.600, 5386 +55.674, 5426 +61.904) is followed 0.09 to
  #   0.12 s later by the CopMap (field 50) with that cop added.
  @PUR-COP-JOIN-001
  Scenario: A cop that sights the pursued racer joins the chase
    Given the pursuit's heat is 2
    And cop A is the only chasing cop
    When the client reports that cop B, which is not a chasing cop, sights the racer
    Then cop B is a chasing cop
    And the CopMap sent to the client names cop A and cop B

  # Evidence [TRACED]: the join function refuses when the pursuit's heat is 1 or lower
  #   ([record+0x1d8] <= 1, 0x144635e6a; the value is copied from the mode's "Heat" member).
  #   Spec note 11.17.
  @PUR-COP-JOIN-002
  Scenario: At heat 1 or lower no cop joins
    Given the pursuit's heat is 1
    And cop A is the only chasing cop
    When the client reports that cop B sights the racer
    Then cop B is not a chasing cop
    And no CopMap is sent

  # Evidence [TRACED]: the join function tests the heat (0x144635e6a) and one flag (0x144635e78),
  #   not the pursuit's state. Spec note 11.18 (correcting 11.17). Waiting at heat 5 is
  #   observed in TT020 ep5 (spec note 11.50); E1026 ep3 was already live at creation.
  @PUR-COP-JOIN-003
  Scenario: A pursuit that is not yet live takes a join when its heat is above 1
    Given the pursuit is waiting at heat 5 and has not gone live yet
    And cop A is the only chasing cop
    When the client reports that cop B sights the racer
    Then cop B is a chasing cop

  # Evidence [INFERRED]: from spec note 11.16 ("each first report of a cop not on the CopMap" is
  #   followed by the CopMap with it added) and from the official CopMaps, none of which names a
  #   cop twice, while a chasing cop goes on being reported. What the join function does with a cop
  #   already on its list is not recorded as traced.
  @PUR-COP-JOIN-004
  Scenario: A further sighting by a cop already chasing changes nothing
    Given the pursuit's heat is 2
    And cop A and cop B are the chasing cops
    When the client reports again that cop B sights the racer
    Then the chasing cops are still cop A and cop B
    And no CopMap is sent

  # Evidence [OBSERVED]: every one of the 36 host joins in six official timelines (drag, MRO,
  #   E1026, Manu, medium-long, medium-short) shows the same calls on the mode: GameModeRoot
  #   method 2 (participant added), RpcReferences selector 1 method 0 (the escape state's list),
  #   TargetVisibility method 0, and mode entity 1 event [3] within 0.21 s (drag ep4 row 75591 for
  #   cop 4355). Spec note 11.47, 11.51.
  @PUR-COP-JOIN-005
  Scenario: A joining cop becomes a participant of the pursuit
    Given the pursuit's heat is 2 and the pursuit is live
    When cop B joins the chase
    Then the client is told that cop B is added to the pursuit's participants
    And the client is told that cop B is added to the list of the pursuit's chase state (the escape state's list)
    And the chase state reports that it took a participant (mode entity 1, event 3)

  # Evidence [OBSERVED]: the mode's Chase field (field 14), sent with its value only, carries the
  #   number of cops in the pursuit's states whenever it changes: Manu 235.095 "2" and E1026
  #   462.793 "2" with their second cop. Spec note 11.51.
  @PUR-COP-JOIN-006
  Scenario: The number of cops is told to the client when a cop joins
    Given the pursuit's heat is 2
    And cop A is the only chasing cop
    When cop B joins the chase
    Then the client is told that the pursuit has 2 cops

  # ----------------------------------------------------------------------------------------------
  # The fine for an extra cop (CopJoin)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - in the join function a flag is cleared when the cops
  #   already on the pursuit's record are as many as the cop limit or more (0x144635e5b); after the
  #   add a set flag sends the CopJoin fine (action 3, 0x144635f95, 0x144635fa6). The limit is the
  #   mode's "CopLimit" member. Spec note 11.17. OBSERVED - heat 2, one cop: drag ep4's unfined
  #   joins (4355 +18.776 and others), Manu's four; heat 4, one cop: drag ep4 rows 83387 +171.193
  #   (5698), 96975 +435.797 (5354), 133161 +1131.212 (6275), each with CopJoin +50 in the join's
  #   row, and MRO ep3 +155.601; heat 4, two cops: drag ep4 6586 at +210.697 (row 85406), no fine;
  #   heat 5, one cop: medium-long 1005 at +3.900, fined at +4.101. That the record's list holds
  #   the chasing cops is INFERRED (its writer is not traced); every official join fits it.
  @PUR-COP-FINE-001
  Scenario Outline: A join is fined only while the cops already chasing are fewer than the cop limit
    Given the pursuit's heat is <heat>, so the cop limit is <limit>
    And <before> cops are chasing
    When one more cop joins the chase
    Then the CopJoin fine of 50 is charged <fines> times

    Examples:
      | heat | limit | before | fines |
      | 2    | 1     | 1      | 0     |
      | 4    | 2     | 1      | 1     |
      | 4    | 2     | 2      | 0     |
      | 5    | 2     | 1      | 1     |

  # Evidence [TRACED]: the path that creates the pursuit clears the fine's flag (0x144635c5d), so
  #   the pursuit's first cop never owes CopJoin. Spec note 11.17.
  @PUR-COP-FINE-002
  Scenario: The cop that starts the pursuit is not fined as a join
    When a pursuit is created at heat 4 with cop A as its first chasing cop
    Then no CopJoin fine is charged for cop A

  # Evidence [TRACED]: CopJoin has no repeat limit in the fine table (EBX: CopJoin 50, no
  #   FineLimit; spec note 1.5) and goes out through the fines' common sender (0x1446305c0). Spec
  #   note 11.17. No capture has two fined joins this close together.
  @PUR-COP-FINE-003
  Scenario: Two joins below the cop limit are each fined
    Given the pursuit's heat is 6, so the cop limit is 3
    And cop A is the only chasing cop
    When cop B joins the chase
    And cop C joins the chase 1.0 s later
    Then the CopJoin fine of 50 is charged 2 times

  # ----------------------------------------------------------------------------------------------
  # The excess list
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the excess recompute (0x1446172e0) takes the chasing cops, clears the excess
  #   list and, when they are more than the cop limit, puts the farthest (cops minus limit) of them
  #   on it (sorted farthest first, comparator 0x1445fd9d0; a cop without a vehicle counts as the
  #   farthest). Chase trace; spec note 11.16.
  @PUR-COP-EXC-001
  Scenario Outline: The farthest cops beyond the cop limit are the excess cops
    Given the pursuit's heat is <heat>, so the cop limit is <limit>
    And <chasing> cops are chasing, each at a different distance
    When the excess list is worked out
    Then the <excess> farthest chasing cops are excess cops
    And every other chasing cop is a kept cop

    Examples:
      | heat | limit | chasing | excess |
      | 2    | 1     | 3       | 2      |
      | 4    | 2     | 2       | 0      |
      | 4    | 2     | 4       | 2      |
      | 6    | 3     | 4       | 1      |

  # Evidence [TRACED, OBSERVED]: TRACED - adding a cop to the chase list sets the chase list's
  #   timer to 2.0 (0x1446099a0); the update counts it down by the frame time and works the excess
  #   list out when, with the frame time taken off, it is at or below zero (0x14460e74c-0x14460e765;
  #   the value compared is taken to be zero). Chase trace and its listing. OBSERVED - drag ep4: with
  #   these rules the drop of cop 4046 (309.5 m at heat 2, capture time 1502.087) is predicted
  #   within 0.35 s.
  @PUR-COP-EXC-002
  Scenario: The excess list is worked out 2.0 s after a cop joins
    Given the pursuit's heat is 2
    And cop A is the only chasing cop and no cop is excess
    When cop B joins the chase
    Then the excess list is not worked out before the timer expires
    And it is worked out in the host frame in which those 2.0 s have run out

  # Evidence [TRACED]: every add sets the timer to 2.0 again (0x1446099a0). Chase trace.
  @PUR-COP-EXC-003
  Scenario: Another join starts the 2.0 s wait again
    Given cop B joined the chase 1.5 s ago and the excess list has not been worked out since
    When cop C joins the chase
    Then the excess list is next worked out 2.0 s after cop C's join, not 0.5 s after it

  # Evidence [TRACED]: when the timer runs out the update works the excess list out and sets the
  #   timer to 2.0 again (0x14460e500). Chase trace; spec note 11.16.
  @PUR-COP-EXC-004
  Scenario: The excess list is worked out again every 2.0 s
    Given the excess list was just worked out on its timer
    And no cop joins or leaves the chase
    When 2.0 s of frame time have passed
    Then the excess list is worked out again

  # Evidence [TRACED]: removing a participant other than the target from the chase list calls the
  #   excess recompute at once (0x144609b90 -> 0x1446172e0). Chase trace; spec note 11.16.
  @PUR-COP-EXC-005
  Scenario: The excess list is worked out at once when a cop leaves the chase list
    Given the pursuit's heat is 4, so the cop limit is 2
    And cops A, B and C are chasing at 100 m, 200 m and 400 m, and cop C is the excess cop
    When cop B leaves the chase list
    Then the excess list is worked out at once
    And cop C is a kept cop

  # Evidence [TRACED]: nothing but the timer and a removal works the excess list out, and the
  #   drop-off reads the list as it stands. Chase trace. The fit of drag ep4's cop 4046 (spec note
  #   11.16) rests on this.
  @PUR-COP-EXC-006
  Scenario: A far cop is not dropped as excess before the excess list names it
    Given the pursuit's heat is 2, so the cop limit is 1 and the excess distance is 300 m
    And cop A is the only chasing cop, 310.0 m away, and no cop is excess
    When cop B joins the chase 80.0 m away
    Then cop A stays in the chase while the 2.0 s recomputation timer is still positive
    And cop A is dropped once the excess list has been worked out and names it

  # Evidence [TRACED]: the chase list's update (0x14460e500) calls the drop-off first (0x14460e6b2)
  #   and counts the timer down, working the excess list out, after it (0x14460e73b-0x14460e76a):
  #   the order of the calls in the chase trace's listing of the update. So a cop put on the excess
  #   list in one frame is first tested as an excess cop in the next frame.
  @PUR-COP-EXC-007
  Scenario: A cop newly on the excess list is dropped in the following frame
    Given the pursuit's heat is 2
    And cop A is 310.0 m away and cop B is 80.0 m away, both kept cops
    When the timer runs out in a host frame and the excess list names cop A
    Then cop A is not dropped in that frame
    And cop A is dropped in the next host frame

  # ----------------------------------------------------------------------------------------------
  # The drop-off
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the drop-off evaluates two installed curves by the heat
  #   (linear between their end points, clamped outside them; evaluator 0x144020040): EBX
  #   escapegamemode ChaseInterface ExcessCopDropOffDistance (2, 300)-(10, 800) and
  #   DropOffInnerRadius (2, 200)-(10, 400). Chase trace; spec note 11.16. OBSERVED - official
  #   drops of excess cops at heat 2 at 303.0 to 313.9 m (drag ep4 four, Manu four) and at heat 4
  #   at 425.2 to 430.9 m (drag ep4 five).
  @PUR-COP-DROP-001
  Scenario Outline: The excess distance and the inner radius grow with the heat
    Given the pursuit's heat is <heat>
    When a host frame runs
    Then the excess distance is <excess> m
    And the inner radius is <inner> m

    Examples:
      | heat | excess | inner |
      | 1    | 300.0  | 200.0 |
      | 2    | 300.0  | 200.0 |
      | 3    | 362.5  | 225.0 |
      | 4    | 425.0  | 250.0 |
      | 5    | 487.5  | 275.0 |
      | 10   | 800.0  | 400.0 |

  # Evidence [TRACED]: the chase list's update runs the drop-off for every chase that has a target,
  #   every frame (0x14460e500, 0x14460e651). Chase trace; spec note 11.16, 11.51.
  @PUR-COP-DROP-002
  Scenario: The drop-off runs in every host frame
    Given the pursuit's heat is 2
    And cop A is an excess cop, 290.0 m away, and cop B is a kept cop, 80.0 m away
    When cop A is 301.0 m away in a host frame
    Then cop A is dropped in that frame

  # Evidence [TRACED, OBSERVED]: TRACED - an excess cop is dropped when its distance is greater
  #   than the smaller of the excess distance and the keep radius (0x144617a50). Chase trace.
  #   OBSERVED - drag ep4 cop 4046 dropped at 309.5 m at heat 2 (row 76498), 5391 at 306.3 m, 4355
  #   at 303.2 m, 5386 at 305.7 m; Manu 24 at 313.9 m, 15 at 305.5 m, 3504 at 308.7 m, 4251 at
  #   303.0 m.
  @PUR-COP-DROP-003
  Scenario: An excess cop farther than the excess distance is dropped
    Given the pursuit's heat is 2, so the excess distance is 300 m
    And cop B, a kept cop, is 80.0 m away
    And cop A is an excess cop, 309.5 m away
    When a host frame runs
    Then cop A is dropped from the chase

  # Evidence [TRACED]: the comparison is "greater than" (0x144617a50). Chase trace.
  @PUR-COP-DROP-004
  Scenario: An excess cop at exactly the excess distance is not dropped
    Given the pursuit's heat is 2, so the excess distance is 300 m
    And cop B, a kept cop, is 80.0 m away
    And cop A is an excess cop, 300.0 m away
    When a host frame runs
    Then cop A is not dropped

  # Evidence [TRACED, OBSERVED]: TRACED - the drop-off loops over every chasing cop in one frame.
  #   Chase trace. OBSERVED - drag ep4 cops 4047 and 5426 dropped together at capture time
  #   1723.592, at 428.7 m and 429.4 m, heat 4.
  @PUR-COP-DROP-005
  Scenario: Every excess cop beyond the excess distance is dropped in the same frame
    Given the pursuit's heat is 4, so the cop limit is 2 and the excess distance is 425 m
    And cops A and B are kept cops, 100.0 m and 150.0 m away
    And cops C and D are excess cops, 428.7 m and 429.4 m away
    When a host frame runs
    Then cop C and cop D are both dropped in that frame

  # Evidence [TRACED]: keep radius = outer radius + (inner radius - outer radius) x s, where
  #   s = (far time - wait before shrinking) / shrinking time, held between 0 and 1 (0x144617a50;
  #   EBX DropOffOuterRadius 800, TimeOutsideBeforeShrinking 0, DropOffShrinkingTime 5). Chase
  #   trace; spec note 11.16.
  @PUR-COP-DROP-006
  Scenario Outline: The keep radius shrinks from 800 m to the inner radius over 5 s
    Given the pursuit's heat is 3, so the inner radius is 225 m
    And the far time is <far> s
    When a host frame runs
    Then the keep radius in that frame is <keep> m

    Examples:
      | far | keep  |
      | 0.0 | 800.0 |
      | 1.0 | 685.0 |
      | 2.5 | 512.5 |
      | 5.0 | 225.0 |
      | 8.0 | 225.0 |

  # Evidence [TRACED]: a chasing cop nearer than the inner radius marks the frame "near"; after
  #   the frame's cops have been looked at, the far time is set to 0 when one was near (0x144617a50).
  #   Chase trace.
  @PUR-COP-DROP-007
  Scenario: A cop nearer than the inner radius keeps the keep radius at 800 m
    Given the pursuit's heat is 3, so the cop limit is 2 and the inner radius is 225 m
    And cop A is 100.0 m away and cop B is 500.0 m away, both kept cops
    When 30.0 s of host frames run
    Then cop B is not dropped

  # Evidence [TRACED]: as PUR-COP-DROP-007: the far time is set to 0 in any frame with a near cop.
  #   Chase trace.
  @PUR-COP-DROP-008
  Scenario: The far time starts again from zero when a cop comes back within the inner radius
    Given the pursuit's heat is 3, so the inner radius is 225 m
    And the far time is 3.0 s
    When a host frame runs in which a chasing cop is 224.0 m away
    Then the far time is 0 s after that frame

  # Evidence [TRACED]: the far time is updated after the frame's cops have been looked at: 0 with
  #   a near cop, otherwise the far time plus the frame time (0x144617a50). Chase trace.
  @PUR-COP-DROP-009
  Scenario: The far time grows by the frame time after the frame's drops are decided
    Given the pursuit's heat is 3, so the inner radius is 225 m
    And the far time is 0 s
    And no chasing cop is nearer than 225 m
    When a host frame of dt runs
    Then the keep radius used in that frame is 800 m
    And the far time is dt after that frame

  # Evidence [TRACED, OBSERVED]: TRACED - a kept cop is dropped when its distance is greater than
  #   the keep radius, while more than one kept cop remains (0x144617a50). Chase trace. OBSERVED -
  #   drag ep4 cop 1632, a kept cop, dropped at 806.7 m (capture time 2503.999).
  @PUR-COP-DROP-010
  Scenario: A kept cop farther than the keep radius is dropped while another kept cop remains
    Given the pursuit's heat is 4, so the cop limit is 2
    And cop A is 100.0 m away and cop B is 806.7 m away, both kept cops
    When a host frame runs
    Then cop B is dropped from the chase
    And cop A is not dropped

  # Evidence [TRACED, OBSERVED]: TRACED - a kept cop is dropped by distance only while more than
  #   one kept cop remains (0x144617a50). Chase trace. OBSERVED - drag ep3: its single cop is never
  #   dropped by distance.
  @PUR-COP-DROP-011
  Scenario: The last kept cop is never dropped for being far away
    Given the pursuit's heat is 2
    And cop A is the only chasing cop and is 5000.0 m away
    When 30.0 s of host frames run
    Then cop A is not dropped

  # Evidence [TRACED]: each kept cop dropped in a frame lowers that frame's count of kept cops,
  #   and the test "more than one remains" uses the lowered count (0x144617a50). Chase trace.
  @PUR-COP-DROP-012
  Scenario: Of several kept cops beyond the keep radius, one always stays
    Given the pursuit's heat is 6, so the cop limit is 3 and the inner radius is 300 m
    And cops A, B and C are kept cops, each 700.0 m away
    And the far time is 5.0 s, so the keep radius is 300 m
    When a host frame runs
    Then two of the three cops are dropped in that frame
    And one of them is still a chasing cop

  # Evidence [TRACED]: an excess cop is tested against the smaller of the excess distance and the
  #   keep radius (0x144617a50, minimum 0x143297450). Chase trace; spec note 11.16.
  @PUR-COP-DROP-013
  Scenario: An excess cop is dropped at the keep radius once that is the smaller distance
    Given the pursuit's heat is 2, so the excess distance is 300 m and the inner radius is 200 m
    And cop A, the only kept cop, is 220.0 m away
    And cop B is an excess cop, 250.0 m away
    And the far time is 5.0 s, so the keep radius is 200 m
    When a host frame runs
    Then cop B is dropped from the chase
    And cop A is not dropped

  # Evidence [TRACED]: a chasing cop with no vehicle is dropped at once, whatever the distances
  #   (0x144617a50). Chase trace; spec note 11.16.
  @PUR-COP-DROP-014
  Scenario: A chasing cop without a vehicle is dropped at once
    Given the pursuit's heat is 2
    And cop A is 20.0 m away and cop B is 30.0 m away, both chasing
    When cop B has no vehicle in a host frame
    Then cop B is dropped in that frame

  # Evidence [TRACED, OBSERVED]: TRACED - the chase list's update reads no state of the pursuit
  #   (0x14460e500). OBSERVED - cops dropped while the pursuit was in cooldown: E1026 ep3 1214 at
  #   +22.498, MRO ep3 1106 at +286.908, Manu 19 at capture time 796.786, medium-long 941 at
  #   219.287, 7883 at 2493.415 and 14 at 2498.916. Spec note 11.51.
  @PUR-COP-DROP-015
  Scenario: Cops are dropped during a cooldown as well
    Given the pursuit's heat is 2 and the pursuit is in cooldown
    And cop A is 50.0 m away and cop B is 900.0 m away
    When a host frame runs
    Then cop B is dropped from the chase
    And cop A is not dropped

  # ----------------------------------------------------------------------------------------------
  # After a drop
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: drag ep4 row 76498 (capture time 1502.087): the CopMap goes from the racer,
  #   4046 and 4355 to the racer and 4355; row 76509 (1502.286) carries the mode's calls naming
  #   4046: RpcReferences selector 1 method 1 and selector 14 method 0, GameModeRoot method 3,
  #   TargetVisibility method 1 (the same four calls at row 140708). Each of drag ep4's drops is
  #   followed within 0.2 s by the TargetVisibility call naming its cop. The drop's event is wired
  #   to the participant's move to the mode's final state (EBX: ChaseInterface event 715347009 ->
  #   TriggeredParticipantTransition). Spec note 11.30, 11.47.
  @PUR-COP-OUT-001
  Scenario: A dropped cop leaves the CopMap and the pursuit's participants
    Given cop A and cop B are the chasing cops and the pursuit is live
    When cop A is dropped from the chase
    Then the CopMap sent to the client names cop B and no longer names cop A
    And the client is told that cop A has left the chase state's list and the pursuit's participants

  # Evidence [OBSERVED]: the mode's Chase field (field 14), sent with its value only, carries the
  #   number of cops whenever it changes: Manu 239.389 "1" at cop 24's drop, MRO 620.948 "0". Spec
  #   note 11.51.
  @PUR-COP-OUT-002
  Scenario: The number of cops is told to the client when a cop is dropped
    Given cop A and cop B are the chasing cops
    When cop A is dropped from the chase
    Then the client is told that the pursuit has 1 cop

  # Evidence [INFERRED]: from drag ep4 - cop 5391 (dropped +70.494) is named in 38 sighting reports
  #   from +88.576 and cop 5386 (dropped +74.495) in 29 from +80.608, and neither is on a later
  #   CopMap; and from a scan of every CopMap of five captures: no cop leaves a CopMap that still
  #   names another cop and later comes back in the same pursuit. Spec note 11.16. The client code
  #   behind it is not traced.
  @PUR-COP-OUT-003
  Scenario: A dropped cop does not join the same pursuit again
    Given the pursuit's heat is 2
    And cop A was dropped from the chase
    When the client reports that cop A sights the racer
    Then cop A is not a chasing cop
    And no CopMap is sent

  # Evidence [OBSERVED]: drag ep4's 11 drops: six cops have their chase orders
  #   (ChaseTargetGoal and its LookForLawbreakers goal) replaced by patrol orders (WanderGoal and
  #   LookForLawbreakers) in the drop's row (4046 row 76498, 5391 78247, 5386 78450, 5698 92515,
  #   6586 95119, 5354 110238), one a frame later (4355); four get an empty list of orders instead.
  #   The reason some cops receive empty orders instead is unknown. Spec note 11.17.
  @PUR-COP-OUT-004
  Scenario: Cop 4046 resumes patrolling when dropped in drag episode 4
    Given cop 4046 is chasing the racer in the recorded drag episode 4 pursuit
    When cop 4046 is dropped at row 76498
    Then its orders to chase the racer are removed in that row
    And it is given orders to wander and look for lawbreakers

  # Evidence [OBSERVED]: drag ep4 - cop 4046, dropped at +36.993, lost its driver and its vehicle
  #   at +61.597 and +61.697 (rows 77792, 77796), and its participant stayed until the mode ended
  #   (row 146013, +1368.809); cops 4355, 5391 and 5386 the same. Spec note 11.18.
  @PUR-COP-OUT-005
  Scenario: A dropped cop's participant stays until the pursuit's mode ends
    Given cop A was dropped from the chase
    When cop A's car and driver are removed from the world
    Then cop A's participant is not removed before the pursuit's mode ends

  # ----------------------------------------------------------------------------------------------
  # The pursuit's hold on its cops
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the removal of far police cars (0x144618920) skips a cop
  #   that has a hold (0x1446189b4). Spec note 11.37. OBSERVED - drag ep4 cop 8146, chasing since
  #   +337.0, was 426 to 441 m from the racer at +582 to +586 and 416 to 419 m at +612 to +616
  #   with no other player near, and kept its car; it left only at its drop at +775.4, at 425.2 m.
  @PUR-COP-HOLD-001
  Scenario: A chasing cop keeps its car farther than 400 m from every player
    Given cop A is a chasing cop and the pursuit has a hold on it
    And cop A is 441.0 m from the racer and no other player is nearer
    When the host removes the police cars that are far from every player
    Then cop A's car is not removed
    And cop A is still a chasing cop

  # Evidence [OBSERVED, INFERRED]: OBSERVED - 11 of drag ep4's dropped cops are named by the host's
  #   TargetVisibility method 1 within 0.2 s of the drop (4046 rows 76498/76509, 5391 78247/78254,
  #   4355 78303/78308, 5386 78450/78455 and others), and their cars are removed 4 to 68 s later.
  #   INFERRED - that this is the end of the pursuit's hold; the code that releases it is not
  #   traced. Spec note 11.30, 11.31.
  @PUR-COP-HOLD-002
  Scenario: The pursuit's hold on a cop ends when the cop is dropped
    Given cop A is a chasing cop and the pursuit has a hold on it
    When cop A is dropped from the chase
    Then the pursuit has no hold on cop A
    And cop A's car may be removed like any free police car that is far from every player

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep4's last TargetVisibility method 1 (cop 1947,
  #   row 146013) comes with the mode's end. INFERRED - that the mode's end releases the hold on
  #   every cop still chasing (spec note 11.19 lists it as a step of the dispatch trace without an
  #   address). Spec note 11.30.
  @PUR-COP-HOLD-003
  Scenario: The pursuit's holds end when the pursuit's mode ends
    Given cop A is a chasing cop and the pursuit has a hold on it
    When the pursuit's mode ends
    Then the pursuit has no hold on cop A

# Not specified here, for want of exact evidence (spec note 11.16-11.18, 11.47, 11.51, 11.53):
#   - a cop that joins during a cooldown, and a cop that leaves during one and the re-spot's
#     CopMap: specified in the sight, escape and cooldown feature (PUR-VIS-008, PUR-SPOT-014);
#   - the second condition that refuses a join (a flag on the pursuit's record): its writer is
#     not traced;
#   - which frame a join and its fine go out in (0.09 to 0.12 s after the report in drag ep4; one
#     fine two frames after its join in medium-long): the schedule is not traced;
#   - the orders a joining cop is given, and the two "took a participant" events with no CopMap
#     change in drag ep4 (+1283.508, +1329.108): not grounded by this draft;
#   - a list in the drop-off that switches every drop off while the racer is on it: not traced;
#   - the order in which a frame looks at the cops (it decides which kept cop stays when several
#     are beyond the keep radius, and which of two equally far cops is excess), and the CopMap's
#     order: not traced;
#   - whether distances are measured in three dimensions or on the ground, and between which
#     points of the cars: not recorded in the notes read;
#   - whether a join is taken before or after the chase list's update of the same frame (it
#     decides whether the join's own frame counts toward the 2.0 s): not traced;
#   - whether a cop leaving the chase list also starts the 2.0 s wait again, the wait's value
#     before the first join, and the comparisons at exactly the keep radius and the inner radius
#     beyond the words "greater than" and "nearer than": not recorded in the notes read;
#   - four of 21 official CopMap removals that fit no rule (kept cops at 20 to 510 m), two cops
#     sent after another target (drag 33, long 3171) and two chasing cops removed whole (Manu 30
#     at 510 m, long 2650 at 609 m, the only cop): the deciding code is not traced;
#   - when a dropped cop's car and driver are removed (4 to 68 s after the drop), and six official
#     removals from the visibility map that come with the car's removal and no drop: not traced;
#   - what moves the creation's cops into the chase state 0.1 to 1.4 s after the creation: not
#     traced.
