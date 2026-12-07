# Status: APPROVED 2026-12-07 3c5b6b303a9e7997

Feature: Driver-owned scoring state

  # Evidence [CONSTRUCTED]: Two scoring sessions run the same graph with distinct lifetimes. The test checks all override targets during a vehicle change and both retirements.
  @REP-ENG-001
  Scenario: Each scoring session applies its burnout setting only to its current car
    Given two scoring sessions each supply a burnout value for the same car
    When one session switches to a different car and later ends
    Then that session stops supplying its burnout value to the old car and applies it once to the new car
    And ending that session clears its value from the new car while the other session keeps its value on the original car
