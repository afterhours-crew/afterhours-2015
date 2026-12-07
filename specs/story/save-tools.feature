# Status: APPROVED 2026-12-07 47e3452b528ae45d

Feature: Skip the prologue or explicitly restart the career

  # Evidence [OBSERVED]: E1271, owner report 2026-10-30, "Prologue and launcher story
  # timeline". The car selection was confirmed in the game; the old launcher preview was stale.
  @STY-EDIT-001
  Scenario: Skipping the prologue makes the chosen starter the active garage car
    Given the player selects a starter car in the Skip Prologue action
    When the server applies the skip and reloads the account
    Then the career starts after the prologue with the chosen starter in the active garage slot

  # Evidence [OBSERVED]: E1274 full-career Restart qualification (157d8b1), verified
  # on a copy of the save; E1275 records the owner's acceptance of that package.
  @STY-EDIT-002
  Scenario: An explicit full-career restart clears progression and keeps the driver identity
    Given the stopped account already owns a car and has earned cash and career progress
    When the player confirms a full-career Restart at the opening
    Then the new career is at the opening with no owned car, no cash and no completed story milestones
    And the driver's identity, entitlements and settings are preserved

  # Evidence [OBSERVED]: E1274, copied-save reset/retry qualification. This was an offline check.
  @STY-EDIT-003
  Scenario: Retrying the same completed restart is harmless
    Given the full-career Restart has already been applied
    When the same confirmed operation is retried
    Then the saved career is unchanged and there is still only one backup for that operation
