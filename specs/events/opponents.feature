# Status: APPROVED 2026-12-07 734a3e94c7453608

Feature: Populate the event grid with the event’s opponents

  # Evidence [OBSERVED]: E1282 race entry and the native opponent roster and grid spawning in the November 2 event inventory.
  @EVT-AI-001
  Scenario: Selected opponents start on their own grid spots with stationary cars
    Given an event defines an opponent and a grid position for each of its starting slots
    When the server creates the opponent field for that event
    Then each opponent has a stationary car at its own authored grid position

  # Evidence [OBSERVED]: Official Amy race 1 and the installed wanderoutro delay. The server hands adopted cars to its roaming population after the outro.
  @EVT-AI-002
  Scenario: Opponents return to roaming rivals thirty seconds after their own finish or, if still racing, after the player leaves
    Given an event is running with two opponents
    When one opponent finishes first and the player later departs while the other opponent is still racing
    Then the finished opponent joins the roaming population thirty seconds after its own finish and the other joins thirty seconds after departure
