# Status: DRAFT (not approved)

Feature: Receive the calls that advance Amy's opening story

  # Evidence [OBSERVED]: E1280 and E1282, owner runs. E1282 recorded Amy's opening
  # call. E1026 records the chapter messages scheduled after the prologue.
  @PHO-INV-001
  Scenario: Amy calls at the start of her story
    Given the prologue is complete and Amy's opening invitation is pending
    When the invitation becomes due while the player is in free roam
    Then the player receives Amy's opening call
