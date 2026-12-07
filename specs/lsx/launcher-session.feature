# Status: DRAFT (not approved)

Feature: Reach the game splash with the project launcher

  # Evidence [OBSERVED]: E871 event-02 and E878 startup-02, Launcher startup gates.
  # Both Windows runs reached the splash with the game's launcher requests handled locally.
  @LSX-SES-001
  Scenario: Starting a previously activated installation reaches the splash
    Given the supported Windows game is already activated and EA Desktop is closed
    When the player starts the game using the local project launcher
    Then the game receives its local launcher session and displays Press Space to Continue
