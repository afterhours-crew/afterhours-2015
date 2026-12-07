# Status: DRAFT (not approved)

Feature: Drift corner results

  # Evidence [OBSERVED]: E1285 drift finishes, installed activity target and E1288 appendix 64.
  @ACT-DRF-001
  Scenario: A drift corner uses the banked score for its target
    Given the driver enters a drift corner through its approach gate
    When the drift scorer banks a chain above the corner target
    Then the server awards event REP and saves the completed corner with the banked score
    And leaving with a score below target queues neither a result nor an award

  # Evidence [OBSERVED]: E1285 reported drift collisions and E1288 appendix 64 crash case.
  @ACT-DRF-002
  Scenario: A disqualifying collision ends the corner without credit
    Given the driver is in a running drift corner with an active collision query
    When the controlling client reports a disqualifying collision
    Then the server sends the disqualification once and retires the mode without saving a result

  # Evidence [OBSERVED]: E1285 drift approaches and E1288 appendix 64 gate timing.
  @ACT-DRF-003
  Scenario: The approach direction and arming period control entry
    Given a driver approaches the drift corner’s directional gate
    When the driver enters the corner after approaching through the gate
    Then the server launches only for an eligible driver who faced the gate and entered before the arming period expired
