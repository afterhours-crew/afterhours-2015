# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Speed and Outlaw REP on the road

  # Evidence [OBSERVED]: E918 October 17 owner drive recorded fourteen Speed banks on 35 and 55 mph roads. E917 checked the 35 mph example against the installed scoring rules.
  @REP-SPD-001
  Scenario: Sustained speeding on a road with a posted limit earns Speed REP
    Given the driver is in free roam on a road with a 35 mph speed limit
    When the driver sustains 30 metres per second (about 67 mph) for 10 seconds and banks the award
    Then the driver's Speed REP increases

  # Evidence [OBSERVED]: E918 October 17 owner drive attributed four Outlaw banks to wrong-way driving or destruction; it did not separate the points per action.
  @REP-SPD-002
  Scenario: Wrong-way and destructive driving earn Outlaw REP
    Given the player is driving in free roam on a road with oncoming traffic
    When the player drives the wrong way and smashes roadside objects during the drive
    Then the player earns Outlaw REP when the awards bank
