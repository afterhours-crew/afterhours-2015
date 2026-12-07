# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Keeping a REP level earned on the road

  # Evidence [OBSERVED]: E925 October 17, initial 9,000 REP, owner-driven threshold crossing and game/server restart; docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-LVL-001
  Scenario: A driver who earns level two keeps it after a restart
    Given the post-intro driver has 9,000 REP and has not yet reached level 2
    When the driver earns and banks enough driving REP to reach level 2
    Then the player reaches level 2
    When the game and server restart and the player continues with that driver
    Then the player's REP level is still 2
