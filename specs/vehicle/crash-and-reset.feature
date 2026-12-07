# Status: APPROVED 2026-12-07 44426fdd0fe49063
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Recovering from a crash in free roam

  # Evidence [OBSERVED]: E1019 October 21 owner acceptance on the v0.5.0 ancestor, including two ordinary crashes, driving recovery, and a garage return.
  @VEH-CRASH-001
  Scenario: An ordinary crash preserves nearby traffic and permits a subsequent garage return
    Given an ordinary traffic car is in range of a driver in free roam
    When the driver reports a crash and completes the server’s crash sequence
    Then the same traffic car remains in the world and the participant returns to free roam
    And the server accepts the driver’s subsequent garage return through its entry prompt

  # Evidence [OBSERVED]: E1019 October 20 owner roof reset, with return to driving also recorded in the October 21 follow-up. The corrected visual fade and heading were never separately retested on a rollover.
  @VEH-CRASH-002
  Scenario: An overturned car returns upright to an earlier road position
    Given the driver has reported upright road positions followed by a crash with the car at rest on its roof
    When the game finishes the crash sequence
    Then the server sends the driver’s car an upright road position from before the crash
    When the game acknowledges that teleport for the car
    Then the server returns the same driver to free roam
