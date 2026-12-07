# Status: APPROVED 2026-12-07 7e0a1606c542735b

Feature: Remind the driver about an outstanding invitation

  # Evidence [TRACED]: E1288 story-save reminder gate and delayed sender, exercised against the timer scheduler.
  @PHO-REM-001
  Scenario: A read invitation with an active objective makes its reminder due once after the delay
    Given the driver opens a session with the invitation already read, its objective active and its reminder still outstanding
    When the reminder’s delay of 20 to 30 minutes of world time expires with that objective still active
    Then the reminder becomes due at that deadline
    And a later check does not queue the same reminder twice

  # Evidence [TRACED]: E1288 story-save §5.5, invitation read and event eligibility gate.
  @PHO-REM-002
  Scenario: Closing the invitation's gate cancels its pending reminder
    Given reading an invitation has armed its reminder
    When the invitation becomes ineligible before the reminder deadline
    Then the pending timer is canceled and passing its former deadline sends nothing
