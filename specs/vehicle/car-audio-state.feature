# Status: APPROVED 2026-12-07 8fcbff98c78f0527

Feature: Vehicle audio state sent by the server

  # Evidence [OBSERVED]: November 2 world inventory, vehicle audio state, and the opening-car construction regression.
  @VEH-AUD-001
  Scenario: The opening car has its own audio setup
    Given the same car and its inventory can be constructed for ordinary driving or the opening sequence
    When the server constructs those two driving cars
    Then the opening car uses the intro audio settings and the ordinary driving car keeps its normal audio settings
    And rebuilding the ordinary car preserves its normal audio settings, the rest of its driving state and its saved inventory

  # Evidence [OBSERVED]: E981 rival creation and November 2 world inventory, recorded vehicle audio state.
  @VEH-AUD-002
  Scenario: A spawned rival receives its recorded engine-audio state
    Given a roaming rival can be spawned in the world
    When the server creates its vehicle
    Then the car carries the rival audio flag in its initial component state
