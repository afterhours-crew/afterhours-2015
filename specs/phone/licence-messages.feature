# Status: DRAFT (not approved)

Feature: Resolve messages granted by a reported licence

  # Evidence [TRACED]: E1026 pre-order licence introduction and E912 restore, with independently constructed sender graphs.
  @PHO-LIC-001
  Scenario: Only an authored licence sender can select its message and delivery manager
    Given the installed story defines a sender tied to a licence report
    When the server resolves that sender
    Then it identifies the report, gating objective, message and manager specified by the sender
