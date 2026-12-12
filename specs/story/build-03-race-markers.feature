# Status: DRAFT (not approved)

Feature: Build 03 race switches after Amy's invitation to Sprint 037 and Touge 010

  # Evidence [OBSERVED]: the official Amy Medium career capture, main progression ghost entity 274 (research record r37 build03-map-official.json, 149,055 rows, 394 fields): 164 ms after the read of Amy's invitation 309 (build_03_obj03_pho_invite01_01) one entity update turns fields 177, 179 and 180 on. [READ] The installed build03 chapter (research record r37 build03-map-graph.json): field 177 is the invitation's read AND the combined Sprint 037 / Touge 010 objective active; 179 (Touge 010) and 180 (Sprint 037) are that gate AND NOT the race leg's saved positive integer.
  @STY-B3M-001
  Scenario: Reading Amy's invitation to the two races turns on the Build 03 switch and both race switches
    Given the driver has Amy's combined Sprint 037 and Touge 010 objective active and has not read her invitation to the two races
    When the driver reads the invitation and the server saves that change
    Then the server tells the game in one update that the Build 03 switch, the Touge 010 switch and the Sprint 037 switch are now true

  # Evidence [OBSERVED]: the same capture: winning Sprint 037 turns off only field 180 in its result packet, then winning Touge 010 turns off only field 179 in its result packet. [INFERRED] The reverse order (Touge 010 first) follows from the authored rule in r37 build03-map-graph.json; no capture played it.
  @STY-B3M-002
  Scenario Outline: Winning one of the two races turns off only that race's switch
    Given the driver has read Amy's invitation to the two races and has won neither race
    When the driver wins <race> and the server saves that race's result
    Then the server tells the game in one update that only the <race> switch is now false
    And the <other> switch and the Build 03 switch stay true

    Examples:
      | race       | other      |
      | Sprint 037 | Touge 010  |
      | Touge 010  | Sprint 037 |

  # Evidence [OBSERVED]: the same capture: 904 ms after Touge 010's result packet, with both races won, field 177 turns off when the combined objective completes.
  @STY-B3M-003
  Scenario: Completing the combined objective turns off the Build 03 switch
    Given the driver has won both races, so only the Build 03 switch is still true
    When the combined objective is completed and the server saves that change
    Then the server tells the game that the Build 03 switch is now false

  # Evidence [INFERRED]: the installed graph (r37 build03-map-graph.json) reads each leg's saved integer as a positive-value test; the research saved-state matrix (r37 build03-saved-fields.json, 72 committed and reopened account states over the nine installed pairs) checks missing, zero, negative and positive values.
  @STY-B3M-004
  Scenario: Only a positive saved race result counts as a win
    Given the driver has read Amy's invitation to the two races and the combined objective is active
    When a race's saved result is missing, zero or negative
    Then that race's switch stays true
    When that race's saved result is positive
    Then that race's switch is false

  # Evidence [INFERRED]: the restoration model of STY-SYN-002 with the race leg integers, which the main branch's restoration owns (r37 build03-compiler.json restoration_ints).
  @STY-B3M-005
  Scenario: A new session shows the race switches from the save
    Given the driver's save records the invitation as read, the combined objective as active and Sprint 037 as won
    When the server starts a new world session for that driver
    Then the initial story state sent to the game shows the Build 03 and Touge 010 switches as true and the Sprint 037 switch as false
    And the next update does not announce them again

  # Evidence [CONSTRUCTED]: a project rule: the server answers a switch only from saved state it restores, so a switch reading a saved integer that no story branch restores (an unknown ID, or an objective's ID) makes the prepared content invalid.
  @STY-B3M-006
  Scenario: The server refuses race switches that read a saved value the story does not restore
    Given prepared story content in which a race switch reads a saved value that no story branch restores
    When the server loads that content
    Then the server refuses the content

  # Evidence [OBSERVED]: installed game content, the main progression branch (research record r37 build03-compiler.json): 18 Bool roles read a saved race-leg integer, in nine pairs (fields 49/50, 60/61, 74/75, 85/86, 95/96, 109/110, 179/180, 217/218, 279/280); each pair shares one objective and one invitation, and every integer has a main restoration owner. Only Build 03's pair 179/180 has an official capture (above).
  @STY-B3M-007
  Scenario: Every installed pair of race switches follows the same rule
    Given the supported game installation
    When the server prepares its story content
    Then the story has 18 race switches in nine pairs, each true only while its pair's invitation is read, its pair's objective is active and its own race's saved result is not positive
