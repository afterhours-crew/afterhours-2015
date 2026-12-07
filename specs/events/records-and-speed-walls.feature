# Status: APPROVED 2026-12-07 d221cc0de1a1b390

Feature: Story race results and the return to racing

  # Evidence [OBSERVED]: E1282, In The Driver's Seat on dd364dc. Race 1 sent progress for
  # the standard race and the client continued through the outro. E1280 crashed after its finish.
  @EVT-REC-001
  Scenario: Finishing Amy’s story race credits its ordinary Speedwall and lets the driver enter the next race
    Given the player has entered the story version of In The Driver's Seat
    When the player finishes and the race result is handed to the Speedwall
    Then the result identifies the standard race rather than a separate story-only race
    And the server releases the driver from the outro and accepts the next race in the same session
