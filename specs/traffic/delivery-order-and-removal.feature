# Status: APPROVED 2026-12-07 fadbcbec65346d38

Feature: Traffic delivery order and removal

  # Evidence [OBSERVED]: November 2 world inventory, reliable traffic creation and deferred motion.
  @TRF-ORD-001
  Scenario: Traffic creation is delivered before its first client movement update
    Given a traffic car has a queued creation and its controlling client has already sent motion
    When the movement update cannot fit and the server retries after space becomes available
    Then the refused update leaves the world unchanged and the queued creation still precedes that car’s movement

  # Evidence [OBSERVED]: November 2 world inventory, departure pressure and reliable-group size.
  @TRF-ORD-002
  Scenario: Traffic departure notices precede deletion, in ordered groups of at most fifteen calls
    Given ordinary traffic is active when the server is asked to disable it
    When the server has to wait before it can send the departure notices
    Then it keeps the car until it can report the participant leaving, detach the car and delete it in that order
    And when more than fifteen calls are waiting, the server sends them in order in groups of at most fifteen
