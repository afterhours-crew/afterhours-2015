# Status: APPROVED 2026-12-07 a2b461e23e16300b

Feature: Judge solo time trials against the course clock

  # Evidence [OBSERVED]: E1284 official time-trial result and E1288 failed REP channel. The fixture varies finish time while keeping the route and award tiers fixed.
  @EVT-TT-001
  Scenario: Finishing exactly on the target passes and finishing after it receives the failed rewards
    Given a solo time trial defines a target time and separate passed and failed rewards
    When the driver finishes just before, exactly on or just after the target
    Then the first two finishes earn the passed rewards and the late finish earns the failed cash and REP
