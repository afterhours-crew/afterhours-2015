# Status: DRAFT (not approved)

Feature: World car ownership and lifetime

  # Evidence [OBSERVED]: E748 car swap and E866–E867 garage exits; the November 2 world inventory records owner-scoped creation.
  @VEH-CRE-001
  Scenario: Only the session that owns a garage car may request its world replacement
    Given the server has a world spawn configured for a local garage
    When a world spawn is requested before a garage car exists or through another connection
    Then the server refuses the request and its live object count stays unchanged
