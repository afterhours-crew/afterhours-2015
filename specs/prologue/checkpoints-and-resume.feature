# Status: APPROVED 2026-12-07 9d44ad96032a6859

Feature: Resume a completed prologue with the same career

  # Evidence [OBSERVED]: E1263 actual client restart on e44214a, 2026-10-29, after the
  # E1261 Civic journey. The closed-save comparison retained completion, the selected
  # Civic and all objective rows. The owner drove out and returned.
  @PRO-SAVE-001
  Scenario: Restarting a completed prologue returns to the ordinary garage
    Given the player finished the prologue and reached the ordinary garage with their chosen starter
    When a new session loads that save
    Then the same car is still selected and the prologue is still complete
    And the player can drive out and return without replaying the opening
