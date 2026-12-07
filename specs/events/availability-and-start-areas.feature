# Status: APPROVED 2026-12-07 fbccb1d46a610add

Feature: Offer road starts for available events

  # Evidence [OBSERVED]: Progression-gated map and start-area flow checked in the November 2 inventory and the maintained Amy story replay.
  @EVT-MAP-001
  Scenario: Starting a story variant requires an active career gate even if an old prompt is sent
    Given the driver has not unlocked a story event
    When the relevant objective becomes active and the driver enters its start area
    Then the server creates the start prompt for that driver
    When the objective is completed and the driver tries the old start prompt
    Then the server withdraws the start area and the old prompt can no longer start a race
