# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Tracking the driver's car on the minimap

  # Evidence [OBSERVED]: E870, first and second exits with a moving own-car marker and three ordinary garage round trips; docs/LOCAL-LAUNCHER.md at v0.3.0.
  @FRM-ACT-001
  Scenario: The own-car marker follows the driver after leaving the garage again
    Given the player is driving in free roam after an ordinary garage exit
    When the player drives along the road
    Then the minimap marker follows the player's car
    When the player returns to the garage, drives out again and moves along the road
    Then the minimap marker follows the car on the new drive
