# Status: DRAFT (not approved)

Feature: Receive the calls that advance Amy's opening story

  # Evidence [OBSERVED]: E1280 and E1282, owner runs. E1282 recorded Amy's opening
  # call and the joint call and additional map events after the second finish.
  @PHO-INV-001
  Scenario: Amy calls at the start of her story
    Given the local career has reached Amy's opening story after the prologue
    When the player enters free roam for that story
    Then the player receives Amy's opening call
