# Status: DRAFT (not approved)
# Area: police
# Modules: server::pursuit::host
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content; captures are named as the server's test comments name them
#   (drag ep2/ep3/ep4, E1026 ep3, Manu, MRO ep2/ep3, TT020 ep4/ep5/ep6); times are seconds from
#   the pursuit's creation unless a capture clock is given; rows are capture row numbers.
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the note, not the disassembly.
# Official row times are the client capture's times. They come 0.03 to 0.33 s after the host's
# decision (spec note 11.42), so a row time is evidence for a host time, never the host time itself.
# Tests are named crate-directory::module::...::test_fn. "0.1 s frames" in a test note means the
# test steps the host on a constructed 100 ms grid, not on the official host's frames.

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
    And "the CopMap" is the list of cops chasing the racer (the escape state's participants other than the racer)
    And "the visibility map" is the TargetVisibility entity's map of cops, each added (state 0), lost (state 1) or seeing (state 2)

  # ----------------------------------------------------------------------------------------------
  # The hidden time and the allowed time (escape state update)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: the escape state's constructor 0x14465fd3d sets the hidden time (+0x348) to
  #   4.0 and the allowed time (+0x34c) to 5.0; EBX escapegamemodestateprefab #20
  #   TimeHiddenUntilCooldown 4.0, TimeBeforeCooldownAllowed 5.0. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out
  #       its last lines assert the hidden time reads 4.0 on a new pursuit whose clock ran 20 s
  #       with no host frame. The allowed time's 5.0 is not read by any assertion.
  #   - content::pursuit::tests::installed_escape_timings_match_the_content_dump [gated: AFTERHOURS_GAME_DIR]
  #       asserts the values read from the installed game equal the compiled ones (4.0, 5.0 among them).
  @PUR-ESC-001 @partial
  Scenario: A new pursuit starts with a full hidden time and a full allowed time
    When a pursuit is created
    Then its hidden time is 4.0 s
    And its allowed time is 5.0 s

  # Evidence [TRACED, INFERRED]: TRACED - the game mode's update 0x14466af70 calls the escape update
  #   0x14466c3e0 once per run with the UpdateInfo's first float as dt (movss xmm1,[r12] at
  #   0x14466afdb), from the moment the racer entered the escape state (+0x338, set at 0x144667694,
  #   at creation). INFERRED - that this update runs on the host's 1/30 s update walks with
  #   dt = 1/30 s (the update pass and its dt are not traced). Spec note 11.42, 11.53 items 1-2.
  # Tests:
  #   - server::pursuit::host::tests::tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out
  #       TT020 ep6's reports on 1/30 s walks: asserts the cooldown starts on exactly the walk the
  #       hidden time reaches 0 (walk 183 plus the number of 1/30 s steps from 4.0 to 0) and that
  #       this walk lies in (10.099, 10.199], the official send at +10.199 (row 54227).
  @PUR-ESC-002
  Scenario: The hidden time is updated once per host frame
    Given the last cop lost the racer at +6.104 s and the allowed time has run out
    When the host runs its frames of 1/30 s
    Then the hidden time falls by 1/30 s in each frame
    And no change is made to the hidden time between frames

  # Evidence [TRACED]: escape update 0x14466c3e0 step 1 (0x14466c57a): while the allowed time is
  #   above 0 it falls by dt and the hidden time is put back to 4.0. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::an_unseen_pursuit_cools_down_nine_seconds_after_creation
  #       no cop ever reports; asserts no cooldown before, and one cooldown at, 9.2 s on 0.1 s
  #       frames (5.0 s allowed then 4.0 s hidden, each one frame longer in 32-bit floats).
  #   - server::pursuit::host::tests::a_caller_cooldown_after_a_respot_counts_seeing_time_afresh
  #       a cop loses the racer at 1.0 s; asserts the cooldown still comes at 9.2 s, not 5.0 s.
  #   Missing: no assertion reads the allowed time ("falls by dt"); the 9.2 s is the server's own
  #   arithmetic on a constructed 0.1 s grid.
  @PUR-ESC-003 @partial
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
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       cop 300 m away, a roadblock distance of 40.0 m given to the host: asserts no cooldown in
  #       20 s (0.1 s frames). The distance is handed in as a number: that a roadblock in state 2
  #       produces it (server::pursuit::roadblocks::Manager::target_distance) is not tested.
  @PUR-ESC-004 @partial
  Scenario: A blocking roadblock within 40 m keeps the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a blocking roadblock is 30.0 m from the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: as PUR-ESC-004 (the 40 m test); FLT_MAX is used when no roadblock qualifies.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       same set-up with 40.5 m: asserts the cooldown comes at 9.2 s (the hidden time ran out).
  #       As PUR-ESC-004, the distance is a number handed in; the roadblock's part is not tested.
  @PUR-ESC-005 @partial
  Scenario: A blocking roadblock farther than 40 m does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And the nearest blocking roadblock is 40.5 m from the racer
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: 0x14474b800 skips entries of type Smashable (1) and Spikestrip (5)
  #   (dec eax; test eax, 0xfffffffb). Spec note 11.42.
  # Tests: none
  #   (server::pursuit::roadblocks::Manager::target_distance implements the filter; no test calls it.)
  @PUR-ESC-006 @untested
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
  # Tests: none
  #   (as PUR-ESC-006: Manager::target_distance has no test.)
  @PUR-ESC-007 @untested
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
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       cop 300 m away, spotter 33 set at 0.5 s: asserts no cooldown up to 12.0 s; the spotter is
  #       cleared at 12.0 s and the cooldown then comes at 16.1 s (4.0 s later on 0.1 s frames).
  @PUR-ESC-008
  Scenario: A spotter that has not crashed keeps the hidden time full
    Given the allowed time has run out
    And no cop sees the racer and no chasing cop is within 250 m
    And the client named participant 33 as the spotter (method 4)
    And participant 33 has not crashed
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: escape update step 3 tests the spotter's crash flag. Spec note 11.42.
  # Tests: none
  @PUR-ESC-009 @untested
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
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       one chasing, seeing cop at 249.0 m: asserts no cooldown in 20 s (0.1 s frames).
  @PUR-ESC-010
  Scenario: A chasing cop within 250 m keeps the hidden time full while a cop sees the racer
    Given the allowed time has run out
    And a cop on the CopMap that has not crashed is 249.0 m from the racer
    And one cop that has not crashed is seeing the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the comparison is strict (250^2 > d^2), 0x14466c3e0 step 4. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       the seeing cop at exactly 250.0 m: asserts the cooldown comes at 9.2 s.
  @PUR-ESC-011
  Scenario: A cop at exactly 250 m is not near enough
    Given the allowed time has run out
    And the only cop on the CopMap is 250.0 m from the racer and is seeing the racer
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED, OBSERVED]: TRACED as PUR-ESC-010. OBSERVED: drag ep4's last cooldown at
  #   +1350.108 - cop 1947 reports seeing (method 2) at +1349.606 but is farther than 250 m, and
  #   the hidden time is not put back. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::sight_fixtures::the_traced_lost_sight_follows_every_official_cooldown_and_respot [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       replays five official episodes; asserts all 23 official cooldowns and re-spots come 0 to
  #       0.35 s after the host's, and that the host decides no others. Returns at once (passing)
  #       when the two variables are not set.
  @PUR-ESC-012 @gated
  Scenario: A seeing cop farther than 250 m does not keep the hidden time full
    Given the allowed time has run out
    And the nearest cop on the CopMap is farther than 250 m from the racer
    And that cop reports seeing the racer (method 2)
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 4 needs a cop in state 2; a cop in state 1 (lost) is
  #   not one. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       cop at 10 m reported lost at 0.4 s: asserts the cooldown comes at 9.2 s.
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
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       cop listed, 10 m away, never reported: asserts no cooldown in 20 s.
  @PUR-ESC-014
  Scenario: A near cop keeps the hidden time full while no cop has reported anything yet
    Given the allowed time has run out
    And a cop on the CopMap is 10.0 m from the racer
    And every cop on the visibility map is still in state 0 (added, no report)
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the nearest-cop search (lambda 0x14465dae0, flag argument 1) skips crashed
  #   cops, and the visible test needs a cop that has not crashed. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       seeing cop at 10 m, upside down in every frame: asserts the cooldown comes at 9.2 s and
  #       that the cop reads as crashed.
  @PUR-ESC-015
  Scenario: A crashed cop does not keep the hidden time full
    Given the allowed time has run out
    And the only cop on the CopMap is 10.0 m from the racer and is seeing the racer
    And that cop has crashed
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Evidence [TRACED]: escape update step 5: with none of the four conditions the hidden time
  #   falls by dt, not below 0. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out
  #       asserts the cooldown comes on the walk the hidden time, less 1/30 s a walk and held at 0,
  #       first reads 0.
  #   Missing: "stops at zero" is not asserted. The expected walk is worked out in the test with
  #   the same clamp as the code, and no assertion reads the hidden time: a hidden time that
  #   went below zero would pass.
  @PUR-ESC-016 @partial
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
  # Tests:
  #   - server::pursuit::host::tests::sight_fixtures::the_traced_lost_sight_follows_every_official_cooldown_and_respot [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       MRO ep3 is one of its five episodes, with one frame at the gap's end carrying the gap;
  #       asserts only that the official +278.506 comes 0 to 0.35 s after the host's cooldown.
  #       Returns at once (passing) when the two variables are not set.
  #   Missing: the hidden time after the frame (2.999 s) is not asserted by any test.
  @PUR-ESC-017 @partial @gated
  Scenario: A frame after a host stall takes the whole stall off the hidden time
    Given the allowed time has run out and the hidden time is 4.0 s
    And the host ran no frame from +274.408 s to +275.409 s
    And the last seeing cop's "lost" report arrived at +274.853 s, and nothing else keeps the hidden time full
    When the host runs its next frame at +275.409 s, with a frame time of 1.001 s
    Then the hidden time is 2.999 s after that frame

  # Evidence [TRACED]: nothing but the escape update writes the hidden time (+0x348); a re-spot
  #   does not put it back, the next frame's update decides. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::a_respot_with_no_cop_near_cools_down_again_at_the_next_frame
  #       cooldown at 9.2 s, a re-spot forced at 9.6 s with no cop seeing: asserts a second
  #       cooldown starts at 9.6 s (the next frame finds the hidden time still at 0).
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
  # Tests: none
  @PUR-ESC-019 @untested
  Scenario: The near cop and the seeing cop may be two different cops
    Given the allowed time has run out
    And cop A on the CopMap has not crashed, is 100.0 m from the racer and last reported that it lost the racer
    And cop B has not crashed, is 300.0 m from the racer and is seeing the racer
    When a host frame runs
    Then the hidden time is 4.0 s

  # Evidence [TRACED]: the mode's update 0x14466af70 calls the escape update only while the racer
  #   is in the escape state (+0x338) and has a vehicle. Spec note 11.53 item 1.
  # Tests: none
  @PUR-ESC-020 @untested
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
  # Tests: none
  @PUR-ESC-021 @untested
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
  # Tests:
  #   - server::pursuit::session::tests::a_sighting_in_the_pursuit_joins_its_cop_to_the_cop_map
  #       drag ep4's cop 4355 joins at 18.9 s: asserts the join's frame is exactly the mode add
  #       (`0 m2`), the escape-list add (`1 m0`), the visibility-map add (`46 m0`), the chase count,
  #       the CopMap with 4355 and one [3].
  #   Missing: the map's state after the add (state 0) is not asserted by any test.
  @PUR-VIS-001 @partial
  Scenario: The host puts a cop on the visibility map when it joins the pursuit
    When a cop joins the pursuit
    Then the host tells the client, in the frame of the join, that the cop is added to the visibility map
    And the cop is on the visibility map as added, with no report yet (state 0)

  # Evidence [TRACED]: client RPC method 2 (handler 0x144634230) looks the named participant up in
  #   the map (+0x1e0) and sets its state to 2. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::frames_apply_reports_at_arrival_and_refuse_bad_ones_singly
  #       asserts a "sees" report on listed cop 1 is accepted.
  #   Missing: that cop 1 is then seeing is not asserted; the test reads the seeing cops only later,
  #   for cop 2 after a different sequence of reports.
  @PUR-VIS-002 @partial
  Scenario: A "sees" report sets a listed cop to seeing
    Given cop 1 is on the visibility map
    When the client reports that cop 1 sees the racer (TargetVisibility method 2)
    Then cop 1 is seeing (state 2)

  # Evidence [TRACED]: client RPC method 3 (handler 0x144630e30) sets a listed participant's state
  #   to 1. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       cop 7 sees, then a "lost" report at 5.0 s: asserts no cop is seeing afterwards.
  #   Missing: the test cannot tell "lost" (state 1) from "added" (state 0) or from off the map,
  #   and that difference decides PUR-ESC-014.
  @PUR-VIS-003 @partial
  Scenario: A "lost" report sets a listed cop to lost
    Given cop 7 is on the visibility map and seeing
    When the client reports that cop 7 lost the racer (TargetVisibility method 3)
    Then cop 7 is lost (state 1)

  # Evidence [TRACED]: methods 2 and 3 change a state only if the participant is in the map; a
  #   report on any other cop changes nothing. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::frames_apply_reports_at_arrival_and_refuse_bad_ones_singly
  #       a "sees" report naming cop 77, never listed: asserts the report is answered "not listed".
  #   Missing: that no cop's state changed and that cop 77 is still off the map is not asserted.
  @PUR-VIS-004 @partial
  Scenario: A report on a cop that is not on the visibility map changes nothing
    Given cop 77 is not on the visibility map
    When the client reports that cop 77 sees the racer (TargetVisibility method 2)
    Then no cop's state changes
    And cop 77 is still not on the map

  # Evidence [OBSERVED, TRACED]: OBSERVED - the host removes a cop with TargetVisibility method 1
  #   at a ChaseInterface drop (17 rows, spec note 11.31; list calls `1 m1`, `14 m0`, `0 m3`,
  #   `46 m1`, row 140708). TRACED - after that the cop is not in the map, so PUR-VIS-004 applies.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       cop 8 sees, is removed at 5.0 s: asserts it is off the map, no longer seeing, and its
  #       method 2 at 5.05 s has the effect "not listed".
  #   - server::pursuit::session::tests::the_chase_interface_drops_the_excess_cop_and_the_hidden_time_starts
  #       drag ep4's excess cop 4046 is dropped: asserts the drop's calls include the
  #       visibility-map remove (`46 m1`) naming it and the CopMap goes out without it.
  @PUR-VIS-005
  Scenario: A cop the host dropped from the chase is taken off the visibility map
    Given cop 8 is on the visibility map and seeing
    When the host drops cop 8 from the chase
    Then the host tells the client that cop 8 is taken off the visibility map
    And cop 8 is not on the visibility map
    And a later "sees" report naming cop 8 changes nothing

  # Evidence [TRACED]: client RPC method 4 (handler 0x144634140) sets the entity's +0x1c8 to the
  #   named participant. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       names spotter 33 at 0.5 s with the cop 300 m away: asserts no cooldown up to 12.0 s (the
  #       spotter's effect; the spotter itself is not read).
  @PUR-VIS-006
  Scenario: The client names the spotter
    When the client names participant 33 as the spotter (TargetVisibility method 4)
    Then participant 33 is the spotter

  # Evidence [TRACED]: method 4 with the null reference clears +0x1c8 (0x1446341c3). Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       spotter 33 set, the null reference sent at 12.0 s: asserts the hidden time then runs out
  #       (cooldown at 16.1 s on 0.1 s frames).
  @PUR-VIS-009
  Scenario: The client clears the spotter
    Given participant 33 is the spotter
    When the client names nobody as the spotter (TargetVisibility method 4 with the null reference)
    Then there is no spotter

  # Evidence [TRACED]: the cooldown keeps the visibility map; the cooldown update reads its
  #   visible cops from it. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       cop 9, listed before the cooldown, reports seeing during it: asserts its reports count
  #       (the pursuit re-spots at 10.9 s).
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
  # Tests:
  #   - server::pursuit::session::tests::a_cop_joining_in_the_cooldown_is_on_the_respots_cop_map
  #       a second cop joins during drag ep2's first cooldown and re-spots: asserts the join's list
  #       calls and that the re-spot's CopMap names it.
  #   - server::net::players::pursuits::tests::a_sighting_in_the_cooldown_joins_the_cooldowns_list_and_the_respot
  #       the same through the world loop: a sighting in the cooldown joins the cop and the re-spot
  #       it causes shows it.
  @PUR-VIS-008
  Scenario: A cop that joins during a cooldown is listed and joins the cooldown's list
    Given the pursuit is in cooldown
    When a cop joins the pursuit
    Then the cop is put on the visibility map
    And the cop is moved from the escape state's list to the cooldown state's list at once
    And the list of chasing cops (CopMap) is sent to the client empty again
    And no CopJoin fine is charged

  # ----------------------------------------------------------------------------------------------
  # The crash detector
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: CopCrashDetectorEntity update 0x1446161a0 adds the frame time to a cop's
  #   entry (+0x28) while the cop's up axis y is below cosf(2.7925268 rad) = cos 160 deg = -0.9397
  #   (constant 0x4032b8c3 at 0x1422b9fd8), and at CrashDetectTime (EBX copslogic #8, 0.75 s) calls
  #   0x144607ee0, which sets the crashed flag. Spec note 11.42. OBSERVED: no official cop is
  #   upside down for 0.75 s in the 21 pose files (longest: drag ep4 cop 8146, 0.10 s at +574.0).
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       a cop upside down in every frame reads as crashed after 20 s; a cop upside down 0.7 s in
  #       every 0.8 s never does. Brackets the time between 0.7 s and "always"; 0.75 s itself and
  #       the angle (the caller hands in "upside down" as a yes/no) are not asserted.
  @PUR-CRASH-001 @partial
  Scenario: A cop upside down for 0.75 s is crashed
    Given a cop's up axis y is below -0.9397 (the cosine of 160 degrees)
    When that has been so in every host frame for 0.75 s
    Then the cop is marked crashed

  # Evidence [TRACED]: 0x1446161a0 resets the entry's time in any frame the up axis y is not below
  #   the threshold. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       upside down for seven 0.1 s frames, upright for one, 25 times over: asserts the cop never
  #       reads as crashed.
  @PUR-CRASH-002
  Scenario: The crash time starts again when the cop is upright
    Given a cop has been upside down for 0.7 s
    When the cop's up axis y is at or above -0.9397 in one host frame
    Then the cop's crash time is 0 s
    And the cop is not marked crashed

  # Evidence [TRACED]: 0x144607ee0 sets the crashed flag and never clears it. Spec note 11.42.
  # Tests: none
  @PUR-CRASH-003 @untested
  Scenario: A crashed cop stays crashed
    Given a cop is marked crashed
    When the cop is upright again
    Then the cop is still marked crashed

  # Evidence [TRACED]: 0x144633f60 (the roadblock collision path) also sets the crashed flag. Its
  #   caller is not traced, so when it fires is unknown. Spec note 11.42, 11.38.
  # Tests: none
  @PUR-CRASH-004 @not-built
  Scenario: A cop that hits a roadblock is marked crashed
    When the roadblock collision handler reports a cop
    Then the cop is marked crashed

  # ----------------------------------------------------------------------------------------------
  # The cooldown starts
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: after the escape update, a hidden time at or below 0 starts the cooldown in
  #   the same run of the mode's update (0x14466afe9 -> 0x14466b00f -> 0x14465d440), which moves
  #   the escape state's participants to the cooldown state. Spec note 11.42, 11.53 item 1.
  # Tests:
  #   - server::pursuit::host::tests::tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out
  #       asserts the cooldown is decided on the very walk the hidden time reaches 0 (in a pursuit
  #       that is already active; for one that is not, see PUR-COOL-002).
  @PUR-COOL-001
  Scenario: The cooldown starts in the frame the hidden time reaches zero
    Given the racer is in the escape state with at least one cop on the CopMap
    When a host frame leaves the hidden time at 0 s
    Then the cooldown starts in that frame

  # Evidence [TRACED]: in the mode's update the cooldown start (0x14466b00f) comes before the test
  #   of the mode's state (+0x37c at 0x14466b014, where 4 is active), so it does not depend on the
  #   activation. Spec note 11.53 item 1. No official episode has a hidden time run out before the
  #   activation, so no capture row shows it either way.
  # Tests: none
  #   (server::pursuit::host::tests::a_late_unseen_activation_cools_down_at_the_next_frame asserts
  #   the opposite, constructed, behaviour: activation at 20.0 s, cooldown at 20.1 s.)
  # Code differs: the server starts the cooldown only once the pursuit is active (a constructed
  #   rule); a hidden time that ran out earlier waits for the activation.
  @PUR-COOL-002 @untested @code-differs
  Scenario: The cooldown start does not wait for the activation
    Given the pursuit is spotted but not yet active
    When a host frame leaves the hidden time at 0 s
    Then the cooldown starts in that frame

  # Evidence [TRACED, OBSERVED]: TRACED - escape update steps 1 and 5: the allowed 5.0 s, during
  #   which the hidden time stays full, then the hidden 4.0 s. OBSERVED - nine official cooldowns
  #   lie on this bound, their rows 8.999 to 9.099 s after the creation (E1026 mode 985; Manu modes
  #   1457, 1897 and 3973; MRO modes 2517 and 6892; long modes 1005, 2390 and 4775). They are
  #   pursuits whose racer was unseen from before the allowed time ran out, not pursuits no cop
  #   was near: Manu 3973's only report before the cooldown is a "lost" (method 3) 0.026 s after
  #   the creation, and its cooldown row is at +9.098. Spec note 11.2, 11.42.
  # Tests:
  #   - server::pursuit::host::tests::tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time
  #       TT020 ep4's reports (the cop lost from +4.075): asserts the cooldown within 0.3 s of the
  #       capture's row time +9.002.
  #   - server::pursuit::host::tests::an_unseen_pursuit_cools_down_nine_seconds_after_creation
  #       asserts 9.2 s on 0.1 s frames for a pursuit with no cop on the CopMap at all, which the
  #       official host never has (its creation cop is on the map).
  #   Missing: no test asserts 9.0 s; the first allows 0.3 s around a row time, the second asserts
  #   the server's arithmetic on a constructed grid and a constructed situation.
  @PUR-COOL-003 @partial
  Scenario: A racer lost before the allowed time runs out cools down 9.0 s after the creation
    Given the only cop on the visibility map reported that it lost the racer 0.026 s after the creation
    And no cop reports seeing the racer after that
    And no blocking roadblock is within 40 m and no spotter is set
    When the host has run its frames for 9.0 s since the creation
    Then the cooldown starts in the frame that leaves the hidden time at 0 s, 9.0 s after the creation

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - escape update step 5 and PUR-COOL-001: once
  #   nothing keeps the hidden time full it runs 4.0 s and the cooldown starts. OBSERVED - the
  #   official cooldown rows after a last "lost" report (method 3): drag ep2 +46.482 -> +50.700 and
  #   +150.224 -> +154.399; E1026 ep3 +15.452 -> +19.599; TT020 ep5 +6.869 -> +10.998; TT020 ep6
  #   +6.104 -> +10.199; over the decoded episodes 24 cooldown rows come 4.04 to 4.39 s after the
  #   last method 3 (one 4.58). INFERRED - host frames of 1/30 s: TT020 ep6's report is read on
  #   walk 184 and the hidden time takes 121 walks in 32-bit floats, a host cooldown at +10.133
  #   against the row at +10.199. Spec note 1.9, 11.2, 11.42, 11.53.
  # Tests:
  #   - server::pursuit::host::tests::tt020_ep6_cools_down_on_the_walk_the_hidden_time_runs_out
  #       asserts the cooldown on exactly the walk the hidden time reaches 0 after the report at
  #       +6.104, and that this walk lies in (10.099, 10.199].
  #   - server::pursuit::host::tests::drag_ep2_visibility_decides_both_cooldowns_and_the_respot
  #       replays drag ep2's 18 reports with the cop held at a constructed 10 m: asserts two
  #       cooldowns within 0.3 s of the row times +50.7 and +154.399.
  #   - server::pursuit::host::tests::e1026_ep3_short_gaps_do_not_start_a_cooldown
  #       asserts one cooldown within 0.3 s of the row time +19.599.
  #   - server::pursuit::host::tests::tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time
  #       asserts TT020 ep5's and ep6's cooldowns within 0.3 s of the row times.
  #   - story: won-outlaw-01-chases / pursuit_order "cooldowns", "last cooldown"
  #       the decoded episode against the drag ep2 fixture (the case fails at server dab0a0bd on
  #       another row, the timer start; spec note 11.53).
  #   - story: won-time-trial-020-nar / pursuit_order "cooldowns", "last cooldown"
  #       the three TT020 fixtures (the case fails at server dab0a0bd; spec note 11.53).
  #   Missing: only the first test asserts the host's frame; the others allow 0.3 s around the
  #   capture's row times, which are not the host's times.
  @PUR-COOL-004 @partial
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
  # Tests:
  #   - server::pursuit::host::tests::e1026_ep3_short_gaps_do_not_start_a_cooldown
  #       asserts one cooldown, within 0.3 s of +19.599, and no re-spot.
  #   - server::pursuit::host::tests::mro_ep2_has_no_cooldown
  #       asserts no cooldown in the episode's 29.4 s.
  @PUR-COOL-005
  Scenario: Losing the racer for less than 4.0 s starts no cooldown
    Given a cop loses the racer and sees it again 2.7 s later
    When the host runs its frames over that gap
    Then no cooldown starts in the gap

  # Evidence [OBSERVED, TRACED]: OBSERVED - the cooldown's row: mode entity 1 events [47, 48, 50],
  #   pursuitstatsplb entity 1 [8], the CopMap empty, and per participant the list calls
  #   `1 m1` (leave the escape list) and `18 m0` (enter the cooldown list); drag ep2 row 44062, drag
  #   ep4 row 116853. TRACED - the walk 0x14465d440 (event 0xe9a0568e). Spec note 1.9, 11.46, 11.47.
  # Tests:
  #   - server::pursuit::session::tests::cooldown_and_respot_send_the_official_rows
  #       asserts the whole row for drag ep2: stats [8], mode [47, 48, 50], empty CopMap, the two
  #       list calls for the racer (401), the 10.0 s timer start, the two list calls for cop 2257.
  @PUR-COOL-008
  Scenario: The cooldown's start is told to the client in one frame
    Given a pursuit of racer 401 chased by cop 2257
    When the cooldown starts
    Then the host tells the client, in that one frame, that the pursuit's statistics entered the cooldown (event 8)
    And that the pursuit mode entered the cooldown (its events 47, 48 and 50)
    And that the list of chasing cops (CopMap) is now empty
    And that racer 401 and cop 2257 each left the escape list and entered the cooldown list
    And that the cooldown timer started

  # Evidence [OBSERVED, INFERRED]: OBSERVED - from the last cooldown row to the escape (code 3):
  #   10.0 s at heat 2 (E1026 184.692 -> 194.691, 466.893 -> 476.995; Manu 245.286 -> 255.284,
  #   293.984 -> 303.989, 792.785 -> 802.785; MRO 544.950 -> 554.949), 15.0 s at heat 3 (drag
  #   978.080 -> 993.081), 20.0 to 20.1 s at heat 5 and 6 (MRO TT020 2950.080 -> 2970.082,
  #   2988.882 -> 3008.882, 3029.682 -> 3049.681; MRO 2740.575 -> 2760.676). "Heat" is the
  #   pursuit's heat as spec note 1.9 names it for those rows. INFERRED - the rule "5 + 5 x visual
  #   heat" read from EBX CooldownGameModeState.EvadeTime (curve (1, 10) -> (5, 30)); how the
  #   client evaluates the curve is not traced, and the note does not say how heat maps to visual
  #   heat (the rows need visual heat 1, 2 and 3 for heat 2, 3 and 5 or 6). No official row is
  #   recorded for heat 4 or for any heat above 6, so the table stops at the observed rows.
  # Tests:
  #   - content::pursuit::tests::evade_time_follows_visual_heat
  #       asserts 10.0 s at heat 2, 15.0 at 3, 20.0 at 5 and 6 (and, beyond the evidence, 10.0 at
  #       heat 0 and 30.0 at 9).
  #   - server::pursuit::tests::drag_ep2_escape_follows_the_official_order
  #       asserts drag ep2's two cooldowns are 10.0 s and 15.0 s long.
  @PUR-COOL-009
  Scenario Outline: The cooldown lasts by the pursuit's heat
    Given the pursuit's heat is <heat>
    When the cooldown starts
    Then the cooldown timer is <seconds> s

    Examples:
      | heat | seconds |
      | 2    | 10.0    |
      | 3    | 15.0    |
      | 5    | 20.0    |
      | 6    | 20.0    |

  # Evidence [TRACED, OBSERVED]: TRACED - the cooldown start disables the racer's fine tracker
  #   (0x14465d4a3). OBSERVED - three official offence calls that are not fined come in a cooldown
  #   or at the outcome: drag ep2 +172.921, drag ep4 +1362.534, E1026 ep3 +21.626. Spec note
  #   11.21, 11.24.
  # Tests:
  #   - server::pursuit::tests::a_cooldown_refuses_fines_until_the_respot
  #       cooldown at 10.0 s, ObjectSmash at 12.0 s: asserts no fine and an unchanged total.
  #   - server::pursuit::session::tests::a_fine_raised_on_a_walk_before_the_cooldown_in_the_same_tick_is_charged
  #       asserts a fine raised on the walk before the cooldown's is charged and one on the walk
  #       after is not.
  @PUR-COOL-010
  Scenario: No fine is charged during a cooldown
    Given the pursuit is in cooldown
    When the racer commits an offence
    Then no fine is charged
    And the pursuit's fine total does not change

  # Evidence [TRACED]: the cooldown start 0x14465d440 moves the escape state's participants out;
  #   with none it does nothing. Spec note 11.42.
  # Tests: none
  @PUR-COOL-011 @untested
  Scenario: With nobody in the escape state the cooldown start does nothing
    Given the escape state's list has no participant
    When a host frame leaves the hidden time at 0 s
    Then nothing is sent to the client
    And no participant enters the cooldown list

  # Evidence [OBSERVED]: Manu mode 4920: the cop loses the racer at +2.089 and reports seeing it
  #   again at +8.958, 0.042 s before the 9.0 s bound; the official host starts no cooldown there
  #   (its first cooldown row is at +14.709). Spec note 11.2. The cop's distance is not known (no
  #   pose of it), so that it was within 250 m is INFERRED from PUR-ESC-010.
  # Tests:
  #   - server::pursuit::host::tests::manu_4920_sees_the_racer_again_just_before_the_creation_bound
  #       replays the reports with the cop held at a constructed 10 m: asserts no cooldown before
  #       +14.709 (the server's comes at +17.6).
  #   Missing: the cop's distance is constructed; see the end of this file for the official +14.709.
  @PUR-COOL-012 @partial
  Scenario: A cop that sees the racer again 0.042 s before the 9.0 s bound prevents the cooldown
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
  # Tests:
  #   - server::pursuit::host::tests::respot_fixtures::the_traced_respot_follows_the_official_respots [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       replays 13 official cooldowns with the official speeds and distances; asserts each of the
  #       10 re-spots comes within -0.5 to +0.1 s of the official one and the 3 that end in an
  #       outcome get none. Returns at once (passing) when the two variables are not set. The
  #       re-spot times depend on the distances; no test asserts the distances themselves, and no
  #       ungated test has a moving racer.
  @PUR-SPOT-001 @partial @gated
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
  # Tests:
  #   - server::pursuit::host::tests::respot_fixtures::the_traced_respot_follows_the_official_respots [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       as PUR-SPOT-001; a cop beyond the far distance appears only in these official episodes,
  #       and only the re-spot times are asserted, not that such a cop's spotted time falls.
  @PUR-SPOT-002 @partial @gated
  Scenario: A cop beyond the far distance does not see the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a cop that has not crashed last reported seeing the racer (method 2)
    And that cop is 121.0 m from the racer
    When a host frame of dt runs
    Then the cop's spotted time falls by dt, not below 0 s

  # Evidence [TRACED]: 0x14466d530 (rule step 5): the spotted time shrinks by dt in a frame the cop
  #   does not see the racer. Spec note 11.41.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       a cop at 10 m sees for 0.3 s, is lost for 0.2 s, sees again: asserts the re-spot 0.4 s
  #       later (0.3 - 0.2 + 0.4 = 0.5 s), at 10.9 s.
  #   Missing: the spotted time is not read; only the re-spot time that follows from it is asserted.
  @PUR-SPOT-003 @partial
  Scenario: The spotted time shrinks while a cop does not see the racer
    Given the pursuit is in cooldown
    And a cop 10.0 m from the stopped racer has a spotted time of 0.3 s
    When the cop does not see the racer for 0.2 s
    Then the cop's spotted time is 0.1 s

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466d530 (rule step 5): the spotted time grows by dt
  #   in a frame the cop sees the racer. OBSERVED - drag ep2's re-spot at +52.202 comes before the
  #   second seeing stretch alone (from +51.985) reaches 0.5 s. Spec note 11.41.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       as PUR-SPOT-003: asserts the re-spot at 10.9 s, 0.4 s into the second seeing stretch.
  #   - server::pursuit::host::tests::drag_ep2_visibility_decides_both_cooldowns_and_the_respot
  #       asserts drag ep2's re-spot comes before +52.485 (the second stretch's start + 0.5 s).
  #   Missing: the spotted time is not read; only the re-spot time that follows from it is asserted.
  @PUR-SPOT-015 @partial
  Scenario: The spotted time grows while a cop sees the racer
    Given the pursuit is in cooldown
    And a cop 10.0 m from the stopped racer has a spotted time of 0.1 s
    When the cop sees the racer for 0.4 s
    Then the cop's spotted time is 0.5 s

  # Evidence [TRACED]: rule step 5: the spotted time is kept within 0 and MaxSpottedTime (3.0 s).
  #   Spec note 11.41.
  # Tests: none
  @PUR-SPOT-016 @untested
  Scenario: The spotted time does not fall below zero
    Given the pursuit is in cooldown
    And a cop has a spotted time of 0.1 s
    When the cop does not see the racer for 0.2 s
    Then the cop's spotted time is 0 s

  # Evidence [TRACED]: the cooldown update runs one record per cop (the per-cop pass 0x14466d640);
  #   each cop's spotted time is its own. Spec note 11.41.
  # Tests: none
  @PUR-SPOT-017 @untested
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
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       a cop at 10 m (closer than the near distance): asserts the re-spot at 0.5 s of spotted time.
  #   - server::pursuit::host::tests::respot_fixtures::the_traced_respot_follows_the_official_respots [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       the official distances; see PUR-SPOT-001. No ungated test has a cop between the near and
  #       far distances, so the 1.75 s and 3.0 s rows are proven only with the gated data.
  @PUR-SPOT-004 @partial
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
  # Tests:
  #   - server::pursuit::host::tests::a_spotter_respots_at_once_and_a_roadblock_after_its_spotted_time
  #       in cooldown, spotter 33 (with a position, 500 m away) named at 2.05 s: asserts the re-spot
  #       in the next frame, 2.1 s.
  @PUR-SPOT-005
  Scenario: A spotter with a vehicle re-spots the racer at once
    Given the pursuit is in cooldown
    When the client names participant 33, which has a vehicle, as the spotter (method 4)
    Then the pursuit is re-spotted in the next host frame

  # Evidence [TRACED]: the immediate path needs the named participant to have a vehicle
  #   (0x14466d1d3-0x14466d304). Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::a_spotter_respots_at_once_and_a_roadblock_after_its_spotted_time
  #       spotter 33 named with no position given for it: asserts no re-spot in the next 1.5 s.
  @PUR-SPOT-006
  Scenario: A spotter without a vehicle does not re-spot the racer
    Given the pursuit is in cooldown
    When the client names participant 33, which has no vehicle, as the spotter (method 4)
    Then the pursuit is not re-spotted in the next host frame

  # Evidence [TRACED]: the cooldown update runs a roadblock record (0x14466d860 at 0x14466d2ca): it
  #   sees while the racer is within the cooldown state's VisibleRadiusToRoadblocks (40 m) of a
  #   blocking roadblock, at that distance's closeness, and re-spots when its spotted time reaches
  #   the required time (flag +0x2c0). Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::a_spotter_respots_at_once_and_a_roadblock_after_its_spotted_time
  #       racer stopped, roadblock distance 20 m given from 2.0 s: asserts the re-spot at 2.5 s.
  #       The distance is a number handed in; that a deployed Static roadblock produces it is not
  #       tested, nor is a roadblock farther than 40 m.
  @PUR-SPOT-007 @partial
  Scenario: Staying near a blocking roadblock re-spots the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a deployed Static roadblock is 20.0 m from the racer
    When the racer has stayed there for 0.5 s
    Then the pursuit is re-spotted in that frame

  # Evidence [TRACED]: the cop records skip a crashed cop (0x14466d6ad). Spec note 11.42.
  # Tests: none
  @PUR-SPOT-008 @untested
  Scenario: A crashed cop cannot re-spot the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a crashed cop 10.0 m from the racer last reported seeing it
    And no other cop is on the visibility map, no spotter is set and no blocking roadblock is within 40 m
    When the host has run its frames for 3.0 s
    Then the pursuit has not been re-spotted

  # Evidence [INFERRED]: the spotted times start at 0 at each cooldown (no difference in the fit to
  #   the ten official re-spots; the reset itself is not traced). Spec note 11.41.
  # Tests:
  #   - server::pursuit::host::tests::a_caller_cooldown_after_a_respot_counts_seeing_time_afresh
  #       a cop keeps seeing through a re-spot; a second cooldown is started at 12.1 s: asserts the
  #       next re-spot 0.5 s later (12.6 s), not at once.
  @PUR-SPOT-009
  Scenario: Each cooldown starts with empty spotted times
    Given a cop has seen the racer for 2.0 s
    When a cooldown starts
    Then that cop's spotted time is 0 s

  # Evidence [TRACED, INFERRED]: TRACED - rule step 2: the EngineOff values apply below LowSpeed
  #   with the engine off; EBX TargetSpot: LowSpeed 10, EngineOff distances 15 / 90, EngineOff
  #   spotted times 2.0 / 6.0. INFERRED - when the engine counts as off (the spec note records
  #   only that the server treats it as always on), and the unit of the speed (as PUR-SPOT-001).
  #   Spec note 11.41.
  # Tests: none
  @PUR-SPOT-010 @not-built
  Scenario: With the engine off the racer is harder to spot
    Given the pursuit is in cooldown
    And the racer's speed is 5 m/s and its engine is off
    When the host works out the spotting distances
    Then the near distance is 15.0 m and the far distance is 90.0 m
    And the least spotted time is 2.0 s and the greatest is 6.0 s

  # Evidence [TRACED, OBSERVED]: TRACED - at a re-spot (0x14466d3fd) the cooldown update enables
  #   the racer's fine tracker (0x14466d40a) and charges Spotted (action 2) through the racer's
  #   limiter (0x1446305c0 at 0x14466d4b6). OBSERVED - drag ep2: re-spot at capture time 875.883; the
  #   Spotted action's fine is 100 (the spec note's fine table). Spec note 1.9, 11.24, 11.46.
  # Tests:
  #   - server::pursuit::tests::a_cooldown_refuses_fines_until_the_respot
  #       asserts a Spotted fine of 100 is charged after the re-spot and the total grows by 100.
  #   - server::net::players::pursuits::tests::a_respot_charges_the_spotted_fine
  #       the same through the world loop: asserts one Spotted 100 follows the re-spot.
  #   - server::pursuit::session::tests::a_fine_raised_in_the_cooldown_before_the_respot_in_the_same_tick_is_not_charged
  #       asserts a fine raised on a walk before the re-spot's is not charged, one after it is, and
  #       the re-spot's own Spotted goes through the limiter on its walk.
  @PUR-SPOT-011
  Scenario: A re-spot charges the Spotted fine
    Given the pursuit is in cooldown
    When the pursuit is re-spotted
    Then fines are charged again from that frame
    And the Spotted offence (fine 100) is put to the racer's fine limiter in that frame
    And it is charged unless the limiter refuses it, as for any other fine

  # Evidence [OBSERVED, TRACED]: OBSERVED - the re-spot's rows (drag ep2 rows 44145 and 44151; drag
  #   ep4 row 116900): pursuitstatsplb entity 1 [10], mode entity 1 [54, 56, 57], mode entity
  #   4 [8], the CopMap restored, per participant `18 m1` and `1 m0`, the timer stopped, and one
  #   mode entity 1 [3] per CopMap member in that row or the next (20 of 20 official re-spots).
  #   TRACED - the walk 0x14465d370 (event 0xeafec20f). Spec note 1.9, 11.46, 11.47.
  # Tests:
  #   - server::pursuit::session::tests::cooldown_and_respot_send_the_official_rows
  #       asserts the whole re-spot frame for drag ep2: stats [10], mode [54, 56, 57], entity 4 [8],
  #       CopMap [2257, 401], the list calls for 401 and 2257 with the timer stop, and two [3]s.
  @PUR-SPOT-012
  Scenario: The re-spot is told to the client in one frame
    Given a pursuit of racer 401 chased by cop 2257 is in cooldown
    When the pursuit is re-spotted
    Then the host tells the client, in that one frame, that the pursuit's statistics left the cooldown (event 10)
    And that the pursuit mode is back in the chase (its events 54, 56 and 57, and its fourth part's event 8)
    And that the list of chasing cops (CopMap) again names 2257 and 401
    And that racer 401 and cop 2257 each left the cooldown list and entered the escape list
    And that the cooldown timer stopped
    And one "chasing" event (event 3) for each of the two CopMap members

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14465d370 walks the cooldown state's own participant
  #   list (+0x1d0) and sends every member back, so the re-spot's CopMap is the cooldown list: the
  #   cops the cooldown took in, plus cops that joined during it, less any that left. The cops
  #   seeing the racer at the re-spot play no part. OBSERVED - 10 of 10 official re-spots restore
  #   the map the cooldown hid; drag ep4's third re-spot (+824.102) shows [401, 1947, 1632] although
  #   1632 last reported lost (+818.469). Spec note 11.45, 11.46.
  # Tests:
  #   - server::pursuit::session::tests::the_respot_shows_the_cop_map_the_cooldown_hid
  #       two cops chase, one lost the racer, the other re-spots: asserts the re-spot's CopMap
  #       names both.
  #   - server::pursuit::session::tests::a_seeing_cop_outside_the_cooldowns_list_is_not_on_the_respots_map
  #       a cop on the visibility map that never joined re-spots the pursuit: asserts it is not on
  #       the re-spot's CopMap.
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
  # Tests:
  #   - server::pursuit::session::tests::a_cop_retired_in_the_cooldown_is_not_on_the_respots_cop_map
  #       a hidden cop is retired during the cooldown: asserts the re-spot's CopMap leaves it out
  #       and no drop of it follows.
  #   - server::pursuit::session::tests::the_chase_interface_drops_a_hidden_cop_in_the_cooldown
  #       a hidden cop past the keep radius is dropped in the cooldown: asserts its list calls and
  #       that the re-spot leaves it off the CopMap.
  #   - server::net::players::pursuits::tests::a_hidden_cop_the_traffic_retires_in_the_cooldown_is_not_on_the_respots_map
  #       the same through the world loop with two cops: asserts the re-spot restores only the other.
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
  # Tests:
  #   - server::pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call
  #       TT020 ep4: asserts code 3 within 0.3 s of the capture's row time and the row's exact
  #       content: entity 5 [3], the list moves for both participants with the timer stop, the
  #       roadblockcollisionplb delete.
  #   - server::pursuit::tests::drag_ep2_escape_follows_the_official_order
  #       asserts the escape within 0.1 s of 993.081 and the result's outcome score 3.
  #   Missing: no test asserts the escape exactly one timer length after the cooldown's start;
  #   both allow 0.1 to 0.3 s around a capture row time, which is not the host's time.
  @PUR-END-001 @partial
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
  # Tests:
  #   - server::pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call
  #       asserts the end row comes 3.6 s (within 0.11 s) after code 3 and starts with Chase (0, 0).
  #       (It also asserts more of the row's content, which this draft could not ground in the
  #       spec note; see the end of this file.)
  #   Missing: 3.6 s exactly is not asserted (0.11 s allowed).
  @PUR-END-002 @partial
  Scenario: The chase is reported over 3.6 s after the escape
    Given the racer escaped (outcome code 3)
    When 3.6 s have passed
    Then the host tells the client the chase is over: Chase with value 0 and no participant

  # Evidence [OBSERVED]: the escape's REP is granted 3.5 s after code 3: 18 of 18 official escapes
  #   at +3.498 to +3.799 s; EBX evadedgamemodestateprefab
  #   fires pursuitscoring_escaped at 3.5 s. Spec note 1.9, 11.19.
  # Tests:
  #   - server::net::players::pursuits::tests::an_escape_rep_is_granted_three_and_a_half_seconds_after_the_code_3
  #       asserts nothing is granted in the outcome's frame or before code 3 + 3.5 s, and one
  #       grant on the first tick at or after it.
  @PUR-END-003
  Scenario: The escape's REP is granted 3.5 s after the escape
    Given the racer escaped (outcome code 3)
    When 3.5 s have passed
    Then the escape's REP is granted once
    And nothing was granted before that

  # Evidence [OBSERVED]: the mode is deleted 3.7 to 4.4 s after code 3, on the client's GameModeRoot
  #   selector 0 method 0 call (TT020 ep4: call at +32.841, deleted at +33.002; drag ep2: code 3 at
  #   993.081, deleted 996.884). Spec note 1.9.
  # Tests:
  #   - server::pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call
  #       asserts the mode, its vfx and stats ghosts are deleted in the frame of the client's call
  #       at +32.841, the session is finished and one result (escaped, score 3) went out.
  #   - server::pursuit::tests::drag_ep2_escape_follows_the_official_order
  #       asserts the deletion within 0.3 s of 996.884.
  @PUR-END-004
  Scenario: The mode is deleted when the client asks, after the end row
    Given the racer escaped and the end row was sent
    When the client asks the host to delete the mode (GameModeRoot call 0, method 0)
    Then the host deletes the mode and its vfx and stats objects
    And the pursuit's result has gone out exactly once, with outcome 3

# Not specified here, for want of exact evidence (spec note 11.42, 11.51, 11.53):
#   - which cops the crash detector's map holds (the server keeps every cop with a pose: INFERRED);
#   - the mode's per-frame floats during a cooldown (field 23 cooldown progress, field 25
#     Spottedness, field 54 nearest cop distance): observed, not decoded to a rule, not sent;
#   - CrashTimePenalty 15.0 (EBX): never observed in a capture;
#   - a chasing cop for which the host has no position: the server counts it as near (CONSTRUCTED);
#   - the cops' search goals sent at the cooldown start: spec note 1.9 names them without their content;
#   - Manu mode 4920's cooldown at +14.709, 2.8 s earlier than its last "lost" report allows, and two
#     more early ones (MRO 5418, long 5436): unexplained (HYPOTHESIS in spec note 11.2), so no rule;
#   - the rest of the end row 3.6 s after the escape (TargetVisibility cleared, the illegalactivityplb
#     deleted, the participants' leave calls): asserted by the server's test from its fixture, not
#     found in the spec note by this draft; to be grounded before it becomes a scenario;
#   - the comparison at exactly 40.0 m (roadblock radius): not recorded in the spec note.
#
# Retired IDs (never reused): PUR-COOL-006 (the TT020 replays; their rows are now evidence of
#   PUR-COOL-003 and PUR-COOL-004), PUR-COOL-007 (Manu 4920's +14.709; see the list above).
