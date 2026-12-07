# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "wire fixtures" = the ten official episodes extracted for the wire check (spec note 11.51):
#   drag ep2, drag ep3, drag ep4, E1026 ep3, E1026 ep4, MRO ep2, MRO ep3, TT020 ep4, ep5 and ep6;
#   addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names; times written
#   "+n s" are seconds from the pursuit's creation; "row" is a capture row number and "fixture
#   row" the row number in a wire fixture's own decode (the two number differently).
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the note and the fixtures, not the disassembly.
# Call names used in the evidence comments: "L mN" is method N on the mode's list L (selector 1
# the escape state's list, 14 the final state's, 15 the busted state's, 18 the cooldown state's,
# 21 the evaded state's, 29 the surrendered state's; method 0 adds, method 1 removes); "0 mN" is
# GameModeRoot (m2 adds a participant to the mode, m3 removes it, m1 ends the mode, m7 answers the
# client's GameModeRoot method 0); "46 m0/m1" lists and unlists a cop on the TargetVisibility
# map; selector 20 is the cooldown's SyncedTimer (m0 start, m1 stop); field 14 is Chase.
# Official row times are the client capture's times; a row time is evidence for the order of
# what the host sent, not for the host's own clock.

Feature: The pursuit as the game receives it
  A pursuit lives on the client as one pursuit object (the mode) with three helper objects. The
  mode keeps one list of participants per state (chase, cooldown, escaped, busted, surrendered,
  final). Whatever happens in a pursuit, the host tells the client by moving participants from
  list to list, by starting and stopping the cooldown timer and by a few plain numbers. This file
  says in which form and order those messages arrive. When each thing happens (a cooldown, a
  re-spot, a join, a drop, an outcome) is specified in the files of those features.

  Background:
    Given "the mode" is the pursuit's game-mode object on the client (escapegamemode)
    And "the chase list", "the cooldown list", "the escaped list", "the busted list", "the surrendered list" and "the final list" are the mode's participant lists of its escape, cooldown, evaded, busted, surrendered and final states
    And "the visibility map" is the mode's list of cops that can be reported as seeing the racer (TargetVisibility)
    And "a walk" is the host moving every participant of one list to another list

  # ----------------------------------------------------------------------------------------------
  # The creation
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the host creates, in one row, escapegamemode, roadblockcollisionplb,
  #   pursuitstatsplb and pursuitvfxplb (drag ep2 row 41422; drag ep1 row 39652). Spec note 1.1.
  #   The watching object (illegalactivityplb) exists before that row and is not created again
  #   (specified with the pursuit's start).
  @PUR-WIRE-NEW-001
  Scenario: The pursuit and its three helper objects are created together
    Given racer 401 is watched by cop 2257
    When the pursuit of racer 401 is created
    Then the client receives, in one frame, the creation of the mode, of the roadblock collision object, of the pursuit statistics object and of the pursuit effects object
    And none of the four is created in an earlier or a later frame

  # Evidence [OBSERVED]: drag ep2 row 41422, the mode's creation: field 14 Chase {value 1,
  #   participant 401, flag false}, field 16 (heat) 1, field 32 true, field 50 CopMap [2257, 401],
  #   field 53 TargetVisibility {participant 401, [2257]}. Spec note 1.1. The CopMap's order
  #   varies between episodes (the pursued first in 7 of 9 fixtures, spec note 11.7), so this
  #   scenario fixes only who is named, not the order.
  @PUR-WIRE-NEW-002
  Scenario: The creation names the racer, the cop and the heat
    Given racer 401 is watched by cop 2257
    When the pursuit of racer 401 is created at heat 1
    Then the creation says the chase is on (Chase value 1) with racer 401 as the chased participant and its flag off
    And the creation gives the heat as 1
    And the creation's list of chasing cops (CopMap) names cop 2257 and racer 401
    And the creation's visibility map names racer 401 as the target and cop 2257 as its only cop

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the creation's three FineSnapshot values match [heat,
  #   minimum, maximum]: the first equals the creation's heat field in every decoded creation;
  #   the other two are [0, 4] before Outlaw 01 completes, [0, 8] after and [5, 7] in the
  #   TT020 story run (drag ep2 [1, 0, 4]; E1026 ep3 [2, 0, 4]; MRO ep3, created at heat 0 after
  #   Outlaw 01; TT020 ep4, created at heat 5). INFERRED - the meaning of each slot, from these
  #   matches; the instance range for TT020 is also traced in spec note 11.46.
  #   Spec note 1.1, 1.4, 3, 11.9, 11.50.
  @PUR-WIRE-NEW-003
  Scenario Outline: The creation carries the heat and the allowed heat range
    Given the allowed heat range of the pursuit is <lowest> to <highest>
    When the pursuit is created at heat <heat>
    Then the three numbers sent with the creation's fines are <heat>, <lowest> and <highest>, in that order

    Examples:
      | heat | lowest | highest |
      | 1    | 0      | 4       |
      | 2    | 0      | 4       |
      | 0    | 0      | 8       |
      | 5    | 5      | 7       |

  # Evidence [OBSERVED]: the chase list (field 1) holds the cop and the pursued in its initial
  #   value at the creation, in the CopMap's order, and no list call is sent for them (six
  #   timelines; drag ep2: the first list call of the episode is the cooldown walk at +50.603).
  #   Spec note 11.51 section 2.
  @PUR-WIRE-NEW-004
  Scenario: The first cop and the racer are on the chase list from the creation
    Given racer 401 is watched by cop 2257
    When the pursuit of racer 401 is created
    Then the mode is created with cop 2257 and racer 401 already on its chase list, in the order of the creation's CopMap
    And no separate "entered the chase list" message is sent for either of them

  # ----------------------------------------------------------------------------------------------
  # Moving participants between the lists
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: six official timelines; every transition moves the participants between
  #   the state lists with one removal (method 1) and one add (method 0) each: cooldown `1 m1`,
  #   `18 m0` (drag ep2 row 44062); re-spot `18 m1`, `1 m0` (drag ep2 row 44156); escaped `18 m1`,
  #   `21 m0` (drag ep2 +169.400); busted `1 m1`, `15 m0` (MRO ep2 row 30927); surrendered `1 m1`,
  #   `29 m0` (E1026 ep4 +2.297). Spec note 11.51 section 2; wire fixtures.
  @PUR-WIRE-LST-001
  Scenario Outline: When <what happens> every participant moves from <from> to <to>
    Given a pursuit of racer 401 chased by cop 2257
    And both are on <from>
    When <what happens>
    Then the client is told that racer 401 left <from> and entered <to>
    And the client is told that cop 2257 left <from> and entered <to>
    And each of the two is told exactly once to leave and exactly once to enter

    Examples:
      | what happens                     | from              | to                   |
      | the cooldown starts              | the chase list    | the cooldown list    |
      | the pursuit is re-spotted        | the cooldown list | the chase list       |
      | the racer escapes (outcome 3)    | the cooldown list | the escaped list     |
      | the racer is busted (outcome 1)  | the chase list    | the busted list      |
      | the racer surrenders (outcome 2) | the chase list    | the surrendered list |

  # Evidence [OBSERVED]: in every walk of the wire fixtures the calls come participant by
  #   participant, the removal directly before the add: drag ep3 +31.601 `1 m1 [3067]`, `18 m0
  #   [3067]`, `1 m1 [401]`, `18 m0 [401]`; MRO ep3 +278.506 the same for 1106, 1476 and 377;
  #   E1026 ep4 +2.297 for 1731 and 362. Only the pursued's pair has the timer's call between
  #   or after it (PUR-WIRE-TMR-001, PUR-WIRE-TMR-003). It holds for every list removal of the
  #   ten wire fixtures. Spec note 11.51 section 2.
  @PUR-WIRE-LST-002
  Scenario: A walk moves one participant at a time, leaving first
    Given a pursuit of racer 377 chased by cops 1106 and 1476
    When the cooldown starts
    Then for each participant the "left the chase list" message comes before its "entered the cooldown list" message
    And no other participant's list message comes between the two

  # Evidence [TRACED, OBSERVED]: TRACED - the walkers 0x14465d440 and 0x14465d370 iterate a
  #   sorted set at the state's +0x1d0 whose find 0x14402a550 compares the stored participant
  #   pointer unsigned: the order is the order of the host's participant objects in memory, and
  #   no capture holds those addresses. OBSERVED - every walk of every wire fixture fits one
  #   order per episode: drag ep3's nine walks all move cop 3067 before racer 401; drag ep2's
  #   four all move racer 401 before cop 2257; drag ep4's twelve fit [8146, 1632, 6709, 6586,
  #   1947, 33, 401, 5354]. Spec note 11.51 section 2, 11.53 item 5, 11.54 item 4.
  @PUR-WIRE-LST-003
  Scenario: Every walk of one pursuit moves its participants in the same order
    Given a pursuit of racer 401 chased by cop 3067
    And the host's set of participants holds cop 3067 before racer 401
    When the cooldown starts, the pursuit is re-spotted and the cooldown starts again
    Then in each of the three walks cop 3067 is moved before racer 401

  # Evidence [TRACED, OBSERVED]: TRACED - as PUR-WIRE-LST-003: the set is ordered by the
  #   participant object's address, not by its number and not by its role. OBSERVED - both
  #   orders occur: the pursued first (drag ep2: 401 before 2257) and the cop first (drag ep3:
  #   3067 before 401; TT020 ep4: 6866 before 377; E1026 ep4: 1731 before 362).
  @PUR-WIRE-LST-004
  Scenario: The racer is not always moved first
    Given a pursuit of racer 377 chased by cop 6866
    And the host's set of participants holds cop 6866 before racer 377
    When the cooldown starts
    Then cop 6866 is moved to the cooldown list before racer 377

  # Evidence [OBSERVED, INFERRED]: OBSERVED - TT020 ep4 fixture row 53056 (+32.805): the end
  #   row's first four calls carry the null reference (`21 m1`, `14 m0`, `0 m3`, `46 m1`, then
  #   `14 m1` at +32.904), before the racer's. INFERRED - that they are cop 6866's, whose
  #   participant was gone by then: it is the only other participant of that pursuit, and the
  #   host resolves a deleted object's number to the null reference (spec note 11.22, 11.23,
  #   11.51 section 4: "the official host names the null reference"). One episode.
  @PUR-WIRE-LST-005
  Scenario: The messages for a cop that no longer exists are still sent, naming nobody
    Given the racer escaped and cop 6866 is on the escaped list
    And cop 6866 has been removed from the world
    When the end of the pursuit is sent
    Then the client still receives the cop's four leaving messages (left the escaped list, entered the final list, left the pursuit, taken off the visibility map)
    And each of them names no participant

  # ----------------------------------------------------------------------------------------------
  # The cooldown timer
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the cooldown's SyncedTimer starts (selector 20 method 0) right after the
  #   pursued's `18 m0`, in every cooldown walk of the wire fixtures, wherever the pursued stands
  #   in the walk: drag ep2 +50.603 (pursued first: timer before the cop's pair), drag ep3
  #   +31.601 and MRO ep3 +278.506 (pursued last: timer last). Spec note 11.51 section 2.
  @PUR-WIRE-TMR-001
  Scenario: The cooldown timer starts right after the racer enters the cooldown list
    Given a pursuit of racer 401 chased by cop 2257
    When the cooldown starts
    Then the "cooldown timer started" message comes directly after racer 401's "entered the cooldown list" message
    And exactly one "cooldown timer started" message is sent

  # Evidence [OBSERVED]: the start carries two single-precision numbers, the host clock's seconds
  #   and the length: drag ep2 (12371.866, 10.0) and (12475.634, 15.0); TT020 ep4 (15045.900,
  #   20.0). The clock is the one whose reading the mode's creation carries as its start: drag
  #   ep2's creation gives 12321.176, so the two starts are 50.690 s and 154.458 s after it (the
  #   list calls are in capture rows at +50.603 and +154.399). Spec note 11.51 section 2, 11.53
  #   item 12. How long a cooldown lasts is specified with the cooldown.
  @PUR-WIRE-TMR-002
  Scenario Outline: The timer's start carries the host clock and the cooldown's length
    Given the mode's creation gave the host clock as <created> s
    And the cooldown starts <after> s later and lasts <length> s
    When the cooldown timer is started
    Then the start message carries the clock time <clock> s and the length <length> s

    Examples:
      | created   | after   | clock     | length |
      | 12321.176 | 50.690  | 12371.866 | 10.0   |
      | 12321.176 | 154.458 | 12475.634 | 15.0   |

  # Evidence [OBSERVED]: the timer stops (selector 20 method 1, no numbers) right after the
  #   pursued's `18 m1` and before its add to the next list, in every walk out of the cooldown:
  #   re-spots drag ep2 +52.403, drag ep3 +33.001, +44.202, +65.793 and +90.402; escapes drag ep2
  #   +169.400, TT020 ep4 +29.004, E1026 ep3 +29.6, MRO ep3 +298.607. Spec note 11.51 section 2.
  @PUR-WIRE-TMR-003
  Scenario Outline: The cooldown timer stops right after the racer leaves the cooldown list
    Given a pursuit of racer 401 chased by cop 2257 is in cooldown
    When <what happens>
    Then the "cooldown timer stopped" message comes directly after racer 401's "left the cooldown list" message
    And racer 401's "entered <next>" message comes directly after the "cooldown timer stopped" message

    Examples:
      | what happens                  | next             |
      | the pursuit is re-spotted     | the chase list   |
      | the racer escapes (outcome 3) | the escaped list |

  # ----------------------------------------------------------------------------------------------
  # A cop joining and a cop dropped
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: every join shows `0 m2`, `1 m0`, `46 m0` naming the cop, in that order
  #   (E1026 ep3 fixture row 8117 for cop 1214 at +15.499; MRO ep3 fixture row 46905 for cop 1476 at
  #   +155.601;
  #   drag ep4 row 75591 for cop 4355). Spec note 11.47, 11.51 section 2. When a cop joins is
  #   specified with the cops joining and dropping.
  @PUR-WIRE-JOIN-001
  Scenario: A joining cop is added to the pursuit, then to the chase list, then to the visibility map
    Given a live pursuit of racer 362 chased by cop 1115
    When cop 1214 joins the chase
    Then the client is told, in this order, that cop 1214 joined the pursuit's participants, entered the chase list and was put on the visibility map

  # Evidence [OBSERVED]: a join during a cooldown sends the same three calls and then `1 m1`,
  #   `18 m0` for the cop: Manu row 40983 (cop 671, 0.4 s into the cooldown) and medium-long rows
  #   22060, 114776, 139095 and 140386. Spec note 11.47, 11.51 section 2. None of the ten wire
  #   fixtures holds a join during a cooldown.
  @PUR-WIRE-JOIN-002
  Scenario: A cop joining during a cooldown enters the chase list first and is then moved to the cooldown list
    Given a pursuit of racer 355 is in cooldown
    When cop 671 joins the chase
    Then the client is told, in this order, that cop 671 joined the pursuit's participants, entered the chase list and was put on the visibility map
    And then that cop 671 left the chase list and entered the cooldown list

  # Evidence [OBSERVED, TRACED]: OBSERVED - a dropped cop's calls are `1 m1`, `14 m0`, `0 m3`,
  #   `46 m1` in the chase (drag ep4 row 76509 for cop 4046) and `18 m1`, `14 m0`, `0 m3`,
  #   `46 m1` in a cooldown (E1026 ep3 fixture row 8263 for cop 1214 at +22.498; MRO ep3 cop
  #   1106 at +286.908; Manu 19 at 796.786; medium-long 941, 7883 and 14). TRACED - the drop-off
  #   0x144617a50 runs for every chase entity with a target and reads no game-mode state, so it
  #   runs in a cooldown too. Spec note 11.51 sections 2 and 3. When a cop is dropped is
  #   specified with the cops joining and dropping.
  @PUR-WIRE-DROP-001
  Scenario Outline: A dropped cop leaves its list for the final list, then the pursuit, then the visibility map
    Given a pursuit of racer 362 with cops 1115 and 1214 on <list>
    When cop 1214 is dropped from the chase
    Then the client is told, in this order, that cop 1214 left <list>, entered the final list, left the pursuit's participants and was taken off the visibility map

    Examples:
      | list              |
      | the chase list    |
      | the cooldown list |

  # Evidence [OBSERVED]: the drop itself carries no `14 m1`; the same cop's `14 m1` comes when
  #   its vehicle goes: drag ep4 cop 4046 dropped at +37.2, `14 m1` at +61.6 (its driver and
  #   vehicle go at +61.597 and +61.697); E1026 ep3 cop 1214 dropped at +22.498, `14 m1` at
  #   +24.801. Spec note 11.51 section 2, 11.18.
  @PUR-WIRE-DROP-002
  Scenario: A dropped cop stays on the final list until its car is gone
    Given cop 4046 was dropped from the chase and is on the final list
    When cop 4046's car is removed from the world
    Then the client is told that cop 4046 left the final list
    And no "left the final list" message for cop 4046 was sent before that

  # ----------------------------------------------------------------------------------------------
  # The number of cops
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: field 14 sent with its value only (participant and flag absent) carries
  #   the number of cops in the mode's states whenever it changes: Manu 235.095 "2" and 239.389
  #   "1"; E1026 ep3 "2" at +15.499 (join) and "1" at +22.498 (drop); MRO ep3
  #   "2" then "1"; MRO ep2 "0" at +41.497 and drag ep3 "0" at +132.501 (the busting cop released
  #   after the busted result). Spec note 11.51 section 2.
  @PUR-WIRE-CNT-001
  Scenario Outline: A change in the number of cops is sent as a bare number
    Given the pursuit has <before> cops in its lists
    When <what happens>
    Then the client receives a chase update that carries the number <after> and neither a participant nor a flag

    Examples:
      | before | what happens                                | after |
      | 1      | a second cop joins the chase                | 2     |
      | 2      | one cop is dropped from the chase           | 1     |
      | 1      | the cop is released after the busted result | 0     |

  # Evidence [OBSERVED]: drag ep2 (one cop from the creation to the end, two cooldowns, one
  #   re-spot, escape) holds no count update at all, and in no wire fixture are two successive
  #   counts equal (drag ep4 holds 17 joins and 18 leaves). Spec note 11.51 section 2 ("whenever
  #   it changes"); wire fixtures.
  @PUR-WIRE-CNT-002
  Scenario: No cop count is sent while the number of cops stays the same
    Given a pursuit of racer 401 chased by cop 2257 only
    When the cooldown starts, the pursuit is re-spotted, the cooldown starts again and the racer escapes
    Then no bare cop count is sent in the whole pursuit

  # ----------------------------------------------------------------------------------------------
  # The end of the pursuit
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the end row: each remaining cop leaves its outcome list for the final
  #   one and leaves the mode and the visibility map (`21 m1`, `14 m0`, `0 m3`, `46 m1`), then
  #   the pursued leaves its outcome list for the final one: E1026 ep3 fixture row 8497
  #   (+33.300) for cop 1115 then racer 362; MRO ep3 fixture row 49857 (+302.207) for cop 1476
  #   then racer 377. Spec note 11.51 section 2. The surrender's end is specified with the
  #   surrender, the bust's below.
  @PUR-WIRE-END-001
  Scenario: At the end of an escape every participant moves to the final list and the cops leave the pursuit
    Given racer 362 escaped and cop 1115 and racer 362 are on the escaped list
    When the end of the pursuit is sent
    Then the client is told, in this order, that cop 1115 left the escaped list, entered the final list, left the pursuit's participants and was taken off the visibility map
    And the client is told that racer 362 left the escaped list and entered the final list

  # Evidence [OBSERVED]: GameModeRoot method 1 comes exactly once in each of the ten wire
  #   fixtures, after the pursued's add to the final list: E1026 ep3 +33.300, MRO ep3 +302.207,
  #   drag ep2 +173.006, E1026 ep4 +3.298, drag ep3 +133.000, MRO ep2 +41.696, TT020 ep4
  #   +32.805. Spec note 11.51 section 2 ("then `0 m1`").
  @PUR-WIRE-END-002
  Scenario: The pursuit-ended message follows the racer entering the final list
    Given racer 362 escaped and cop 1115 and racer 362 are on the escaped list
    When the end of the pursuit is sent
    Then the "pursuit ended" message (GameModeRoot method 1) comes after racer 362's "entered the final list" message
    And exactly one "pursuit ended" message is sent in the pursuit

  # Evidence [OBSERVED]: after the end row the cop's `14 m1` follows in a later row: E1026 ep3
  #   cop 1115 at +33.399 (end row +33.300), TT020 ep4 at +32.904 (end row +32.805). Spec note
  #   11.51 section 2 ("the cops also `46 m1` and `14 m1`"). Two episodes show it; in the others
  #   the mode is deleted first.
  @PUR-WIRE-END-003
  Scenario: A cop leaves the final list after the pursuit was told ended
    Given racer 362 escaped and the end of the pursuit was sent with cop 1115 moved to the final list
    When the next frame is sent
    Then the client is told that cop 1115 left the final list
    And that message was not sent before the "pursuit ended" message

  # Evidence [OBSERVED]: after a bust the cops leave with the Stop of the busted result and the
  #   pursued only at the end row: MRO ep2 cop 1694 at +41.497 (`15 m1`, `14 m0`, `0 m3`,
  #   `46 m1`, row 31558 of the capture), racer 377 at +41.696 (`15 m1`, `14 m0`, then `0 m1`);
  #   drag ep3 cop 3067 at +132.703, racer 401 at +133.000. Spec note 11.51 section 2. When the
  #   Stop comes is specified with the bust.
  @PUR-WIRE-END-004
  Scenario: After a bust the cop leaves the busted list before the racer does
    Given racer 377 was busted and cop 1694 and racer 377 are on the busted list
    When the host stops the busted result
    Then the client is told, in this order, that cop 1694 left the busted list, entered the final list, left the pursuit's participants and was taken off the visibility map
    And racer 377 is still on the busted list
    And racer 377 leaves the busted list for the final list only at the end of the pursuit, before the "pursuit ended" message

  # Evidence [OBSERVED]: GameModeRoot method 7 answers the client's GameModeRoot method 0. Where
  #   the wire fixtures hold it, it comes once, after method 1 and before the deletion: E1026
  #   ep3 +33.300 (deleted +33.499), MRO ep2 +41.696 (deleted +41.897), TT020 ep4 +32.805
  #   (deleted +33.002), TT020 ep5. Spec note 11.51 section 2. The other six wire fixtures hold
  #   no method 7.
  @PUR-WIRE-END-005
  Scenario Outline: The recorded reply to the end request comes after the pursuit ends
    Given the recorded pursuit <episode>
    When the client asks the host to delete the mode (GameModeRoot call 0, method 0)
    Then exactly one reply (GameModeRoot method 7) appears after the pursuit-ended message and before the deletion

    Examples:
      | episode   |
      | E1026 ep3 |
      | MRO ep2   |
      | TT020 ep4 |
      | TT020 ep5 |

  # Evidence [OBSERVED]: spec note 11.9 records the official order of the last deletions as the
  #   mode, then the vfx object, then the stats object; the note names no row for it. That the
  #   mode goes on the client's request is specified with the escape's end.
  @PUR-WIRE-END-006
  Scenario: The mode is deleted before its effects object and its statistics object
    Given the pursuit has ended and the client asked the host to delete the mode
    When the host deletes the pursuit's objects
    Then the deletions name the mode first, the pursuit effects object second and the pursuit statistics object third

  # ----------------------------------------------------------------------------------------------
  # How many messages fit in one frame
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - every official end row holds 13 to 15 host
  #   calls and none holds more; drag ep2's end row (row 50533) holds 15 and none of cop 2257's
  #   leaving calls. INFERRED - that fifteen is an upper bound; calls can span several
  #   frames even below the bound. Examples of walks continuing in the following
  #   row (E1026 ep3 +29.600 and +29.701: the cop's pair and the racer's "left", then the timer
  #   stop and the racer's "entered"; MRO ep3 +298.508 and +298.607). Spec note 11.51 section 2,
  #   11.53 item 5. The host's queue itself is not traced.
  @PUR-WIRE-CAP-001
  Scenario: No more than 15 host calls go to the client in one frame
    Given 17 calls of the pursuit are due in the same frame
    When the host sends that frame
    Then the frame carries at most 15 calls
    And at least 2 of those calls are absent from this frame

