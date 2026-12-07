# Status: DRAFT (not approved)

Feature: Resolve messages granted by a reported licence

  # Evidence [TRACED]: E1026 pre-order licence introduction and E912 restore, with independently constructed sender graphs.
  @PHO-LIC-001
  Scenario: Only an authored licence sender can select its message and delivery manager
    Given the installed story defines a sender tied to a licence report
    When the server resolves that sender
    Then it identifies the report, gating objective, message and manager specified by the sender

  # Evidence [OBSERVED]: E1026 reports the licence on the owned Intro logic and announces preorderclaimparts on the Underground manager; E912 restores it on a later login. The fixture commits the message through the account worker.
  @PHO-LIC-002
  Scenario: The owned licence report releases one unread pre-order message on the Underground manager
    Given the driver has completed the intro objective for the pre-order message and has not received it
    When the driver’s intro logic reports the pre-order licence
    Then the server stores one unread pre-order message in the Underground inbox and announces it on that manager
    And repeating the licence report cannot produce a second message
