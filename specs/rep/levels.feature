# Status: APPROVED 2026-12-07 04412fa9ba2d6b1c
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Keeping a REP level earned on the road

  # Evidence [OBSERVED]: E925 October 17, initial 9,000 REP, owner-driven threshold crossing and game/server restart; docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-LVL-001
  Scenario: Banked driving REP raises the driver's level across a threshold and survives restart
    Given the driver's saved REP is below the next level threshold
    When the driver earns and banks driving REP that crosses the threshold
    Then the player's REP level advances to the newly earned level
    When the game and server restart and the player continues with that driver
    Then the driver retains the banked REP and the newly earned level
