# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "dispatch trace" = the police-r7 trace record of the client's dispatch manager (its rules
#   S1 to S8, which spec note 11.19 summarises); "spawn trace" = the police-r13 trace record of
#   the spawn loop; "population trace" = the police-r12 trace record with its slot table;
#   client addresses are in the game client image; EBX = installed game content; captures are
#   named by their research names (drag, drag ep2/ep4, E1026, Manu, MRO, long); times are capture
#   clock seconds unless "+" marks seconds from a pursuit's creation; rows are capture row numbers.
# TRACED in this file means one of those records gives the behaviour as traced in the client; the
# draft's author read the records, not the disassembly.
# Official row times are the client capture's times, a little after the host's decision, so a row
# time is evidence for a host time, never the host time itself.

Feature: Police cars on patrol and dispatch
  The open world has a fixed set of authored places where a police car can appear: parking
  points and patrol routes. The host fills slots that meet their heat, spawn and player-view conditions, so the
  police can already be in the world before a pursuit starts. A police car patrols until it sees
  something. On the game's request it may tail a racing rival, up to 800 m. A police car that
  has left its patrol, that nothing holds any more and that is 400 m or more from every player
  is taken out of the world, and its place can be filled again.

  Background:
    Given dispatch placing and removal are enabled for the running world
    And the open world's four police districts (D1 to D4) with their installed slots
    And "a slot" is an authored place for one police car: a point (CopSpawnPoint, one parking position) or a patrol (CopSpawnPatrol, a route with eight start positions)
    And "the dispatch" is the host's manager of the open world's police cars (CopDispatchManager), and "a dispatch update" is one run of its update
    And "the free list" is the dispatch's ordered list of the slots that have no police car
    And "a player's view" is the circle of 400 m radius around that player's car, measured on the ground: only the two ground coordinates count, the height does not
    And "inside a view" means nearer than 400 m to that player's car on the ground
    And a cop is "patrolling" from the moment it is placed (state 0), "tailing" while it follows a racing rival at the game's request (state 1) and "released" once a tail has ended or a game mode has taken it (state 2)
    And "a hold" is a claim on a cop, by its tail or by a game mode such as a pursuit; a cop can have several
    And "a racer" is a computer-driven rival roaming the world or a computer-driven opponent of a running event; a traffic car is not a racer and a cop is not a racer

  # ----------------------------------------------------------------------------------------------
  # The slots and the free list
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the dispatch's init 0x14460aed0 pushes one free-list entry per linked point
  #   (link 0x114cb69d, 0x14460b6cf-0x14460b7e4) and per linked patrol (link 0x24e45f27). Spawn
  #   trace 1; population trace. EBX D1_Cops to D4_Cops (population trace slot table): linked
  #   points 10, 10, 9, 8 and linked patrols 7, 7, 6, 6. Spec note 11.32 item 3, 11.37 item 1.
  @PUR-DSP-SLOT-001
  Scenario: The free list starts with every linked slot of the four districts
    When the dispatch starts
    Then the free list holds 63 slots: 37 points and 26 patrols
    And no police car has been placed yet

  # Evidence [TRACED]: as PUR-DSP-SLOT-001 - the init takes only the points and patrols linked to
  #   the dispatch. EBX (population trace slot table): 70 authored slots, 7 of them not linked:
  #   D1 patrol 2, D2 points 20 to 24 and D3 point 34.
  @PUR-DSP-SLOT-002
  Scenario: A slot that is not linked to the dispatch is never filled
    Given the patrol with route index 2 of district D1, which is authored but not linked to the dispatch
    And none of its start positions is inside a player's view
    When the dispatch runs its updates
    Then no police car is ever placed on that patrol

  # Evidence [TRACED]: spawn loop 0x144618160 (called only from the dispatch update 0x144616330 at
  #   0x14461638e) walks the whole free list; an entry that spawns is erased in place and the walk
  #   goes on; there is no count compare and no early exit. Spawn trace 1; spec note 11.37 item 1.
  #   OBSERVED: all three captures create their cops in one burst at the world's start - drag 29
  #   at 23.1 to 23.6 s, E1026 26 at 22.8 to 23.0 s and 1 at 24.4 s, MRO 25 at 23.1 to 23.5 s;
  #   about 30 cops stand in the first 30 s sample of each (spawn trace 3, corrected in spec note
  #   11.37). The heat limit of chasing cops (1, 1, 2, 2, 2, 3, 3, 4, 4, 4) does not limit this.
  @PUR-DSP-SLOT-003
  Scenario: One dispatch update fills the 30 eligible slots in the four installed districts
    Given the free list holds 63 slots, 30 of which need no heat
    And no player's view covers any slot and no pursuit is running
    When one dispatch update runs
    Then 30 police cars are placed in that update, one at each slot that needs no heat
    And the free list holds the other 33 slots

  # Evidence [TRACED]: the init puts every linked slot on the free list (PUR-DSP-SLOT-001); EBX
  #   RequiredHeat of the 63 linked slots, all AutoSpawn (population trace slot table; spawn
  #   trace 1): heat 0 - 16 points and 14 patrols; heat 7 - 1 patrol (D4 patrol 2); heat 8 - 15
  #   points and 7 patrols; heat 9 - 6 points and 4 patrols. How the heat opens a slot is
  #   PUR-DSP-SLOT-009. OBSERVED: no capture reaches heat 7, so no capture shows a slot that
  #   needs heat being filled (spawn trace 4).
  @PUR-DSP-SLOT-004
  Scenario Outline: The free list's slots that need heat <heat>
    When the dispatch starts
    Then <points> points and <patrols> patrols of the free list need heat <heat>
    And no slot of the free list needs a heat that is not 0, 7, 8 or 9

    Examples:
      | heat | points | patrols |
      | 0    | 16     | 14      |
      | 7    | 0      | 1       |
      | 8    | 15     | 7       |
      | 9    | 6      | 4       |

  # Evidence [TRACED]: a point's entry stays when 0x144607d20(views, position) is true; that test
  #   is (x - vx)^2 + (z - vz)^2 < [view+0x40] for any view, reading the two ground coordinates
  #   only; [view+0x40] = 400^2 is stored at 0x14461912c; one view per player, centred on the
  #   player's car (0x144604410, 0x144618f70). Spawn trace 1; dispatch trace (view radius). Spec
  #   note 11.37 item 1. OBSERVED: drag - the least ground distance from a point to any player at
  #   its cop's listing is 407, 440, 445, 450, 453, 457, 479, 497 m and more (and 382 m with the
  #   racer at speed on a 3.9 m position grid; one case at 205 m is unexplained) (spawn trace 4).
  @PUR-DSP-SLOT-005
  Scenario Outline: A point is filled only when it is inside no player's view (<distance> m)
    Given a point that needs no heat is on the free list
    And the only player's car is <distance> m from the point on the ground
    When one dispatch update runs
    Then a police car <placed> placed at the point

    Examples:
      | distance | placed |
      | 300.0    | is not |
      | 399.9    | is not |
      | 400.0    | is     |
      | 401.0    | is     |

  # Evidence [TRACED]: the view test 0x144607d20 reads the position's first and third coordinate
  #   only ([rdx] and [rdx+8]). Spawn trace 1; spec note 11.37 item 1.
  @PUR-DSP-SLOT-006
  Scenario: The height between a player and a point does not count
    Given a point that needs no heat is on the free list
    And the only player's car is 300.0 m from the point on the ground and 300.0 m below it
    When one dispatch update runs
    Then no police car is placed at the point

  # Evidence [TRACED]: the view test is run against every view of the view system
  #   ([+0x320, +0x328), one per player); one hit keeps the entry. Dispatch trace (despawn test,
  #   the same function); spawn trace 1.
  @PUR-DSP-SLOT-007
  Scenario: One player's view is enough to keep a point empty
    Given a point that needs no heat is on the free list
    And one player's car is 900.0 m from the point and another player's car is 350.0 m from it, both on the ground
    When one dispatch update runs
    Then no police car is placed at the point

  # Evidence [TRACED]: the spawn loop keeps a point's entry when its AutoSpawn (record +0x4c) is 0
  #   (0x144618318-0x144618370). Spawn trace 1. EBX: every linked district slot is AutoSpawn; the
  #   police logic's own CopSpawnPatrol and the Cops_SpawnPoints point are not (spec note 1.7;
  #   dispatch trace, open item on the spawn group data). A patrol that does not spawn by itself
  #   is the event feature's (it is placed only on the game's request).
  @PUR-DSP-SLOT-008
  Scenario: A point that does not spawn by itself is never filled
    Given a point that does not spawn by itself (AutoSpawn false) is on the free list
    And no player's view covers it
    When the dispatch runs its updates
    Then no police car is placed at that point

  # Evidence [TRACED, INFERRED]: TRACED - after the view test an entry stays when its RequiredHeat
  #   is above 0x144605370(dispatch, position, 500.0): the highest [record+0x1d8] over the pursuit
  #   records whose racer's car lies within 500 m, all three coordinates counted
  #   (0x144605478-0x144605516); for a patrol the test is made at the start position that passed
  #   the view test, and a failure keeps the entry (0x1446182f1-0x14461830e). Spawn trace 1.
  #   INFERRED - that +0x1d8 is the pursuit's heat as the client is told it (the capped heat):
  #   the member's name hash and one fit (drag, a slot of heat 9 near an uncapped heat 9 with no
  #   spawn). Spec note 11.37 item 1. The comparison at exactly 500.0 m is not recorded.
  @PUR-DSP-SLOT-009
  Scenario Outline: A slot that needs heat 8 and a pursuit of heat <heat> at <distance> m
    Given a point that needs heat 8 is on the free list and is inside no player's view
    And the only pursuit has heat <heat> and its racer's car is <distance> m from the point
    When one dispatch update runs
    Then a police car <placed> placed at the point

    Examples:
      | heat | distance | placed |
      | 7    | 100.0    | is not |
      | 8    | 499.0    | is     |
      | 8    | 501.0    | is not |
      | 9    | 499.0    | is     |

  # Evidence [TRACED]: 0x144605370 returns 0 when no pursuit's racer is within 500 m, and a slot
  #   with RequiredHeat above that stays. Spawn trace 1.
  @PUR-DSP-SLOT-010
  Scenario: A slot that needs heat stays empty while no pursuit is near
    Given a point that needs heat 8 is on the free list and is inside no player's view
    And no pursuit is running
    When the dispatch runs its updates
    Then no police car is placed at the point

  # Evidence [TRACED]: 0x144605370 takes the maximum over the pursuits in range
  #   (0x144605478-0x144605516). Spawn trace 1.
  @PUR-DSP-SLOT-011
  Scenario: Of several pursuits near a slot the highest heat counts
    Given a point that needs heat 8 is on the free list and is inside no player's view
    And a pursuit of heat 3 and a pursuit of heat 8 each have their racer's car 200.0 m from the point
    When one dispatch update runs
    Then a police car is placed at the point

  # Evidence [TRACED]: an entry that does not pass is left where it is and the walk moves to the
  #   next (r15 += 0xc); it is tested again on the next call. Spawn trace 1; spec note 11.37 item 1.
  @PUR-DSP-SLOT-012
  Scenario: A slot that does not pass keeps its place on the free list and is tried again
    Given the free list holds point A, then point B, both needing no heat
    And point A is inside a player's view and point B is not
    When one dispatch update runs
    Then a police car is placed at point B
    And the free list holds point A alone
    And point A is filled by the first later update in which it is inside no player's view

  # Evidence [OBSERVED, TRACED]: OBSERVED - drag ep4: the first pose of every official cop parked
  #   at a point is 0 to 1 m from a linked heat-0 point (13 cops, among them 5354 at D1 point 3,
  #   33 at D1 point 7 and 7564 at D2 point 19); over the captures 29 cop listings with a position
  #   within 6 s lie within 6 m of a point (drag 17, E1026 2, MRO 10) and none is off a slot.
  #   Spawn trace 4; spec note 11.32. TRACED - the spawn request is given the point's record.
  @PUR-DSP-SLOT-013
  Scenario: A police car placed at a point stands at the point's authored position
    Given D1 point 3 is on the free list and is inside no player's view
    When one dispatch update runs
    Then a police car stands at that point's authored position

  # Evidence [TRACED, OBSERVED]: TRACED - the spawn loop places police cars at free-list entries
  #   only; it does not read the racer's position except for the heat test, does not query the
  #   road network and has no per-heat count; the four other callers of the participant request
  #   0x144610530 are generic spawners that use neither the free list, the views nor the heat.
  #   Spawn trace 1, 2. OBSERVED - every pursuit cop of the captures first appears at a linked
  #   heat-0 slot, listed 19.5 to 1,103 s before its first pose near the racer (spawn trace 4 as
  #   corrected in spec note 11.37; drag ep4 7564: listed at +221.3, first pose at +656.3).
  @PUR-DSP-SLOT-014
  Scenario: A pursuit brings no extra police car into the world
    Given every slot that needs no heat has its police car
    When a pursuit of heat 2 starts
    Then no police car is placed for the pursuit
    And the cops that join it are cops already placed at slots

  # Evidence [OBSERVED, INFERRED, TRACED]: OBSERVED - every official cop has a participant, a driver
  #   (Actor with the cop words [0, 1]) and the police list's add call naming it (Cops sub-level
  #   selector 12 method 0 [Cops, cop]) in its creation rows: drag cop 2257, rows 40637 and 40648.
  #   Spec note 11.9. INFERRED - that this call is the dispatch's notice of a new cop (dispatch
  #   trace: the calls pair with the removals, PUR-DSP-GONE-006). TRACED - the new participant is
  #   named "Ai-N" from a counter with no capacity check (0x144610530, 0x144604200; spawn trace 1).
  @PUR-DSP-SLOT-015
  Scenario: A newly placed cop is put on the police list
    When a police car is placed at a slot
    Then the host creates the cop's participant and driver
    And the host tells the client that the cop is on the police list (Cops add)

  # ----------------------------------------------------------------------------------------------
  # Patrol routes and patrol orders
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the init's sampler 0x144604db0 takes eight positions per patrol at k/8 of
  #   the route's length, k = 0 to 7 (population trace, slot table script); the spawn loop reads
  #   them as the patrol record's samples (record of 0x38 bytes, samples of 64 bytes each; spawn
  #   trace 1). The trace measured the length along the route's authored points; the exact curve
  #   the client measures along is not recorded. Spec note 11.32 item 3.
  @PUR-DSP-PAT-001
  Scenario: A patrol has eight start positions, evenly spaced along its route
    Given a patrol whose route is 800 m long
    When the dispatch starts
    Then the patrol's start positions are at 0, 100, 200, 300, 400, 500, 600 and 700 m along the route

  # Evidence [TRACED, INFERRED]: TRACED - for a patrol entry the start index is
  #   0x1433ff940(dispatch+0x3d0, 0, n-1), a random whole number from 0 to n-1, when
  #   0x1433ca9f0(ctx, 0x142f69748) is true and n > 1, else 0; it is drawn for each entry on each
  #   pass (0x14461821e-0x14461824c). Spawn trace 1. INFERRED - that the flag is
  #   EnableRandomPatrolPositions (EBX CopsInstancePrefab: true); the generator itself is not
  #   read; the distribution of its draws is unknown.
  @PUR-DSP-PAT-002
  Scenario: A patrol's first start position is drawn at random each time it is tried
    Given a patrol that needs no heat is on the free list
    And random patrol starts are enabled
    When a dispatch update tries the patrol
    Then the start position it tries first is drawn from positions 0 through 7
    And a new draw is made the next time the patrol is tried

  # Evidence [TRACED]: each start position is tested against every view on the ground,
  #   (x - vx)^2 + (z - vz)^2 < [view+0x40] (0x14461829a-0x1446182b9); inside any view the walk
  #   moves to the next position (0x1446182d1); the first position outside every view is taken.
  #   Spawn trace 1; spec note 11.37 item 1. OBSERVED: drag - 10 cop listings within 80 m of a
  #   patrol start position, E1026 3, MRO 14 (spawn trace 4).
  @PUR-DSP-PAT-003
  Scenario: A patrol car starts at the first start position, from the drawn one on, that no player can see
    Given a patrol whose start positions 0 to 3 are inside a player's view and 4 to 7 are inside none
    And the start position drawn for this try is position 2
    When the dispatch update tries the patrol
    Then a police car is placed at start position 4

  # Evidence [TRACED]: after a full turn through the start positions with every one inside a view
  #   the entry stays on the free list (0x1446182e0). Spawn trace 1; spec note 11.37 item 1.
  @PUR-DSP-PAT-004
  Scenario: A patrol whose every start position is inside a view stays empty
    Given a patrol that needs no heat is on the free list
    And all eight of its start positions are inside a player's view
    When one dispatch update runs
    Then no police car is placed on the patrol
    And the patrol is still on the free list

  # Evidence [OBSERVED]: a patrol cop carries a route order naming its district's police level,
  #   the patrol class 5373 and the route's index among the district's registered patrols, and a
  #   look-for-lawbreakers order with no target: E1026 cop 1115 at 425.592 (row 21887), route
  #   index 5 of D2's 7, then look for lawbreakers {no target, true}; drag has 39 such route
  #   orders, all on heat-0 patrols (D1 0/1/3/4/6, D2 4/5, D3 2/5, D4 1/3/4/5), with the districts'
  #   counts 8, 7, 6 and 6 (spawn trace 4; population trace slot table). Spec note 11.10, 11.32.
  @PUR-DSP-PAT-005
  Scenario Outline: A cop placed on a patrol is ordered to drive its route and look for lawbreakers (<district>)
    When a police car is placed on the patrol with route index <index> of district <district>
    Then the cop is ordered to drive route <index> of that district's <count> patrol routes (TrafficGoal)
    And the cop is ordered to look for lawbreakers, with no target (LookForLawbreakersGoal)
    And the cop is patrolling

    Examples:
      | district | index | count |
      | D1       | 4     | 8     |
      | D2       | 5     | 7     |
      | D3       | 2     | 6     |
      | D4       | 3     | 6     |

  # Evidence [OBSERVED, INFERRED]: OBSERVED - some official cops carry the look-for-lawbreakers
  #   order alone, with no route: drag cop 2257 (row 40637), whose first pose is at D2 point 19
  #   (spawn trace 4); the dispatch trace counts such cops as patrolling (they were granted
  #   tails: E1026 1731, Manu 68 and 5910). INFERRED - that these are the cops placed at points:
  #   the rows of one cop and the absence of a route at a point; no trace of the order's builder.
  #   Spec note 11.9, 11.10.
  @PUR-DSP-PAT-006
  Scenario: A cop placed at a point is ordered to look for lawbreakers and has no route
    When a police car is placed at a point
    Then the cop is ordered to look for lawbreakers, with no target (LookForLawbreakersGoal)
    And the cop is given no route
    And the cop is patrolling

  # ----------------------------------------------------------------------------------------------
  # Tailing a racing rival (the dispatch's soft chase)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the client's request (Cops selector 11 method 0
  #   [Cops, cop, vehicle], delegate 0x144610230) reaches the grant 0x144607f70, which needs: the
  #   cop's state is 0; a racer of the racer set (+0x3b0) owns the vehicle; no other state-1 cop
  #   already targets that racer. On a grant: target = the racer, state 1, holds + 1, the cop's
  #   orders rebuilt (0x144603690, 0x144603dd0), the rival manager told (0x1446809e0). Dispatch
  #   trace (traced 1). OBSERVED - E1026 cop 1115: request naming vehicle 2134 of racer 2100 at
  #   432.579 (row 22250); its orders become chase 2100 and look for lawbreakers {no target,
  #   true} at 432.693 (row 22256). Every such request in E1026 and Manu from a patrolling cop
  #   with a free racer was granted within 0.1 to 0.2 s (10 grants). Spec note 11.19.
  @PUR-DSP-TAIL-001
  Scenario: A patrolling cop is allowed to tail a racer when the game asks
    Given cop 1115 is patrolling
    And vehicle 2134 is the car of racer 2100, and no cop is tailing racer 2100
    When the game asks that cop 1115 tail vehicle 2134 (tail request)
    Then cop 1115 is tailing racer 2100
    And cop 1115's patrol orders are replaced by an order to chase racer 2100 and an order to look for lawbreakers with no target
    And the tail has one hold on cop 1115

  # Evidence [OBSERVED, TRACED]: OBSERVED - the granted targets are rivals roaming the world
  #   (wander order) and computer-driven opponents of a running race (E1026 cop 1115's racer 2100
  #   and cop 1214's racer 2104 are opponents of race 2115); 13 of 13 E1026 requests and 27 of 27
  #   Manu requests fit the grant rule. Dispatch trace (traced 2, fits); spec note 11.37 item 3.
  #   TRACED - the racer set is a participant set read through a racer adapter (link 0x33b6b8cc);
  #   what puts a participant in it is not traced.
  @PUR-DSP-TAIL-002
  Scenario Outline: The car of <racer> can be tailed
    Given a patrolling cop
    And a vehicle driven by <racer> that no cop is tailing
    When the game asks that the cop tail that vehicle
    Then the cop is tailing that racer

    Examples:
      | racer                                         |
      | a rival roaming the world                     |
      | a computer-driven opponent of a running event |

  # Evidence [TRACED, OBSERVED]: TRACED - the three conditions of the grant 0x144607f70 (state 0;
  #   the vehicle is a racer's; no other state-1 cop targets that racer, loop at 0x1446080ef).
  #   OBSERVED - refusals in the captures: a cop already tailing (E1026 1115's second request at
  #   437.714, row 22516, gets no change of orders) or released; a vehicle of a cop (Manu 671 ->
  #   15; drag 8 -> 2257 and 3067); a vehicle of traffic (Manu 15 -> 3593, 4251 -> 5538 and
  #   5573); a racer already tailed (Manu 671 -> racer 3503, tailed by 3920). No host row answers
  #   a refused request. Dispatch trace (traced 2).
  @PUR-DSP-TAIL-003
  Scenario Outline: A tail request is refused when <reason>
    Given <reason>
    When the game asks that the cop tail the vehicle
    Then the cop's state and orders do not change
    And the host sends nothing in answer

    Examples:
      | reason                                                     |
      | the cop is already tailing another racer                   |
      | the cop is released                                        |
      | the vehicle is another cop's car                           |
      | the vehicle is a traffic car                               |
      | another cop is already tailing the racer the vehicle is of |

  # Evidence [TRACED]: the dispatch update 0x144616330 (0x14461663e-0x1446166c3) adds a cop to the
  #   NonPursuitParticipants set (name hash 0x459fbf6a) with 0x14405c8c0 and removes it with
  #   0x144062860 so that membership equals "state is 1". Dispatch trace (traced 0). What the set
  #   is used for (the facing test at a pursuit's start) is the pursuit-start feature's.
  @PUR-DSP-TAIL-004
  Scenario: The set of tailing cops holds exactly the cops that are tailing
    Given cop A is tailing a racer and cops B and C are not
    When a dispatch update runs
    Then the set of tailing cops (NonPursuitParticipants) holds cop A
    And it holds neither cop B nor cop C

  # Evidence [TRACED]: the dispatch update releases a tail when the square of the ground distance
  #   between the cop and its target is above 640000, that is 800 m (constant at 0x1422b9fe4);
  #   the release 0x1446093d0 takes one hold off, sets state 2 and builds a wander order
  #   {false, false, true} and a look-for-lawbreakers order {no target, true} (0x143fcda80,
  #   0x143fbd610, 0x14463a9f0). Dispatch trace (traced 3, rule S4). Spec note 11.19.
  @PUR-DSP-TAIL-005
  Scenario Outline: A tail ends when the racer is more than 800 m from the cop (<distance> m)
    Given a cop is tailing a racer
    And the racer's car is <distance> m from the cop's car on the ground
    When a dispatch update runs
    Then the cop <result>

    Examples:
      | distance | result           |
      | 799.0    | is still tailing |
      | 800.0    | is still tailing |
      | 800.5    | is released      |
      | 848.0    | is released      |

  # Evidence [TRACED]: the 800 m test uses the two ground coordinates (2D distance squared).
  #   Dispatch trace (traced 3).
  @PUR-DSP-TAIL-006
  Scenario: The height between the cop and the racer does not count for the 800 m
    Given a cop is tailing a racer
    And the racer's car is 790.0 m from the cop's car on the ground and 200.0 m above it
    When a dispatch update runs
    Then the cop is still tailing

  # Evidence [TRACED]: the same update rule releases a tail whose target is gone. Dispatch trace
  #   (traced 3, rule S4).
  @PUR-DSP-TAIL-007
  Scenario: A tail ends when the racer's car is gone
    Given a cop is tailing a racer
    When the racer's car is removed from the world
    Then the cop is released in the next dispatch update

  # Evidence [TRACED, OBSERVED]: TRACED - the release 0x1446093d0 (as PUR-DSP-TAIL-005) and the
  #   set's rule (PUR-DSP-TAIL-004). OBSERVED - the released cops of the captures carry the wander
  #   and look-for-lawbreakers orders ("released-wander": E1026 1214 at 472.095, 1115 at 480.693;
  #   dispatch trace census).
  @PUR-DSP-TAIL-008
  Scenario: A cop whose tail ends wanders and looks for lawbreakers
    Given a cop is tailing a racer and has no other hold
    When the tail ends
    Then the cop's order to chase the racer is replaced by an order to wander and an order to look for lawbreakers with no target
    And the cop is released and has no hold
    And the cop is no longer in the set of tailing cops

  # Evidence [TRACED]: the game-mode add 0x144609a80 ends a soft chase first, then sets state 2
  #   and adds a hold. Dispatch trace (traced 4, rule S5). OBSERVED: E1026 ep3 - cop 1115, tailing
  #   racer 2100 since 432.579, is the creation cop of the pursuit of racer 362 at 447.294 (row
  #   23014: its orders become chase 362).
  @PUR-DSP-TAIL-009
  Scenario: A pursuit that takes a tailing cop ends the tail
    Given cop 1115 is tailing racer 2100
    When a pursuit takes cop 1115 as one of its cops
    Then cop 1115 is no longer tailing racer 2100
    And cop 1115 is released, with one hold, the pursuit's

  # ----------------------------------------------------------------------------------------------
  # Holds
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: 0x144609910 registers every game mode's participant set with the dispatch,
  #   with no filter; a cop added to such a set goes through 0x144609a80: state 2, holds + 1.
  #   Dispatch trace (traced 4, rule S5). Which cops a pursuit takes, and when it lets them go, is
  #   the joining-and-dropping feature's.
  @PUR-DSP-HOLD-001
  Scenario: A cop a game mode takes is released from patrol and held
    Given a patrolling cop with no hold
    When a game mode takes the cop as one of its participants
    Then the cop is released (no longer patrolling)
    And the cop has one hold

  # Evidence [TRACED]: the game-mode remove 0x144609e30 takes one hold off and, at 0, builds the
  #   wander and look-for-lawbreakers orders; the removal of a mode (0x14460a260) unregisters its
  #   set. Dispatch trace (traced 4, rule S5).
  @PUR-DSP-HOLD-002
  Scenario: A cop whose last hold ends wanders and looks for lawbreakers
    Given a released cop with one hold, a game mode's
    When that game mode lets the cop go
    Then the cop has no hold
    And the cop is ordered to wander and to look for lawbreakers with no target
    And the cop stays released: it is not given a patrol route again

  # Evidence [TRACED]: holds are a count (+0x4c), raised by each add and lowered by each remove;
  #   the wander orders are built only at 0. Dispatch trace (traced 4).
  @PUR-DSP-HOLD-003
  Scenario: A cop held twice stays held until both holds end
    Given a released cop with two holds
    When one of the holds ends
    Then the cop has one hold
    And the cop's orders do not change

  # ----------------------------------------------------------------------------------------------
  # Taking police cars out of the world
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the removal 0x144618920(dispatch, force 0), run from the
  #   dispatch update at 0x144616398, takes a cop when its state is not 0 (+0x44), its holds are 0
  #   (+0x4c), it has a vehicle (+0x220) and the view test 0x144607d20 on the vehicle's position
  #   is false (PUR-DSP-SLOT-005: on the ground, d^2 < 400^2 is "inside"). Dispatch trace (traced
  #   5, 6, rule S6); spawn trace 1. OBSERVED - of the 229 official removals with a cop and a
  #   player position, 209 are at 370 m or more (positions on a 4 m grid, up to 2 s old); the
  #   other 20 are put down to stale positions of cops driving away (four examples given), to the
  #   bust and wreck path (two), and one is unexplained (long 6392 at 88 m). Dispatch trace
  #   (traced 9).
  @PUR-DSP-GONE-001
  Scenario Outline: A released cop with no hold is removed once its car is inside no player's view (<distance> m)
    Given a released cop with no hold
    And its car is <distance> m from the only player's car on the ground
    When one dispatch update runs
    Then the cop's car <removed> removed from the world

    Examples:
      | distance | removed |
      | 100.0    | is not  |
      | 399.0    | is not  |
      | 400.0    | is      |
      | 414.0    | is      |

  # Evidence [TRACED]: the removal's view test is run against every player's view; one hit keeps
  #   the car. Dispatch trace (traced 5).
  @PUR-DSP-GONE-002
  Scenario: One player within 400 m keeps a free police car in the world
    Given a released cop with no hold
    And its car is 399.0 m from one player's car and 900.0 m from another's, on the ground
    When one dispatch update runs
    Then the cop's car is not removed

  # Evidence [TRACED]: the removal skips a cop in state 0 (0x1446189aa); a patrolling cop is never
  #   removed. Spawn trace 1; dispatch trace (traced 5). Spec note 11.31.
  @PUR-DSP-GONE-003
  Scenario: A patrolling cop is never removed, however far it is from every player
    Given a patrolling cop whose car is 3,000 m from every player's car
    When the dispatch runs its updates
    Then the cop's car is not removed
    And its slot stays off the free list

  # Evidence [TRACED]: the removal skips a cop whose holds are not 0 (0x1446189b4); a tail is one
  #   hold (PUR-DSP-TAIL-001). Dispatch trace (traced 5); spec note 11.37 item 4. The same rule
  #   for a cop a pursuit holds is the joining-and-dropping feature's.
  @PUR-DSP-GONE-004
  Scenario: A tailing cop is not removed while it is tailing
    Given a cop is tailing a racer
    And the cop's car is 500.0 m from every player's car
    When one dispatch update runs
    Then the cop's car is not removed

  # Evidence [TRACED]: the removal needs the cop to have a vehicle (+0x220). Dispatch trace
  #   (traced 5). The other way a cop goes, after it has lost its car in a bust or a wreck, is
  #   not traced (dispatch trace, open item).
  @PUR-DSP-GONE-005
  Scenario: A cop without a car is not removed by the far-car rule
    Given a released cop with no hold and no car
    When one dispatch update runs
    Then the cop is not removed by that update

  # Evidence [OBSERVED, INFERRED]: OBSERVED - a removed cop is named by the police list's remove
  #   call (Cops selector 12 method 1 [Cops, cop]) and its orders, driver, car and participant are
  #   deleted: 35 such removals in E1026, 46 in Manu, 70 in MRO, 139 in drag, 122 in long (E1026
  #   cop 1115 at 480.693, row 24805, 605 m from the player). INFERRED - that the call is the
  #   dispatch's notice of the removal and comes before the deletions (dispatch trace, inferred
  #   1, rule S6; the erase path's event 0x1445f45f0).
  @PUR-DSP-GONE-006
  Scenario: A removed cop is taken off the police list and deleted
    Given a released cop with no hold and no game mode that still lists its participant
    When the dispatch removes the cop's car
    Then the host tells the client that the cop is off the police list (Cops remove)
    And the cop's orders, driver, car and participant are deleted

  # Evidence [TRACED]: the removal pushes the cop's slot {index, type, not forced} at the end of
  #   the free list (0x144618c79-0x144618cbf). Spawn trace 1; spec note 11.37 item 1.
  @PUR-DSP-GONE-007
  Scenario: A removed cop's slot goes to the end of the free list
    Given the free list holds point A, then point B, and a released cop with no hold came from point C
    When the dispatch removes that cop's car
    Then the free list holds point A, then point B, then point C

  # Evidence [TRACED, OBSERVED]: TRACED - in the dispatch update the spawn loop (0x14461638e)
  #   runs before the removal (0x144616398), so a slot freed by an update is first tried by the
  #   next. Spawn trace 1. OBSERVED - an add follows a removal 0.0 to 0.5 s later in most pairs
  #   (E1026: 198.590 -> 198.790, 472.095 -> 472.493, 480.693 -> 480.793); drag's point slots
  #   refill with the nearest player 407 to 497 m away. Dispatch trace (inferred 1); spawn trace 4.
  @PUR-DSP-GONE-008
  Scenario: A freed slot is filled again by a later update, not by the one that freed it
    Given a released cop with no hold came from a point that needs no heat and is inside no player's view
    When a dispatch update removes that cop's car
    Then no police car is placed at that point in the same update
    And a new police car, a new cop, is placed at that point by the next dispatch update

  # Evidence [OBSERVED, INFERRED]: OBSERVED - cops released close to a player are removed 7 to 25
  #   s later, having driven away at 15 to 40 m/s (drag 4046: 24.6 s; 16 of 18 released-wander
  #   removals fit within the position age); cops already beyond 400 m when their pursuit's mode
  #   ends are removed at the mode's end (E1026 cop 26 at 198.590, mode end 198.690; E1026 1115
  #   at 480.693, end 480.793; Manu 40 at 259.084, end 259.184). INFERRED - that the delay is the
  #   distance rule alone (PUR-DSP-GONE-001), with no timer. Dispatch trace (traced 10, inferred
  #   2). One counter-case is unexplained: MRO cop 1106, kept at 412 to 483 m for about 5 s.
  @PUR-DSP-GONE-009
  Scenario: A released cop stays while its car is within the player's view
    Given a pursuit lets its last hold on a cop go while the cop's car is 50.0 m from the only player's car
    When the cop drives away
    Then the cop's car is not removed while it is nearer than 400 m to the player's car on the ground

  # ----------------------------------------------------------------------------------------------
  # Which police cars a player's game is given (the participant view)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - all 30 cop drivers (Actors) are sent to the
  #   recording client at once (drag, 30 at 23.6 s), but a cop's car only later: drag cop 5354 is
  #   listed at 1301.284 (row 66443) and has no car on the client until 1887.690 (row 96304), when
  #   it is 474.7 m from the racer; the recording client holds 12 cars in steady state (its own
  #   and 11 computer-driven) and never more than 11 cars that a computer-driven participant
  #   names, in drag, E1026 and MRO. INFERRED - that the car is sent to exactly the clients whose
  #   participant view holds the cop (PUR-DSP-VIEW-002); the sending rule itself is not traced.
  #   Spec note 11.37 item 2; spawn trace 3; population trace item 1.
  @PUR-DSP-VIEW-001
  Scenario: A placed cop exists for every player, but its car is sent only to players whose view of participants holds it
    Given a police car was placed at a slot 1,500 m from the only player
    When the host sends that player's game the world
    Then the game is sent the cop's participant and driver
    And the game is not sent the cop's car
    And the game is sent the car once the player's participant view holds the cop

  # Evidence [TRACED]: the participant view's update 0x1445f1000-0x1445f17ff and its scoring
  #   0x1445e2ff0: the centre is the player's car; a candidate at a distance (all three
  #   coordinates) of MaxDistance or more is skipped; the sorted list is taken while fewer than
  #   ParticipantCount are held (cmp r8d, [r13+0xf0] at 0x1445f12d0). EBX ParticipantViewEntityData
  #   (world instancing schematic): ParticipantCount 12, MaxDistance 800. Spec note 11.37 item 2.
  @PUR-DSP-VIEW-002
  Scenario Outline: A player's participant view takes a cop only within 800 m (<distance> m)
    Given fewer than 12 participants are within 800 m of the player's car
    And a cop's car is <distance> m from the player's car
    When the player's participant view is worked out
    Then the view <holds> the cop

    Examples:
      | distance | holds         |
      | 700.0    | holds         |
      | 799.0    | holds         |
      | 800.0    | does not hold |
      | 900.0    | does not hold |

  # Evidence [TRACED]: as PUR-DSP-VIEW-002 (the count test at 0x1445f12d0; ParticipantCount 12).
  #   The view also holds players, rivals and event opponents; its overlap and least-inclusion
  #   sets are not traced. Spec note 11.37 item 2.
  @PUR-DSP-VIEW-003
  Scenario: A player's participant view holds at most 12 participants
    Given 15 participants, the player among them, are within 800 m of the player's car
    When the player's participant view is worked out
    Then the view holds 12 participants, those with the lowest scores

  # Evidence [TRACED]: scoring functor 0x1445e2ff0: score = distance, plus HysteresisBias 200 when
  #   the candidate is not yet in the view, less PlayerDistanceBias 100 for a player (EBX
  #   ParticipantViewEntityData). A further CohesionDistanceBias for a "cohesive" candidate is
  #   traced but when it applies is not. Spec note 11.37 item 2.
  @PUR-DSP-VIEW-004
  Scenario Outline: The view prefers what it already holds, and players (<candidate>)
    Given a candidate for a player's participant view: <candidate>, 500.0 m from the player's car
    And the cohesion bias does not apply to the candidate
    When the candidate's score is worked out
    Then the score is <score>

    Examples:
      | candidate                                 | score |
      | a cop the view already holds              | 500.0 |
      | a cop the view does not yet hold          | 700.0 |
      | another player the view already holds     | 400.0 |
      | another player the view does not yet hold | 600.0 |

