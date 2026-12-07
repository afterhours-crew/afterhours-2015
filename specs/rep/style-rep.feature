# Status: APPROVED 2026-12-07 fa90a7cbbf49d391
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Earning Style REP during a drive

  # Evidence [OBSERVED]: E931 final owner note at 04:24 UTC on October 18 and saved movement with airborne samples; docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-STY-001
  Scenario: A qualifying jump adds Style to an active Speed chain
    Given the driver approaches a jump during an active Speed chain
    When the car stays airborne long enough to earn airtime and the driver banks the chain
    Then the bank credits both Style and Speed and exceeds the same two awards earned separately

  # Evidence [OBSERVED]: E919 October 17 live movement and score bank at 13:38:53. The car turned four times in one scoring window and earned one 300-point doughnut.
  @REP-STY-002
  Scenario: A sustained low-speed doughnut earns Style REP
    Given the car is in free roam with no other active Style award
    When the car slides sideways at walking pace through four full turns within one 15-second scoring window
    And the driver banks the score
    Then the driver receives one doughnut Style award for that 15-second window
