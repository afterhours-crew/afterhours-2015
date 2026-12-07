# Status: APPROVED 2026-12-07 fab350e8d556e38e

Feature: Show unclaimed donor-car rewards in the parts inbox

  # Evidence [OBSERVED]: E1130, 612a1c3 preview. The owner saw the clutch in the inbox;
  # trying to claim it hung in this run. Only listing the reward was verified live.
  @ITM-CLM-001
  Scenario: A donor-car reward stays available to claim in the parts inbox
    Given the driver has collected a donor car and has an unclaimed part from it
    When the server reloads the driver's inventory
    Then it returns the same rewarded part as available to claim
