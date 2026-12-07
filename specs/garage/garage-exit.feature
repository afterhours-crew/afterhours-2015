# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Driving the selected garage car into the world

  # Evidence [OBSERVED]: E866 and E867, three exits with the same Mustang on October 13; v0.3.0 garage loop.
  @GAR-EXIT-001
  Scenario: Exit Garage puts the player behind the wheel of the selected car
    Given the player's active Mustang is on display in the garage
    When the player chooses Exit Garage and the roll-out finishes
    Then the player can drive that Mustang in free roam
