# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Speed and Outlaw REP on the road

  # Evidence [OBSERVED]: E918 October 17 owner drive recorded fourteen Speed banks on 35 and 55 mph roads. E917 checked the 35 mph example against the installed scoring rules.
  @REP-SPD-001
  Scenario: Sustained speeding on a road with a posted limit earns Speed REP
    Given the driver is in free roam on a road with a posted speed limit
    When the driver maintains a qualifying speed above the posted limit and banks the driving award
    Then the driver's Speed REP increases

  # Evidence [OBSERVED]: E918 October 17 owner drive attributed four Outlaw banks to wrong-way driving or destruction; it did not separate the points per action.
  # E917 independently reproduced the wrong-way award against the installed rules.
  # Open: E918 does not establish how much Outlaw REP an isolated roadside smash earns.
  @REP-SPD-002
  Scenario: Sustained wrong-way driving earns Outlaw REP
    Given the player is in free roam on a road with a defined traffic direction and speed limit
    When the driver travels far and fast enough against the traffic direction to earn a wrong-way award, then banks it
    Then the driver's Outlaw REP increases
