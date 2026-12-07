# Status: DRAFT (not approved)

Feature: Open Crew 01 after the Style Diner mission

  # Evidence [OBSERVED]: E1026 Manu Easy and E1288. The maintained stage has the alternate high-REP invitation gate closed; its ordinary invitation has a five-second active-objective delay.
  @CRW-01-001
  Scenario: Completing Style FMV01 starts the Crew delay and its ordinary invitation unlocks the story drift trial
    Given the Style Diner mission is complete and the alternate Crew invitation gate is closed
    When 840 seconds of world time have elapsed since the Crew delay started
    Then the server activates the Crew drift trial objective and sends the ordinary invitation five seconds later
    When the driver reads that invitation and starts the available story Drift Trial 023
    Then the server enters the narrative drift trial with its single opponent
