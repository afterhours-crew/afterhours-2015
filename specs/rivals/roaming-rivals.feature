# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Seeing roaming rivals on the road and the map

  # Evidence [OBSERVED]: E989 October 19 owner drive on the v0.4.0 line; two independently roaming racers came near enough to appear as cars. E992 corroborates the handovers.
  @RIV-POP-001
  Scenario: Roaming rivals appear as moving cars and on the map
    Given roaming rivals are enabled in solo free roam
    When the player drives through an area with active rivals
    Then the player can see rival markers on the map
    And nearby rival cars appear and drive on the road
