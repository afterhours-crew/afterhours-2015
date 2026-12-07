# Status: APPROVED 2026-12-07 e5bdf356e6cc1867

Feature: Receive the calls that advance Amy's opening story

  # Evidence [OBSERVED]: E1280 and E1282, owner runs. E1282 recorded Amy's opening
  # call. The installed build01 objective starts its 480-second delay when the intro completes.
  # The E1026 official career recording places Amy's invitation about 479.9 seconds after completion.
  @PHO-INV-001
  Scenario: Amy calls at the start of her story
    Given the prologue is complete and Amy's opening invitation is pending
    When the 480-second world-time delay from prologue completion expires during free roam
    Then the player receives Amy's opening call
