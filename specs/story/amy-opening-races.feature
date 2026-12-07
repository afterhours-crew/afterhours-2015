# Status: APPROVED 2026-12-07 b8f53a14b0decd4e

Feature: Finish Amy's first two races and continue the story

  # Evidence [OBSERVED]: E1282, owner run on dd364dc, 2026-11-02, "Amy A1 run E1282
  # recorded run", race 1. This run followed an earlier build that crashed after the finish.
  @AMY-RACE-001
  Scenario: In The Driver's Seat remains playable through the finish
    Given the player starts Amy's race In The Driver's Seat
    When the player drives the course through the finish
    Then the server sends updated race progress as the driver crosses checkpoints
    And the first race finishes and the player can continue to Amy's second race in the same session

  # Evidence [OBSERVED]: E1282 race 2, second attempt. On the first attempt the race
  # stalled while the owner led. The recorded finish followed a restart and letting Amy pass.
  # E1026 and E912 identify the two invitations as build_01_obj04_pho_invite02_goodresult_02 (win)
  # and build_01_obj04_pho_invite03_badresult_01 (loss).
  @AMY-RACE-002
  Scenario Outline: Amy's follow-up to Let's Heat Things Up reflects the race result
    Given the player completed In The Driver's Seat and started Let's Heat Things Up
    When the player completes the course with a <result>
    Then Amy sends the driver her follow-up invitation for <outcome>

    Examples:
      | result | outcome          |
      | win    | winning the race |
      | loss   | losing the race  |