# Not specified here, for want of exact evidence (spec note 1.7, 7, 11.37, 11.49; the traces' open items):
#   - how often the dispatch update runs, so every delay above is "the next update", not a time;
#   - the two conditions that switch the dispatch's placing and removing on (a non-empty world
#     instancing set and an unidentified value of the AI participant manager, 0x14411c680), and so
#     why the official cops appear 22.8 to 23.6 s into a session;
#   - the first order of the free list (points and patrols, district by district): not traced;
#   - the comparison at exactly 500.0 m of the heat test, and whether a slot's heat is ever read
#     from anything but a pursuit;
#   - a player without a car (in the garage or a menu): whether such a player has a view at all;
#     one official point was refilled with a player 205 m away, unexplained;
#   - how often a view's centre is refreshed (it may lag a fast car: one refill at 382 m);
#   - the removal of every police car when the dispatch is torn down (a forced removal, traced as
#     a call only), and what happens to the police when the last player leaves the world;
#   - the way a cop goes after it has lost its car in a bust or a wreck (car gone, participant
#     removed 0.2 to 3.7 s later: MRO 1694, Manu 37): not traced;
#   - whether a player's car can be tailed: no official request names one, and what makes a
#     participant "a racer" for the grant is not traced;
#   - the delay between a tail request and its grant as a rule (0.1 to 0.2 s in the rows), the
#     actor flag written at a grant, and when a tail on an event's opponent ends at the event's end;
#   - how a police car drives: the patrol, wander, chase and search orders' parameters and the
#     host's own motion of a police car no game is driving are not traced (a replay of recorded
#     host motion was tried and withdrawn, spec note 11.49); which machine drives a police car
#     near a player is not this feature's;
#   - the cops' orders during a pursuit, a cooldown and after a drop: other police features;
#   - the police car's model and its variants (Crown Victoria; EBX names a Charger bundle too) and
#     which slot gets which: not read;
#   - six official cops of drag ep4 (4232, 4873, 5368, 5490, 5737, 5976) that never show a
#     position: which slots they took is unknown;
#   - the participant view's overlap and least-inclusion sets and its cohesion test.
