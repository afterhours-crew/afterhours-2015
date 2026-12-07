# Status: APPROVED 2026-12-07 cc69212e825efd0b
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The garage roll-out and handover to the driving view

  # Evidence [OBSERVED]: E866 and E867, ordinary garage exits, rear-camera handoff and HUD screenshots sampled about 0.9 seconds apart.
  @GAR-ARR-001
  Scenario: On a second garage exit, free roam starts only after the car finishes rolling out
    Given the driver has left the garage once and returned to customize the car
    When the driver leaves again and the car starts rolling out of the garage
    Then the driver stays in the garage-to-road transition until the rollout finishes
    When the game reports that the rollout has finished
    Then the server tells the game that arrival has ended before it tells the game that free roam has begun
    When the game reports the same completion again
    Then the server sends neither notice again
