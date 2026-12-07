# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   client addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names
#   (drag ep2/ep3/ep4, E1026 ep3, Manu, MRO ep2/ep3, TT020 ep4/ep5/ep6); times are seconds from
#   the pursuit's creation unless a capture clock is given; rows are capture row numbers.
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the note, not the disassembly.
# Official row times are the client capture's times. They come 0.03 to 0.33 s after the host's
# decision (spec note 11.42), so a row time is evidence for a host time, never the host time itself.

Feature: Police pursuit - sight, escape and cooldown
  While a racer is pursued, the host keeps a "hidden time". It stays full while the police can
  still find the racer and runs down while they cannot. When it reaches zero the pursuit goes
  into cooldown: the police search, and the racer escapes when the cooldown timer runs out,
  unless a cop spots the racer again first (a re-spot), which puts the pursuit back into the chase.

  Background:
    Given a pursuit of one racer
    And these installed values: hidden time 4.0 s (TimeHiddenUntilCooldown), allowed time 5.0 s (TimeBeforeCooldownAllowed), cop distance threshold 250 m (CooldownDistThreshold), roadblock radius 40 m (CooldownVisibleRadiusToRoadblocks), crash time 0.75 s (CrashDetectTime)
    And "the host frame" is one run of the game mode's update with its frame time dt
    And "a blocking roadblock" is a roadblock in state 2 or 3 whose type is neither Smashable (type 1) nor Spikestrip (type 5)
    And "the CopMap" is the participant list shown to the client during the chase, including the racer and its chasing cops
    And the search for the nearest chasing cop excludes the racer
    And "the visibility map" is the TargetVisibility entity's map of cops, each added (state 0), lost (state 1) or seeing (state 2)

  # ----------------------------------------------------------------------------------------------
  # The hidden time and the allowed time (escape state update)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the escape state's constructor 0x14465fd3d sets the hidden time (+0x348) to
  #   4.0 and the allowed time (+0x34c) to 5.0; EBX escapegamemodestateprefab #20
  #   TimeHiddenUntilCooldown 4.0, TimeBeforeCooldownAllowed 5.0. Spec note 11.42.
  @PUR-ESC-001
  Scenario: A new pursuit starts with a full hidden time and a full allowed time
    When a pursuit is created
    Then its hidden time is 4.0 s
    And its allowed time is 5.0 s

  # Evidence [TRACED, INFERRED]: TRACED - the game mode's update 0x14466af70 calls the escape update
  #   0x14466c3e0 once per run with the UpdateInfo's first float as dt (movss xmm1,[r12] at
  #   0x14466afdb), from the moment the racer entered the escape state (+0x338, set at 0x144667694,
  #   at creation). INFERRED - that this update runs on the host's 1/30 s update walks with
  #   dt = 1/30 s (the update pass and its dt are not traced). Spec note 11.42, 11.53 items 1-2.
  @PUR-ESC-002
  Scenario: The hidden time is updated once per host frame
    Given the last cop lost the racer at +6.104 s and the allowed time has run out
    When the host runs its frames of 1/30 s
    Then the hidden time falls by 1/30 s in each frame
    And no change is made to the hidden time between frames

  # Evidence [TRACED]: escape update 0x14466c3e0 step 1 (0x14466c57a): while the allowed time is
  #   above 0 it falls by dt and the hidden time is put back to 4.0. Spec note 11.42.
  @PUR-ESC-003
  Scenario: While the allowed time is above zero the hidden time stays full
    Given the allowed time is above 0 s
    And no cop sees the racer
    When a host frame of dt runs
    Then the allowed time falls by dt
    And the hidden time is 4.0 s

  # Evidence [TRACED, OBSERVED]: TRACED - escape update step 2: the hidden time is put back to 4.0 when the
  #   visibility entity's +0x214 is within 40 m; +0x214 is written at 0x144637724 from the
  #   RoadblockManager's 0x14474b800, the distance from the racer to the nearest roadblock entry in
  #   state 2 or 3 whose type is not Smashable (1) or Spikestrip (5). Spec note 11.42. The
  #   comparison at exactly 40.0 m is not recorded in the spec note.
  #   State 2 is set when the entry is deployed, state 3 by the collision handler 0x144750ce0;
  #   OBSERVED - no capture shows state 3 (spec note 11.38).
  @PUR-ESC-004
  Scenario: A blocking roadblock within 40 m keeps the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a blocking roadblock is 30.0 m from the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: as PUR-ESC-004 (the 40 m test); FLT_MAX is used when no roadblock qualifies.
  @PUR-ESC-005
  Scenario: A blocking roadblock farther than 40 m does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And the nearest blocking roadblock is 40.5 m from the racer
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: 0x14474b800 skips entries of type Smashable (1) and Spikestrip (5)
  #   (dec eax; test eax, 0xfffffffb). Spec note 11.42.
  @PUR-ESC-006
  Scenario Outline: A <type> roadblock within 40 m does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a <type> roadblock in state 2 is 30.0 m from the racer
    And no other roadblock is within 40 m
    When a host frame of dt runs
    Then the hidden time falls by dt

    Examples:
      | type                |
      | Smashable (type 1)  |
      | Spikestrip (type 5) |

  # Evidence [TRACED]: 0x14474b800 takes only entries in state 2 or 3. Spec note 11.42.
  @PUR-ESC-007
  Scenario: A roadblock in a state other than 2 or 3 does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a roadblock that is neither Smashable nor Spikestrip, in state 1, is 30.0 m from the racer
    And no other roadblock is within 40 m
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 3: the hidden time is put back to 4.0 when the
  #   visibility entity's +0x1c8 names a participant (the spotter, set by client method 4) that has
  #   not crashed. Spec note 11.42. OBSERVED: the only official method 4 calls are drag ep4's four
  #   (cop 33 at +425.604 and +426.004, each cleared 0.37 s and 0.07 s later) and two in E1026 mode 985.
  @PUR-ESC-008
  Scenario: A spotter that has not crashed keeps the hidden time full
    Given the allowed time has run out
    And no cop sees the racer and no chasing cop is within 250 m
    And the client named participant 33 as the spotter (method 4)
    And participant 33 has not crashed
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: escape update step 3 tests the spotter's crash flag. Spec note 11.42.
  @PUR-ESC-009
  Scenario: A crashed spotter does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer and no chasing cop is within 250 m
    And the client named participant 33 as the spotter (method 4)
    And participant 33 has crashed
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 4: 0x144663f10 finds the nearest participant of the
  #   escape state's list (+0x1d0, the CopMap) other than the racer that has not crashed (lambda
  #   0x14465dae0); the hidden time is put back to 4.0 when it is nearer than 250 m (250^2 > d^2)
  #   while one cop that has not crashed is in state 2 (visible list 0x14462e320). Spec note 11.42.
  @PUR-ESC-010
  Scenario: A chasing cop within 250 m keeps the hidden time full while a cop sees the racer
    Given the allowed time has run out
    And a cop on the CopMap that has not crashed is 249.0 m from the racer
    And one cop that has not crashed is seeing the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the comparison is strict (250^2 > d^2), 0x14466c3e0 step 4. Spec note 11.42.
  @PUR-ESC-011
  Scenario: A cop at exactly 250 m is not near enough
    Given the allowed time has run out
    And the only cop on the CopMap is 250.0 m from the racer and is seeing the racer
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED, OBSERVED]: TRACED as PUR-ESC-010. OBSERVED: drag ep4's last cooldown at
  #   +1350.108 - cop 1947 reports seeing (method 2) at +1349.606 but is farther than 250 m, and
  #   the hidden time is not put back. Spec note 11.42.
  @PUR-ESC-012
  Scenario: A seeing cop farther than 250 m does not keep the hidden time full
    Given the allowed time has run out
    And the nearest cop on the CopMap is farther than 250 m from the racer
    And that cop reports seeing the racer (method 2)
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 4 needs a cop in state 2; a cop in state 1 (lost) is
  #   not one. Spec note 11.42.
  @PUR-ESC-013
  Scenario: A near cop that lost the racer does not keep the hidden time full
    Given the allowed time has run out
    And the only cop on the CopMap is 10.0 m from the racer
    And its last report is that it lost the racer (method 3)
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 4: a near cop also keeps the hidden time full while the
  #   visibility entity has no reported cop at all (0x14462ef20: no entry with a state other than 0).
  #   Spec note 11.42.
  @PUR-ESC-014
  Scenario: A near cop keeps the hidden time full while no cop has reported anything yet
    Given the allowed time has run out
    And a cop on the CopMap is 10.0 m from the racer
    And every cop on the visibility map is still in state 0 (added, no report)
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the nearest-cop search (lambda 0x14465dae0, flag argument 1) skips crashed
  #   cops, and the visible test needs a cop that has not crashed. Spec note 11.42.
  @PUR-ESC-015
  Scenario: A crashed cop does not keep the hidden time full
    Given the allowed time has run out
    And the only cop on the CopMap is 10.0 m from the racer and is seeing the racer
    And that cop has crashed
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 5: with none of the four conditions the hidden time
  #   falls by dt, not below 0. Spec note 11.42.
  @PUR-ESC-016
  Scenario: With no condition holding, the hidden time runs down and stops at zero
    Given the allowed time has run out
    And no blocking roadblock is within 40 m, no spotter is set and no chasing cop is within 250 m
    And the hidden time is 0.02 s
    When a host frame of 1/30 s runs
    Then the hidden time is 0 s

  # Evidence [INFERRED, OBSERVED]: OBSERVED - MRO ep3: the capture has no host row from +274.408
  #   to +275.409; the cop's last method 3 is at +274.853; the cooldown row is at +278.506, 0.35 s
  #   before "4.0 s after the last method 3". INFERRED - that the host ran no frame in that gap (a
  #   stall, deduced from the missing rows) and that its next frame's dt carried the whole 1.001 s:
  #   the explanation fitted to this one episode (spec note 11.42). The frame time is traced only as
  #   "the UpdateInfo's first float"; which pass runs the update and with what dt is not traced
  #   (spec note 11.53 item 2), and the note records catch-up rows 20 to 40 ms apart after the gap.
  #   If those are separate updates of 1/30 s each, this scenario is wrong and PUR-ESC-002 alone holds.
  @PUR-ESC-017
  Scenario: A frame after a host stall takes the whole stall off the hidden time
    Given the allowed time has run out and the hidden time is 4.0 s
    And the host ran no frame from +274.408 s to +275.409 s
    And the last seeing cop's "lost" report arrived at +274.853 s, and nothing else keeps the hidden time full
    When the host runs its next frame at +275.409 s, with a frame time of 1.001 s
    Then the hidden time is 2.999 s after that frame

  # Evidence [TRACED]: nothing but the escape update writes the hidden time (+0x348); a re-spot
  #   does not put it back, the next frame's update decides. Spec note 11.42.
  @PUR-ESC-018
  Scenario: A re-spot does not refill the hidden time
    Given the pursuit is in cooldown and its hidden time is 0 s
    And no blocking roadblock is within 40 m, no spotter is set and no chasing cop is within 250 m
    When the pursuit is re-spotted
    Then the hidden time is still 0 s
    And the cooldown starts again in the next host frame

  # Evidence [TRACED]: escape update step 4 has two separate tests: the nearest participant of the
  #   escape state's list that has not crashed is nearer than 250 m (0x144663f10), and one cop
  #   that has not crashed is in state 2 on the visibility map (0x14462e320). Nothing ties the two
  #   to the same cop. Spec note 11.42.
  @PUR-ESC-019
  Scenario: The near cop and the seeing cop may be two different cops
    Given the allowed time has run out
    And cop A on the CopMap has not crashed, is 100.0 m from the racer and last reported that it lost the racer
    And cop B has not crashed, is 300.0 m from the racer and is seeing the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the mode's update 0x14466af70 calls the escape update only while the racer
  #   is in the escape state (+0x338) and has a vehicle. Spec note 11.53 item 1.
  @PUR-ESC-020
  Scenario: The hidden time and the allowed time stand still while the racer has no vehicle
    Given the racer is in the escape state and has no vehicle
    And the allowed time is 3.0 s and the hidden time is 4.0 s
    When a host frame of dt runs
    Then the allowed time is still 3.0 s
    And the hidden time is still 4.0 s

  # Evidence [INFERRED]: from MRO ep3 - the cop is lost for 4.0 s (269.7 to 273.7 in the
  #   episode's times) and the official host starts no cooldown at the end of it; that fits only if the
  #   "sees" report that ends the gap is applied before the update of the frame it arrives in.
  #   The order is not traced. Spec note 11.42 (the 02-stage row of its results table).
  @PUR-ESC-021
  Scenario: A frame's reports are applied before the frame's update
    Given the allowed time has run out and the hidden time is 0.02 s
    And a cop on the CopMap that has not crashed is 10.0 m from the racer and last reported that it lost the racer
    When that cop's "sees" report arrives in the next host frame of 1/30 s
    Then the hidden time is 4.0 s after that frame
    And no cooldown starts

  # ----------------------------------------------------------------------------------------------
  # The visibility map (TargetVisibility entity) and the client's reports
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the host lists a cop with TargetVisibility method 0 at its join (drag ep4
  #   cop 4355, row 75591, together with GameModeRoot method 2 and RpcReferences method 0), and the
  #   creation cop with the mode (the mode's TargetVisibility field). Spec note 11.42, 11.47.
  @PUR-VIS-001
  Scenario: The host puts a cop on the visibility map when it joins the pursuit
    When a cop joins the pursuit
    Then the host tells the client, in the frame of the join, that the cop is added to the visibility map
    And the cop is on the visibility map as added, with no report yet (state 0)

  # Evidence [TRACED]: client RPC method 2 (handler 0x144634230) looks the named participant up in
  #   the map (+0x1e0) and sets its state to 2. Spec note 11.42.
  @PUR-VIS-002
  Scenario: A "sees" report sets a listed cop to seeing
    Given cop 1 is on the visibility map
    When the client reports that cop 1 sees the racer (TargetVisibility method 2)
    Then cop 1 is seeing (state 2)

  # Evidence [TRACED]: client RPC method 3 (handler 0x144630e30) sets a listed participant's state
  #   to 1. Spec note 11.42.
  @PUR-VIS-003
  Scenario: A "lost" report sets a listed cop to lost
    Given cop 7 is on the visibility map and seeing
    When the client reports that cop 7 lost the racer (TargetVisibility method 3)
    Then cop 7 is lost (state 1)

  # Evidence [TRACED]: methods 2 and 3 change a state only if the participant is in the map; a
  #   report on any other cop changes nothing. Spec note 11.42.
  @PUR-VIS-004
  Scenario: A report on a cop that is not on the visibility map changes nothing
    Given cop 77 is not on the visibility map
    When the client reports that cop 77 sees the racer (TargetVisibility method 2)
    Then no cop's state changes
    And cop 77 is still not on the map

  # Evidence [OBSERVED, TRACED]: OBSERVED - the host removes a cop with TargetVisibility method 1
  #   at a ChaseInterface drop (17 rows, spec note 11.31; list calls `1 m1`, `14 m0`, `0 m3`,
  #   `46 m1`, row 140708). TRACED - after that the cop is not in the map, so PUR-VIS-004 applies.
  @PUR-VIS-005
  Scenario: A cop the host dropped from the chase is taken off the visibility map
    Given cop 8 is on the visibility map and seeing
    When the host drops cop 8 from the chase
    Then the host tells the client that cop 8 is taken off the visibility map
    And cop 8 is not on the visibility map
    And a later "sees" report naming cop 8 changes nothing

  # Evidence [TRACED]: client RPC method 4 (handler 0x144634140) sets the entity's +0x1c8 to the
  #   named participant. Spec note 11.42.
  @PUR-VIS-006
  Scenario: The client names the spotter
    When the client names participant 33 as the spotter (TargetVisibility method 4)
    Then participant 33 is the spotter

  # Evidence [TRACED]: method 4 with the null reference clears +0x1c8 (0x1446341c3). Spec note 11.42.
  @PUR-VIS-009
  Scenario: The client clears the spotter
    Given participant 33 is the spotter
    When the client names nobody as the spotter (TargetVisibility method 4 with the null reference)
    Then there is no spotter

  # Evidence [TRACED]: the cooldown keeps the visibility map; the cooldown update reads its
  #   visible cops from it. Spec note 11.42.
  @PUR-VIS-007
  Scenario: The visibility map is kept through a cooldown
    Given cop 9 is on the visibility map
    When the cooldown starts
    Then cop 9 is still on the visibility map
    And its reports still change its state

  # Evidence [OBSERVED, TRACED]: OBSERVED - Manu row 40983: cop 671 joins 0.4 s into a cooldown
  #   (`0 m2`, `1 m0`, `46 m0`, then at once `1 m1`, `18 m0`, the CopMap empty again, entity 1 [3]);
  #   the re-spot 0.7 s later shows it (row 41024, CopMap [355, 671]). TRACED - the join path
  #   0x1446357d0 has no state test. Spec note 11.47.
  @PUR-VIS-008
  Scenario: A cop that joins during a cooldown is listed and joins the cooldown's list
    Given the pursuit is in cooldown
    When a cop joins the pursuit
    Then the cop is put on the visibility map
    And the cop is moved from the escape state's list to the cooldown state's list at once
    And the pursuit participant map (CopMap) is sent to the client empty again
    And no CopJoin fine is charged

  # ----------------------------------------------------------------------------------------------
  # The crash detector
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: CopCrashDetectorEntity update 0x1446161a0 adds the frame time to a cop's
  #   entry (+0x28) while the cop's up axis y is below cosf(2.7925268 rad) = cos 160 deg = -0.9397
  #   (constant 0x4032b8c3 at 0x1422b9fd8), and at CrashDetectTime (EBX copslogic #8, 0.75 s) calls
  #   0x144607ee0, which sets the crashed flag. Spec note 11.42. OBSERVED: no official cop is
  #   upside down for 0.75 s in the 21 pose files (longest: drag ep4 cop 8146, 0.10 s at +574.0).
  @PUR-CRASH-001
  Scenario: A cop upside down for 0.75 s is crashed
    Given a cop's up axis y is below -0.9397 (the cosine of 160 degrees)
    When that has been so in every host frame for 0.75 s
    Then the cop is marked crashed

  # Evidence [TRACED]: 0x1446161a0 resets the entry's time in any frame the up axis y is not below
  #   the threshold. Spec note 11.42.
  @PUR-CRASH-002
  Scenario: The crash time starts again when the cop is upright
    Given a cop has been upside down for 0.7 s
    When the cop's up axis y is at or above -0.9397 in one host frame
    Then the cop's crash time is 0 s
    And the cop is not marked crashed

  # Evidence [TRACED]: 0x144607ee0 sets the crashed flag and never clears it. Spec note 11.42.
  @PUR-CRASH-003
  Scenario: A crashed cop stays crashed
    Given a cop is marked crashed
    When the cop is upright again
    Then the cop is still marked crashed

  # Evidence [TRACED]: 0x144633f60 (the roadblock collision path) also sets the crashed flag. Its
  #   caller is not traced, so when it fires is unknown. Spec note 11.42, 11.38.
  @PUR-CRASH-004
  Scenario: A cop that hits a roadblock is marked crashed
    When the roadblock collision handler reports a cop
    Then the cop is marked crashed

  # ----------------------------------------------------------------------------------------------
  # The cooldown starts
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: after the escape update, a hidden time at or below 0 starts the cooldown in
  #   the same run of the mode's update (0x14466afe9 -> 0x14466b00f -> 0x14465d440), which moves
  #   the escape state's participants to the cooldown state. Spec note 11.42, 11.53 item 1.
  @PUR-COOL-001
  Scenario: The cooldown starts in the frame the hidden time reaches zero
    Given the racer is in the escape state with at least one cop on the CopMap
    When a host frame leaves the hidden time at 0 s
    Then the cooldown starts in that frame

  # Evidence [TRACED]: in the mode's update the cooldown start (0x14466b00f) comes before the test
  #   of the mode's state (+0x37c at 0x14466b014, where 4 is active), so it does not depend on the
  #   activation. Spec note 11.53 item 1. No official episode has a hidden time run out before the
  #   activation, so no capture row shows it either way.
  @PUR-COOL-002
  Scenario: The cooldown start does not wait for the activation
    Given the pursuit is spotted but not yet active
    When a host frame leaves the hidden time at 0 s
    Then the cooldown starts in that frame

  # Evidence [TRACED, OBSERVED]: TRACED - escape update steps 1 and 5: the allowed 5.0 s, during
  #   which the hidden time stays full, then the hidden 4.0 s. OBSERVED - nine official cooldowns
  #   have their first cooldown rows 8.999 to 9.099 s after the creation (E1026 mode 985; Manu modes
  #   1457, 1897 and 3973; MRO modes 2517 and 6892; long modes 1005, 2390 and 4775). They are
  #   pursuits whose racer was unseen from before the allowed time ran out, not pursuits no cop
  #   was near: Manu 3973's only report before the cooldown is a "lost" (method 3) 0.026 s after
  #   the creation, and its cooldown row is at +9.098. Spec note 11.2, 11.42.
  @PUR-COOL-003
  Scenario: A racer lost during the allowed time cools down when both timers have run down
    Given the only cop on the visibility map reported that it lost the racer 0.026 s after the creation
    And no cop reports seeing the racer after that
    And no blocking roadblock is within 40 m and no spotter is set
    When the host runs its frames from the creation
    Then the hidden time stays at 4.0 s while the 5.0 s allowed time runs down
    And once the allowed time has run out the hidden time falls by each frame's duration
    And the cooldown starts on the frame that leaves the hidden time at 0 s

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - escape update step 5 and PUR-COOL-001: once
  #   nothing keeps the hidden time full it runs 4.0 s and the cooldown starts. OBSERVED - the
  #   official cooldown rows after a last "lost" report (method 3): drag ep2 +46.482 -> +50.700 and
  #   +150.224 -> +154.399; E1026 ep3 +15.452 -> +19.599; TT020 ep5 +6.869 -> +10.998; TT020 ep6
  #   +6.104 -> +10.199; over the decoded episodes 24 cooldown rows come 4.04 to 4.39 s after the
  #   last method 3 (one 4.58). INFERRED - host frames of 1/30 s: TT020 ep6's report is read on
  #   walk 184 and the hidden time takes 121 walks in 32-bit floats, a host cooldown at +10.133
  #   against the row at +10.199. Spec note 1.9, 11.2, 11.42, 11.53.
  @PUR-COOL-004
  Scenario: The cooldown starts 4.0 s after the last seeing cop loses the racer
    Given the allowed time has run out and the hidden time is 4.0 s
    And the only seeing cop's "lost" report is read by a host frame
    And no cop reports seeing the racer after that, no blocking roadblock is within 40 m and no spotter is set
    When the host runs its frames of 1/30 s
    Then the cooldown starts 4.0 s after the frame that read the report
    And that is the 121st frame, counting the frame that read the report as the first

  # Evidence [OBSERVED]: E1026 ep3 (mode 2386): the cop is lost from +10.823 to +13.552 (2.7 s)
  #   with no cooldown; the cooldown row is at +19.599 after the last method 3 at +15.452.
  #   MRO ep2 (mode 2926, busted): hidden stretches of 0.9 s and 0.5 s, no cooldown.
  @PUR-COOL-005
  Scenario: Losing the racer for less than 4.0 s starts no cooldown
    Given a cop loses the racer and sees it again 2.7 s later
    When the host runs its frames over that gap
    Then no cooldown starts in the gap

  # Evidence [OBSERVED, TRACED]: OBSERVED - the cooldown transition: mode entity 1 events [47, 48, 50],
  #   pursuitstatsplb entity 1 [8], the CopMap empty, and per participant the list calls
  #   `1 m1` (leave the escape list) and `18 m0` (enter the cooldown list); drag ep2 rows 44062 and 44066,
  #   drag ep4 row 116853. TRACED - the walk 0x14465d440 (event 0xe9a0568e). Spec note 1.9, 11.46, 11.47.
  #   Section 11.53 item 5: the transition can reach the client across several updates.
  @PUR-COOL-008
  Scenario: The client receives the cooldown transition
    Given a pursuit of racer 401 chased by cop 2257
    When the cooldown starts
    Then the host tells the client that the pursuit's statistics entered the cooldown (event 8)
    And that the pursuit mode entered the cooldown (its events 47, 48 and 50)
    And that the pursuit participant map (CopMap) is now empty
    And that racer 401 and cop 2257 each left the escape list and entered the cooldown list
    And that the cooldown timer started

  # Evidence [OBSERVED, INFERRED]: OBSERVED - from the last cooldown row to the escape (code 3):
  #   10.0 s at heat 2 (E1026 184.692 -> 194.691, 466.893 -> 476.995; Manu 245.286 -> 255.284,
  #   293.984 -> 303.989, 792.785 -> 802.785; MRO 544.950 -> 554.949), 15.0 s at heat 3 (drag
  #   978.080 -> 993.081), 15.0 s at heat 4 (drag ep4 2815.202 -> 2830.203, spec note 3),
  #   20.0 to 20.1 s at heat 5 and 6 (MRO TT020 2950.080 -> 2970.082,
  #   2988.882 -> 3008.882, 3029.682 -> 3049.681; MRO 2740.575 -> 2760.676). "Heat" is the
  #   pursuit's heat as spec note 1.9 names it for those rows. INFERRED - the rule "5 + 5 x visual
  #   heat" read from EBX CooldownGameModeState.EvadeTime (curve (1, 10) -> (5, 30)); how the
  #   client evaluates the curve is not traced, and the note does not say how heat maps to visual
  #   heat (the rows fit visual heat 1 at heat 2, 2 at heat 3 and 4, and 3 at heat 5 and 6).
  #   No official cooldown length is recorded above heat 6.
  @PUR-COOL-009
  Scenario Outline: The cooldown lasts by the pursuit's heat
    Given the pursuit's heat is <heat>
    When the cooldown starts
    Then the cooldown timer is <seconds> s

    Examples:
      | heat | seconds |
      | 2    | 10.0    |
      | 3    | 15.0    |
      | 4    | 15.0    |
      | 5    | 20.0    |
      | 6    | 20.0    |

  # Evidence [TRACED, OBSERVED]: TRACED - the cooldown start disables the racer's fine tracker
  #   (0x14465d4a3). OBSERVED - three official offence calls that are not fined come in a cooldown
  #   or at the outcome: drag ep2 +172.921, drag ep4 +1362.534, E1026 ep3 +21.626. Spec note
  #   11.21, 11.24.
  @PUR-COOL-010
  Scenario: No fine is charged during a cooldown
    Given the pursuit is in cooldown
    When the racer commits an offence
    Then no fine is charged
    And the pursuit's fine total does not change

  # Evidence [TRACED]: the cooldown start 0x14465d440 moves the escape state's participants out;
  #   with none it does nothing. Spec note 11.42.
  @PUR-COOL-011
  Scenario: With nobody in the escape state the cooldown start does nothing
    Given the escape state's list has no participant
    When a host frame leaves the hidden time at 0 s
    Then nothing is sent to the client
    And no participant enters the cooldown list

  # Evidence [OBSERVED]: Manu mode 4920: the cop loses the racer at +2.089 and reports seeing it
  #   again at +8.958, 0.042 s before 9.0 s after creation; the official host starts no cooldown there
  #   (its first cooldown row is at +14.709). Spec note 11.2. The cop's distance is not known (no
  #   pose of it), so that it was within 250 m is INFERRED from PUR-ESC-010.
  @PUR-COOL-012
  Scenario: A cop that sees the racer again at 8.958 s prevents the early cooldown
    Given the only cop on the CopMap lost the racer 2.089 s after the creation
    And that cop is within 250 m of the racer and has not crashed
    When the cop reports seeing the racer 8.958 s after the creation
    Then no cooldown starts 9.0 s after the creation

  # ----------------------------------------------------------------------------------------------
  # The re-spot (cooldown state update)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, INFERRED]: TRACED - cooldown update 0x14466cfa0, per-cop pass 0x14466d640 ->
  #   0x14466d530, rule steps 1 and 2: k = clamp((v - LowSpeed) / (HighSpeed - LowSpeed)) for the
  #   racer's speed v; the near and far distances each go from their low-speed to their high-speed
  #   value by k. EBX TargetSpot: LowSpeed 10, HighSpeed 50, MinDist 30 / 40, MaxDist 120 / 200.
  #   Spec note 11.41. INFERRED - the unit of the speed: the note gives none; metres per second is
  #   assumed from the world's unit (metres).
  @PUR-SPOT-001
  Scenario Outline: The spotting distances grow with the racer's speed
    Given the pursuit is in cooldown
    And the racer's speed is <speed> m/s
    When the host works out the spotting distances
    Then the near distance is <near> m
    And the far distance is <far> m

    Examples:
      | speed | near | far   |
      | 0     | 30.0 | 120.0 |
      | 10    | 30.0 | 120.0 |
      | 30    | 35.0 | 160.0 |
      | 50    | 40.0 | 200.0 |
      | 80    | 40.0 | 200.0 |

  # Evidence [TRACED]: per-cop record 0x14466d640 -> 0x14466d530: a cop sees when it has not
  #   crashed (0x14466d6ad), its last report is method 2, and its distance d <= the far distance.
  #   Spec note 11.41, 11.42.
  @PUR-SPOT-002
  Scenario: A cop beyond the far distance does not see the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a cop that has not crashed last reported seeing the racer (method 2)
    And that cop is 121.0 m from the racer
    When a host frame of dt runs
    Then the cop's spotted time falls by dt, not below 0 s

  # Evidence [TRACED]: 0x14466d530 (rule step 5): the spotted time shrinks by dt in a frame the cop
  #   does not see the racer. Spec note 11.41.
  @PUR-SPOT-003
  Scenario: The spotted time shrinks while a cop does not see the racer
    Given the pursuit is in cooldown
    And a cop 10.0 m from the stopped racer has a spotted time of 0.3 s
    When the cop does not see the racer for 0.2 s
    Then the cop's spotted time is 0.1 s

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466d530 (rule step 5): the spotted time grows by dt
  #   in a frame the cop sees the racer. OBSERVED - drag ep2's re-spot at +52.202 comes before the
  #   second seeing stretch alone (from +51.985) reaches 0.5 s. Spec note 11.41.
  @PUR-SPOT-015
  Scenario: The spotted time grows while a cop sees the racer
    Given the pursuit is in cooldown
    And a cop 10.0 m from the stopped racer has a spotted time of 0.1 s
    When the cop sees the racer for 0.4 s
    Then the cop's spotted time is 0.5 s

  # Evidence [TRACED]: rule step 5: the spotted time is kept within 0 and MaxSpottedTime (3.0 s).
  #   Spec note 11.41.
  @PUR-SPOT-016
  Scenario: The spotted time does not fall below zero
    Given the pursuit is in cooldown
    And a cop has a spotted time of 0.1 s
    When the cop does not see the racer for 0.2 s
    Then the cop's spotted time is 0 s

  # Evidence [TRACED]: the cooldown update runs one record per cop (the per-cop pass 0x14466d640);
  #   each cop's spotted time is its own. Spec note 11.41.
  @PUR-SPOT-017
  Scenario: Spotted times are kept per cop and are not added together
    Given the pursuit is in cooldown and the racer is stopped
    And cops A and B are each 10.0 m from the racer and have not crashed
    When cop A sees the racer for 0.3 s and then cop B, alone, sees it for 0.3 s
    Then the pursuit has not been re-spotted

  # Evidence [TRACED]: 0x14466d530: closeness c = 1 - clamp((d - near) / (far - near), 0, 1);
  #   required time = 0.5 c + 3.0 (1 - c) (MinSpottedTime 0.5, MaxSpottedTime 3.0); the cop has
  #   spotted once spotted time / required time >= 1, which re-spots the pursuit (rule steps 3, 6
  #   and 7). OBSERVED: the ten official re-spots (drag ep2 +52.202; drag ep3 +32.9, +44.002,
  #   +65.793, +90.402; drag ep4 +392.796, +591.701, +824.102, +939.303, +957.801). Spec note 11.41.
  @PUR-SPOT-004
  Scenario Outline: A nearer cop re-spots the racer sooner
    Given the pursuit is in cooldown and the racer is stopped
    And a cop that has not crashed is <distance> m from the racer
    When that cop has seen the racer for <seconds> s
    Then the pursuit is re-spotted in that frame

    Examples:
      | distance | seconds |
      | 10.0     | 0.5     |
      | 30.0     | 0.5     |
      | 75.0     | 1.75    |
      | 120.0    | 3.0     |

  # Evidence [TRACED]: cooldown update 0x14466d1d3-0x14466d304: when the visibility entity's +0x1c8
  #   names a participant with a vehicle, [state+0x343] is set at once, with no spotted time.
  #   Spec note 11.42. No official method 4 call falls in a cooldown.
  @PUR-SPOT-005
  Scenario: A spotter with a vehicle re-spots the racer at once
    Given the pursuit is in cooldown
    When the client names participant 33, which has a vehicle, as the spotter (method 4)
    Then the pursuit is re-spotted in the next host frame

  # Evidence [TRACED]: the immediate path needs the named participant to have a vehicle
  #   (0x14466d1d3-0x14466d304). Spec note 11.42.
  @PUR-SPOT-006
  Scenario: A spotter without a vehicle does not re-spot the racer
    Given the pursuit is in cooldown
    When the client names participant 33, which has no vehicle, as the spotter (method 4)
    Then the pursuit is not re-spotted in the next host frame

  # Evidence [TRACED]: the cooldown update runs a roadblock record (0x14466d860 at 0x14466d2ca): it
  #   sees while the racer is within the cooldown state's VisibleRadiusToRoadblocks (40 m) of a
  #   blocking roadblock, at that distance's closeness, and re-spots when its spotted time reaches
  #   the required time (flag +0x2c0). Spec note 11.42.
  @PUR-SPOT-007
  Scenario: Staying near a blocking roadblock re-spots the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a deployed Static roadblock is 20.0 m from the racer
    When the racer has stayed there for 0.5 s
    Then the pursuit is re-spotted in that frame

  # Evidence [TRACED]: the cop records skip a crashed cop (0x14466d6ad). Spec note 11.42.
  @PUR-SPOT-008
  Scenario: A crashed cop cannot re-spot the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a crashed cop 10.0 m from the racer last reported seeing it
    And no other cop is on the visibility map, no spotter is set and no blocking roadblock is within 40 m
    When the host has run its frames for 3.0 s
    Then the pursuit has not been re-spotted

  # Evidence [INFERRED]: the spotted times start at 0 at each cooldown (no difference in the fit to
  #   the ten official re-spots; the reset itself is not traced). Spec note 11.41.
  @PUR-SPOT-009
  Scenario: Each cooldown starts with empty spotted times
    Given a cop has seen the racer for 2.0 s
    When a cooldown starts
    Then that cop's spotted time is 0 s

  # Evidence [TRACED, INFERRED]: TRACED - rule step 2: the EngineOff values apply below LowSpeed
  #   with the engine off; EBX TargetSpot: LowSpeed 10, EngineOff distances 15 / 90, EngineOff
  #   spotted times 2.0 / 6.0. INFERRED - when the engine counts as off (not traced), and the unit of the speed (as PUR-SPOT-001).
  #   Spec note 11.41.
  @PUR-SPOT-010
  Scenario: With the engine off the racer is harder to spot
    Given the pursuit is in cooldown
    And the racer's speed is 5 m/s and its engine is off
    When the host works out the spotting distances
    Then the near distance is 15.0 m and the far distance is 90.0 m
    And the least spotted time is 2.0 s and the greatest is 6.0 s

  # Evidence [TRACED, OBSERVED]: TRACED - at a re-spot (0x14466d3fd) the cooldown update enables
  #   the racer's fine tracker (0x14466d40a) and charges Spotted (action 2) through the racer's
  #   limiter (0x1446305c0 at 0x14466d4b6). OBSERVED - drag ep2: re-spot at capture time 875.883; the
  #   Spotted fine was reported at 876.084. Its amount is 100 and its installed descriptor
  #   has no limit (PUR-FIN-AMT-001, PUR-FIN-LIM-008). Spec note 1.9, 11.24, 11.46.
  @PUR-SPOT-011
  Scenario: A re-spot charges the Spotted fine
    Given the pursuit is in cooldown
    When the pursuit is re-spotted
    Then fines are charged again from that frame
    And the host charges the Spotted fine of 100 in that frame

  # Evidence [OBSERVED, TRACED]: OBSERVED - the re-spot's rows (drag ep2 rows 44145, 44151 and 44156; drag
  #   ep4 row 116900): pursuitstatsplb entity 1 [10], mode entity 1 [54, 56, 57], mode entity
  #   4 [8], the CopMap restored, per participant `18 m1` and `1 m0`, the timer stopped, and one
  #   mode entity 1 [3] per CopMap member in that row or the next (20 of 20 official re-spots).
  #   TRACED - the walk 0x14465d370 (event 0xeafec20f). Spec note 1.9, 11.46, 11.47.
  #   Section 11.53 item 5: the transition can reach the client across several updates.
  @PUR-SPOT-012
  Scenario: The client receives the re-spot transition
    Given a pursuit of racer 401 chased by cop 2257 is in cooldown
    When the pursuit is re-spotted
    Then the host tells the client that the pursuit's statistics left the cooldown (event 10)
    And that the pursuit mode is back in the chase (its events 54, 56 and 57, and its fourth part's event 8)
    And that the pursuit participant map (CopMap) again names 2257 and 401
    And that racer 401 and cop 2257 each left the cooldown list and entered the escape list
    And that the cooldown timer stopped
    And one "chasing" event (event 3) for each of the two CopMap members

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14465d370 walks the cooldown state's own participant
  #   list (+0x1d0) and sends every member back, so the re-spot's CopMap is the cooldown list: the
  #   cops the cooldown took in, plus cops that joined during it, less any that left. The cops
  #   seeing the racer at the re-spot play no part. OBSERVED - 10 of 10 official re-spots restore
  #   the map the cooldown hid; drag ep4's third re-spot (+824.102) shows [401, 1947, 1632] although
  #   1632 last reported lost (+818.469). Spec note 11.45, 11.46.
  @PUR-SPOT-013
  Scenario: A re-spot shows the cops the cooldown hid, not the cops then seeing the racer
    Given cops 1947 and 1632 were on the CopMap when the cooldown started
    And cop 1632's last report is that it lost the racer
    When cop 1947 re-spots the racer
    Then the CopMap sent with the re-spot names 1947 and 1632

  # Evidence [OBSERVED, TRACED]: OBSERVED - a participant that goes during the cooldown leaves the
  #   cooldown list (`18 m1`, `14 m0`, `0 m3`, `46 m1`: Manu row 40983, cop 15; E1026 ep3 row 24220,
  #   cop 1214, 2.9 s into the cooldown) and is not on the re-spot's map. TRACED - the re-spot sends
  #   only the list's members (0x14465d370). Spec note 11.46, 11.47, 11.51.
  @PUR-SPOT-014
  Scenario: A cop that left during the cooldown is not on the re-spot's CopMap
    Given cops 7 and 11 were on the CopMap when the cooldown started
    When cop 11 leaves the pursuit during the cooldown
    And cop 7 re-spots the racer
    Then the CopMap sent with the re-spot names 7 and not 11

  # ----------------------------------------------------------------------------------------------
  # The cooldown ends: escape (outcome code 3) and what follows
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: when the cooldown timer runs out the host sends LOGIC entity 5 event [3]
  #   (outcome code 3, escaped) and deletes the roadblockcollisionplb in the same row; the
  #   participants move from the cooldown list to the evaded list (`18 m1`, `21 m0`) and the timer
  #   stops. Drag ep2: last cooldown row at capture time 978.080, code 3 at 993.081 (15.0 s).
  #   Spec note 1.9, 11.51.
  @PUR-END-001
  Scenario: When the cooldown timer runs out the racer has escaped
    Given the pursuit is in cooldown with a timer of 15.0 s
    And the pursuit is not re-spotted
    When 15.0 s have passed since the cooldown started
    Then the host tells the client that the racer escaped (outcome code 3)
    And that every participant moved from the cooldown list to the evaded list
    And that the cooldown timer stopped
    And the roadblock collision object is deleted in the same frame

  # Evidence [OBSERVED]: Chase goes to value 0 and participant 0 about 3.6 s after code 3 (drag
  #   996.687 row 50533, 3.606 s after 993.081; MRO 2764.276); EBX evadedgamemodestateprefab runs a
  #   3.6 s Sequence. Spec note 1.6, 1.9.
  @PUR-END-002
  Scenario: The chase is reported over 3.6 s after the escape
    Given the racer escaped (outcome code 3)
    When 3.6 s have passed
    Then the host tells the client the chase is over: Chase with value 0 and no participant

  # Evidence [OBSERVED]: the escape's REP is granted 3.5 s after code 3: 18 of 18 official escapes
  #   at +3.498 to +3.799 s; EBX evadedgamemodestateprefab
  #   fires pursuitscoring_escaped at 3.5 s. Spec note 1.9, 11.19.
  @PUR-END-003
  Scenario: The escape's REP is granted 3.5 s after the escape
    Given the racer escaped (outcome code 3)
    When 3.5 s have passed
    Then the escape's REP is granted once
    And nothing was granted before that

  # Evidence [OBSERVED]: the mode is deleted 3.7 to 4.4 s after code 3, on the client's GameModeRoot
  #   selector 0 method 0 call (TT020 ep4: call at +32.841, deleted at +33.002; drag ep2: code 3 at
  #   993.081, deleted 996.884). Spec note 1.9.
  @PUR-END-004
  Scenario: The mode is deleted when the client asks, after the end row
    Given the racer escaped and the end row was sent
    When the client asks the host to delete the mode (GameModeRoot call 0, method 0)
    Then the host deletes the mode and its vfx and stats objects
    And the pursuit's result has gone out exactly once, with outcome 3

# Not specified here, for want of exact evidence (spec note 11.42, 11.51, 11.53):
#   - which cops the crash detector's map holds: not traced;
#   - the HUD feature covers field 23 (cooldown progress) and field 54 (closest cop distance).
#     The rule that produces field 25 (Spottedness) remains untraced;
#   - CrashTimePenalty 15.0 (EBX): never observed in a capture;
#   - what the host does about a chasing cop for which it has no position: not traced;
#   - the cops' search goals sent at the cooldown start: spec note 1.9 names them without their content;
#   - Manu mode 4920's cooldown at +14.709, 2.8 s earlier than its last "lost" report allows, and two
#     more early ones (MRO 5418, long 5436): unexplained (HYPOTHESIS in spec note 11.2), so no rule;
#   - the participant leave calls at the end of the chase are covered by PUR-WIRE-END-001
#     through PUR-WIRE-END-006 (spec note 11.51). Clearing TargetVisibility and deleting the
#     illegal activity object at the end are not specified here;
#   - the comparison at exactly 40.0 m (roadblock radius): not recorded in the spec note.
