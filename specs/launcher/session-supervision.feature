# Status: DRAFT (not approved)

Feature: Keeping a game session and its server in the expected state

  # Evidence [OBSERVED]: E884, recovered garage and normal Alt+F4 on 2026-10-16;
  # server v0.5.0 local launcher guide, developer validation and current limits.
  @LCH-SES-001
  Scenario: Quitting a game started with its own local server ends the session
    Given the player is playing a Windows game started with its own local server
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
  Scenario: A separate terminal reports loss of the active session's supervisor
    Given a local session is ready under its supervising launcher
    When its supervising launcher process is stopped unexpectedly
    Then a separate status command reports the session as interrupted

  # Evidence [OBSERVED]: E884, stopped-account recovery and active-session refusal
  # on 2026-10-16; documented in the server v0.5.0 local launcher guide.
  @LCH-SES-004
  Scenario: Recovering a stopped driver's save is repeatable and preserves progress
    Given the game and server have stopped and the selected driver record is missing
    And the player's saved driver still exists
    When the player recovers that driver and repeats the same recovery
    Then each request selects the same driver and preserves the saved data
