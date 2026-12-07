# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "trigger trace" = the police-r5 trigger trace, "racing trace" = the police-r6 racing and
#   hooning trace, "dispatch trace" = the police-r7 dispatch trace (trace records of the police lane);
#   addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names
#   (drag ep1/ep2/ep3/ep4, E1026 ep1/ep2/ep3/ep4, Manu ep1-ep8, MRO ep1/ep2/ep3, TT020 ep4/ep5/ep6);
#   times are capture seconds unless a "+" offset from the pursuit's creation is given; rows are
#   capture row numbers.
# TRACED in this file means the spec note or a trace record names the behaviour as traced in the
# client; the draft's author read those records, not the disassembly.
# Official row times are the client capture's times. They show when a change reached the client;
# its exact host decision time is generally unknown (spec note 11.42).

Feature: Police pursuit - how a pursuit starts
  A pursuit starts in two stages. First a cop sees a racer: the host starts watching that racer
  and keeps a list of the cops that see it. Nothing else happens while the racer behaves. If the
  racer commits a triggering offence while it is watched, the host starts a pursuit and names the
  first cop on the list as the pursuer. If every watching cop loses the racer for more than 1.0 s
  first, the watching ends and no pursuit starts.

  Background:
    Given a racer outside a pursuit unless the scenario begins with an existing pursuit
    And these installed values: sighting decay time 1.0 s (ServerVisDecayTime), offence memory 3.0 s (FineRememberTime)
    And "a sighting" is the client's report that names a cop and the racer that cop sees
    And "the seen list" is the racer's own list of the cops that reported seeing it, in order, each with the host time of its last sighting
    And "the first cop" is the first entry of the seen list
    And "the watching object" is the racer's illegal-activity object (illegalactivityplb), which the host creates when it starts watching the racer
    And "a remembered offence" is an offence the racer committed while watched, kept with its amount and its host time
    And "a triggering offence" is one of CopSmash, Speeding, ExcessiveSpeeding, Racing and Hooning (the offences marked IsPursuitTrigger in the installed fine table)
    And "a tailing cop" is a cop the host has let follow a racing rival (the dispatch's soft chase)
    And "the host frame" is one run of the host's update, which also runs the watching update

  # ----------------------------------------------------------------------------------------------
  # Sightings: the seen list and the watching object
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - sighting callback 0x14462c2e0 (cop, racer): a new cop is
  #   appended to the racer's seen list (16-byte {cop, time} entries at rec+0x08), and the first
  #   entry of an empty list creates the racer's illegalactivityplb (0x144055cf0 with r8b = 1,
  #   0x14462c411-0x14462c423); nothing else is started. Trigger trace; spec note 11.12.
  #   OBSERVED - 27 of 30 decoded illegalactivityplb creations follow a sighting that starts a
  #   series by +0.019 to +0.224 s (drag ep2: report row 41395 at 823.272, the object at 823.384;
  #   drag ep4: report row 74508 at 1463.203, the object row 74512 at 1463.285), and four of E1026's
  #   eight objects are never followed by a pursuit (436.693 to 442.093, 547.994 to 553.294,
  #   583.994 to 590.095, 871.992 to 876.492). Spec note 11.9, 11.21.
  @PUR-TRG-SEE-001
  Scenario: The first sighting starts the watching and no pursuit
    Given the racer's seen list is empty
    When a sighting of the racer by cop 7 arrives
    Then cop 7 is the only cop on the racer's seen list
    And the host creates the racer's watching object in the host frame that handles the sighting
    And no pursuit is created

  # Evidence [TRACED]: sighting callback 0x14462c2e0: a cop already on the list gets the tracker's
  #   clock ([this+0x1e8]) as its time (0x14462c403); nothing is appended or created. Trigger
  #   trace; spec note 11.12. The trigger trace classifies 29 of E1026's 67 reports as such refreshes.
  @PUR-TRG-SEE-002
  Scenario: A further sighting by a listed cop renews its time
    Given cop 7 is the only cop on the racer's seen list, last sighted 0.87 s ago
    When another sighting of the racer by cop 7 arrives
    Then cop 7's last sighting time is the host time of the new sighting
    And cop 7 is still the only cop on the seen list
    And no second watching object is created

  # Evidence [TRACED, OBSERVED]: TRACED - sighting callback 0x14462c2e0: a cop not on the list is
  #   appended behind the entries already there; the watching object is created only by the first
  #   entry of an empty list. OBSERVED - E1026 rows 22762 and 22818 are such appends (cop 1115
  #   behind 1214 at 442.514). Trigger trace; spec note 11.12.
  @PUR-TRG-SEE-003
  Scenario: A second cop is added behind the first
    Given cop 7 is the only cop on the racer's seen list
    When a sighting of the racer by cop 8 arrives
    Then the racer's seen list is cop 7, then cop 8
    And no second watching object is created

  # Evidence [TRACED]: sighting callback 0x14462c2e0 returns at once on a null cop (test rdx, rdx;
  #   je 0x14462c4ff) or a null racer (test r8, r8; je 0x14462c4f3). Spec note 11.21.
  @PUR-TRG-SEE-004
  Scenario Outline: A sighting that names <missing> does nothing
    When a sighting arrives that names <missing>
    Then no seen list changes
    And no watching object is created

    Examples:
      | missing  |
      | no cop   |
      | no racer |

  # Evidence [INFERRED]: from PUR-TRG-SEE-004 (TRACED null checks) - that the host resolves a
  #   deleted cop's reference to "no cop" is inferred; the host's reference resolution is not
  #   traced. A police-lane run showed such a report arrive 12 ms after the cop was removed.
  #   Spec note 11.21, 11.22.
  @PUR-TRG-SEE-005
  Scenario: A sighting by a cop the host has already removed does nothing
    Given the host removed cop 7 from the world
    When a sighting of the racer by cop 7 arrives
    Then the racer's seen list does not change
    And no watching object is created

  # Evidence [TRACED, INFERRED]: TRACED - the sighting callback 0x14462c2e0 skips the cop when the
  #   entity at [this+0x1d0] flags it through 0x144607120 (trigger trace); 0x144607120 reads the
  #   CopCrashDetectorEntity's map (+0x68, byte +0x2c), the flag 0x144607ee0 sets (spec note 11.42).
  #   INFERRED - that the tracker's [this+0x1d0] is that crash detector: the two records are joined
  #   by the function address only. No official cop is crashed in the 21 pose files.
  @PUR-TRG-SEE-006
  Scenario: A sighting by a crashed cop is ignored
    Given cop 7 is marked crashed
    And the racer's seen list is empty
    When a sighting of the racer by cop 7 arrives
    Then the racer's seen list is still empty
    And no watching object is created

  # Evidence [TRACED, OBSERVED]: TRACED - the sighting callback (cop, racer) acts on the named
  #   racer's own record: its seen list, or its own pursuit's join path; never on another racer's.
  #   OBSERVED - drag ep2's sighting of another human (cop 66, racer 93) at +170.847 is followed by
  #   no change to the chased racer 401's pursuit; drag ep4 has 82 such sightings. Spec note 11.43.
  @PUR-TRG-SEE-007
  Scenario: A sighting counts only for the racer it names
    Given racer A and racer B, neither in a pursuit, both with an empty seen list
    When a sighting of racer B by cop 7 arrives
    Then cop 7 is on racer B's seen list
    And racer A's seen list is still empty
    And no watching object is created for racer A

  # Evidence [TRACED]: sighting callback 0x14462c2e0: while the PursuitManager says the racer is in
  #   a pursuit (isInPursuit 0x14462f580) the report goes to the join path 0x144636a80 and jumps to
  #   the exit (0x14462c3b0), so it never touches the seen list. Trigger trace; spec note 11.12.
  #   What the join path does belongs to the feature "Cops joining and dropping out of a chase".
  @PUR-TRG-SEE-008
  Scenario: A sighting of a pursued racer leaves the seen list alone
    Given the racer is in a pursuit
    When a sighting of the racer by cop 11 arrives
    Then the racer's seen list does not change
    And no watching object is created

  # ----------------------------------------------------------------------------------------------
  # Losing sight: the decay of the seen list and the end of the watching
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: watching update 0x144636fa0: an entry whose age (the tracker's clock less the
  #   entry's time) is above ServerVisDecayTime 1.0 is dropped (strict, ja at 0x14463703e). The
  #   clock is a 32-bit float to which each update adds its frame time (0x144636fc7). Trigger
  #   trace; spec note 11.12, 11.48.
  @PUR-TRG-DEC-001
  Scenario: A cop whose last sighting is more than 1.0 s old is dropped from the seen list
    Given cop 7 is on the racer's seen list
    And cop 7's last sighting is 1.05 s old
    When a host frame runs
    Then cop 7 is not on the racer's seen list

  # Evidence [TRACED]: as PUR-TRG-DEC-001: the comparison is strict (ja at 0x14463703e), so an age
  #   of exactly 1.0 s does not drop the entry.
  @PUR-TRG-DEC-002
  Scenario: A sighting exactly 1.0 s old still counts
    Given cop 7 is the only cop on the racer's seen list
    And cop 7's last sighting is exactly 1.0 s old
    When a host frame runs
    Then cop 7 is still on the racer's seen list
    And the racer's watching object still exists

  # Evidence [TRACED, OBSERVED]: TRACED - watching update 0x144636fa0: when the racer's seen list
  #   is empty and no pursuit owns the racer's record (rec+0x68 null), the illegalactivityplb is
  #   deleted (0x144055cf0 with r8b = 0, 0x1446370a4-0x1446370dc). OBSERVED - the objects that end
  #   without a pursuit are deleted at the series' last sighting + 1.0 s + 0.114 to 0.232 s (E1026:
  #   last report 440.910, the object deleted at 442.093). Trigger trace; spec note 11.9, 11.12.
  @PUR-TRG-DEC-003
  Scenario: The watching ends in the frame the last cop is dropped
    Given cop 7 is the only cop on the racer's seen list
    And cop 7's last sighting is 1.05 s old
    When a host frame runs
    Then the racer's seen list is empty
    And the host deletes the racer's watching object in that frame
    And no pursuit is created

  # Evidence [TRACED]: watching update 0x144636fa0 removes an entry by putting the list's last
  #   entry in its place (swap-with-last, 0x14463704a-0x144637084), which then is tested in that
  #   place. Trigger trace; spec note 11.12, 11.13.
  @PUR-TRG-DEC-004
  Scenario: The last cop on the list takes the place of a cop that is dropped
    Given the racer's seen list is cop A, then cop B, then cop C
    And cop A's last sighting is 1.05 s old
    And cops B and C were each sighted 0.2 s ago
    When a host frame runs
    Then the racer's seen list is cop C, then cop B

  # Evidence [TRACED, OBSERVED]: TRACED - PUR-TRG-DEC-001, PUR-TRG-DEC-004 and PUR-TRG-SEE-003.
  #   OBSERVED - E1026 ep3: cop 1214 reports at 442.170 and next at 443.515 (1.345 s apart), cop
  #   1115 reports from 442.514 about every 0.87 s; the pursuit created at 447.294 (row 23014)
  #   names 1115 although 1214 reported last (447.052, row 23003). Trigger trace; spec note 11.7,
  #   11.12.
  @PUR-TRG-DEC-005
  Scenario: A cop that was dropped and reports again goes behind the cops still seeing
    Given cop 1214 was sighted at 442.170 s and cop 1115 at 442.514 s, so the seen list is 1214, then 1115
    And cop 1115 is sighted again at 443.388 s
    And cop 1214 is not sighted again until 443.515 s
    When the sighting of the racer by cop 1214 arrives at 443.515 s
    Then the racer's seen list is cop 1115, then cop 1214

  # Evidence [TRACED, INFERRED]: TRACED - watching update 0x14463701f-0x14463709e: one
  #   swap-with-last pass removes both the entries whose cop was deleted (null handle,
  #   0x144637022-0x14463702b) and the decayed ones; until that pass a deleted cop's entry keeps
  #   its place. INFERRED - when the handle turns null (taken to be when the host removes the
  #   cop). Spec note 11.13, 11.14.
  @PUR-TRG-DEC-006
  Scenario: Deleted and timed-out cops leave the seen list in one pass
    Given the racer's seen list is cop A, then cop B, then cop C, then cop D
    And cop A's last sighting is 1.05 s old
    And the host removed cop B from the world since the last host frame
    And cops C and D were each sighted 0.4 s ago or less
    When a host frame runs
    Then the racer's seen list is cop D, then cop C

  # Evidence [TRACED]: watching update 0x144636fa0 deletes the illegalactivityplb only when no
  #   pursuit owns the racer's record (rec+0x68 null). Trigger trace; spec note 11.12.
  @PUR-TRG-DEC-007
  Scenario: The watching object stays while the racer is pursued
    Given the racer is in a pursuit
    And the racer's seen list is empty
    When the host runs its frames for 30.0 s
    Then the racer's watching object still exists

  # Evidence [TRACED, OBSERVED]: TRACED - PUR-TRG-SEE-001 on a list emptied by PUR-TRG-DEC-003.
  #   OBSERVED - E1026: the object created at 436.693 is deleted at 442.093; the sighting at
  #   442.170 is followed by a new object at 442.294. Spec note 11.9, 11.30.
  @PUR-TRG-DEC-008
  Scenario: A sighting after the watching ended starts a new watching
    Given the racer's watching object was deleted because its seen list emptied
    When a sighting of the racer by cop 7 arrives
    Then cop 7 is the only cop on the racer's seen list
    And the host creates a new watching object for the racer

  # ----------------------------------------------------------------------------------------------
  # Offences while watched: what is remembered
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: onActionDetected 0x144630170, the path of a racer not in a pursuit: the cop
  #   is the first entry of the seen list (0x14462e020); with the list empty the offence skips the
  #   limiter, the remembering and tryStart. Trigger trace; spec note 11.12, 11.14.
  @PUR-TRG-MEM-001
  Scenario: An offence nobody watches is ignored
    Given the racer's seen list is empty
    When the racer commits a Speeding offence
    Then no pursuit is created
    And the offence is not remembered
    And the offence does not count against the racer's fine limits

  # Evidence [TRACED, INFERRED]: TRACED - onActionDetected 0x14463027a-0x14463028b: a first entry
  #   whose cop handle is null jumps past the limiter, the remembering and tryStart. INFERRED -
  #   when the handle turns null (as PUR-TRG-DEC-006). Spec note 11.14.
  @PUR-TRG-MEM-002
  Scenario: An offence is ignored while the first cop on the list has been deleted
    Given the racer's seen list is cop 9, then cop 8
    And the host removed cop 9 from the world since the last host frame
    When the racer commits a Speeding offence before the next host frame
    Then no pursuit is created
    And the offence is not remembered
    And the offence does not count against the racer's fine limits

  # Evidence [TRACED]: onActionDetected 0x144630170: an offence that passes the racer's limiter
  #   (0x14462ca20 at 0x1446302a6-0x1446302b0) is stored as {action, value, time} in the racer's
  #   remembered list (rec+0x48) before tryStart is called. Trigger trace; spec note 11.12.
  @PUR-TRG-MEM-003
  Scenario: An offence committed while watched is remembered
    Given cop 9 is on the racer's seen list
    When the racer commits a VehicleCollision offence that its fine limit allows
    Then the offence is remembered with its amount and the host time

  # Evidence [TRACED]: watching update 0x144636fa0: a remembered offence older than FineRememberTime
  #   3.0 is dropped (strict, the loop from 0x144637175). Trigger trace; spec note 11.13.
  @PUR-TRG-MEM-004
  Scenario: A remembered offence is forgotten after more than 3.0 s
    Given the racer has a remembered VehicleCollision offence that is 3.05 s old
    When a host frame runs
    Then the VehicleCollision offence is no longer remembered

  # Evidence [TRACED]: as PUR-TRG-MEM-004: the comparison is strict, so an age of exactly 3.0 s
  #   keeps the offence. Spec note 11.13.
  @PUR-TRG-MEM-005
  Scenario: An offence exactly 3.0 s old is still remembered
    Given the racer has a remembered VehicleCollision offence that is exactly 3.0 s old
    When a host frame runs
    Then the VehicleCollision offence is still remembered

  # Evidence [TRACED]: watching update 0x144636fa0 deletes only the illegalactivityplb
  #   (0x1446370ac-0x1446370dc) and leaves the remembered list; entries go only by
  #   FineRememberTime. Spec note 11.13.
  @PUR-TRG-MEM-006
  Scenario: The end of the watching keeps the remembered offences
    Given the racer committed a VehicleCollision offence while watched, 0.95 s ago
    When the racer's watching object is deleted because its seen list emptied
    Then the VehicleCollision offence is still remembered

  # Evidence [TRACED, OBSERVED]: TRACED - onActionDetected 0x144630170 runs the racer's limiter
  #   0x14462ca20 before the remembering and before tryStart; a refused offence reaches neither.
  #   OBSERVED - E1026 ep3: the Racing polls from 437.693 to 446.794 start no pursuit after the
  #   poll at 437.193 passed the 10 s limit. Racing trace; spec note 11.12, 11.30. The limits
  #   themselves belong to the feature "Fine amounts and the running total".
  @PUR-TRG-MEM-007
  Scenario: An offence the fine limit refuses is not remembered and starts nothing
    Given cop 9 is on the racer's seen list
    And the racer's fine limit refuses a Racing offence now
    When the racer commits a Racing offence
    Then no pursuit is created
    And the offence is not remembered

  # Evidence [TRACED]: the remembered list is cleaned like the seen list, by swap-with-last
  #   (0x14463719d), so a forgotten offence's place is taken by the last one. Spec note 11.13.
  @PUR-TRG-MEM-008
  Scenario: The last remembered offence takes the place of one that is forgotten
    Given the racer's remembered offences are VehicleCollision, then ObjectSmash, then ObeyingSpeedLimit
    And the VehicleCollision offence is 3.05 s old and the others are less than 3.0 s old
    When a host frame runs
    Then the racer's remembered offences are ObeyingSpeedLimit, then ObjectSmash

  # ----------------------------------------------------------------------------------------------
  # The trigger: a watched racer's offence starts the pursuit
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - onActionDetected 0x144630170 calls tryStart 0x144636b30
  #   (at 0x144630351) for a passed offence, and tryStart starts a pursuit when the action's fine
  #   descriptor is an IsPursuitTrigger; EBX copslogic #11 FineDescriptors mark CopSmash (4),
  #   Speeding (9), ExcessiveSpeeding (10), Racing (16) and Hooning (17). OBSERVED - creations on
  #   Speeding (drag ep1, drag ep3 row 59270, E1026 ep4, MRO ep3), ExcessiveSpeeding (drag ep2 row
  #   41422), Racing (E1026 ep3 row 23014, Manu ep7, MRO ep2) and CopSmash (drag ep4 row 74601);
  #   the spec note records no official creation on Hooning. Trigger trace, racing trace; spec note
  #   1.1, 1.5, 11.12.
  @PUR-TRG-TRG-001
  Scenario Outline: A <offence> offence by a watched racer starts a pursuit
    Given cop 9 is the first cop on the racer's seen list
    And cop 9 is not tailing another racer
    When the racer commits a <offence> offence that its fine limit allows
    Then a pursuit of the racer is created

    Examples:
      | offence           |
      | CopSmash          |
      | Speeding          |
      | ExcessiveSpeeding |
      | Racing            |
      | Hooning           |

  # Evidence [TRACED]: as PUR-TRG-TRG-001: tryStart starts nothing for an action whose descriptor
  #   is not an IsPursuitTrigger; the offence stays remembered (PUR-TRG-MEM-003). EBX copslogic #11:
  #   the six offences below are not marked. The event map of spec note 11.15 lists them as the
  #   watching object's other offences. Spec note 1.5, 11.12.
  @PUR-TRG-TRG-002
  Scenario Outline: A <offence> offence by a watched racer starts no pursuit
    Given cop 9 is the first cop on the racer's seen list
    When the racer commits a <offence> offence that its fine limit allows
    Then no pursuit is created
    And the offence is remembered

    Examples:
      | offence           |
      | CopGrind          |
      | VehicleCollision  |
      | VehicleNearMiss   |
      | ObeyingSpeedLimit |
      | WrongWayDriving   |
      | ObjectSmash       |

  # Evidence [TRACED, OBSERVED]: TRACED - the cop tryStart gets is the first entry of the seen list
  #   (0x14462e020). OBSERVED - the named cop is the first cop of the list rebuilt from the client's
  #   reports in 31 of 34 official starts (the three others are put down to sightings the client
  #   did not report or to a lost creation, both inferred); E1026 ep3 names 1115, not the last
  #   reporter 1214. Trigger trace; spec note 11.7, 11.12.
  @PUR-TRG-TRG-003
  Scenario: The pursuit names the first cop on the seen list, not the last to report
    Given the racer's seen list is cop 1115, then cop 1214
    And cop 1214 reported last
    When the racer commits a triggering offence that its fine limit allows
    Then the pursuit names cop 1115 as its cop

  # Evidence [OBSERVED]: the creation's list of chasing cops (the mode's field 50, CopMap) holds
  #   the named cop and the pursued racer and nobody else, and its visibility map (field 53,
  #   TargetVisibility) holds that cop: drag ep2 row 41422 (2257 and 401), E1026 ep3 row 23014 (362
  #   and 1115, although 1214 was on the seen list), drag ep4 (401 and 4046), and the other six
  #   fixture creations. The order of the two is not specified: the pursued comes first in 7 of
  #   the 9 fixtures. Spec note 1.1, 11.7.
  @PUR-TRG-TRG-004
  Scenario: Only the first cop of the seen list is in the new pursuit
    Given the racer 362's seen list is cop 1115, then cop 1214
    When the racer commits a triggering offence that its fine limit allows
    Then the list of chasing cops sent with the creation (CopMap) holds cop 1115 and racer 362 and nobody else
    And the visibility map sent with the creation holds cop 1115 and not cop 1214

  # Evidence [TRACED]: tryStart is called from inside onActionDetected (0x144630351), and
  #   onActionDetected from the offence's event handler (0x14462d1d6), so the pursuit is created
  #   while the offence is handled, not at a later update. Trigger trace; spec note 11.12, 11.15.
  #   The wait from an offence to its capture row is not a host delay (see the head of this file).
  @PUR-TRG-TRG-005
  Scenario: The pursuit is created in the host frame that handles its triggering offence
    Given cop 9 is the first cop on the racer's seen list
    When a host frame handles a triggering offence of the racer that its fine limit allows
    Then the pursuit is created in that host frame

  # Evidence [TRACED]: onPursuitCreated 0x144634d70 walks the remembered list in list order
  #   (0x144634e10-0x144634e62), charges each entry to the new pursuit and clears the list; the
  #   triggering offence was remembered before tryStart, so it is one of them. Spec note 11.12,
  #   11.13. The amounts belong to the feature "Fine amounts and the running total".
  @PUR-TRG-TRG-006
  Scenario: The new pursuit is charged every remembered offence, in the order of the list
    Given cop 9 is the first cop on the racer's seen list
    And the racer's remembered offences are ObeyingSpeedLimit, then VehicleCollision
    When the racer commits a Speeding offence that its fine limit allows
    Then the new pursuit is charged ObeyingSpeedLimit, then VehicleCollision, then Speeding
    And the racer has no remembered offence left

  # Evidence [OBSERVED]: the creation's fine snapshot holds one triggering offence in every decoded
  #   creation: Speeding (9, 50), ExcessiveSpeeding (10; 95, 115, 155 or 195) or Racing (16), and
  #   CopSmash (4, 150) in drag ep4; the other offences of the watching travel in the same snapshot
  #   (drag ep4 row 74601: CopSmash 150, VehicleCollision 75, ObeyingSpeedLimit 50), and no official
  #   creation row carries a separate fine call (the earliest comes 0.197 s later). Spec note 1.1,
  #   11.21, 11.24 (decision 3).
  @PUR-TRG-TRG-007
  Scenario: The triggering offence and the remembered offences are sent with the creation
    Given cop 4046 is the first cop on the racer's seen list
    And the racer has a remembered ObeyingSpeedLimit offence
    When the racer commits a CopSmash offence that its fine limit allows
    Then the fines sent with the pursuit's creation hold a CopSmash entry and an ObeyingSpeedLimit entry
    And no separate fine message for either offence is sent

  # Evidence [TRACED, OBSERVED]: TRACED - tryStart creates the pursuit on the racer's existing
  #   record; the illegalactivityplb was created by the first sighting (PUR-TRG-SEE-001) and no
  #   path creates a second. OBSERVED - the illegalactivityplb comes about 0.3 s before the mode
  #   (drag 823.384 and 823.681; MRO 2461.769 and 2462.069) and the creation row creates the mode
  #   and three other helper objects, no second illegalactivityplb (drag ep2 row 41422). Spec note
  #   1.1, 11.12.
  @PUR-TRG-TRG-008
  Scenario: The pursuit takes over the racer's watching object
    Given the racer is watched and has its watching object
    When the racer commits a triggering offence that its fine limit allows
    Then the racer's watching object becomes the pursuit's
    And no second watching object is created

  # Evidence [TRACED, OBSERVED, INFERRED]: each racer has its own traced record (seen list, remembered offences, pursuit
  #   handle); the sighting callback and onActionDetected ask "is this racer in a pursuit"
  #   (0x14462f580) for the racer they were given (spec note 11.12, 11.43). In drag ep2,
  #   other PursuitInfo objects appear while this racer remains in pursuit (see PUR-INT-OTH-001;
  #   spec note 1.6, 11.49 item 2). Their assignment to other racers is inferred.
  @PUR-TRG-TRG-009
  Scenario: A second racer is watched and pursued while another racer's pursuit lives
    Given racer A is in a pursuit
    And racer B is not in a pursuit and cop 7 is the first cop on racer B's seen list
    And cop 7 is not tailing another racer
    When racer B commits a triggering offence that its fine limit allows
    Then a pursuit of racer B is created
    And racer A's pursuit continues without a new outcome from racer B's trigger

  # Evidence [TRACED, OBSERVED]: TRACED - a new pursuit sends the PursuitManager's method 9 through
  #   0x144629ea0 with the racer, the cop and the action; the action is the last remembered offence
  #   that is a triggering offence (found by the replay 0x144634d70), which is the offence that
  #   started the pursuit. OBSERVED - E1026 row 8760 (175.890, the creation at 175.690: reason 10
  #   ExcessiveSpeeding), row 15347 (299.991: reason 10) and row 23028 (447.495, the creation at
  #   447.294: cop 1115, reason 16 Racing); 34 such starts are decoded. Trigger trace; spec note
  #   11.12. When the call is sent after the creation is not specified (0.2 s later in two of these
  #   rows, 0.9 s in the third).
  @PUR-TRG-TRG-010
  Scenario: The host announces the pursuit with its racer, its cop and the offence that started it
    Given the racer 362's seen list is cop 1115, then cop 1214
    When the racer commits a Racing offence that its fine limit allows
    Then the host tells the client that a pursuit of racer 362 by cop 1115 started (pursuit-start call, method 9)
    And the reason given in that call is Racing

  # ----------------------------------------------------------------------------------------------
  # Triggers that start nothing
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: onActionDetected 0x144630170, the path of a racer in a pursuit
  #   (0x14463020c-0x144630248): the limiter, then the pursuit's own fine; tryStart is not on this
  #   path. Trigger trace; spec note 11.12, 11.13.
  @PUR-TRG-REF-001
  Scenario: An offence of a pursued racer starts no second pursuit
    Given the racer is in a pursuit
    When the racer commits a CopSmash offence that its fine limit allows
    Then no second pursuit of the racer is created
    And the offence is charged to the racer's pursuit

  # Evidence [TRACED, OBSERVED]: TRACED - startPursuit 0x1446357d0 runs a facing check when the cop
  #   is in the CopDispatchManager's participant set at pm+0x318 (link 0x546d019b; 0x14462f4d0),
  #   whose only traced writer (dispatch update 0x144616330) keeps it equal to the cops tailing a
  #   racing rival (dispatch state 1): the cop must satisfy dot(racer position - cop position, cop
  #   forward) > the constant at 0x141f5a0c0 (1e-6), else startPursuit returns with no pursuit
  #   (0x144635997-0x1446359c3). OBSERVED - E1026 ep3: cop 1115, tailing since 432.579, is 65.9 m
  #   from the racer with the racer behind it (dot -63.1) at the Racing poll of 437.193, and no
  #   pursuit starts; it faces the racer (dot +67.4) at 447.294, where the pursuit is created.
  #   Racing trace, dispatch trace; spec note 11.19, 11.30, 11.43.
  @PUR-TRG-REF-002
  Scenario Outline: A cop tailing another racer starts a pursuit only when the offender is ahead of it
    Given cop 9 is the first cop on the racer's seen list
    And cop 9 is tailing another racer
    And cop 9 is at (0, 0, 0) m and faces along +Z
    And the racer is at <racer position> m
    When the racer commits a Speeding offence that its fine limit allows
    Then <result>

    Examples:
      | racer position | result                           |
      | (0, 0, 10)     | a pursuit of the racer is created |
      | (0, 0, -10)    | no pursuit is created             |
      | (10, 0, 0)     | no pursuit is created             |

  # Evidence [TRACED]: startPursuit skips the facing check for action 4 CopSmash and action 6
  #   CopTakedown (lea eax,[r12-4]; test eax,~2 at 0x14463594e). Racing trace; spec note 11.19.
  #   CopTakedown is not a triggering offence, so only CopSmash is specified.
  @PUR-TRG-REF-003
  Scenario: Ramming a tailing cop starts a pursuit whichever way the cop faces
    Given cop 9 is the first cop on the racer's seen list
    And cop 9 is tailing another racer
    And the racer is behind cop 9
    When the racer commits a CopSmash offence that its fine limit allows
    Then a pursuit of the racer is created

  # Evidence [TRACED, OBSERVED]: TRACED - the facing check runs only for a cop in the tailing set
  #   (PUR-TRG-REF-002). OBSERVED - six official creations on Speeding or ExcessiveSpeeding have the
  #   named cop driving away from the racer (Manu ep1 cop 24 dot -66.0, ep3 cop 62 -58.8, ep4 cop 19
  #   -69.0, ep5 cop 15 -16.8, ep8 cop 4251 -26.7; MRO ep1 cop 1903 -16.0); none of the six was
  #   tailing a racer. Racing trace, dispatch trace.
  @PUR-TRG-REF-004
  Scenario: A cop that is not tailing a racer starts a pursuit even with the offender behind it
    Given cop 24 is the first cop on the racer's seen list
    And cop 24 is not tailing another racer
    And the racer is behind cop 24
    When the racer commits a Speeding offence that its fine limit allows
    Then a pursuit of the racer is created

  # Evidence [TRACED, OBSERVED]: TRACED - the limiter stores its time on a pass (0x14462cac5) inside
  #   onActionDetected, before tryStart (0x144630351), so a trigger the facing check refuses has
  #   still used its limit time; Racing's limit is 10.0 s, passed at 10.0 s or more (0x14462cab9).
  #   OBSERVED - E1026 ep3: the Racing poll at 437.193 passes the limit and is refused by facing;
  #   the polls every 0.5 s from 437.693 to 446.794 start nothing although the cop faces the racer
  #   from 440.193; the poll at 447.294 (10.101 s after 437.193) creates the pursuit. Racing trace;
  #   spec note 11.30.
  @PUR-TRG-REF-005
  Scenario: A trigger refused for the cop's facing still uses up its fine limit time
    Given a Racing offence may be charged once in 10.0 s (its fine limit)
    And cop 1115 is the first cop on the racer's seen list and is tailing another racer
    And the racer committed a Racing offence at 437.193 s that its fine limit allowed, with the racer behind cop 1115
    And no pursuit was created
    And from 440.193 s on the racer is ahead of cop 1115
    When the racer commits a Racing offence at 446.794 s and again at 447.294 s
    Then no pursuit is created at 446.794 s
    And a pursuit of the racer is created at 447.294 s

  # Evidence [TRACED]: the offence is put on the remembered list inside onActionDetected before
  #   tryStart is called, and startPursuit's refusal removes nothing. Racing trace (limiter and
  #   remembering before tryStart); spec note 11.19 ("the limiter slot and remembered fines kept
  #   on a refusal").
  @PUR-TRG-REF-006
  Scenario: A trigger refused for the cop's facing stays remembered
    Given cop 9 is the first cop on the racer's seen list and is tailing another racer
    And the racer is behind cop 9
    When the racer commits a Speeding offence that its fine limit allows
    Then no pursuit is created
    And the Speeding offence is remembered

  # Evidence [TRACED]: onActionDetected 0x144630170, the path of a racer not in a pursuit: when
  #   tryStart starts nothing and the action's fine descriptor is not marked NoSirenBlip (desc+0x12),
  #   the first cop blips its siren (its virtual call +0x108, 0x1447329f0). tryStart starts nothing
  #   for an action that is not an IsPursuitTrigger. EBX copslogic #11: NoSirenBlip is set on
  #   ObeyingSpeedLimit (11) only. Trigger trace. No capture row of a blip is cited in the records.
  @PUR-TRG-SIR-001
  Scenario Outline: The first cop blips its siren at a <offence> offence that starts no pursuit
    Given cop 9 is the first cop on the racer's seen list
    When the racer commits a <offence> offence that its fine limit allows
    Then no pursuit is created
    And cop 9 blips its siren once

    Examples:
      | offence          |
      | CopGrind         |
      | VehicleCollision |
      | VehicleNearMiss  |
      | WrongWayDriving  |
      | ObjectSmash      |

  # Evidence [TRACED]: as PUR-TRG-SIR-001: the blip is skipped for an action marked NoSirenBlip;
  #   EBX copslogic #11 marks ObeyingSpeedLimit (11). Trigger trace.
  @PUR-TRG-SIR-002
  Scenario: No siren blip for obeying the speed limit
    Given cop 9 is the first cop on the racer's seen list
    When the racer commits an ObeyingSpeedLimit offence that its fine limit allows
    Then no pursuit is created
    And cop 9 does not blip its siren

  # ----------------------------------------------------------------------------------------------
  # After a pursuit
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: 19 illegalactivityplb objects alive at a pursuit's end are deleted in
  #   exactly the frame the pursuit leaves the host's list of pursuits (row difference 0.000 s;
  #   E1026 row 30221, Manu row 40414). Trigger trace (fit of the object's deletions).
  @PUR-TRG-END-001
  Scenario: The watching object goes when the pursuit is removed
    Given the racer is in a pursuit
    When the host removes the pursuit from its list of pursuits
    Then the host deletes the racer's watching object in the same frame

  # Evidence [OBSERVED, TRACED]: OBSERVED - no waiting time after a pursuit: Manu ep4 to ep5 has a
  #   new series of sightings 0.76 s after the pursuit's end (trigger trace), and E1026 has a new
  #   object at 583.994, 0.1 s after the surrendered pursuit was deleted (deleted again at 590.095
  #   with no pursuit; spec note 11.9). TRACED - once the racer is no longer in a pursuit the
  #   sighting callback takes the seen-list path again (PUR-TRG-SEE-001).
  @PUR-TRG-END-002
  Scenario: A sighting after a pursuit ends starts a new watching period
    Given the racer's pursuit was removed 0.76 s ago and its watching object was deleted
    And the racer's seen list is empty
    When a sighting of the racer by cop 11 arrives
    Then cop 11 is the only cop on the racer's seen list
    And the host creates a new watching object for the racer
    And no pursuit is created

# Not specified here, for want of exact evidence (spec note 11.9, 11.12, 11.21; trigger, racing and
# dispatch traces):
#   - a pursuit with no sighting from the client: E1026 ep2's object at 298.892 (row 15282) and its
#     pursuit at 299.093 follow no client sighting, E1026 ep1 names cop 26 where the client's reports
#     give cop 9, and one more object in the long capture has no report. Put down to the host's own
#     cop vision calling the same sighting path for cops the client does not drive; that caller is
#     not traced, so no rule;
#   - the racers a trigger never starts a pursuit for: tryStart refuses a racer in a participant
#     set published on the escape game mode's channel (0x144636b74-0x144636b91); who is put in that
#     set is not traced. Three official objects in a race intro or after a finish see no pursuit;
#   - a second refusal in startPursuit: a cop on another list (pm+0x320..0x328, 0x1446359d6) also
#     refuses; what that list holds is not traced;
#   - the facing comparison at exactly 1e-6, and which point of the two cars is measured;
#   - the order in which the host handles two offences that arrive together (drag ep4: the
#     VehicleCollision that came with the triggering CopSmash is in the creation's fines);
#   - sightings that name a participant who is not a human racer (E1026: ten reports name AI racers
#     108 and 127): no host answer follows in the captures; whether such a racer can be watched or
#     pursued is not traced;
#   - the order of the cop and the racer in the creation's list of chasing cops (pursued first in 7
#     of 9 fixtures);
#   - the client's other cop reports that no official host row answers;
#   - how a siren blip reaches the client, and whether a trigger refused for the cop's facing
#     (PUR-TRG-REF-002) blips: the trace says "when tryStart starts nothing", and whether a facing
#     refusal counts as that is not recorded;
#   - the "cop hits" the host remembers for CopSmash and CopGrind (CopHitRememberTime) and what
#     they are used for;
#   - when the pursuit-start call (method 9) is sent after the creation;
#   - from which moment of a pursuit's ending the racer no longer counts as pursued for sightings and
#     offences (the fit above ties it to the pursuit leaving the host's list; the test itself,
#     0x14462f580, is traced, what clears it is not);
#   - when each offence is raised (speeds, times, the Racing poll and its first poll) and how often it
#     may be charged: the features "Offences the police fine" and "Fine amounts and the running total";
#   - whether the new pursuit is live at once or first offers the pull-over: the feature "Pull-over
#     prompt and the chase going live";
#   - the pursuit's creation as the client receives it (objects, fields, their order): the feature
#     "The pursuit as the game receives it".
