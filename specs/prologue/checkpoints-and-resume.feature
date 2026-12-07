# Status: DRAFT (not approved)

Feature: Resume a completed prologue with the same career

  # Evidence [OBSERVED]: E1263 actual client restart on e44214a, 2026-10-29, after the
  # E1261 Civic journey. The closed-save comparison retained completion, the selected
  # Civic and all objective rows. The owner drove out and returned.
  @PRO-SAVE-001
  Scenario: Restarting a completed prologue returns to the ordinary garage
    Given the player finished the prologue and reached the ordinary garage with their chosen starter
    When the player closes and restarts the game with that save
    Then the same car is still selected and the prologue is still complete
    And the player can drive out and return without replaying the opening
