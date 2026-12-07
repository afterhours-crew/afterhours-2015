# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Returning to the garage during an ordinary drive

  # Evidence [OBSERVED]: E866 and E867, three ordinary exits and returns with the same Mustang.
  # E879, E883's second Windows launcher run and the v0.3.0 Local Launcher guide corroborate the PageDown return.
  @GAR-RET-001
  Scenario: Returning to the garage preserves the active car on successive trips
    Given the player has an active car in the garage
    When the player exits the garage and uses the Enter Garage prompt on returning
    Then the player arrives back in the garage with the car they drove
    When the player leaves and returns again in the same session
    Then each return brings the player back to the garage with the same car
