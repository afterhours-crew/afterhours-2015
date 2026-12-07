# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The garage roll-out and handover to the driving view

  # Evidence [OBSERVED]: E866 and E867, ordinary garage exits, rear-camera handoff and HUD screenshots sampled about 0.9 seconds apart.
  @GAR-ARR-001
  Scenario: A repeat garage exit enters free roam only after rollout completion
    Given the participant has driven out and returned to garage customization
    When the participant exits again and reaches the garage rollout sequence
    Then the participant remains in arrival before that sequence completes
    And on completion the server sends leave-arrival before enter-free-roam and ignores a repeated completion
