# Status: DRAFT (not approved)

Feature: Keeping a game session and its server in the expected state

  # Evidence [OBSERVED]: E884, recovered garage and normal Alt+F4 on 2026-10-16;
  # server v0.5.0 local launcher guide, developer validation and current limits.
  @LCH-SES-001
  Scenario: Quitting a game started with its own local server ends the session
    Given the player used start on Windows and is in the saved garage
    When the player quits the game normally
    Then the launcher reports a finished session with exit code 0
    And the local server started for that session is no longer running

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, Play; the desktop v0.5.0
  # README also distinguishes returning to hosting from quitting a standalone game.
  @LCH-SES-002
  Scenario: Quitting a game joined to a serving session leaves the server ready
    Given the local server was already serving on Windows when the player chose play
    When the player quits that game normally
    Then the same session returns to ready and reports that its server is still running

  # Evidence [OBSERVED]: E884, interrupted ready Windows session on 2026-10-16,
  # before entering gameplay; server v0.5.0 local launcher guide, developer validation.
  @LCH-SES-003
  Scenario: A launcher interruption during startup is reported from a second terminal
    Given the Windows game session reached ready and the player has not entered gameplay
    When its supervising launcher process is stopped unexpectedly
    Then a separate status command reports the session as interrupted

  # Evidence [OBSERVED]: E884, stopped-account recovery and active-session refusal
  # on 2026-10-16; documented in the server v0.5.0 local launcher guide.
  @LCH-SES-004
  Scenario: A stopped save can be reselected twice without altering it
    Given the game and server have stopped and the selected driver record is missing
    And the player's saved driver still exists
    When the player recovers that driver and repeats the same recovery
    Then both requests succeed and the saved driver data is unchanged
