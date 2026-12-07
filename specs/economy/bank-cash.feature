# Status: APPROVED 2026-12-07 f985d4cab9aa5316

Feature: Keep the driver's bank balance consistent

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The bank service exercises spending the exact balance and spending more than is available.
  @ECO-BNK-001
  Scenario: A purchase cannot overdraw the driver's account
    Given the driver's current balance
    When a debit is requested
    Then an amount above the balance is refused and spending the exact balance leaves zero
