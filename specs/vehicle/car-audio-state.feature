# Status: DRAFT (not approved)

Feature: Vehicle audio state sent by the server

  # Evidence [OBSERVED]: November 2 world inventory, vehicle audio state, and the opening-car construction regression.
  @VEH-AUD-001
  Scenario: The opening car has its own audio setup
    Given the same car and its inventory can be constructed for ordinary driving or the opening sequence
    When the server constructs those two driving cars
    Then the opening car uses its intro audio flags and the ordinary car keeps its normal audio flags
    And rebuilding the ordinary car leaves both its state and inventory unchanged

  # Evidence [OBSERVED]: E981 rival creation and November 2 world inventory, recorded vehicle audio state.
  @VEH-AUD-002
  Scenario: A spawned rival receives its recorded engine-audio state
    Given a roaming rival can be spawned in the world
    When the server creates its vehicle
    Then the car carries the rival audio flag in its initial component state
