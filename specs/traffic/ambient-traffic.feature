# Status: APPROVED 2026-12-07 b19439b19d2afe6a
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Meeting ordinary traffic in free roam

  # Evidence [OBSERVED]: E962, E982 and E992 owner drives, traffic positions and moving/stationary observations, on the line shipped in v0.4.0.
  @TRF-POP-001
  Scenario: Nearby traffic keeps its route when the driver stops
    Given the server assigns a road route to a traffic car while the driver is moving
    When the driver stops nearby and the controlling game continues reporting that traffic car’s movement
    Then the same game still controls the same traffic car and the car keeps its original route
    And the server accepts its new position, speed and direction while the driver stays stopped
