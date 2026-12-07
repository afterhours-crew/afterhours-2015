# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The entrance prompt on a return visit to the garage

  # Evidence [OBSERVED]: E866 and E867, drive-away and reverse approach after an ordinary garage visit. E1282 recorded a separate failure after an in-race Restart.
  @GAR-SPAWN-001
  Scenario: Driving out of the entrance and back changes the garage prompt
    Given the player has returned to the garage and driven out again without entering an event
    And the stationary car by the entrance shows the Enter Garage prompt with PageDown
    When the player drives clear of the entrance
    Then the prompt disappears
    When the player reverses back into the entrance
    Then the Enter Garage prompt appears again
