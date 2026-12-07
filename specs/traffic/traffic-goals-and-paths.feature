# Status: APPROVED 2026-12-07 d11e0c11294166bc

Feature: Traffic road goals

  # Evidence [OBSERVED]: E945–E947 traffic goal reference and November 2 world inventory.
  @TRF-GOAL-001
  Scenario: A traffic car follows the road path assigned in its own scene
    Given the traffic car’s scene defines a road path with a spline asset and an index
    When the server creates that traffic car
    Then its road-following instruction identifies the spline asset and index from that scene

  # Evidence [OBSERVED]: E946–E947 traffic authority and E962 owner drive. November 2 world inventory lists delegated report and lifetime tests.
  @TRF-GOAL-002
  Scenario: Only the delegated connection can update a traffic car on its road
    Given a traffic car is assigned to its controlling connection
    When its motion is reported by the controlling and a foreign connection
    Then the server accepts the controlling connection’s motion and drops the foreign report
    And repeated movement produces no duplicate update and retirement ends the delegation
