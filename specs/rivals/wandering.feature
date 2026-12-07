# Status: APPROVED 2026-12-07 b7aa26d6c5536eff

Feature: Guide wandering rivals along the road network

  # Evidence [OBSERVED]: Native wander goal and road-junction selection in the November 2 rival inventory.
  @RIV-WAND-001
  Scenario: The rival follows eligible exits at a road junction
    Given a rival approaches a junction with a straight road, a turning road and a U-turn
    When the road guide selects exits with and without the prefer-straight instruction
    Then the prefer-straight instruction selects the straight road every time
    And ordinary wandering can use either onward road and excludes the U-turn
