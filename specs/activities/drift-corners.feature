# Status: APPROVED 2026-12-07 1216f8e183517f7a

Feature: Drift corner results

  # Evidence [OBSERVED]: E1285 drift finishes, installed activity target and E1288 appendix 64.
  @ACT-DRF-001
  Scenario: A drift corner uses the banked score for its target
    Given the driver enters a drift corner through its approach gate
    When the driver banks a drift chain equal to or above the target
    Then the driver earns event REP and the server saves the corner as completed with that score
    When a driver leaves the corner with a score below the target
    Then the server records no result and gives no award for that attempt

  # Evidence [OBSERVED]: E1285 reported drift collisions and E1288 appendix 64 crash case.
  @ACT-DRF-002
  Scenario: A collision reported during a drift corner ends that attempt without credit
    Given the drift corner is running and the driver's game is reporting collisions
    When the driver's game reports a collision to the running drift corner
    Then the server tells the driver they are disqualified once and ends the attempt without saving a result

  # Evidence [OBSERVED]: E1285 drift approaches and E1288 appendix 64 gate timing.
  @ACT-DRF-003
  Scenario: Starting a drift corner depends on approach direction and time since leaving the gate
    Given the drift corner has a gate that marks the approach direction
    When a free-roaming driver crosses the gate facing that direction and enters the corner less than ten seconds after leaving the gate
    Then the drift corner starts
    When a driver leaves the gate without ever facing the marked direction, reaches the corner ten seconds or more after leaving the gate, or is already in another event
    Then the drift corner does not start
