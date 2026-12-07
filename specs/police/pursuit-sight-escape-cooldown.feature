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
    And "a blocking roadblock" is a roadblock of type Static, SuperStatic or Staggered that is deployed (state 2 or 3)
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
  @PUR-ESC-003
  Scenario: While the allowed time is above zero the hidden time stays full
    Given the allowed time is above 0 s
    And no cop sees the racer
    When a host frame of dt runs
    Then the allowed time falls by dt
    And the hidden time is 4.0 s

  # Evidence [TRACED]: escape update step 2: the hidden time is put back to 4.0 when the
  #   visibility entity's +0x214 is within 40 m; +0x214 is written at 0x144637724 from the
  #   RoadblockManager's 0x14474b800, the distance from the racer to the nearest roadblock entry in
  #   state 2 or 3 whose type is not Smashable (1) or Spikestrip (5). Spec note 11.42. The
  #   comparison at exactly 40.0 m is not recorded in the spec note.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       cop 300 m away, a roadblock distance of 40.0 m given to the host: asserts no cooldown in
  #       20 s (0.1 s frames). The distance is handed in as a number: that a deployed Static
  #       roadblock produces it (server::pursuit::roadblocks::Manager::target_distance) is not tested.
  @PUR-ESC-004 @partial
  Scenario: A blocking roadblock within 40 m keeps the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a deployed Static roadblock is 30.0 m from the racer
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
    And the nearest deployed Static roadblock is 40.5 m from the racer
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
    And a deployed <type> roadblock is 30.0 m from the racer
    And no other roadblock is within 40 m
    When a host frame of dt runs
    Then the hidden time falls by dt

    Examples:
      | type       |
      | Smashable  |
      | Spikestrip |

  # Evidence [TRACED]: 0x14474b800 takes only entries in state 2 or 3. Spec note 11.42.
  # Tests: none
  #   (as PUR-ESC-006: Manager::target_distance has no test.)
  @PUR-ESC-007 @untested
  Scenario: A roadblock that is not deployed does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer
    And a Static roadblock in a state other than 2 or 3 is 30.0 m from the racer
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
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       two seeing cops held at 10 m: asserts no cooldown in the first 5.0 s.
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
  @PUR-ESC-012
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
  @PUR-ESC-016
  Scenario: With no condition holding, the hidden time runs down and stops at zero
    Given the allowed time has run out
    And no blocking roadblock is within 40 m, no spotter is set and no chasing cop is within 250 m
    And the hidden time is 0.02 s
    When a host frame of 1/30 s runs
    Then the hidden time is 0 s

  # Evidence [TRACED, OBSERVED]: TRACED - dt is the frame's own time, so a frame after a host stall
  #   carries the whole gap. OBSERVED - MRO ep3: the host sent nothing from +274.408 to +275.409;
  #   the cop's last method 3 is at +274.853; the cooldown row is at +278.506, 0.35 s before
  #   "4.0 s after the last method 3". Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::sight_fixtures::the_traced_lost_sight_follows_every_official_cooldown_and_respot [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       MRO ep3 is one of its five episodes, with one frame at the stall's end carrying the gap;
  #       asserts the official +278.506 comes 0 to 0.35 s after the host's cooldown.
  @PUR-ESC-017
  Scenario: A frame after a host stall takes the whole stall off the hidden time
    Given the host ran no frame from +274.408 s to +275.409 s
    And the last seeing cop reported losing the racer at +274.853 s
    When the host runs its next frame at +275.409 s
    Then the hidden time falls by the whole 1.001 s in that frame
    And the cooldown starts before +278.853 s

  # Evidence [TRACED]: nothing but the escape update writes the hidden time (+0x348); a re-spot
  #   does not put it back, the next frame's update decides. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::a_respot_with_no_cop_near_cools_down_again_at_the_next_frame
  #       cooldown at 9.2 s, a re-spot forced at 9.6 s with no cop seeing: asserts a second
  #       cooldown starts at 9.6 s (the next frame finds the hidden time still at 0).
  @PUR-ESC-018
  Scenario: A re-spot does not refill the hidden time
    Given the pursuit is in cooldown and its hidden time is 0 s
    When the pursuit is re-spotted
    Then the hidden time is still 0 s
    And only the next host frame's escape update may put it back to 4.0 s

  # ----------------------------------------------------------------------------------------------
  # The visibility map (TargetVisibility entity) and the client's reports
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the host lists a cop with TargetVisibility method 0 at its join (drag ep4
  #   cop 4355, row 75591, together with GameModeRoot method 2 and RpcReferences method 0), and the
  #   creation cop with the mode (field 53). Spec note 11.42, 11.47.
  # Tests:
  #   - server::pursuit::session::tests::a_sighting_in_the_pursuit_joins_its_cop_to_the_cop_map
  #       drag ep4's cop 4355 joins at 18.9 s: asserts the join's frame is exactly the mode add
  #       (`0 m2`), the escape-list add (`1 m0`), the visibility-map add (`46 m0`), the chase count,
  #       the CopMap with 4355 and one [3]. The map's state after the add, and the creation cop's
  #       listing with the mode, are not asserted by any test.
  @PUR-VIS-001 @partial
  Scenario: The host puts a cop on the visibility map when it joins the pursuit
    When a cop joins the pursuit
    Then the host sends TargetVisibility method 0 naming that cop
    And the cop is on the visibility map in state 0

  # Evidence [TRACED]: client RPC method 2 (handler 0x144634230) looks the named participant up in
  #   the map (+0x1e0) and sets its state to 2. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::frames_apply_reports_at_arrival_and_refuse_bad_ones_singly
  #       asserts a method 2 on listed cop 1 is applied, and later that cop 2 is the one seeing cop.
  @PUR-VIS-002
  Scenario: A "sees" report sets a listed cop to seeing
    Given cop 1 is on the visibility map
    When the client sends TargetVisibility method 2 naming cop 1
    Then cop 1's state is 2 (seeing)

  # Evidence [TRACED]: client RPC method 3 (handler 0x144630e30) sets a listed participant's state
  #   to 1. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       cop 7 sees, then a method 3 at 5.0 s: asserts no cop is seeing afterwards.
  @PUR-VIS-003
  Scenario: A "lost" report sets a listed cop to lost
    Given cop 7 is on the visibility map and seeing
    When the client sends TargetVisibility method 3 naming cop 7
    Then cop 7's state is 1 (lost)

  # Evidence [TRACED]: methods 2 and 3 change a state only if the participant is in the map; a
  #   report on any other cop changes nothing. Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::frames_apply_reports_at_arrival_and_refuse_bad_ones_singly
  #       a method 2 naming cop 77, never listed: asserts the effect "not listed".
  @PUR-VIS-004
  Scenario: A report on a cop that is not on the visibility map changes nothing
    Given cop 77 is not on the visibility map
    When the client sends TargetVisibility method 2 naming cop 77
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
    Then the host sends TargetVisibility method 1 naming cop 8
    And cop 8 is not on the visibility map
    And a later method 2 naming cop 8 changes nothing

  # Evidence [TRACED]: client RPC method 4 (handler 0x144634140) sets the entity's +0x1c8 to the
  #   named participant, and clears it on the null reference (0x1446341c3). Spec note 11.42.
  # Tests:
  #   - server::pursuit::host::tests::each_traced_condition_keeps_the_hidden_time_full
  #       sets spotter 33, later sends the null reference: asserts the hidden time is held, then
  #       runs out 4.0 s after the clear (cooldown at 16.1 s).
  @PUR-VIS-006
  Scenario: Method 4 sets the spotter and the null reference clears it
    When the client sends TargetVisibility method 4 naming participant 33
    Then participant 33 is the spotter
    When the client sends TargetVisibility method 4 with the null reference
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
  #   (`0 m2`, `1 m0`, `46 m0`, then at once `1 m1`, `18 m0`, field 50 empty again, entity 1 [3]);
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
    And the CopMap (field 50) is sent empty again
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

  # Evidence [TRACED]: the flag set at 0x144607f1b is never cleared. Spec note 11.42.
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
  #       asserts the cooldown is decided on the very walk the hidden time reaches 0.
  @PUR-COOL-001
  Scenario: The cooldown starts in the frame the hidden time reaches zero
    Given the pursuit is active
    When a host frame leaves the hidden time at 0 s
    Then the cooldown starts in that frame

  # Evidence [INFERRED]: the traced path from the escape update to the cooldown start
  #   (0x14466afe9 -> 0x14466b00f) is described in spec note 11.42 and 11.53 with no test of the
  #   activation state; the state test (+0x37c) comes after it. No official episode has a hidden
  #   time run out before activation, so there is no capture row either way.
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

  # Evidence [OBSERVED]: pursuits no cop ever reports seeing cool down 9.0 to 9.1 s after creation
  #   (E1026 mode 985, Manu modes 1457 and 1897, MRO mode 2517); TT020 ep4 at +9.002. That is the
  #   allowed 5.0 s plus the hidden 4.0 s. Spec note 11.2, 11.42.
  # Tests:
  #   - server::pursuit::host::tests::an_unseen_pursuit_cools_down_nine_seconds_after_creation
  #       asserts 9.2 s on 0.1 s frames, which is the server's own arithmetic on a constructed
  #       grid, not the official 9.0 to 9.1 s.
  #   - server::pursuit::host::tests::tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time
  #       TT020 ep4's reports (hidden from +4.075): asserts the cooldown within 0.3 s of +9.002.
  @PUR-COOL-003 @partial
  Scenario: A pursuit no cop sees cools down 9.0 s after its creation
    Given no cop reports seeing the racer after the pursuit's creation
    And no blocking roadblock is within 40 m and no spotter is set
    When 9.0 s have passed since the creation
    Then the cooldown starts (official rows: 9.0 to 9.1 s after creation)

  # Evidence [OBSERVED]: drag ep2 (mode 2381): cop 2257's last report before the first cooldown is
  #   a method 3 at +46.482; cooldown row [47, 48, 50] at +50.700; re-spot row [54, 56, 57] at
  #   +52.202; last method 3 at +150.224; second cooldown at +154.399. Spec note 1.9, 11.42.
  # Tests:
  #   - server::pursuit::host::tests::drag_ep2_visibility_decides_both_cooldowns_and_the_respot
  #       replays the 18 reports with the cop held at a constructed 10 m: asserts two cooldowns
  #       within 0.3 s of +50.7 and +154.399, exactly one re-spot, and that it comes before +52.485.
  #   - server::pursuit::session::tests::cooldown_and_respot_send_the_official_rows
  #       asserts the cooldown row within 0.3 s of +50.7 and the re-spot row within 0.3 s of +52.202.
  #   - story: won-outlaw-01-chases / pursuit_order "milestone order", "cooldowns", "last cooldown"
  #       the story case's decoded episode against the drag ep2 fixture (the case fails at server
  #       dab0a0bd on a different row, the timer start; spec note 11.53).
  @PUR-COOL-004
  Scenario: Drag ep2 cools down twice and is re-spotted once
    Given the official visibility reports of drag ep2
    When the host runs the pursuit
    Then the first cooldown starts at +50.700 s
    And the pursuit is re-spotted at +52.202 s
    And the second cooldown starts at +154.399 s
    And there is no other cooldown or re-spot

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

  # Evidence [OBSERVED]: TT020 ep4 (mode 6892) cooldown at +9.002; ep5 (7108) at +10.998 after the
  #   last method 3 at +6.869; ep6 (7315) at +10.199 after the last method 3 at +6.104; each ends in
  #   code 3 20.0 s later (+29.004, +30.998, +30.198). Spec note 1.9.
  # Tests:
  #   - server::pursuit::host::tests::tt020_cooldowns_follow_the_creation_bound_or_the_hidden_time
  #       asserts each cooldown and each escape within 0.3 s of the official times.
  #   - story: won-time-trial-020-nar / pursuit_order "cooldowns", "last cooldown"
  #       the three TT020 fixtures (the case fails at server dab0a0bd; spec note 11.53).
  @PUR-COOL-006
  Scenario Outline: The TT020 pursuits cool down at the official times
    Given the official visibility reports of <episode>
    When the host runs the pursuit
    Then the cooldown starts at <cooldown> s
    And the racer escapes at <escape> s

    Examples:
      | episode   | cooldown | escape  |
      | TT020 ep4 | +9.002   | +29.004 |
      | TT020 ep5 | +10.998  | +30.998 |
      | TT020 ep6 | +10.199  | +30.198 |

  # Evidence [OBSERVED]: Manu mode 4920: the cooldown row is at +14.709, although the cop's method
  #   3 at +13.524 would allow it only from +17.5 if the cop were near. Whether the cop was beyond
  #   250 m is not known (no pose of it). Spec note 11.2, 11.42.
  # Tests: none
  #   (server::pursuit::host::tests::manu_4920_sees_the_racer_again_just_before_the_creation_bound
  #   asserts the server's +17.6 with the cop held at a constructed 10 m, and only that it is not
  #   before +14.709.)
  @PUR-COOL-007 @untested
  Scenario: Manu mode 4920 cools down at the official time
    Given the official visibility reports and cop positions of Manu mode 4920
    When the host runs the pursuit
    Then the cooldown starts at +14.709 s

  # Evidence [OBSERVED, TRACED]: OBSERVED - the cooldown's row: mode entity 1 events [47, 48, 50],
  #   pursuitstatsplb entity 1 [8], CopMap (field 50) empty, and per participant the list calls
  #   `1 m1` (leave the escape list) and `18 m0` (enter the cooldown list); drag ep2 row 44062, drag
  #   ep4 row 116853. TRACED - the walk 0x14465d440 (event 0xe9a0568e). Spec note 1.9, 11.46, 11.47.
  # Tests:
  #   - server::pursuit::session::tests::cooldown_and_respot_send_the_official_rows
  #       asserts the whole row for drag ep2: stats [8], mode [47, 48, 50], empty CopMap, the two
  #       list calls for the racer (401), the 10.0 s timer start, the two list calls for cop 2257.
  @PUR-COOL-008
  Scenario: The cooldown's start is sent as the official row
    Given a pursuit of racer 401 chased by cop 2257
    When the cooldown starts
    Then the host sends pursuitstatsplb entity 1 event [8]
    And the mode's entity 1 events [47, 48, 50]
    And the CopMap (field 50) empty
    And for racer 401 and for cop 2257: a remove from the escape list (selector 1 method 1) and an add to the cooldown list (selector 18 method 0)
    And the cooldown timer's start (selector 20 method 0)

  # Evidence [OBSERVED, INFERRED]: OBSERVED - from the last [47, 48, 50] to code 3: 10.0 s at heat 2
  #   (E1026 184.692 -> 194.691, 466.893 -> 476.995; Manu 245.286 -> 255.284, 293.984 -> 303.989,
  #   792.785 -> 802.785; MRO 544.950 -> 554.949), 15.0 s at heat 3 (drag 978.080 -> 993.081),
  #   20.0 to 20.1 s at heat 5 and 6 (MRO TT020 2950.080 -> 2970.082, 2988.882 -> 3008.882,
  #   3029.682 -> 3049.681; MRO 2740.575 -> 2760.676). INFERRED - the rule "5 + 5 x visual heat"
  #   read from EBX CooldownGameModeState.EvadeTime (curve (1, 10) -> (5, 30)); how the client
  #   evaluates the curve is not traced. Spec note 1.9. The heat 4 row (drag ep4, 15.0 s) is
  #   recorded only in the server's content test comment, not in spec note 1.9's list of rows.
  # Tests:
  #   - content::pursuit::tests::evade_time_follows_visual_heat
  #       asserts 10.0 s at heat 0 and 2, 15.0 at 3, 20.0 at 5 and 6, 30.0 at 9.
  #   - content::pursuit::tests::ranges_and_caps_bound_the_heat
  #       its last lines assert 15.0 s at heat 4 (drag ep4's fine total under the cap of 4).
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
      | 4    | 15.0    |
      | 5    | 20.0    |
      | 6    | 20.0    |

  # Evidence [TRACED, OBSERVED]: TRACED - the cooldown start disables the racer's fine tracker
  #   (0x14465d4a3). OBSERVED - offence reports inside a cooldown are not fined: E1026 mode 2386
  #   ObjectSmash at +21.626, Manu 1222 +24.53, 1457 +31.701, 1897 +17.352, MRO 5418 +288.089,
  #   6892 +10.209. Spec note 11.24.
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

  # ----------------------------------------------------------------------------------------------
  # The re-spot (cooldown state update)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: cooldown update 0x14466cfa0 (0x14466d0d2-0x14466d174): k = clamp((v - 10) /
  #   (50 - 10), 0, 1) for the racer's speed v (its vehicle's velocity length); MinD = 30 + 10 k,
  #   MaxD = 120 + 80 k. EBX TargetSpot: LowSpeed 10, HighSpeed 50, MinDistance 30 / 40,
  #   MaxDistance 120 / 200. Spec note 11.41.
  # Tests:
  #   - server::pursuit::host::tests::respot_fixtures::the_traced_respot_follows_the_official_respots [gated: AFTERHOURS_POLICE_POSES, AFTERHOURS_POLICE_FIXTURES]
  #       replays 13 official cooldowns with the official speeds and distances; asserts each of the
  #       10 re-spots comes within -0.5 to +0.1 s of the official one and the 3 that end in an
  #       outcome get none. Returns at once (passing) when the two variables are not set. The
  #       re-spot times depend on the distances; no test asserts the distances themselves, and no
  #       ungated test has a moving racer.
  @PUR-SPOT-001 @partial
  Scenario Outline: The spotting distances grow with the racer's speed
    Given the pursuit is in cooldown
    And the racer's speed is <speed>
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
  @PUR-SPOT-002 @partial
  Scenario: A cop beyond the far distance does not see the racer
    Given the pursuit is in cooldown and the racer is stopped
    And a cop that has not crashed last reported seeing the racer (method 2)
    And that cop is 121.0 m from the racer
    When a host frame of dt runs
    Then the cop's spotted time falls by dt, not below 0 s

  # Evidence [TRACED]: 0x14466d530: the spotted time grows by dt while the cop sees and shrinks by
  #   dt while it does not, kept within 0 and MaxSpottedTime 3.0 s. OBSERVED: drag ep2's re-spot at
  #   +52.202 comes before the second seeing stretch alone (from +51.985) reaches 0.5 s. Spec note 11.41.
  # Tests:
  #   - server::pursuit::host::tests::removed_cops_stop_seeing_and_spotting_time_accumulates
  #       a cop at 10 m sees for 0.3 s, is lost for 0.2 s, sees again: asserts the re-spot 0.4 s
  #       later (0.3 - 0.2 + 0.4 = 0.5 s), at 10.9 s.
  #   - server::pursuit::host::tests::drag_ep2_visibility_decides_both_cooldowns_and_the_respot
  #       asserts the re-spot comes before +52.485 (the second stretch's start + 0.5 s).
  @PUR-SPOT-003
  Scenario: The spotted time grows while a cop sees and shrinks while it does not
    Given the pursuit is in cooldown
    And a cop 10.0 m from the stopped racer has seen it for 0.3 s
    When the cop loses the racer for 0.2 s
    Then the cop's spotted time is 0.1 s
    When the cop sees the racer again for 0.4 s
    Then the cop's spotted time is 0.5 s

  # Evidence [TRACED]: 0x14466d530: closeness c = 1 - clamp((d - near) / (far - near), 0, 1);
  #   required time = 0.5 c + 3.0 (1 - c) (MinSpottedTime 0.5, MaxSpottedTime 3.0); the cop has
  #   spotted once spotted time / required time >= 1, and the first such cop re-spots the pursuit
  #   (0x14466d363). OBSERVED: the ten official re-spots (drag ep2 +52.202; drag ep3 +32.9, +44.002,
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
    Then the pursuit is not re-spotted by it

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
    Given the pursuit is in cooldown
    And a crashed cop 10.0 m from the racer last reported seeing it (method 2)
    When 3.0 s pass
    Then the pursuit is not re-spotted by that cop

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

  # Evidence [TRACED, INFERRED]: TRACED - below LowSpeed 10 with the engine off the distances are
  #   EngineOff 15 m and 90 m and the spotted times 2.0 s and 6.0 s (EBX TargetSpot; the branch in
  #   0x14466d0d2-0x14466d174). INFERRED - the engine flag (0x1441c86f0) reads "on" for a driven
  #   racer; the client does not report it. Spec note 11.41.
  # Tests: none
  @PUR-SPOT-010 @not-built
  Scenario: With the engine off the racer is harder to spot
    Given the pursuit is in cooldown
    And the racer's speed is below 10 and its engine is off
    When the host works out the spotting distances
    Then the near distance is 15.0 m and the far distance is 90.0 m
    And the least spotted time is 2.0 s and the greatest is 6.0 s

  # Evidence [TRACED, OBSERVED]: TRACED - at a re-spot (0x14466d3fd) the cooldown update enables
  #   the racer's fine tracker (0x14466d40a) and charges Spotted (action 2) through the racer's
  #   limiter (0x1446305c0 at 0x14466d4b6). OBSERVED - drag ep2: re-spot at capture time 875.883,
  #   Spotted 100 at 876.084. Spec note 11.24, 11.46.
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
    And a Spotted fine of 100 is charged

  # Evidence [OBSERVED, TRACED]: OBSERVED - the re-spot's rows (drag ep2 rows 44145, 44151, 44156;
  #   drag ep4 row 116900): pursuitstatsplb entity 1 [10], mode entity 1 [54, 56, 57], mode entity
  #   4 [8], the CopMap restored, per participant `18 m1` and `1 m0`, the timer stopped (selector 20
  #   method 1), and one mode entity 1 [3] per CopMap member in that row or the next (20 of 20
  #   official re-spots). TRACED - the walk 0x14465d370 (event 0xeafec20f). Spec note 1.9, 11.46, 11.47.
  # Tests:
  #   - server::pursuit::session::tests::cooldown_and_respot_send_the_official_rows
  #       asserts the whole re-spot frame for drag ep2: stats [10], mode [54, 56, 57], entity 4 [8],
  #       CopMap [2257, 401], the list calls for 401 and 2257 with the timer stop, and two [3]s.
  @PUR-SPOT-012
  Scenario: The re-spot is sent as the official rows
    Given a pursuit of racer 401 chased by cop 2257 is in cooldown
    When the pursuit is re-spotted
    Then the host sends pursuitstatsplb entity 1 event [10]
    And the mode's entity 1 events [54, 56, 57] and entity 4 event [8]
    And the CopMap (field 50) naming 2257 and 401
    And for racer 401 and for cop 2257: a remove from the cooldown list (selector 18 method 1) and an add to the escape list (selector 1 method 0)
    And the cooldown timer's stop (selector 20 method 1)
    And one mode entity 1 event [3] for each of the two CopMap members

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
  #   - server::pursuit::session::tests::every_official_respot_shows_the_cop_map_its_cooldown_hid [gated: AFTERHOURS_POLICE_FIXTURES]
  #       checks the official data only (10 re-spots); by its own comment it passes on any server code.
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
  #   stops. TT020 ep4 row 154408 (+29.004); drag ep2 capture time 993.081. Spec note 1.9, 11.51.
  # Tests:
  #   - server::pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call
  #       TT020 ep4: asserts code 3 within 0.3 s of +29.004 and the row's exact content: entity 5
  #       [3], the list moves for 377 and 6866 with the timer stop, the roadblockcollisionplb delete.
  #   - server::pursuit::tests::drag_ep2_escape_follows_the_official_order
  #       asserts the escape within 0.1 s of 993.081 and the result's outcome score 3.
  @PUR-END-001
  Scenario: When the cooldown timer runs out the racer has escaped
    Given the pursuit is in cooldown with a timer of 20.0 s
    And the pursuit is not re-spotted
    When 20.0 s have passed since the cooldown started
    Then the host sends LOGIC entity 5 event [3] (outcome code 3)
    And every participant moves from the cooldown list to the evaded list
    And the cooldown timer is stopped
    And the roadblockcollisionplb is deleted in the same row

  # Evidence [OBSERVED]: Chase (field 14) goes to value 0 and participant 0 about 3.6 s after code 3
  #   (drag 996.687 row 50533; MRO 2764.276); EBX evadedgamemodestateprefab runs a 3.6 s Sequence.
  #   The end row also clears TargetVisibility (field 53), deletes the illegalactivityplb and sends
  #   the participants' leave calls (TT020 ep4 row 154615). Spec note 1.6, 1.9, 11.51.
  # Tests:
  #   - server::pursuit::session::tests::escape_sends_code_3_the_end_row_and_deletes_on_the_client_call
  #       asserts the end row comes 3.6 s (within 0.11 s) after code 3, starts with Chase (0, 0),
  #       TargetVisibility cleared and the illegalactivityplb delete, and carries the list calls of
  #       row 154615 in order.
  @PUR-END-002
  Scenario: The pursuit's end row follows 3.6 s after the escape
    Given the racer escaped (outcome code 3)
    When 3.6 s have passed
    Then the host sends Chase (field 14) with value 0 and participant 0
    And TargetVisibility (field 53) cleared
    And the illegalactivityplb is deleted
    And every participant leaves the evaded list and the mode

  # Evidence [OBSERVED]: the escape's REP is granted 3.5 s after code 3: 18 of 18 official escapes
  #   at +3.498 to +3.799 s (E1026 ep3 rows 24604 -> 24793, +3.498); EBX evadedgamemodestateprefab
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
    When the client calls GameModeRoot selector 0 method 0
    Then the host deletes the mode and its vfx and stats objects
    And the pursuit's result has gone out exactly once, with outcome 3

# Not specified here, for want of exact evidence (spec note 11.42, 11.51, 11.53):
#   - which cops the crash detector's map holds (the server keeps every cop with a pose: INFERRED);
#   - the mode's per-frame floats during a cooldown (field 23 cooldown progress, field 25
#     Spottedness, field 54 nearest cop distance): observed, not decoded to a rule, not sent;
#   - CrashTimePenalty 15.0 (EBX): never observed in a capture;
#   - a chasing cop for which the host has no position: the server counts it as near (CONSTRUCTED).
