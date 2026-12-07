# Status: APPROVED 2026-12-07 72c4f6bb19ad13d4

Feature: Track world-area membership for each driver

  # Evidence [OBSERVED]: World activation crossing protocol and per-participant subscription in the November 2 world inventory.
  @FRM-VOL-001
  Scenario: The server tracks each driver's crossings in the order they happened
    Given the server tracks whether each of two drivers is inside the same area
    When one driver's game reports entry twice for the same crossing and then reports leaving
    Then a late copy of the earlier entry report leaves that driver outside the area
    And the first driver's game cannot report entry on behalf of the other driver or change whether they are inside
    And a new entry that happened after the exit puts the first driver back inside
