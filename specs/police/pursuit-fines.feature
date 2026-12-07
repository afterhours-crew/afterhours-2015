# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "fines trace" = the police-r5 fines trace: the client listing of the fine tracker and its audit,
#   which runs the traced arithmetic over every official fine (34 episodes, 1,198 fines, all fit);
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content; captures are named by their research names (drag ep2/ep3/ep4,
#   E1026 ep1/ep2/ep3, Manu ep2/ep3/ep4/ep6, MRO ep1/ep2/ep3, TT020 ep4/ep5, long ep2); "+" times are seconds from
#   the pursuit's creation, other times are the capture's clock; rows are capture row numbers.
# TRACED in this file means the spec note or the fines trace records the behaviour as traced in
# the client; the draft's author read those, and the client listing itself only for PUR-FIN-UPL-005
# and PUR-FIN-UPL-006.
# Official row times are the client capture's times. They come 0.03 to 0.33 s after the host's
# decision (spec note 11.42), so a row time is evidence for a host time, never the host time itself.

Feature: Police pursuit - fine amounts and the running total
  Every offence the police charge adds a fine to the pursuit's total. The fine is the offence's
  authored amount, raised when more cops are close to the racer. Two offences work differently:
  the first time each is fined it tops the total up to 500. The same offence is not charged again
  within its limit time, and nothing is charged while the pursuit's fines are switched off.

  Background:
    Given a pursuit of one racer
    And these installed values: near cop radius 15 m (NearCopRadius) with influence 0.25, far cop radius 30 m (FarCopRadius) with influence 0.10, extra fine per speed step 20 (ExcessiveSpeedingExtraFine), periodic fine time 5.0 s (PeriodicFineTime), second heat threshold 500 (HeatLevels)
    And "the total" is the sum of every fine charged in the pursuit
    And "the other cops" are the cops chasing the racer, except the one nearest the racer
    And "a no-surrender offence" is IgnoredSurrender or Racing
    And "the racer's limiter" remembers, for each offence, the clock reading at which the racer last passed it
    And "fines are on" until something switches them off, and nothing is charged while they are off

  # ----------------------------------------------------------------------------------------------
  # The authored amounts
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - fineAdd 0x144600e80 charges the offence's descriptor
  #   amount (0x144601037-0x144601077 with the uplift at 1.0); the amounts are EBX copslogic #11
  #   IllegalActivityTracker FineDescriptors. OBSERVED - every official fine of these offences has
  #   this amount or an uplifted one (fines trace audit; spec note 1.5 per-type sums: Speeding drag
  #   ep2 7 for 350, ObjectSmash drag ep2 3 for 300, Hooning drag ep3 8 for 200, RoadblockSmash
  #   MRO ep3 2 for 600, Spotted drag ep4 5 for 500, CopJoin drag ep4 3 for 150). CopGrind and
  #   CopTakedown are in no capture: their rows rest on the EBX and the traced rule alone.
  @PUR-FIN-AMT-001
  Scenario Outline: The fine for <offence> is <amount>
    Given fines are on
    And none of the other cops is within 30 m of the racer
    When the racer is fined for <offence>
    Then the fine is <amount>
    And the total rises by <amount>

    Examples:
      | offence           | amount |
      | ResistedArrest    | 500    |
      | Spotted           | 100    |
      | CopJoin           | 50     |
      | CopSmash          | 150    |
      | CopGrind          | 50     |
      | CopTakedown       | 2500   |
      | VehicleCollision  | 75     |
      | VehicleNearMiss   | 25     |
      | Speeding          | 50     |
      | ObeyingSpeedLimit | 50     |
      | WrongWayDriving   | 5      |
      | RoadblockDeploy   | 50     |
      | RoadblockSmash    | 300    |
      | ObjectSmash       | 100    |
      | Hooning           | 25     |

  # Evidence [TRACED, OBSERVED]: TRACED - the offence report passes ExcessiveSpeedingExtraFine * k
  #   + Amount (20k + 75) for ExcessiveSpeeding only (0x14463022b-0x14463023c; the creation's
  #   replay does the same, 0x144634e15), k = trunc((mph - 100) * 0.1) (0x141f26ba4, fines trace).
  #   OBSERVED - official ExcessiveSpeeding amounts are 75 (drag ep2 rows 43117, 43643), 95 (E1026
  #   ep1 and TT020 ep5 creations), 115 (E1026 ep2 creation), 135 (TT020 ep5 +10.298), 155 (Manu
  #   ep2, ep3 creations) and 195 (drag ep2 creation); the official speeds behind them are not in
  #   the captures, so the speed column is the traced formula's.
  @PUR-FIN-AMT-002
  Scenario Outline: The ExcessiveSpeeding fine grows by 20 for every full 10 mph above 100 mph
    Given fines are on
    And none of the other cops is within 30 m of the racer
    When the racer is fined for ExcessiveSpeeding at <speed> mph
    Then the fine is <amount>

    Examples:
      | speed | amount |
      | 104.0 | 75     |
      | 112.0 | 95     |
      | 125.0 | 115    |
      | 139.9 | 135    |
      | 140.0 | 155    |
      | 165.0 | 195    |

  # Evidence [OBSERVED]: fines with amount 0 are sent like any other: IgnoredSurrender +0 after the
  #   Racing top-up (MRO ep1 row 26970, Manu ep4 row 38631), Racing +0 (TT020 ep4 at capture time
  #   2941.480; TT020 ep5 row 154851) and every Periodic fine (PUR-FIN-PER-001). Spec note 1.3, 1.5.
  @PUR-FIN-AMT-003
  Scenario: A fine of 0 is still a fine
    Given fines are on
    And the total is 500
    When the racer is fined IgnoredSurrender for the first time
    Then the client is told of an IgnoredSurrender fine of 0
    And the total is still 500

  # ----------------------------------------------------------------------------------------------
  # The uplift for cops close to the racer
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, INFERRED]: TRACED - the uplift 0x144605cf0 (called from fineAdd at
  #   0x14460103a) starts at 1.0 and leaves out the nearest cop of its list. INFERRED - that the
  #   list (the pursuit's own) holds the cops chasing the racer (the CopMap); its writer is not
  #   traced. Spec note 11.12, 11.16.
  @PUR-FIN-UPL-001
  Scenario: The nearest cop does not raise the fine
    Given fines are on
    And the only cop chasing the racer is 3.0 m from the racer
    When the racer is fined for CopSmash
    Then the fine is 150

  # Evidence [TRACED, OBSERVED]: TRACED - each cop but the nearest adds 0.25 within 15 m, else 0.10
  #   within 30 m (0x144605cf0), and the fine is the amount times that sum, cut to a whole number,
  #   then rounded up to a multiple of 5: 5 * ((trunc(f32(base) * m) + 4) / 5)
  #   (0x144601037-0x144601077). OBSERVED - drag ep4: CopSmash 165 and VehicleCollision 85 (rows
  #   92543, 95049, 101500), ObjectSmash 110 (rows 92662, 100833) and 125 (row 101459), CopSmash
  #   190 and VehicleCollision 95 (row 141531), VehicleNearMiss 30 (row 97095), ObeyingSpeedLimit
  #   55 (rows 85706, 137452); MRO ep3 ResistedArrest 550. The cops' distances at those rows are
  #   client samples, not the host's own (spec note 11.49), so the distances here are examples.
  @PUR-FIN-UPL-002
  Scenario Outline: One more cop <distance> m away raises a <offence> fine to <fine>
    Given fines are on
    And the nearest cop chasing the racer is 3.0 m from the racer
    And one other cop chasing the racer is <distance> m from the racer
    When the racer is fined for <offence>
    Then the fine is <fine>

    Examples:
      | offence           | distance | fine |
      | CopSmash          | 20.0     | 165  |
      | CopSmash          | 12.0     | 190  |
      | VehicleCollision  | 20.0     | 85   |
      | VehicleCollision  | 12.0     | 95   |
      | ObjectSmash       | 20.0     | 110  |
      | ObjectSmash       | 12.0     | 125  |
      | VehicleNearMiss   | 20.0     | 30   |
      | ObeyingSpeedLimit | 20.0     | 55   |
      | ResistedArrest    | 20.0     | 550  |

  # Evidence [TRACED]: 0x144605cf0 adds one influence per cop, the sum kept as a 32-bit float;
  #   1.0 + 0.25 + 0.10 = 1.35, 150 * 1.35 = 202.5, cut to 202, rounded up to 205. No official row
  #   needs exactly this mix; drag ep4's RoadblockDeploy 65 (row 113329) and WrongWayDriving 10
  #   (row 100996) need more than one other cop but fit several mixes (fines trace audit).
  @PUR-FIN-UPL-003
  Scenario: Every other cop adds its own share
    Given fines are on
    And the cops chasing the racer are 3.0 m, 10.0 m, 20.0 m and 40.0 m from the racer
    When the racer is fined for CopSmash
    Then the fine is 205

  # Evidence [TRACED]: the rounding of fineAdd (0x144601037-0x144601077): the product is cut to a
  #   whole number before it is rounded up to a multiple of 5. 5 * 1.10 = 5.5, cut to 5, stays 5;
  #   5 * 1.20 = 6.0, rounded up to 10. OBSERVED amounts of 5 and 10 for WrongWayDriving both occur
  #   in drag ep4 (10 at row 100996), without the host's cop distances.
  @PUR-FIN-UPL-004
  Scenario Outline: A WrongWayDriving fine with <others> other cops within 30 m is <fine>
    Given fines are on
    And the nearest cop chasing the racer is 3.0 m from the racer
    And <others> other cops chasing the racer are each 20.0 m from the racer
    When the racer is fined for WrongWayDriving
    Then the fine is <fine>

    Examples:
      | others | fine |
      | 1      | 5    |
      | 2      | 10   |

  # Evidence [TRACED]: read in the client listing of 0x144605cf0 (fines trace): the squared
  #   distance is compared with the squared near radius by comiss / jae at 0x144605eec, so only a
  #   cop strictly nearer than 15 m adds the near influence; a cop at 15.0 m falls to the far test.
  @PUR-FIN-UPL-005
  Scenario: A cop at exactly 15 m counts as far, not near
    Given fines are on
    And the nearest cop chasing the racer is 3.0 m from the racer
    And one other cop chasing the racer is 15.0 m from the racer
    When the racer is fined for CopSmash
    Then the fine is 165

  # Evidence [TRACED]: as PUR-FIN-UPL-005; the far test that follows (0x144605ef9-0x144605f00) is
  #   strict in the same way (comiss with the squared far radius, then jae past the add of the far
  #   influence).
  @PUR-FIN-UPL-006
  Scenario: A cop at exactly 30 m does not raise the fine
    Given fines are on
    And the nearest cop chasing the racer is 3.0 m from the racer
    And one other cop chasing the racer is 30.0 m from the racer
    When the racer is fined for CopSmash
    Then the fine is 150

  # Evidence [TRACED]: 0x144605cf0 adds nothing for a cop at or beyond the far radius. Spec note
  #   11.12.
  @PUR-FIN-UPL-007
  Scenario: A cop farther than 30 m does not raise the fine
    Given fines are on
    And the nearest cop chasing the racer is 3.0 m from the racer
    And one other cop chasing the racer is 40.0 m from the racer
    When the racer is fined for CopSmash
    Then the fine is 150

  # ----------------------------------------------------------------------------------------------
  # The top-up to 500 (IgnoredSurrender and Racing)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - fineAdd: the first fine of a no-surrender offence
  #   (descriptor IsNoSurrender: IgnoredSurrender, Racing) is max(0, HeatLevels[1] - total), whatever
  #   amount was passed (0x14460100d-0x144601031). OBSERVED - drag ep2 420 -> +80 (row 41891), drag
  #   ep3 +285, drag ep4 +125, MRO ep3 50 -> +450 (capture time 2469.368), TT020 ep5 95 -> +405
  #   (row 154839). Spec note 1.3, 11.12.
  @PUR-FIN-TOP-001
  Scenario Outline: The first IgnoredSurrender fine tops a total of <total> up to 500
    Given fines are on
    And the total is <total>
    And the racer has not been fined IgnoredSurrender in this pursuit
    When the racer is fined IgnoredSurrender
    Then the fine is <fine>
    And the total is 500

    Examples:
      | total | fine |
      | 420   | 80   |
      | 215   | 285  |
      | 375   | 125  |
      | 50    | 450  |
      | 95    | 405  |

  # Evidence [TRACED, OBSERVED]: TRACED as PUR-FIN-TOP-001. OBSERVED - MRO ep1 155 -> +345 (row
  #   26970), Manu ep4 50 -> +450 (row 38631), E1026 ep1 95 -> +405 (row 8775), E1026 ep3 0 -> 500
  #   (in its creation). Spec note 1.3; fines trace audit.
  @PUR-FIN-TOP-002
  Scenario Outline: The first Racing fine tops a total of <total> up to 500
    Given fines are on
    And the total is <total>
    And the racer has not been fined Racing in this pursuit
    When the racer is fined Racing
    Then the fine is <fine>
    And the total is 500

    Examples:
      | total | fine |
      | 155   | 345  |
      | 50    | 450  |
      | 95    | 405  |
      | 0     | 500  |

  # Evidence [TRACED, OBSERVED]: TRACED - the top-up is max(0, 500 - total), so it is 0 at or above
  #   500. OBSERVED at exactly 500 only: IgnoredSurrender +0 right after the Racing top-up (MRO ep1
  #   row 26970, Manu ep4 row 38631) and Racing +0 after the IgnoredSurrender top-up (TT020 ep4 at
  #   capture time 2941.480, TT020 ep5 row 154851). No capture has a first no-surrender fine with
  #   the total above 500; that row is the traced formula alone.
  @PUR-FIN-TOP-003
  Scenario Outline: A first <offence> fine at a total of <total> is 0
    Given fines are on
    And the total is <total>
    And the racer has not been fined <offence> in this pursuit
    When the racer is fined <offence>
    Then the fine is 0
    And the total is <total>

    Examples:
      | offence          | total |
      | IgnoredSurrender | 500   |
      | Racing           | 500   |
      | IgnoredSurrender | 625   |

  # Evidence [TRACED, OBSERVED]: TRACED - only the first fine of the offence takes the top-up
  #   branch of fineAdd; a later one is charged like any other offence (Racing's amount is 50).
  #   OBSERVED - Racing +50 after its top-up: E1026 ep3 (capture time 458.093, row 23592), Manu ep4
  #   (row 39175), MRO ep2 (2 for 100), long ep2 (rows 22168, 23367, 23987).
  @PUR-FIN-TOP-004
  Scenario: A later Racing fine is the authored 50
    Given fines are on
    And the racer's first Racing fine in this pursuit topped the total up to 500
    And none of the other cops is within 30 m of the racer
    When the racer is fined Racing again
    Then the fine is 50
    And the total is 550

  # Evidence [TRACED]: the top-up branch of fineAdd (0x14460100d-0x144601031) does not call the
  #   uplift, which is only on the other branch (0x14460103a). Spec note 11.12.
  @PUR-FIN-TOP-005
  Scenario: Cops close to the racer do not change a top-up
    Given fines are on
    And the total is 420
    And the racer has not been fined IgnoredSurrender in this pursuit
    And the cops chasing the racer are 3.0 m and 12.0 m from the racer
    When the racer is fined IgnoredSurrender
    Then the fine is 80

  # ----------------------------------------------------------------------------------------------
  # The total at the pursuit's creation and after
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - at the pursuit's creation the offences remembered for the
  #   racer are charged one by one in the order of the remembered list (onPursuitCreated
  #   0x144634d70, loop 0x144634e10-0x144634e62, each through fineAdd), and the list is cleared.
  #   OBSERVED - MRO ep2's creation holds ObeyingSpeedLimit 50 and Racing 450 (ObeyingSpeedLimit
  #   was remembered before the Racing that started the pursuit). The second row has no capture;
  #   it is the same traced loop on the other order. Spec note 11.13.
  @PUR-FIN-TOT-001
  Scenario Outline: A new pursuit charges the remembered offences in the order they were remembered
    Given the offences remembered for the racer are, in order, <first> then <second>
    And no cop but the nearest is within 30 m of the racer
    When the pursuit is created
    Then the <first> fine is <first fine>
    And the <second> fine is <second fine>
    And the total is <total>

    Examples:
      | first             | second            | first fine | second fine | total |
      | ObeyingSpeedLimit | Racing            | 50         | 450         | 500   |
      | Racing            | ObeyingSpeedLimit | 500        | 50          | 550   |

  # Evidence [OBSERVED]: drag ep4's creation (row 74601) holds CopSmash 150, VehicleCollision 75
  #   and ObeyingSpeedLimit 50, each once; the CopSmash and the VehicleCollision reached the host
  #   in one client packet (row 74594) and the CopSmash started the pursuit. No official creation
  #   row carries a separate fine; the earliest separate fine is 0.197 s after a creation.
  #   Spec note 11.24 decision 3.
  @PUR-FIN-TOT-002
  Scenario: A fine charged in the frame the pursuit is created is part of the creation
    Given ObeyingSpeedLimit is remembered for the racer
    And one client packet reports a CopSmash and then a VehicleCollision
    When the CopSmash starts the pursuit in that host frame
    Then the pursuit is created with a total of 275
    And its creation tells the client of one CopSmash fine of 150, one VehicleCollision fine of 75 and one ObeyingSpeedLimit fine of 50
    And no separate fine is sent in that frame

  # Evidence [OBSERVED]: per episode the fines listed in the creation plus every fine sent after it
  #   make the total the pursuit ends with: drag ep2 195 + 2,145 = 2,340; drag ep3 50 + 2,590 =
  #   2,640; drag ep4 275 + 22,765 = 23,040; MRO ep3 50 + 8,420 = 8,470; E1026 ep3 500 + 310 = 810.
  #   Fines trace audit; spec note 1.4 (the heat follows this total on every change checked).
  @PUR-FIN-TOT-003
  Scenario: The total is the creation's fines plus every fine since
    Given the pursuit was created with one ExcessiveSpeeding fine of 195
    And fines of 2,145 in all have been charged since
    When the pursuit ends
    Then its total is 2,340

  # ----------------------------------------------------------------------------------------------
  # The limit time of an offence (the racer's limiter)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - every offence raised for the racer goes through the
  #   limiter 0x14462ca20 before it is charged or remembered (onActionDetected 0x144630170); a
  #   Timer offence is refused while less than its LimitTime has passed since it last passed. The
  #   limit times are EBX copslogic #11 FineDescriptors. OBSERVED - over nine official episodes the
  #   rule refuses exactly the 7 offence reports that were not fined for this reason and passes the
  #   141 fined ones (spec note 11.15); official Racing fines are never less than 10 s apart (10.2
  #   to 10.8 s in Manu ep4, Manu ep6 and long ep2). CopGrind is in no capture.
  @PUR-FIN-LIM-001
  Scenario Outline: <offence> is not charged again within <limit> s
    Given fines are on
    And <offence> passed the racer's limiter and was fined
    When <offence> is raised again <later> s after that
    Then it is not charged
    And the total does not change

    Examples:
      | offence          | limit | later |
      | CopSmash         | 5.0   | 4.5   |
      | CopGrind         | 5.0   | 4.5   |
      | VehicleCollision | 5.0   | 4.5   |
      | VehicleNearMiss  | 5.0   | 4.5   |
      | WrongWayDriving  | 3.0   | 2.5   |
      | Racing           | 10.0  | 9.5   |

  # Evidence [TRACED]: the limiter passes at elapsed >= LimitTime (comiss at 0x14462cab9, then
  #   jae). Spec note 11.13, 11.17.
  @PUR-FIN-LIM-002
  Scenario: An offence passes again once exactly its limit time has gone by
    Given fines are on
    And VehicleCollision passed the racer's limiter when the limiter's clock read 10.0 s
    When VehicleCollision is raised when the clock reads 15.0 s
    Then it is charged

  # Evidence [TRACED]: the limiter's clock is a 32-bit float sum of the host's frame times, counted
  #   from the building of the tracker's manager (zeroed at 0x144627da8, added in the update at
  #   0x144636fc7); a pass stores the clock (0x14462cac5) and the elapsed time is the clock less the
  #   stored value (0x14462caa8-0x14462cab3). Spec note 11.17, 11.18. The numbers are worked out
  #   from that arithmetic: at 65,536 s a 32-bit float moves in steps of 1/128 s, so a frame of
  #   1/30 s adds 0.03125 s.
  @PUR-FIN-LIM-003
  Scenario: The limit time is measured on the limiter's own 32-bit clock
    Given fines are on
    And the limiter's clock reads 65,536.0 s when Racing passes the racer's limiter
    And the host runs frames of 1/30 s
    And Racing is raised in every frame after that
    When 320 frames have run
    Then Racing passes again in the 320th frame, when the clock reads 65,546.0 s
    And it was refused in each of the 319 frames before

  # Evidence [TRACED]: a refused offence does not store the clock (the store at 0x14462cac5 is on
  #   the passing branch only). Spec note 11.12.
  @PUR-FIN-LIM-004
  Scenario: A refused offence does not start its limit time again
    Given fines are on
    And CopSmash passed the racer's limiter when the limiter's clock read 20.0 s
    And CopSmash was raised and refused when the clock read 23.0 s
    When CopSmash is raised when the clock reads 25.0 s
    Then it is charged

  # Evidence [TRACED]: onActionDetected calls the same limiter with the same per-racer slots
  #   before a pursuit (0x1446302a6-0x1446302b0) and in one (0x14463020c-0x144630216); the
  #   creation's charging of the remembered offences does not go through the limiter and stores
  #   nothing in it (0x144634e10). Spec note 11.13, 11.14.
  @PUR-FIN-LIM-005
  Scenario: The limit time of an offence remembered before the pursuit runs from when it was remembered
    Given a VehicleCollision was remembered for the racer when the limiter's clock read 10.0 s
    And the pursuit was created when the clock read 12.0 s
    When VehicleCollision is raised when the clock reads 14.9 s and again when it reads 15.0 s
    Then the first is not charged
    And the second is charged

  # Evidence [TRACED]: as PUR-FIN-LIM-005: the slots belong to the racer, not to the pursuit, and
  #   nothing clears a Timer slot when a pursuit ends. Spec note 11.13.
  @PUR-FIN-LIM-006
  Scenario: The limit time carries on past the end of the pursuit
    Given CopSmash passed the racer's limiter and was fined 2.0 s before the pursuit ended
    And a cop is watching the racer again
    When CopSmash is raised 2.0 s after the pursuit ended
    Then it is refused
    And it starts no new pursuit

  # Evidence [TRACED]: IgnoredSurrender's limit is "once per chase" (EBX): the limiter passes it
  #   while its slot is at or below 0 and then stores the clock (0x14462ca8a-0x14462ca99). Spec
  #   note 11.18. The activation raises IgnoredSurrender through this limiter (0x14466a9e0,
  #   0x14466cd44 -> 0x1446305c0 -> 0x144630613; spec note 11.14). Where the slot goes back to 0 is
  #   not traced, so nothing is said here about the next pursuit.
  @PUR-FIN-LIM-007
  Scenario: IgnoredSurrender passes the limiter once in a pursuit
    Given fines are on
    And IgnoredSurrender passed the racer's limiter earlier in this pursuit
    When IgnoredSurrender is raised again in this pursuit
    Then it is not charged

  # Evidence [TRACED]: the limiter passes an offence whose descriptor has no limit (EBX FL_None:
  #   ResistedArrest, Spotted, CopJoin, CopTakedown, Speeding, ExcessiveSpeeding,
  #   ObeyingSpeedLimit, RoadblockDeploy, RoadblockSmash, ObjectSmash, Hooning, Periodic). Spec
  #   note 1.5, 11.14. How often each such offence is raised belongs to the offences' own rules.
  @PUR-FIN-LIM-008
  Scenario: An offence without a limit is charged every time it is raised
    Given fines are on
    And ObjectSmash was fined
    When ObjectSmash is raised again 0.2 s later
    Then it is charged

  # Evidence [TRACED, OBSERVED]: TRACED - the limiter runs before fineAdd (0x144630216, then
  #   0x144630248), and fineAdd returns without charging while fines are off, so the offence has
  #   already taken its slot. OBSERVED - MRO ep3: the pull-over prompt shows at +3.100 (row 127376);
  #   the CopSmash at +5.783 and the VehicleCollision at +6.050 are not fined; with those reports
  #   counted as passes the limiter fits all 158 official offence reports (spec note 11.15, 11.24).
  @PUR-FIN-LIM-009
  Scenario: An offence refused because fines are off still starts its limit time
    Given fines are off because the pull-over prompt is showing
    And a VehicleCollision is raised at +6.05 s and is not charged
    And the pursuit is activated at +7.2 s
    When a VehicleCollision is raised at +8.05 s
    Then it is not charged

  # Evidence [TRACED]: the racer's slots are zeroed when the racer's entry is made (0x14462df70 ->
  #   0x144636030 writes 0 to +0x68..+0xbf), and a Timer offence passes at clock - slot >=
  #   LimitTime, so a first offence passes only once the limiter's clock itself has reached the
  #   limit time. Spec note 11.18. No capture shows it (the clock is past every limit time long
  #   before a first offence).
  @PUR-FIN-LIM-010
  Scenario: A first offence is refused while the limiter's clock is below the offence's limit time
    Given the racer has never raised CopSmash
    When CopSmash is raised when the limiter's clock reads 3.0 s
    Then it is refused
    And a CopSmash raised when the clock reads 5.0 s passes

  # ----------------------------------------------------------------------------------------------
  # Fines switched off and on
  # (the cooldown's switch-off is PUR-COOL-010 and the re-spot's switch-on is PUR-SPOT-011, in
  # the sight, escape and cooldown feature)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: drag ep2: CopSmash 150 and VehicleCollision 75 are fined at +1.101 (row
  #   41487), before the pull-over prompt shows at +1.702 (row 41518) and long before the
  #   activation at +8.902; the total is then 195 + 225 = 420. Spec note 1.3, 11.24.
  @PUR-FIN-GATE-001
  Scenario: A new pursuit charges fines before the pull-over prompt shows
    Given the pursuit was created with a total of 195 and is not yet active
    And the pull-over prompt has not shown yet
    When a CopSmash and a VehicleCollision are raised and pass the racer's limiter
    Then they are fined 150 and 75
    And the total is 420

  # Evidence [TRACED, OBSERVED]: TRACED - showing the pull-over prompt switches the fine tracker
  #   off (0x14466ce47), and fineAdd returns at once while it is off, with no fine and no heat
  #   change (0x144600e94-0x144600ea3). OBSERVED - drag ep2: the ObjectSmash at +3.081 (row 41589)
  #   is not fined and the total stays 420; MRO ep3: CopSmash +5.783 and VehicleCollision +6.050
  #   are not fined. Spec note 11.24 decision 2.
  @PUR-FIN-GATE-002
  Scenario: No fine is charged while the pull-over prompt is showing
    Given the total is 420
    And the pull-over prompt is showing
    When an ObjectSmash is raised
    Then it is not charged
    And the total is still 420

  # Evidence [TRACED, OBSERVED]: TRACED - the activation switches the fine tracker on again
  #   (spec note 11.24 decision 2) and raises IgnoredSurrender. OBSERVED - drag ep2: activation at
  #   +8.902 (row 41887), IgnoredSurrender +80 at +9.003 (row 41891), ObeyingSpeedLimit +50 at
  #   +10.402 (row 41964).
  @PUR-FIN-GATE-003
  Scenario: The activation switches fines on again
    Given the total is 420
    And fines are off because the pull-over prompt is showing
    When the pursuit is activated
    Then the IgnoredSurrender fine of 80 is charged
    And an ObeyingSpeedLimit raised after that is fined 50

  # Evidence [TRACED, OBSERVED]: TRACED - every outcome (busted, surrendered, escaped) switches the
  #   fine tracker off (spec note 11.24 decision 2). OBSERVED - drag ep2: the escape is at
  #   +169.400; the ObjectSmash at +172.921, before the pursuit is removed at +173.203, is not
  #   fined (spec note 11.13, 11.21).
  @PUR-FIN-GATE-004
  Scenario: No fine is charged after the pursuit's outcome
    Given the racer has escaped and the pursuit has not been removed yet
    When an ObjectSmash is raised
    Then it is not charged
    And the total does not change

  # Evidence [INFERRED]: from the traced parts - fineAdd tests the switch at the moment it is
  #   called, and the offence queries and the pursuit's own update both run on the host's update
  #   frames (spec note 11.48, 11.53 items 1 and 4) - an offence is charged or refused by the
  #   state its own host frame finds. Which of the two runs first inside one frame is not traced.
  @PUR-FIN-GATE-005
  Scenario: An offence is judged in the host frame that raises it
    Given fines are on
    And the cooldown will start in host frame N
    When an ExcessiveSpeeding is raised in host frame N - 1 and a Speeding in host frame N + 1
    Then the ExcessiveSpeeding is charged
    And the Speeding is not charged

  # ----------------------------------------------------------------------------------------------
  # The periodic fine
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, TRACED, INFERRED]: OBSERVED - while a pursuit is active and not in
  #   cooldown a Periodic fine of 0 is sent about every 5 s: drag ep2 activation at capture time
  #   832.583, then 837.882, 842.884, 847.783, 852.682, 857.582, 862.682, 867.582, 872.583 (rows
  #   4.699 to 5.301 s apart in drag ep2, MRO ep2 and MRO ep3); TT020 ep4 +4.902. TRACED - the
  #   periodic time counter is set to 0 whenever fines are switched off (spec note 11.24).
  #   INFERRED - the exact 5.0 s (EBX PeriodicFineTime) counted from the switch-on; the code that
  #   sends the periodic fine is not traced. Spec note 1.5, 8, 9.
  @PUR-FIN-PER-001
  Scenario: A live chase is charged a periodic fine of 0 every 5.0 s
    Given the pursuit is activated and stays out of cooldown
    When 5.0 s have passed since the activation
    Then a Periodic fine of 0 is told to the client
    And another follows every 5.0 s
    And the total does not change

  # Evidence [OBSERVED, TRACED]: OBSERVED - drag ep2: 8 periodic fines up to the cooldown at
  #   capture time 874.381, none in the cooldown, the re-spot at 875.883 and the next periodic fine
  #   at 881.183; 28 in all, and MRO ep3's 54 equal its active time less its cooldown divided by 5.
  #   TRACED - the cooldown's start switches fines off, which sets the periodic time counter to 0,
  #   and the re-spot switches them on (spec note 11.24). Spec note 8.
  @PUR-FIN-PER-002
  Scenario: The periodic fine stops in a cooldown and starts over at the re-spot
    Given the pursuit is active and its last periodic fine was 1.8 s ago
    And the cooldown starts and a cop re-spots the racer 1.5 s later
    When the chase goes on after the re-spot
    Then no periodic fine is charged during the cooldown
    And the next periodic fine is charged 5.0 s after the re-spot

