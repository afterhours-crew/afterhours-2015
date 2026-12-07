# Status: APPROVED 2026-12-07 4ff9145cc6031e1c

Feature: Open Crew 01 after the Style Diner mission

  # Evidence [OBSERVED]: E1026 Manu Easy and E1288. The maintained stage has the alternate high-REP invitation gate closed; its ordinary invitation has a five-second active-objective delay.
  @CRW-01-001
  Scenario: After the Style Diner mission, the Crew objective opens at 840 seconds and its invitation follows five seconds later
    Given the driver has finished the Style Diner mission and has not completed the Style contest that triggers the alternate invitation
    When 840 seconds of world time have passed since completing the Diner mission started the Crew delay
    Then the server activates the Crew drift trial objective and sends the ordinary invitation five seconds later
    When the driver reads that invitation, then starts story Drift Trial 023
    Then the server enters the narrative drift trial with its single opponent
