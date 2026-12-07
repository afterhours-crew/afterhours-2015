# Status: APPROVED 2026-12-07 70e9ea6c86a7ce27

Feature: Speed run results

  # Evidence [OBSERVED]: E1285 speed-run finishes, E1288 appendix 64 and the activity worker SQLite restart regression.
  @ACT-SPD-001
  Scenario: A qualifying run saves the fastest time and restores the completed route
    Given the driver starts an uncollected speed run from its start area
    When the driver completes the checkpoints before the target time
    Then the server credits the event REP, records the time and announces the first completion once
    And a slower repeat earns nothing while a faster repeat improves the saved best
    And reopening the save restores one completed activity and its best time

  # Evidence [OBSERVED]: E1285 speed-run rules and E1288 appendix 64 activity client cases.
  @ACT-SPD-002
  Scenario: A driver who misses the minimum speed earns no completion
    Given the driver is in a speed run with a minimum speed and a deadline to reach it
    When the countdown ends and the driver stays stopped past that deadline
    Then the server disables the route, ends the run and records no result

  # Evidence [OBSERVED]: E1285 speed-run launch and the installed facing-angle and stopped-speed rules.
  @ACT-SPD-003
  Scenario: Only a stopped driver facing the route can launch a speed run
    Given the speed-run start area is active
    When the car rolls through, stops facing away, then turns toward the route
    Then the server waits during the rolling approach, reports the wrong direction while stopped and launches when aligned

  # Evidence [OBSERVED]: E1285 speed-run route and ordered checkpoint reports.
  @ACT-SPD-004
  Scenario: Only the driver’s next checkpoint advances the run
    Given a driver is starting a speed run with ordered checkpoints
    When checkpoint crossings arrive during the countdown, out of order, repeated or from another driver
    Then only the driver’s expected crossing during the timed run advances the checkpoint count
