# Status: APPROVED 2026-12-07 219aa82569617f4c
# E1288 recorded the official transfer handshake. Its local Roadrunning counterpart was a replay
# on November 24, after v0.5.0. No local player-session acceptance is recorded for this route.

Feature: Travelling to Roadrunning from the free-roam map

  # Evidence [OBSERVED]: E1288 captured Roadrunning’s start volume and a transfer to Stanley Shakedown.
  # The two-win Roadrunning replay selects the installed Roadrunning location and checks the same car and its renewed offer.
  @GAR-DEST-001
  Scenario: Travelling to Roadrunning in the owned car brings the driver to its start
    Given the driver is in free roam with their car and the normal Roadrunning event available
    When the client selects the offered Roadrunning map location and confirms travel
    Then the server teleports the same attached car into the selected start area and returns the driver to free roam
    When the game reports that the car has entered the Roadrunning start area the server offered
    Then the server offers the Roadrunning start prompt and leaves the race unstarted
