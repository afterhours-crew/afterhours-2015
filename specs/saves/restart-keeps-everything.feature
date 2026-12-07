# Status: DRAFT (not approved)

Feature: Restore the driver's earned progress across a restart

  # Evidence [OBSERVED]: E1282, restart check after the two Amy finishes on dd364dc,
  # 2026-11-02. The saved database matched the end-of-run copy; the owner checked the
  # garage, cash, level, phone and available events. These amounts belong to this saved run.
  @SAV-RST-001
  Scenario: Opening the completed two-race Amy save keeps what the player earned
    Given the player ended that run with the same car used for the races, $4,500 and REP level 3
    When the game and server restart with that account
    Then the player sees that car, $4,500, REP level 3, Amy's messages and the previously available map events
    And loading the save does not grant the rewards a second time

  # Evidence [OBSERVED]: E882 live 808 and restart 814, Garage upgrade persistence,
  # 2026-10-15. The pump and the exact balance were recorded in the closed-save audit.
  @SAV-RST-002
  Scenario: Restart keeps the fitted fuel pump without charging again
    Given the pump purchase and equip succeeded and the remaining bank balance is 47,940
    When the game and server restart and the player reopens the garage with the same car
    Then the purchased fuel pump is still fitted and the bank balance is still 47,940
