# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   client addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names
#   (drag ep2/ep3/ep4, E1026 ep3/ep4, Manu, MRO ep2/ep3, medium-long); times are seconds from
#   the pursuit's creation unless a capture clock is given; rows are capture row numbers.
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the note and its trace scripts, not the disassembly.
# "Total" is the pursuit's fine total: the fines carried into its creation plus every fine charged
# since. The totals named with a row are the official fines added up to and including that row.
# The heat is the number the pursuit mode carries as its CopFineTracker value (field 16) and as the
# first of the creation's three values [heat, minimum, maximum].

Feature: Police pursuit - heat level
  Every pursuit has a heat level. It rises with the pursuit's fine total, inside a range whose top
  depends on how many Outlaw chapters the player has completed. The heat sets how many cops may
  chase and which level the player is shown. What else the heat changes (how long a cooldown
  lasts, the REP of an escape, the pull-over, cops joining and dropping, roadblocks) and the heat
  range of a pursuit inside an event are specified in those features.

  Background:
    Given a pursuit of one racer in free roam
    And these installed heat thresholds, in fine total: 100, 500, 1500, 3000, 5000, 8000, 11000, 14000, 17000, 25000 and 1000000 (HeatLevels)
    And this installed list of highest heats by completed Outlaw chapters, from none to five: 4, 8, 8, 15, 15, 15 (MaxHeatPerOutlawThreadUnlocked)
    And this installed list of cop limits, first entry first: 1, 1, 2, 2, 2, 3, 3, 4, 4, 4 (HeatLevelDefs)
    And this installed list of visual heats for heat 0 to 10: 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5 (VisualHeatPerHeat)
    And "the heat range" is the lowest and the highest heat the pursuit may have

  # ----------------------------------------------------------------------------------------------
  # The heat follows the fine total
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the creation charges the fines remembered for the racer,
  #   in list order, through the fine tracker's add (onPursuitCreated 0x144634d70, loop
  #   0x144634e10-0x144634e62; spec note 11.13). OBSERVED - the creation's first value (equal to
  #   field 16 at creation in every decoded episode, spec note 1.1) against the sum of the creation's
  #   fine entries: 50 -> 0 (drag ep3 row 59270, E1026 ep4 row 30043, MRO ep3 row 127205),
  #   195 -> 1 (drag ep2 row 41422), 275 -> 1 (drag ep4 row 74601), 500 -> 2 (E1026 ep3 row 23014,
  #   maximum 4; MRO ep2 row 29293, maximum 8). No official creation row carries a separate fine
  #   call (spec note 11.24).
  @PUR-HEAT-LVL-001
  Scenario Outline: A pursuit starts at the heat of the fines carried into it
    Given the heat range is 0 to <maximum>
    And the fines charged at the pursuit's creation add up to <total>
    When the pursuit is created
    Then the pursuit's heat at creation is <heat>

    Examples:
      | maximum | total | heat |
      | 4       | 50    | 0    |
      | 4       | 195   | 1    |
      | 4       | 275   | 1    |
      | 4       | 500   | 2    |
      | 8       | 500   | 2    |

  # Evidence [OBSERVED, INFERRED]: OBSERVED - every official heat change in the decoded episodes,
  #   with the total before and after the row that carries it: drag ep3 +10.199, 50 -> 100, heat
  #   0 -> 1; drag ep2 +110.300 (row 47197), 1375 -> 1600 (1525 after the first of two fines),
  #   2 -> 3; drag ep3 +65.793, 1440 -> 1540, 2 -> 3; drag ep4 +88.296, 1310 -> 1535, 2 -> 3, and
  #   +162.792, 2920 -> 3020, 3 -> 4; MRO ep3 +60.102 (row 130472), 1485 -> 1510, 2 -> 3;
  #   +131.199 (row 134321), 2860 -> 3085, 3 -> 4; +193.198 (row 137627), 4800 -> 5085, 4 -> 5;
  #   +266.701 (row 141537), 7870 -> 8170, 5 -> 6. The drag episodes have the range 0 to 4, MRO
  #   ep3 0 to 8. INFERRED - the rule "the heat is the number of thresholds the total has reached",
  #   from the installed thresholds (EBX escapegamemode #16 CopFineTracker.HeatLevels) and these
  #   rows; "reached" means at or above (100 and 500 are met exactly: drag ep3 +10.199 and the
  #   500 rows of PUR-HEAT-LVL-001). The client's own heat step is not recorded as traced.
  #   Spec note 1.4.
  @PUR-HEAT-LVL-002
  Scenario Outline: The heat is the number of thresholds the fine total has reached
    Given the heat range is 0 to <maximum>
    When fines have brought the pursuit's total to <total>
    Then the heat is <heat>

    Examples:
      | maximum | total | heat |
      | 4       | 100   | 1    |
      | 4       | 1375  | 2    |
      | 4       | 1440  | 2    |
      | 4       | 1540  | 3    |
      | 4       | 1600  | 3    |
      | 4       | 2920  | 3    |
      | 4       | 3020  | 4    |
      | 8       | 1485  | 2    |
      | 8       | 1510  | 3    |
      | 8       | 2860  | 3    |
      | 8       | 3085  | 4    |
      | 8       | 4800  | 4    |
      | 8       | 5085  | 5    |
      | 8       | 7870  | 5    |
      | 8       | 8170  | 6    |

  # Evidence [INFERRED]: from the installed thresholds (EBX escapegamemode #16
  #   CopFineTracker.HeatLevels) and the counting rule of PUR-HEAT-LVL-002. No official pursuit
  #   passes heat 6 (MRO ep3 ends at 8470), so no capture row shows a heat of 7 or more; the
  #   highest heat range, 0 to 15, is itself content only (PUR-HEAT-CAP-002). Spec note 1.4, 3.
  @PUR-HEAT-LVL-003
  Scenario Outline: The higher thresholds raise the heat in the same way
    Given the heat range is 0 to 15
    When fines have brought the pursuit's total to <total>
    Then the heat is <heat>

    Examples:
      | total   | heat |
      | 10999   | 6    |
      | 11000   | 7    |
      | 14000   | 8    |
      | 17000   | 9    |
      | 25000   | 10   |

  # Evidence [OBSERVED]: MRO ep3 (range 0 to 8): created at heat 0 with a total of 50 (row
  #   127205); field 16 goes to 2 at +7.200 (row 127600) and the one fine that takes the total
  #   from 50 to 500 (IgnoredSurrender, 450) is at +7.299; the episode's field 16 values are
  #   0, 2, 3, 4, 5, 6, with no 1. Spec note 1.3, 1.4.
  @PUR-HEAT-LVL-004
  Scenario: Going live at a total of 50 can take the heat from 0 to 2 without reporting heat 1
    Given the heat range is 0 to 8 and the pursuit starts at heat 0 with fines of 50
    When the pursuit goes live after the ignored pull-over
    Then the next heat reported is 2 with no intervening heat of 1

  # Evidence [OBSERVED]: each of the nine official heat changes of PUR-HEAT-LVL-002 is in the
  #   capture row of the fine that takes the total past the threshold (drag ep2 row 47197: field
  #   16 = 3 with CopSmash 150 and VehicleCollision 75; MRO ep3 row 141537: field 16 = 6 with
  #   RoadblockSmash 300; the others likewise). The two rows where the heat comes without its fine
  #   are the top-up rows of PUR-HEAT-LVL-006. Spec note 1.4.
  @PUR-HEAT-LVL-005
  Scenario: A heat change is told to the client with the fine that caused it
    Given the heat range is 0 to 8
    And the pursuit's total is 7870 and its heat is 5
    When a fine of 300 brings the total to 8170
    Then the client is told the heat 6 in the same capture row as that fine

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - the fine tracker's add gives the first fine of each
  #   of the actions IgnoredSurrender and Racing the amount max(0, 500 - total), 500 being the second
  #   threshold (fines trace, fineAdd 0x14460100d-0x144601031; spec note 11.12).
  #   INFERRED - the total and heat correspond at 500. The rows do not establish that the fine
  #   triggers the heat change: spec note 1.3 describes activation raising the heat first. OBSERVED - the four official chases that went live after an ignored
  #   pull-over: drag ep2 420 + 80 (field 16 = 2 at +8.902, row 41887; the fine's call at +9.003,
  #   row 41891); MRO ep3 50 + 450 (+7.200, row 127600; the fine at +7.299); drag ep3 215 + 285
  #   (both at +25.000); drag ep4 375 + 125 (both at +8.103, 0.193 s before the row that makes the
  #   chase live). The heat 2 is never later than the fine; in two of the four it is one capture
  #   row (0.099 and 0.101 s) earlier. Spec note 1.3, 1.4.
  @PUR-HEAT-LVL-006
  Scenario: An ignored pull-over at a total of 420 reports heat 2 by the top-up to 500
    Given the heat range is 0 to 4
    And the pursuit's total is 420 and its heat is 1
    When activation charges the first IgnoredSurrender fine of 80
    Then the client has been told heat 2 by the time it receives the fine

  # Evidence [OBSERVED]: no decoded episode has a field 16 value lower than the one before it.
  #   Drag ep2: heat 2 from +8.902; cooldown row at +50.700 (row 44066) and re-spot at +52.202
  #   (rows 44145, 44151) with no field 16 change; the next change is 3 at +110.300. Drag ep4:
  #   heat 4 from +162.792 to its end at +1365, through five re-spots and six cooldowns.
  #   Spec note 1.9, 11.1.
  @PUR-HEAT-LVL-007
  Scenario: The heat is kept through a cooldown and a re-spot
    Given the heat range is 0 to 4
    And its heat is 2 and its total is 750
    When the cooldown starts and the pursuit is re-spotted with a Spotted fine of 100, below the next threshold of 1500
    Then the heat is still 2
    And the client is told no heat change at the cooldown's start or at the re-spot

  # Evidence [OBSERVED]: one racer, three pursuits in a row (drag): ep2 ends escaped at heat 3
  #   with a total of 2340; ep3 is created 168 s after ep2 is deleted, with a total of 50 at
  #   heat 0 (row 59270), and ends busted at heat 3 with 2640; ep4 is created with a total of
  #   275 at heat 1 (row 74601). Spec note 1.1, 11.1.
  @PUR-HEAT-LVL-008
  Scenario: A new pursuit does not take over the heat of the one before
    Given the heat range is 0 to 4
    And the racer's last pursuit ended at heat 3 with a total of 2340
    When a new pursuit of the same racer is created with fines that add up to 50
    Then the new pursuit's heat at creation is 0
    And its total is 50

  # Evidence [OBSERVED]: spec note 1.3, MRO ep1, row 26970. The Racing fine adds
  #   345 to 155 when the chase goes live; the activation reports heat 2.
  @PUR-HEAT-LVL-009
  Scenario: A Racing activation with 155 in fines reports heat 2
    Given a free-roam pursuit with a fine total of 155
    When the chase goes live with a Racing fine of 345
    Then the reported heat is 2

  # ----------------------------------------------------------------------------------------------
  # The highest heat
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, TRACED]: OBSERVED - drag ep4 (creation values [1, 0, 4]): field 16 goes
  #   1, 2, 3, 4 (4 at +162.792, total 3020) and never changes again, while 581 further fine calls take
  #   the total to 23040, which is nine thresholds; its last cooldown lasts 15.0 s, the length
  #   of heat 4's visual heat 2. TRACED - the mode takes its range once, at its heat set-up
  #   (0x144601af0, range getter 0x14462dd20 at 0x144601bab), and keeps a cap from the heat table
  #   at the range's highest heat (+0x1ec); how the fine path applies that cap is not recorded.
  #   Spec note 3, 11.1, 11.46.
  @PUR-HEAT-MAX-001
  Scenario: The heat stops at the highest heat of the range while the fines go on
    Given the heat range is 0 to 4
    And the pursuit's total is 3020 and its heat is 4
    When further fines bring the total to 23040
    Then the heat is 4 after every one of those fines
    And every one of those fines is charged and added to the total

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the creation's third value, the highest heat: 4 in
  #   every E1026 and drag creation and in Manu's up to 316.398 s (rows 11300, 13200, 15698); 8 in
  #   Manu's from 772.386 s (rows 38603, 40474, 45963, 49315, 57878) and in every MRO creation in
  #   free roam; Manu completes OutlawFMV01, the last objective of Outlaw 01, at 458.784 s (row
  #   22671). The second value, the lowest heat, is 0 in every free-roam creation. INFERRED - that
  #   the list's index is the number of completed Outlaw chapters: EBX copslogic
  #   PursuitHeatManager.MaxHeatPerOutlawThreadUnlocked [4, 8, 8, 15, 15, 15]; the installed
  #   progression wires each Outlaw chapter's Completed output to one of the heat manager's five
  #   thread links. The manager's use of the list is not recorded as traced. Spec note 3, 11.19.
  @PUR-HEAT-CAP-001
  Scenario Outline: The highest heat depends on the Outlaw chapters the player has completed
    Given the player has completed <chapters> Outlaw chapters
    When a pursuit of that player is created in free roam
    Then the pursuit's heat range is 0 to <maximum>

    Examples:
      | chapters | maximum |
      | 0        | 4       |
      | 1        | 8       |

  # Evidence [INFERRED]: from the installed list (EBX copslogic
  #   PursuitHeatManager.MaxHeatPerOutlawThreadUnlocked [4, 8, 8, 15, 15, 15]) and the reading of
  #   its index in PUR-HEAT-CAP-001. No official capture has a free-roam creation with two or more
  #   Outlaw chapters complete. Spec note 3.
  @PUR-HEAT-CAP-002
  Scenario Outline: With more Outlaw chapters completed the highest heat follows the installed list
    Given the player has completed <chapters> Outlaw chapters
    When a pursuit of that player is created in free roam
    Then the pursuit's heat range is 0 to <maximum>

    Examples:
      | chapters | maximum |
      | 2        | 8       |
      | 3        | 15      |
      | 4        | 15      |
      | 5        | 15      |

  # Evidence [OBSERVED]: drag: ep2 completes Outlaw 01's "2 min chase and escape" objective
  #   (row 50340); ep3 (row 59270) and ep4 (row 74601) are created after it with the highest heat
  #   4. E1026: ep3 completes Outlaw 01's "1000 fines" objective (row 24599); ep4 (row 30043) is
  #   created after it with the highest heat 4. The first creation with 8 comes after the
  #   chapter's last objective (PUR-HEAT-CAP-001). Spec note 3.
  @PUR-HEAT-CAP-003
  Scenario: Objectives of Outlaw 01 short of the whole chapter do not raise the highest heat
    Given the player has completed Outlaw 01's "2 min chase and escape" objective
    And the player has not completed the last objective of Outlaw 01
    When a pursuit of that player is created in free roam
    Then the pursuit's heat range is 0 to 4

  # ----------------------------------------------------------------------------------------------
  # What the heat sets: the cop limit and the visual heat
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - the mode keeps a cop limit beside its heat
  #   (+0x350 and +0x354, copied to the pursuit record's +0x1d8 and +0x1dc at 0x144617640); the
  #   join's fine test (0x144635e5b) and the list of excess cops (0x144617390) read it; the spec
  #   note's traced chase-list paragraph records it as the entry heat - 1 of HeatLevelDefs.
  #   OBSERVED - the official joins and drops fit that reading: at heat 2 a second cop is in
  #   excess (drag ep4 cop 4046 dropped at +36.993, row 76498; four drops in drag ep4 and four in
  #   Manu at heat 2 fit a second cop being in excess; no join with a cop already chasing at heat
  #   2 is fined CopJoin); at heat 4 the limit is 2 (drag ep4's three fined joins with one cop
  #   chasing, rows 83387, 96975 and 133161, and its unfined joins with two or more; cop 5698
  #   dropped as the third at +349.095; MRO ep3's fined join at +155.601 with one cop chasing).
  #   INFERRED - that the two members are the mode's "Heat" and "CopLimit" (their name hashes are
  #   traced, the link to these getters is not). Spec note 1.7, 11.16, 11.17, 11.18.
  @PUR-HEAT-COP-001
  Scenario Outline: The heat sets how many cops may chase
    Given the pursuit's heat is <heat>
    When the pursuit decides whether a chasing cop is in excess
    Then it uses a limit of <limit> chasing cops

    Examples:
      | heat | limit |
      | 2    | 1     |
      | 4    | 2     |

  # Evidence [INFERRED]: from the installed list (EBX escapegamemode #22
  #   HeatEscalation.HeatLevelDefs, CopLimit 1, 1, 2, 2, 2, 3, 3, 4, 4, 4) and the index heat - 1
  #   of PUR-HEAT-COP-001. No decoded join or drop tells the limit at one of these heats: no cop
  #   joins at heat 1 or below; no join or drop is recorded at heat 3; the one join at heat 5
  #   (medium-long mode 1005, +3.900, fined with one cop chasing) shows only a limit above 1; the
  #   medium-long pursuits whose fines fit heat 6 to 7 have no heat field in the decode.
  #   Spec note 1.7, 11.17.
  @PUR-HEAT-COP-002
  Scenario Outline: The cop limit at the other heats follows the installed list
    Given the pursuit's heat is <heat>
    When the pursuit decides whether a chasing cop is in excess
    Then it uses a limit of <limit> chasing cops

    Examples:
      | heat | limit |
      | 1    | 1     |
      | 3    | 2     |
      | 5    | 2     |
      | 6    | 3     |
      | 7    | 3     |
      | 8    | 4     |
      | 9    | 4     |
      | 10   | 4     |

  # Evidence [INFERRED]: from the installed list (EBX escapegamemode #16
  #   CopFineTracker.VisualHeatPerHeat [1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]) matched against two
  #   things: the official cooldown lengths, which fit "5 + 5 x visual heat" seconds (10.0 s at
  #   heat 2, 15.0 s at heat 3 and at drag ep4's heat 4, 20.0 to 20.1 s at heat 5 and 6), and the
  #   notes kept with the official captures, which call a total of 500 "heat 1", 1500 "heat 2" and
  #   5000 "heat 3", and the era of the highest heat 4 "ceiling heat level 2". How the client
  #   reads the list is not traced. Spec note 1.4, 1.9, 3.
  @PUR-HEAT-VIS-001
  Scenario Outline: The cooldown uses the visual heat associated with the pursuit's heat
    Given the pursuit's heat is <heat>
    When the cooldown length is determined for that heat
    Then the visual heat used to choose the cooldown length is <visual>

    Examples:
      | heat | visual |
      | 2    | 1      |
      | 3    | 2      |
      | 4    | 2      |
      | 5    | 3      |
      | 6    | 3      |

  # Evidence [INFERRED]: from the installed list alone (EBX escapegamemode #16
  #   CopFineTracker.VisualHeatPerHeat); no official cooldown or note shows these heats' visual
  #   heat (a cooldown is not told apart at heat 0 and 1: no chase is live there). Spec note 1.4.
  @PUR-HEAT-VIS-002
  Scenario Outline: The visual heat at the other heats follows the installed list
    Given the pursuit's heat is <heat>
    When looking up the installed visual heat for that heat
    Then the installed visual heat is <visual>

    Examples:
      | heat | visual |
      | 0    | 1      |
      | 1    | 1      |
      | 7    | 4      |
      | 8    | 4      |
      | 9    | 5      |
      | 10   | 5      |

