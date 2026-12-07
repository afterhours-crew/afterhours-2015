# Status: APPROVED 2026-12-07 6eeff11657c683d2

Feature: World car ownership and lifetime

  # Evidence [OBSERVED]: E748 car swap and E866–E867 garage exits; the November 2 world inventory records owner-scoped creation.
  @VEH-CRE-001
  Scenario: Requesting a road car too early or from another connection leaves the world unchanged
    Given the local garage is set up to place the driver’s car on the road
    When the game requests a road car before a garage car exists, or another connection asks to replace the driver’s garage car
    Then the server refuses each request and creates no additional world object
