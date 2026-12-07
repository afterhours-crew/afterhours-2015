# Status: APPROVED 2026-12-07 3455422c61299d5f

Feature: Keep the starter car the player chose

  # Evidence [OBSERVED]: E1261 selected the Civic in-game and audited its saved ignition and exhaust manifold upgrades.
  # E1260 exercised the Mustang and BRZ in the offline comparison.
  @PRO-CAR-001
  Scenario: The chosen starter becomes the driver's owned active car
    Given the career is ready for starter selection
    When the player confirms a starter choice
    Then the chosen car is owned and occupies the active garage slot
    And the driver receives none of the other starter cars

  # Evidence [OBSERVED]: E1261 owner drive returned to customization after the final scene;
  # E1263 found the saved Civic again. See "Complete prologue plays offline", phases 12–14.
  @PRO-CAR-002
  Scenario: Returning at the end of the prologue keeps the chosen car
    Given the player chose a starter and finished both opening races
    When the player enters the final garage
    Then the garage presents the chosen car and proceeds to customization without another starter choice

  # Evidence [OBSERVED]: E1260 replayed each starter through the prologue. E1261 compared
  # the fitted equipment in all three saved cars with the installation. Only the Civic
  # was also selected and driven through the prologue in an owner game session. The fitted
  # counts in that installation were 43 (Mustang), 43 (Civic) and 42 (BRZ).
  @PRO-CAR-003
  Scenario Outline: The chosen starter receives its own set of fitted parts
    Given the career is ready for starter selection
    When the player selects the <starter> as their starter car
    Then the parts fitted to the saved <starter> match the starter equipment defined for that model

    Examples:
      | starter |
      | Mustang |
      | Civic   |
      | BRZ     |
