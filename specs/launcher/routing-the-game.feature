# Status: DRAFT (not approved)

Feature: Playing on the local server selected by the terminal launcher

  # Evidence [OBSERVED]: E883, Windows Rust launcher on 2026-10-16, second launch:
  # ready at 05:03:24Z; the player pressed Space at 05:04:10Z. Server v0.5.0
  # docs/LOCAL-LAUNCHER.md tells the player to wait for Ready to play before pressing Space.
  @LCH-RTE-001
  Scenario: The local session can become ready before the player continues from the splash
    Given the player starts the supported Windows game against the local server
    When the connection is ready and the player has not yet pressed Space
    Then the launcher reports Ready to play and the player can continue from the splash
