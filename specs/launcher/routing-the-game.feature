# Status: APPROVED 2026-12-07 94d2f5bec3dfd8be

Feature: Playing on the local server selected by the terminal launcher

  # Evidence [OBSERVED]: E883, Windows Rust launcher on 2026-10-16, second launch:
  # ready at 05:03:24Z; the player pressed Space at 05:04:10Z. Server v0.5.0
  # docs/LOCAL-LAUNCHER.md tells the player to wait for Ready to play before pressing Space.
  @LCH-RTE-001
  Scenario: The launcher announces when it is safe to continue from the splash
    Given the local server is running and the launcher is starting a game session
    When the game reports its local connection is ready
    Then the launcher completes local routing before reporting ready and prompting the player to press Space
