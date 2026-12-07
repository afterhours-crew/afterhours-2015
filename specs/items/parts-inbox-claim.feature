# Status: DRAFT (not approved)

Feature: Show unclaimed donor-car rewards in the parts inbox

  # Evidence [OBSERVED]: E1130, 612a1c3 preview. The owner saw the clutch in the inbox;
  # trying to claim it hung in this run. Only listing the reward was verified live.
  @ITM-CLM-001
  Scenario: A donor-car reward stays available to claim in the parts inbox
    Given the driver has collected a donor car and has an unclaimed part from it
    When the player opens the parts inbox
    Then the rewarded part appears as an item available to claim
