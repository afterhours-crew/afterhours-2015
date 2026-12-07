# Status: APPROVED 2026-12-07 5b1e55219da0ad93

Feature: Start racing after the intro and countdown

  # Evidence [OBSERVED]: E1288 records the countdown hand-off and race calls for the time trial and sprint families.
  @EVT-START-001
  Scenario: Completing the road-race countdown removes it and starts the race once
    Given the driver has accepted a road race and its intro is playing
    When the client completes the intro sequence
    Then the server creates the countdown for the human driver before the race begins
    When the client completes the countdown and the race clock starts
    Then the server removes the countdown, the race is running and a repeated completion leaves the same race clock running
