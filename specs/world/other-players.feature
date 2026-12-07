# Status: APPROVED 2026-12-07 e7ceefd8275723de

Feature: Isolation of participant location maps

  # Evidence [CONSTRUCTED]: November 2 world inventory for participant location maps, including the two-owner regression.
  @WLD-PEER-001
  Scenario: Each connection owns its participant location map
    Given two local connections have separate participants, cars and map service sites
    When the second connection tries to update or clear the first driver’s map
    Then the server refuses the change and keeps the first map unchanged
    And the second connection can update and clear its own map independently
