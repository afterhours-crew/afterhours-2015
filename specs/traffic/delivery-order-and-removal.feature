# Status: DRAFT (not approved)

Feature: Traffic delivery order and removal

  # Evidence [OBSERVED]: November 2 world inventory, reliable traffic creation and deferred motion.
  @TRF-ORD-001
  Scenario: Traffic creation is delivered before its first client movement update
    Given a traffic car has a queued creation and its controlling client has already sent motion
    When the movement update cannot fit and the server retries after space becomes available
    Then the refused update leaves the world unchanged and the queued creation still precedes that car’s movement

  # Evidence [OBSERVED]: November 2 world inventory, departure pressure and reliable-group size.
  @TRF-ORD-002
  Scenario: Traffic departures arrive before a car is deleted
    Given ordinary traffic is active when the server is asked to disable it
    When the publication queue is busy and then becomes available
    Then the server retains the car until it can send participant leave, detach and deletion in that order
    And a group of more than fifteen calls is split in order with at most fifteen in each group
