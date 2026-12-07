# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Recovering from a crash in free roam

  # Evidence [OBSERVED]: E1019 October 21 owner acceptance on the v0.5.0 ancestor, including two ordinary crashes, driving recovery, and a garage return.
  @VEH-CRASH-001
  Scenario: Ordinary crashes leave traffic visible and the car driveable
    Given the player is driving in free roam with ambient traffic on the road
    When the player's car crashes and the crash recovery sequence completes
    Then traffic remains visible through recovery and the player regains control of the car
    And the player can drive back to the garage entrance and use the prompt to enter

  # Evidence [OBSERVED]: E1019 October 20 owner roof reset, with return to driving also recorded in the October 21 follow-up. The corrected visual fade and heading were never separately retested on a rollover.
  @VEH-CRASH-002
  Scenario: A car stranded on its roof returns to the road
    Given the player's car has come to rest on its roof during a free-roam drive
    When the rollover reset completes
    Then the car is back on the road and the player can drive it again
