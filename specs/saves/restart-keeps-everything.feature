# Status: APPROVED 2026-12-07 726c8dd6ccabf8b2

Feature: Restore the driver's earned progress across a restart

  # Evidence [OBSERVED]: E1282, restart check after the two Amy finishes on dd364dc,
  # 2026-11-02. The saved database matched the end-of-run copy; the owner checked the
  # garage, cash ($4,500), REP (level 3), phone and available events.
  @SAV-RST-001
  Scenario: Opening the same career in a new server session preserves earned rewards and story progress
    Given the driver has earned cash and REP and unlocked story messages and map events
    When a new server session loads that account
    Then the selected car, cash, REP level, story messages and available map events match the saved career
    And loading the save does not grant the rewards a second time

  # Evidence [OBSERVED]: E882 live 808 and restart 814, Garage upgrade persistence,
  # 2026-10-15. The closed-save audit found the same fitted fuel pump and balance of 47,940.
  @SAV-RST-002
  Scenario: Restarting preserves the fitted part and the amount left after purchase
    Given the player has bought a part and fitted it to an owned car
    When the server opens a new session for the same account and loads the active car
    Then the same part is fitted to that car and the balance matches the balance after purchase
