# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Returning to the garage during an ordinary drive

  # Evidence [OBSERVED]: E866 and E867, three ordinary exits and returns with the same Mustang.
  # E879, E883's second Windows launcher run and the v0.3.0 Local Launcher guide corroborate the PageDown return.
  @GAR-RET-001
  Scenario: PageDown takes the same car through three garage round trips
    Given the player's active car is the Mustang
    When the player exits the garage and presses PageDown at the Enter Garage prompt
    Then the player arrives back in the garage with the Mustang
    When the player repeats that trip twice in the same session
    Then each return brings the player back to the garage with the same car
