# Status: DRAFT (not approved)

Feature: Driver-owned scoring state

  # Evidence [CONSTRUCTED]: Two scoring sessions run the same graph with distinct lifetimes. The test checks all override targets during a vehicle change and both retirements.
  @REP-ENG-001
  Scenario: Changing vehicles moves a scoring override only for its owner
    Given two scoring sessions have bound a burnout override to a vehicle
    When one session changes vehicles and later retires
    Then its previous vehicle loses the override and its replacement receives it once
    And retiring that session clears its replacement while the other session retains its own binding
