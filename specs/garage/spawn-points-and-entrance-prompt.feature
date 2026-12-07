# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The entrance prompt on a return visit to the garage

  # Evidence [OBSERVED]: E866 and E867, drive-away and reverse approach after an ordinary garage visit. E1282 recorded a separate failure after an in-race Restart.
  @GAR-SPAWN-001
  Scenario: The Enter Garage prompt follows the car into and out of the entrance
    Given the player is in ordinary free roam near the garage entrance
    And the car is inside the entrance and the Enter Garage prompt is visible
    When the player drives clear of the entrance
    Then the prompt disappears
    When the player drives back into the entrance
    Then the Enter Garage prompt appears again
