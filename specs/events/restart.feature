# Status: APPROVED 2026-12-07 2cef7adb43d10597

Feature: Restart a running road race

  # Evidence [OBSERVED]: E1282 on dd364dc, Let's Heat Things Up. The missing garage
  # prompt after the second attempt was a failure; this check ends at the new race attempt.
  @EVT-RST-001
  Scenario: Restart returns the player to the start of the active road race
    Given a restartable road race is in progress
    When the player chooses Restart
    Then the player returns to the start of the same race
    And the server accepts a new start for that race
