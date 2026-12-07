# Status: APPROVED 2026-12-07 d83ed872e247d0d9
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Returning to a saved garage from the main menu

  # Evidence [OBSERVED]: E875 and E879, existing-account Windows runs; docs/LOCAL-LAUNCHER.md at v0.3.0 and v0.5.0.
  @GAR-SCN-001
  Scenario: Returning to the garage restores the driver's active car
    Given the driver's garage has a saved active car with a custom finish
    When the server loads that driver's garage
    Then the server sends the driver’s game the active car with its saved finish and offers to load that car exactly once
