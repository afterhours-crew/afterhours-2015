# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Meeting ordinary traffic in free roam

  # Evidence [OBSERVED]: E962, E982 and E992 owner drives, traffic positions and moving/stationary observations, on the line shipped in v0.4.0.
  @TRF-POP-001
  Scenario: Ordinary traffic drives past a moving or stopped player
    Given traffic is enabled and the player is driving on a city road
    When the player encounters traffic and then stops beside the road
    Then ordinary traffic cars are present while the player drives
    And traffic cars continue to move while the player's car is stationary

  # Evidence [OBSERVED]: E982 October 19 owner report. Traffic stopped after a collision and then drove on; repeated impacts sometimes left the other car stationary.
  @TRF-POP-002
  Scenario: A traffic car resumes driving after a single impact
    Given an ordinary traffic car is moving on the road in free roam
    When the player's car hits it once and it stops with the road ahead clear
    Then the traffic car resumes driving
