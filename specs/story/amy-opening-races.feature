# Status: DRAFT (not approved)

Feature: Finish Amy's first two races and continue the story

  # Evidence [OBSERVED]: E1282, owner run on dd364dc, 2026-11-02, "Amy A1 run E1282
  # recorded run", race 1. This run followed an earlier build that crashed after the finish.
  @AMY-RACE-001
  Scenario: In The Driver's Seat remains playable through the finish
    Given the player starts Amy's race In The Driver's Seat
    When the player drives the course through the finish
    Then the player's race position and next waypoint update during the race
    And the first race finishes and the player can continue to Amy's second race in the same session

  # Evidence [OBSERVED]: E1282 race 2, second attempt. On the first attempt the race
  # stalled while the owner led. The recorded finish followed a restart and letting Amy pass.
  @AMY-RACE-002
  Scenario: Finishing Let's Heat Things Up opens the next story step
    Given the player completed In The Driver's Seat and restarted Let's Heat Things Up after the stalled attempt
    When the player lets Amy pass, reaches the remaining checkpoints and finishes the second race
    Then the Amy and Manu call arrives and further events become available on the map
