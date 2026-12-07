# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Meeting ordinary traffic in free roam

  # Evidence [OBSERVED]: E962, E982 and E992 owner drives, traffic positions and moving/stationary observations, on the line shipped in v0.4.0.
  @TRF-POP-001
  Scenario: Traffic cars keep their road goals and continue reporting while the driver stops
    Given the server spawns an ordinary traffic car with a road goal while the driver is moving
    When the driver stops nearby and the controlling client reports that traffic car moving along the road
    Then the same traffic car and its simulation authority remain active
    And the server accepts its new position and velocity while the driver is stationary
