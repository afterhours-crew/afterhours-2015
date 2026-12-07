# Status: APPROVED 2026-12-07 38362a1bb98990cd
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Buying and keeping rewards unlocked by driving REP

  # Evidence [OBSERVED]: E926 official level-up and E927 owner drive from 20,950 REP; both tire offers arrived and one was bought and fitted in the garage.
  @REP-UNL-001
  Scenario: The level-three tires can be bought in the same session
    Given a driver just below level 3 has already loaded their garage inventory
    When the driver earns level 3 in free roam and returns to the garage
    Then the level-three tires are available to buy during that session
    And the player can buy and fit one of those tires

  # Evidence [OBSERVED]: E933 owner applied the Speedhunters heart after a Perfect Nitrous threshold crossing and verified the decal after restarting; docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-UNL-002
  Scenario: The level-61 decal pack is granted during the drive and survives restart
    Given the driver is below level 61 and does not own its decal pack
    When driving REP takes the driver to level 61
    Then the inventory update grants the player the owned level-61 decal pack
    When the game and server restart
    Then the player’s reloaded inventory still contains the same owned decal pack

  # Evidence [OBSERVED]: E925 October 17, level-two grant, restarted game and server, followed by purchase and fitting of the granted air intake.
  @REP-UNL-003
  Scenario: The level-two air intake is available after restarting
    Given the driver has earned level 2 for the first time in free roam
    When the player restarts the game and server and opens the garage parts shop
    Then the level-two air intake is available to buy and fit

  # Evidence [OBSERVED]: E933 October 18, the tire purchase and replacement offer were delivered 200 ms apart while the player remained in the garage. Both records survived restart.
  @REP-UNL-004
  Scenario: A purchased level-three tire gets a new offer without another REP award
    Given a player who has reached level 3 still has an unpurchased level-three tire offer
    When the player purchases that tire in the garage
    Then the purchased tire belongs to the car and another offer for the same tire becomes available before the next REP award
    When the game and server restart
    Then the purchased tire and its replacement offer are both retained