# Not specified here, for want of exact evidence (spec note 7, 11.51 "What remains", 11.53):
#   - in which frame the calls of one walk go when the frame is not full: the official host
#     spreads a walk over up to three sends below the cap too (19 of the 36 official milestone
#     and end rows carry all their calls); its queue pacing is not traced;
#   - what happens to calls still waiting when the mode is deleted (drag ep2: cop 2257's leaving
#     calls never arrive); one episode, no rule;
#   - the racer's own "left the pursuit" call at the end: present in 13 of 18 official end rows,
#     absent in 5; its absence goes with full frames but is not traced;
#   - where the cop count stands among a join's or a drop's other messages (before them in the
#     same row, or up to 0.2 s earlier: MRO ep3 +286.708 and +286.908): no rule;
#   - when the host's answer to the client's request (method 7) is absent: six of the ten wire
#     fixtures hold none;
#   - the order of the names on the CopMap (the pursued first in 7 of 9 creations) and the order
#     of the four creations inside the creation frame;
#   - a change of field 32 after the creation (TT020 ep6, Manu) and the 49 flag-only chase
#     updates of the six timelines: not traced;
#   - the two "took a participant" events after the creation (+0.1 to 0.2 s for a pursuit
#     created live, +0.8 to 1.4 s with a prompt): their trigger is not traced;
#   - the mode's per-frame numbers (busting meter, cooldown progress, how well the cops see the
#     racer, nearest cop distance, the cop audio number) and the loudhailer calls: they belong to
#     the pursuit HUD feature and are identified but not decoded to a rule;
#   - the watching object's own floats and calls, the per-player PursuitInfo objects and the
#     police level's PursuitMaps;
#   - the five extra bits at the end of a fine call (all zero in 858 calls, all one in one Manu
#     call): the client's reader is not traced;
#   - why the host's root clock reading at the creation lies 0.16 to 0.29 of a frame past the
#     timer's frame grid (observed in every episode but drag ep4; not traced).
