# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Earning Style REP during a drive

  # Evidence [OBSERVED]: E931 final owner note at 04:24 UTC on October 18 and saved movement with airborne samples; docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-STY-001
  Scenario: A jump earns airtime during a scoring chain
    Given the player is scoring in free roam and approaches a jump
    When the car leaves the ground long enough to earn airtime
    Then the game awards airtime and stacks the multiplier for the scoring chain

  # Evidence [OBSERVED]: E919 October 17 live movement and score bank at 13:38:53. The car turned four times in one scoring window and earned one 300-point doughnut.
  @REP-STY-002
  Scenario: A sustained low-speed doughnut earns Style REP
    Given the car is in free roam with no other active Style award
    When the driver sustains qualifying low-speed turns within a single doughnut scoring window
    Then banking the doughnut credits its Style REP award once for that window
