# Status: DRAFT (not approved)

Feature: Show a donor reward in the parts inbox

  # Evidence [OBSERVED]: E1130, 612a1c3 preview. The owner saw the clutch in the inbox;
  # trying to claim it hung in this run. Only listing the reward was verified live.
  @ITM-CLM-001
  Scenario: The unclaimed donor clutch is available in the inbox
    Given the local save contains the unclaimed clutch reward from DonorCar_001
    When the player opens the parts inbox
    Then the clutch appears as an item available to claim
