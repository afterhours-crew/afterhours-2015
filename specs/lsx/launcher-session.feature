# Status: APPROVED 2026-12-07 0edb8a2fc1432cdf

Feature: Provide the configured local launcher session at game startup

  # Evidence [OBSERVED]: E871 event-02 and E878 startup-02, Launcher startup gates.
  # Both Windows runs reached the splash with the game's launcher requests handled locally.
  @LSX-SES-001
  Scenario: An established local launcher session returns the selected driver
    Given the local launcher service has an established session for a selected driver
    When the session requests its active driver profile
    Then the service returns the selected local account, persona and driver name
