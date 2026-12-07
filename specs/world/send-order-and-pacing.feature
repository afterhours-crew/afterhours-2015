# Status: APPROVED 2026-12-07 f2b8097709d96344

Feature: Keep world updates moving while the player drives

  # Evidence [OBSERVED]: E1279 controlled-clock and driving replay after E1278 lost
  # race position and waypoints. E1282 kept sending during race 1. Its second race
  # still stalled while leading. The clock replay checked 0 ms followed by 49–399 ms in 50 ms steps.
  @SES-QUE-001
  Scenario: Minor clock jitter preserves the world update cadence
    Given a world update is pending for each 50 ms send interval
    When the send clock runs one millisecond ahead of each deadline
    Then the pending update is eligible on every interval
