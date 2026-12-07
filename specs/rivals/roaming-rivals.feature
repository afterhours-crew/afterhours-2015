# Status: APPROVED 2026-12-07 e3f2bad61d6cf35e
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Seeing roaming rivals on the road and the map

  # Evidence [OBSERVED]: E989 October 19 owner drive on the v0.4.0 line; two independently roaming racers came near enough to appear as cars. E992 corroborates the handovers.
  @RIV-POP-001
  Scenario: A nearby roaming rival becomes a moving car in the driver’s game
    Given the server is moving a roaming rival more than 790 metres from the solo driver
    When the moving rival comes within 790 metres of the driver
    Then the server keeps updating the map position for that same rival
    And the server hands the driver’s game control of that rival’s car at its current road position, speed and direction
