# Status: DRAFT (not approved)
# E1288 recorded the official Roadrunning map trip. Its local counterpart was a private replay
# on November 24, after v0.5.0. No local player-session acceptance is recorded for this route.

Feature: Travelling to Roadrunning from the free-roam map

  # Evidence [OBSERVED]: E1288, Post-Amy playable world, November 24 at 14:59 and 15:27 UTC. The replay checked the selected car, destination bounds and renewed start prompt.
  @GAR-DEST-001
  Scenario: Travelling to Roadrunning in the owned car brings the driver to its start
    Given the driver is in free roam with the two-win REP level 3 save and normal Roadrunning available
    When the driver chooses Roadrunning as the destination on the map and confirms travel
    Then the same car arrives at the selected Roadrunning site in free roam
    When the driver enters its start area
    Then the Roadrunning start prompt becomes available and the race waits for the driver's choice
