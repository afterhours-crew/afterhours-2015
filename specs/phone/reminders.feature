# Status: DRAFT (not approved)

Feature: Remind the driver about an outstanding invitation

  # Evidence [TRACED]: E1288 story-save reminder gate and delayed sender, exercised against the timer scheduler.
  @PHO-REM-001
  Scenario: A reminder becomes due once after its authored delay
    Given an unread reminder is eligible when the session starts
    When its chosen delay expires while the gate is open
    Then that reminder is due once and a later evaluation does not queue it again

  # Evidence [TRACED]: E1288 story-save §5.5, invitation read and event eligibility gate.
  @PHO-REM-002
  Scenario: Closing the invitation's gate cancels its pending reminder
    Given reading an invitation has armed its reminder
    When the invitation becomes ineligible before the reminder deadline
    Then the pending timer is canceled and passing its former deadline sends nothing
