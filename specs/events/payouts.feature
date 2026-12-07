# Status: APPROVED 2026-12-07 4f6acf79b71be9fc

Feature: Award a payout on each completed race

  # Evidence [OBSERVED]: E994 Run 02 and E1283 Sprint 007 repeats. The maintained replay checks both the saved account and its race records.
  @EVT-PAY-001
  Scenario: Winning the same completed sprint again earns its full reward again
    Given the driver has already won In the Driver’s Seat
    When the driver wins the ordinary sprint again on two successive attempts
    Then each win adds $2,000 and the same full REP payout to the driver’s bank
    And each finish adds one attempt to the same race record and preserves the best finish