# Not specified here, for want of exact evidence (spec note 1.5, 7, 11.13-11.18, 11.49, 11.53):
#   - the code that raises the periodic fine, and whether its counter fires at or after 5.0 s: not
#     traced; the official rows are 4.699 to 5.301 s apart;
#   - the last 5 bits sent with every fine (all 0 in 858 official fines, all 1 in Manu ep4 row
#     38631): the client's reader is not traced;
#   - where the "once per chase" slot of IgnoredSurrender goes back to 0 (inferred to be the
#     pursuit's end, not traced);
#   - when the limiter's clock starts (the building of the tracker's manager is traced, the moment
#     it is built is not), so PUR-FIN-LIM-010 names clock readings only;
#   - whether the Racing fine of 0 at an activation starts Racing's 10 s limit time (inferred from
#     two 10.4 s gaps, its path in the client not traced);
#   - which cops the uplift's list holds (inferred: the chasing cops) and the host's own cop
#     distances at the official uplifted rows; drag ep4's +525.202 (CopSmash 165, VehicleCollision
#     85) has the second-nearest client-sampled cop at 30.1 m, so no row is given for it;
#   - whether the uplift's cops are counted in a set order when their float sums differ: the sum
#     order is recorded only in the fines trace model, and no official amount depends on it;
#   - the order, inside one host frame, of the offence queries and the pursuit's own update;
#   - TT020 ep5: created at heat 5 with only ExcessiveSpeeding 95 and topped up 0.197 s later, where
#     other pursuits of that heat carry the top-up in their creation: not traced (spec note 11.13);
#   - a fine's effect on the heat and the activation of a pursuit whose total passes 500: the heat
#     and activation features;
#   - which offence is raised when, and how often (speeding, wrong way, hooning, near misses,
#     roadblocks, cops joining, the re-spot's Spotted, ResistedArrest): the offences' and the other
#     police features; how long an offence is remembered before a pursuit (3.0 s): the trigger feature;
#   - what leaves the bank when the pursuit ends: the bust and surrender features.