# Not specified here, for want of exact evidence (spec note 1.4, 3, 11.17, 11.18, 11.46):
#   - how the client works the heat out of the total: its heat step is not recorded as traced, the
#     rule is fitted to nine official changes; only the thresholds 100 and 500 are met exactly;
#   - whether the host raises the heat in the frame of the top-up fine or one frame before it: two
#     of four official rows show the heat one capture row ahead of the fine's call
#     (PUR-HEAT-LVL-006 says only "no later");
#   - a heat above 10: the highest range is 0 to 15 and a total of 1000000 counts eleven
#     thresholds, but the cop limits have ten entries and the visual heats eleven; what the cop
#     limit and the visual heat are at heat 11 and above is not read;
#   - the cop limit at heat 0 (the entry heat - 1 does not exist): no cop joins at heat 1 or
#     below, so no row shows it;
#   - what happens to a running pursuit's range when an Outlaw chapter completes during it: no
#     capture; the mode's range is traced as taken at its creation only;
#   - the moment the highest heat changes from 4 to 8: Manu has no creation between 316.398 s and
#     772.386 s, the chapter's last objective completing at 458.784 s;
#   - the heat manager's own range values (MinHeatLevel 0, MaxHeatLevel 0) and the two property
#     overrides its range getter applies (0x14557b040, 0x14557afe0): what sets them is not traced;
#   - the cap the mode keeps "from the heat table at the highest heat" (+0x1ec): its use is not read;
#   - ram manoeuvres, allowed from the eighth HeatLevelDefs entry on, and each entry's slots and
#     manoeuvre lists: content only, their effect is not traced;
#   - the per-player PursuitInfo value that becomes 3 with heat 3 (drag 934.082, MRO 2522.171):
#     inferred to mirror the heat, its other values untraced;
#   - the lowest heat of a range other than 0, and a pursuit that starts at it: only an event's
#     own range has one, specified with the pursuits inside events.
