# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "police-r5 record" and "police-r6 record" = the round results of the police lane's fifth and
#   sixth trace rounds (the fine tracker's traces and the official episode table);
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content; captures are named by their research names
#   (drag ep1/ep2/ep3/ep4, E1026 ep1/ep2/ep3/ep4, Manu ep1-ep8, MRO ep1/ep2/ep3, TT020 = MRO
#   ep4/ep5/ep6); times are the capture's clock in seconds; rows are capture row numbers.
# TRACED in this file means the spec note or a round record records the behaviour as traced in the
# client; the draft's author read the notes, not the disassembly.
# Official row times are the client capture's times, so a row time is evidence for a host time,
# never the host time itself.

Feature: Pursuit results - outcome, REP and score rows
  Every pursuit ends in one of three ways: the racer is busted, surrenders or escapes. The host
  tells the game which, and hands the story's objectives a result: how the pursuit ended, the
  total fine and the number of roadblocks smashed. An escape pays REP that grows with the heat
  and the total fine; a bust or a surrender pays none.

  Background:
    Given a pursuit of one racer
    And "the total fine" is everything fined in the pursuit, including what was fined before the pursuit was created
    And these spans per heat, from the fine tracker's installed tables (HeatLevels and RepPerHeat):
      | heat | fine from | fine to   | REP from | REP to  |
      | 0    | 0         | 100       | 0        | 0       |
      | 1    | 100       | 500       | 0        | 100     |
      | 2    | 500       | 1,500     | 100      | 1,000   |
      | 3    | 1,500     | 3,000     | 1,000    | 2,500   |
      | 4    | 3,000     | 5,000     | 2,500    | 5,000   |
      | 5    | 5,000     | 8,000     | 5,000    | 10,000  |
      | 6    | 8,000     | 11,000    | 10,000   | 20,000  |
      | 7    | 11,000    | 14,000    | 20,000   | 40,000  |
      | 8    | 14,000    | 17,000    | 40,000   | 57,000  |
      | 9    | 17,000    | 25,000    | 57,000   | 70,000  |
      | 10   | 25,000    | 1,000,000 | 70,000   | 100,000 |

  # ----------------------------------------------------------------------------------------------
  # The outcome
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the mode's LOGIC entity 5 carries the outcome and
  #   takes only the values 1, 2 and 3 in the 34 official episodes: 1 in the two busts (MRO ep2
  #   608.949 row 30927; drag ep3 1285.486 row 65648), 3 in every escape (drag ep2 993.081 row
  #   50340), 2 in the three 3.5 to 4.6 s pursuits that had no activation and no fine call (drag
  #   ep1 792.979 row 39836; E1026 301.793 and 582.695). INFERRED - that 2 means surrendered: a
  #   client event on the mode (entity 2, event 3762967) comes 0.14 to 0.28 s before each code 2
  #   and before no code 1 or 3. Spec note 1.2, 1.11.
  @PUR-RES-OUT-001
  Scenario Outline: The host tells the game how the pursuit ended
    When the pursuit ends because the racer <ending>
    Then the host tells the client the outcome with code <code>

    Examples:
      | ending      | code |
      | is busted   | 1    |
      | surrenders  | 2    |
      | has escaped | 3    |

  # ----------------------------------------------------------------------------------------------
  # The result handed to the story's objectives
  # ----------------------------------------------------------------------------------------------

  # Evidence [INFERRED]: from EBX and three official rows. The installed mission filters compare
  #   the pursuit's result score (pursuitresultscoretag) with ">= 3" on the escaped branch and
  #   "<= 2" on the lost branch (outlawprogressionhelper #4/#5, bustedinevent #9, outlaw01
  #   #65/#68, outlaw02 #72/#74). Escapes took the ">= 3" branch (drag ep2 completed "2 min chase
  #   and escape", row 50340); the busts and one surrender took the "<= 2" branch (drag ep3 row
  #   65648, MRO ep2 row 30927, E1026 ep4 row 30173). That the score is the outcome code itself is
  #   inferred: the rows cannot tell 1 from 2, and the result controller that reports the score
  #   is not traced. Spec note 1.2, 1.11.
  @PUR-RES-SCO-001
  Scenario Outline: The result score is the outcome code
    Given the pursuit ended because the racer <ending>
    When the result is handed to the story's objectives
    Then its result score is <score>

    Examples:
      | ending      | score |
      | was busted  | 1     |
      | surrendered | 2     |
      | escaped     | 3     |

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026 ep3 was created with 500 already fined (creation
  #   snapshot entries 0 and 500) and fined 310 more; it escaped and completed outlaw01's "1000
  #   fines" objective (completion row 24599 at 476.894), whose installed filter is fine >= 750.
  #   INFERRED - that the result's fine is the whole total: 310 alone would not pass 750.
  #   Spec note 5.
  @PUR-RES-SCO-002
  Scenario: The result's fine is the total fine, with what was fined before the pursuit was created
    Given 500 was fined before the pursuit was created
    And 310 more is fined during the pursuit
    When the pursuit ends
    Then the fine in the result handed to the story's objectives is 810

  # Evidence [TRACED, OBSERVED]: TRACED - the fine tracker's field 585783473, which the content
  #   wires to outlaw02's "2 Roadblocks" gate, is the tracker's per-action field of fine action 14
  #   (RoadblockSmash): the per-action field table built at 0x1445fb0df-0x1445fb11a maps key 14 to
  #   0x22ea58b1, and to no other key. OBSERVED - MRO ep3 escaped with exactly two RoadblockSmash
  #   fines and completed "2 Roadblocks escape" (row 143214). Spec note 1.8, 11.38.
  @PUR-RES-SCO-003
  Scenario: The result's roadblock count is the number of roadblock-smash fines
    Given the racer was fined 2 times for smashing through a roadblock (RoadblockSmash)
    When the pursuit ends
    Then the number of smashed roadblocks in the result handed to the story's objectives is 2

  # ----------------------------------------------------------------------------------------------
  # The escape's REP
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the fine tracker's Rep output, client 0x144569600
  #   (RepPerHeat, HeatLevels, heat, total), written to the tracker's +0x220 ("Rep") and wired by
  #   the content to the evaded state's Rep and on to pursuitscoring_escaped's Score: with
  #   e = min(heat, 10), base = RepPerHeat[e - 1] (0 at e = 0), the result is base +
  #   trunc((RepPerHeat[e] - base) x frac), frac = (total - HeatLevels[e - 1]) / (HeatLevels[e] -
  #   HeatLevels[e - 1]) in single precision, limited to 0..1 (HeatLevels[-1] read as 0). The
  #   differences are taken in 32-bit integers before they are converted (0x144569640-0x144569652),
  #   and a fraction that is not a number reads as 0 (0x14456965f); neither can show with the
  #   installed tables. Police-r5 record; spec note 11.12, 11.13.
  #   OBSERVED - E1026 ep3 escaped at heat 2 with a total of 810 and its REP row carries 379
  #   (police-r6 record).
  @PUR-RES-REP-001
  Scenario: The escape's REP rises in a straight line across the heat's fine span
    Given the pursuit's heat is 2, with fines from 500 to 1,500 and REP from 100 to 1,000
    And its total fine is 810, a share of 310 / 1,000
    When the racer escapes
    Then the escape's REP is 100 + the whole part of (900 x 310 / 1,000), which is 379

  # Evidence [OBSERVED, TRACED]: OBSERVED - the REP rows of the official escapes carry these
  #   amounts (police-r6 record; heat and total fine from the police-r5 record's episode table).
  #   The records count 18 official escape grants; these 17 are the ones whose heat, total and
  #   amount they list. TRACED - every row is what the rule of PUR-RES-REP-001 gives.
  @PUR-RES-REP-002
  Scenario Outline: An escape's REP follows the heat and the total fine (<episode>)
    Given the pursuit's heat is <heat>
    And its total fine is <total fine>
    When the racer escapes
    Then the escape's REP is <REP>

    Examples:
      | episode   | heat | total fine | REP    |
      | E1026 ep1 | 2    | 500        | 100    |
      | E1026 ep3 | 2    | 810        | 379    |
      | drag ep2  | 3    | 2,340      | 1,840  |
      | drag ep4  | 4    | 23,040     | 5,000  |
      | Manu ep1  | 2    | 740        | 316    |
      | Manu ep2  | 2    | 1,055      | 599    |
      | Manu ep3  | 2    | 605        | 194    |
      | Manu ep4  | 2    | 715        | 293    |
      | Manu ep5  | 2    | 730        | 307    |
      | Manu ep6  | 2    | 1,300      | 820    |
      | Manu ep7  | 2    | 975        | 527    |
      | Manu ep8  | 2    | 630        | 216    |
      | MRO ep1   | 2    | 500        | 100    |
      | MRO ep3   | 6    | 8,470      | 11,566 |
      | TT020 ep4 | 5    | 505        | 5,000  |
      | TT020 ep5 | 5    | 695        | 5,000  |
      | TT020 ep6 | 5    | 655        | 5,000  |

  # Evidence [TRACED, OBSERVED]: TRACED - the product is cut to a whole number, not rounded
  #   (0x144569600; police-r5 record). OBSERVED - MRO ep3: share 470 / 3,000, 10,000 times it is
  #   1,566.67, and the official REP row carries 11,566, not 11,567.
  @PUR-RES-REP-003
  Scenario: The part of a REP point is dropped, not rounded
    Given the pursuit's heat is 6
    And its total fine is 8,470
    When the racer escapes
    Then the escape's REP is 11,566
    And it is not 11,567

  # Evidence [TRACED, OBSERVED]: TRACED - the share and the product are single-precision numbers
  #   (0x144569600: cvtdq2ps, then single-precision divide and multiply; police-r5 record).
  #   OBSERVED - Manu ep8: the share 130 / 1,000 is just under 0.13 in single precision, 900 times
  #   it comes out just under 117, and the official REP row carries 216. Exact arithmetic gives
  #   117 and 217.
  @PUR-RES-REP-004
  Scenario: The share is worked out in single-precision numbers
    Given the pursuit's heat is 2
    And its total fine is 630
    When the racer escapes
    Then the escape's REP is 216
    And it is not 217, which exact arithmetic gives

  # Evidence [TRACED, OBSERVED]: TRACED - a fraction below 0 is taken as 0 (jb at 0x14456965f;
  #   police-r5 record). OBSERVED - the three TT020 pursuits are held at heat 5 by the event's heat
  #   range with totals of 505, 695 and 655, below heat 5's first fine of 5,000, and each official
  #   REP row carries 5,000.
  @PUR-RES-REP-005
  Scenario: A total fine below the heat's fines pays the heat's lowest REP
    Given the pursuit's heat is 5
    And its total fine is 505, below heat 5's fines of 5,000 to 8,000
    When the racer escapes
    Then the escape's REP is 5,000

  # Evidence [TRACED, OBSERVED]: TRACED - the fraction is capped at 1.0 (0x144569600; police-r5
  #   record). OBSERVED - drag ep4 ended at heat 4, the highest heat allowed at that point of the
  #   story, with a total of 23,040, above heat 4's last fine of 5,000, and the official REP row
  #   carries 5,000.
  @PUR-RES-REP-006
  Scenario: A total fine above the heat's fines pays the heat's highest REP
    Given the pursuit's heat is 4
    And its total fine is 23,040, above heat 4's fines of 3,000 to 5,000
    When the racer escapes
    Then the escape's REP is 5,000

  # Evidence [TRACED]: 0x144569600 with e = 0: base is 0 and RepPerHeat[0] is 0, so the result is
  #   0 for any total (police-r5 record). No official escape at heat 0 with a known total exists.
  @PUR-RES-REP-007
  Scenario: An escape at heat 0 earns no REP
    Given the pursuit's heat is 0
    And its total fine is 50
    When the racer escapes
    Then the escape's REP is 0

  # Evidence [TRACED]: 0x144569600 reads the tables at e = min(heat, number of RepPerHeat entries
  #   - 1), which is 10 with the installed tables (police-r5 record). Heat 11 is the count of
  #   HeatLevels thresholds a total of 1,000,000 has reached; no capture shows it.
  @PUR-RES-REP-008
  Scenario: A heat above 10 is paid as heat 10
    Given the pursuit's heat is 11
    And its total fine is 1,000,000
    When the racer escapes
    Then the escape's REP is 100,000

  # Evidence [OBSERVED]: each official escape is followed by one REP award (gameplay selector 58,
  #   method 0, a ScoreAward naming the gameplay object and the racer) on the Total keeper only,
  #   carrying the new total and the amount; no category row comes with it. E1026 ep1: outcome 3 at
  #   194.691, then the award of 100 alone at 198.489, row 9987. Police-r6 record (18 of 18
  #   escapes); spec note 11.16. Its time, 3.5 s after the escape, is PUR-END-003.
  @PUR-RES-REP-009
  Scenario: The escape's REP is one award on the racer's total REP only
    Given the racer escaped with heat 2 and a total fine of 500
    And the racer's total REP was T
    When the escape's REP is granted
    Then the host sends one REP award of 100 that names the racer and the new total T + 100
    And no REP is added to the Speed, Style, Build, Crew or Outlaw category

  # Evidence [OBSERVED]: no REP row follows the outcome of a busted or a surrendered pursuit in
  #   E1026 (the surrenders at 301.793 and 582.695) or MRO (the bust at 608.949). Spec note 11.16;
  #   police-r6 record.
  @PUR-RES-REP-010
  Scenario Outline: A pursuit that is not escaped pays no REP
    Given the pursuit's total fine is <total fine>
    When the pursuit ends because the racer <ending>
    Then no REP is granted for the pursuit

    Examples:
      | ending     | total fine |
      | is busted  | 1,200      |
      | surrenders | 115        |

# Not specified here, for want of exact evidence (spec note 1.9-1.11, 5, 7, 11.16, 11.38):
#   - the time in the result: whether it counts from the pursuit's creation or from the chase going
#     live, and how it is rounded; no official episode separates the two (drag ep2: 169.4 s from
#     creation, 160.5 s from activation, both above the objective's 120 s);
#   - an observation that separates a result score of 1 from 2: the official rows show only "2 or
#     less" for busts and the surrender alike (PUR-RES-SCO-001 is inferred);
#   - whether a roadblock-smash fine that was refused still counts as a smashed roadblock: the
#     reader of the per-action field table is not traced;
#   - the result of a pursuit that ends in any other way (garage, map travel, a bust inside an
#     event, an event restart): not observed in any episode;
#   - whether an escape whose REP is 0 still sends a REP award: no official escape with a known
#     total has REP 0;
#   - what sends the REP award and whether it is also a scoring row of another kind: not traced;
#   - a REP award of 0 that MRO sends at 621.551 (row 31594), after the bust and the return to the
#     garage: seen once, not explained;
#   - that an escape takes nothing from the bank: not found in the spec note by this draft; to be
#     grounded before it becomes a scenario;
#   - the story's messages after a pursuit (lost, too short, escaped), the moment an objective's
#     completion follows the outcome, and the thresholds the objectives put on the result (750,
#     120 s, 2,500, 2 roadblocks): these belong to the Outlaw objectives feature;
#   - the busted result sequence (balance and fine words, its 6.0 s steps, the tag 4 phase) and the
#     fine leaving the bank: these belong to the bust and the surrender features;
#   - the moment of the REP award, 3.5 s after the escape: PUR-END-003 in the sight, escape and
#     cooldown feature.
