# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Seeing roaming rivals on the road and the map

  # Evidence [OBSERVED]: E989 October 19 owner drive on the v0.4.0 line; two independently roaming racers came near enough to appear as cars. E992 corroborates the handovers.
  @RIV-POP-001
  Scenario: A roaming rival keeps its location and becomes a moving car near the driver
    Given the server has activated an out-of-range roaming rival for a solo driver
    When the roaming rival moves along its road and comes within simulation range
    Then the rival’s published location follows its progress under the same participant
    And the server delegates that participant’s car at the moving road position and velocity
