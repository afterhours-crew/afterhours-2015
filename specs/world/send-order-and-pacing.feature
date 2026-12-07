# Status: DRAFT (not approved)

Feature: Keep world updates moving while the player drives

  # Evidence [OBSERVED]: E1279 controlled-clock and driving replay after E1278 lost
  # race position and waypoints. E1282 kept sending during race 1. Its second race
  # still stalled while leading, so this check concerns the send clock only.
  @SES-QUE-001
  Scenario: Being one millisecond early does not skip every other world update
    Given a world update is ready at time zero and another is ready for each 50 ms interval
    When the server checks at 0 ms and then at 49, 99, 149, 199, 249, 299, 349 and 399 ms
    Then each check can send its pending update
