# Status: APPROVED 2026-12-07 efd86195801c6f50

Feature: Reading terminal session results

  # Evidence [OBSERVED]: E884, Windows run on 2026-10-16, setup03; server v0.5.0
  # local launcher guide records the correction to the earlier mixed output.
  @LCH-CLI-001
  Scenario: Setup produces a single result for a caller requesting JSON
    Given the player has chosen a supported installation and a fresh data folder
    When setup completes successfully with JSON output requested
    Then the command exits with code 0 and its standard output is one final status object
    And progress is written to standard error

  # Evidence [OBSERVED]: Server v0.5.0 launcher command guide, JSON contract and exit codes;
  # launcher command check with an unused data directory.
  @LCH-CLI-002
  Scenario: Asking for status before the first session succeeds
    Given no session has ever used the selected data folder
    When the player asks the terminal for status
    Then the command exits with code 0 and reports that there is no Afterhours session

  # Evidence [OBSERVED]: Server v0.5.0 launcher command guide, Play and exit codes;
  # launcher command check with an unused data directory.
  @LCH-CLI-003
  Scenario: Play explains when there is no server to join
    Given no session has ever used the selected data folder
    When the player asks the terminal to play with JSON output
    Then the command exits with code 4 and tells the player to start a serving session

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, JSON contract, version record;
  # the release version command reports the available profile and session-history features.
  @LCH-CLI-004
  Scenario: A caller can discover profile and history support before requesting either
    When the caller requests the terminal launcher's version in JSON
    Then the result names the program version and lists profile and sessions among its capabilities
