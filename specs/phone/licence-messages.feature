# Status: APPROVED 2026-12-07 54b808c7f477513d

Feature: Pre-order licence messages in the Underground inbox

  # Evidence [TRACED]: E1026 pre-order licence introduction and E912 restore, with independently constructed sender graphs.
  @PHO-LIC-001
  Scenario: The pre-order licence identifies the message, required objective and destination inbox
    Given the installed story defines a pre-order licence report for the parts-claim message
    When the server loads the phone rules for that licence report
    Then it associates the report with the required story objective, the pre-order parts-claim message and its Underground inbox

  # Evidence [OBSERVED]: E1026 reports the licence on the owned Intro logic and announces preorderclaimparts on the Underground manager; E912 restores it on a later login. The fixture commits the message through the account worker.
  @PHO-LIC-002
  Scenario: The driver’s pre-order licence adds one unread parts-claim message to the Underground inbox
    Given the driver has completed the intro objective for the pre-order message and has not received it
    When that driver’s game reports the pre-order licence during the intro
    Then the server saves one unread parts-claim message in the Underground inbox
    And it tells the game that a new Underground message has arrived
    And repeating the licence report cannot produce a second message
