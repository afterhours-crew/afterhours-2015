# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The garage roll-out and handover to the driving view

  # Evidence [OBSERVED]: E866 and E867, ordinary garage exits, rear-camera handoff and HUD screenshots sampled about 0.9 seconds apart.
  @GAR-ARR-001
  Scenario: The garage roll-out finishes before the driving HUD appears
    Given the player has returned to the garage from ordinary free roam
    When the player exits again and the car rolls out onto the road
    Then the roll-out leads into the driving view behind the car
    And the driving HUD and minimap appear after the camera handoff
