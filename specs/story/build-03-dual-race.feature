# Status: DRAFT (not approved)

Feature: Build 03's combined Sprint 037 and Touge 010 objective and the Build 03 garage movie

  # Evidence [OBSERVED]: installed game content, missionprefabs/persisterdualevent and its instance in missionchapters/build03 (research records r37 build03-lane persisterdualevent.json and build03.json): two result reporters inside the prefab, one per race leg, each reads the categories of its own details (/Build_03_obj03_1, /Build_03_obj03_2); each leg's reported result is wired straight into that leg's persister, which saves 1 under its own stable ID; the prefab's Enabled input is the chapter's gate (invitation 309 read AND the combined objective active). [OBSERVED] Official Amy Medium flow 21 (r37 build03-lane dual-drive.json): narrative Sprint 037 (event 0xc120f490) then narrative Touge 010 (0xeaa7edb1), each first place.
  @STY-B3D-001
  Scenario: Each narrative race saves its own leg while the combined objective is open
    Given the driver has read Amy's invitation to Sprint 037 and Touge 010 and the combined objective is active
    When the driver finishes the narrative Sprint 037 or the narrative Touge 010 and the server attributes the result
    Then the server selects only that race's own saved leg for the combined objective

  # Evidence [OBSERVED]: installed game content, the same prefab: an And of the two persisters' positive values starts, on its true edge, the chapter's 1 s world-time Delay, whose output completes the combined objective. [OBSERVED] Official telemetry: the Touge 010 result at 4432 s, the combined objective at 4433 s; the Sprint 037 result at 4231 s left it incomplete. [INFERRED] The reverse order follows from the authored And; no capture played it.
  @STY-B3D-002
  Scenario: The combined objective is due one second after both legs are saved, in either order
    Given the combined objective is active and not completed
    When the saved state holds no leg, only one leg, or the same leg saved twice
    Then the combined objective is not due
    When the saved state holds both legs, saved in either order
    Then the combined objective is due one second later
    And an objective that is already completed or not active is never due

  # Evidence [OBSERVED]: installed game content, event categories (research r37 build03-lane after_gymkhana_categories.json and the installed test): sprint_race_037, touge_010 and touge_010_pres hold neither leg's category; only the narrative variants hold one each.
  @STY-B3D-003
  Scenario: The ordinary and Prestige races count for neither leg
    Given the driver has read Amy's invitation to Sprint 037 and Touge 010 and the combined objective is active
    When the driver finishes the ordinary Sprint 037, the ordinary Touge 010 or Prestige Touge 010
    Then the server selects no saved leg
    And a narrative race finished while the combined objective is closed is refused, and an ordinary one stays an ordinary attempt

  # Evidence [CONSTRUCTED]: a project rule, as for STY-B3M-006: the server answers a leg only from saved state it restores.
  @STY-B3D-004
  Scenario: The server refuses a two-race rule it cannot answer from the save
    Given prepared story content whose two-race rule names an unrestored saved value, one saved value for both legs, overlapping legs, a non-main objective or a gate that does not read the objective's activation
    When the server loads that content
    Then the server refuses the content

  # Evidence [OBSERVED]: installed game content, build03 chapter: the combined objective's completion activates FMV Delay (120 s world time, 0x24b50da3d5f617ac), whose completion activates BuildFMV04 (0x27feee8e500b3981); BuildFMV04's out-driving sender sends invitation 200 (build_03_pho_invitefmv_01, hash 663126669) after 30 s of driving; the composite video mission is enabled by main ghost field 178, ends on the client's native end (entity 1, event 562631) and completes with entity 79 event 21758796. [OBSERVED] Official flow 21 (r37 build03-lane third-capture.json): FMV Delay at 4553 s; 200 added at row 115534 and read at row 117020; Composite Enter 2,612,002 ms; native end reports from Enter +74.277 s; host stop 125 ms later; owner ACK 42 ms later; entity 79's completion 14 ms after leave.
  @STY-B3D-005
  Scenario: Build 03's garage movie follows the combined objective
    Given the server has prepared the installed story content
    When the combined objective is completed
    Then the 120 second FMV Delay runs, its completion activates Build 03's garage-movie objective, and Amy's garage invitation 200 is sent after 30 seconds of driving
    And reading it enables Build 03's garage movie, which ends on the game's native end and completes on entity 79's completion signal

  # Evidence [OBSERVED]: official flow 21 (r37 build03-lane third-capture.json): the client's movie completion (entity 79) at 2,686,616 ms, then flat 681 (build_04_obj01_pho_invite_01) added at row 138631, 10,088 ms later. Installed game content, missionchapters/build04: BuildFMV04's completion activates a 10 s world-time delay (0x270a5704593396bd), whose completion activates the objective (0x228dbcc9dd2ddd6c) whose activation sends 681.
  @STY-B3D-006
  Scenario: Amy's first Build 04 invitation follows Build 03's garage movie
    Given the server has prepared the installed story content
    When Build 03's garage movie is completed
    Then ten seconds later Amy's Build 04 invitation 681 is sent

  # Not covered yet (lane dualrace, awaiting a later lane): the session writing each leg's saved value with the race's result, the 1 s completion timer at run time, feedback 116 after Sprint 037, feedback 936 after the combined objective, the 830-credit ignition offer and its part message.
