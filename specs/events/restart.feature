# Status: DRAFT (not approved)

Feature: Restart a running road race

  # Evidence [OBSERVED]: E1282 on dd364dc, Let's Heat Things Up. The missing garage
  # prompt after the second attempt was a failure; this check ends at the new race attempt.
  @EVT-RST-001
  Scenario: Restart returns the second Amy race to its start
    Given Let's Heat Things Up is in progress
    When the player chooses Restart
    Then the player returns to the start of Let's Heat Things Up
    And can take the start and drive the course again
