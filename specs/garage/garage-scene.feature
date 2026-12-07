# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Returning to a saved garage from the main menu

  # Evidence [OBSERVED]: E875 and E879, existing-account Windows runs; docs/LOCAL-LAUNCHER.md at v0.3.0 and v0.5.0.
  @GAR-SCN-001
  Scenario: An existing driver sees their saved car
    Given the driver has a saved active car and has reached the main menu
    When the driver continues into the game
    Then the garage opens with the saved active car on display
