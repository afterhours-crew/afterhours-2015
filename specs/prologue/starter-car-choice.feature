# Status: DRAFT (not approved)

Feature: Keep the starter car the player chose

  # Evidence [OBSERVED]: E1261 selected the Civic in-game and audited the saved car and parts.
  # E1260 exercised the Mustang and BRZ in the offline comparison.
  @PRO-CAR-001
  Scenario: Selecting the Civic awards the Civic with its starter equipment
    Given a new career has reached starter selection in the club garage
    When the player chooses the Civic
    Then the selected garage car is the Civic
    And it has its authored starter equipment, including the first ignition and exhaust manifold upgrades

  # Evidence [OBSERVED]: E1261 owner drive returned to customization after the final scene;
  # E1263 found the saved Civic again. See "Complete prologue plays offline", phases 12–14.
  @PRO-CAR-002
  Scenario: Returning at the end of the prologue keeps the chosen car
    Given the player chose the Civic and finished both opening races
    When the player enters the final garage
    Then the garage presents the owned Civic and proceeds to customization without another starter choice

  # Evidence [OBSERVED]: E1260 replayed each starter through the prologue. E1261 compared
  # the fitted equipment in all three saved cars with the installation. Only the Civic
  # was also selected and driven through the prologue in an owner game session.
  @PRO-CAR-003
  Scenario Outline: The chosen starter receives its own set of fitted parts
    Given the starter selection is open in the club garage
    When the player selects the <starter> and reaches the ordinary garage with it
    Then the saved <starter> has <count> fitted parts including its authored clutch and exhaust manifold

    Examples:
      | starter | count |
      | Mustang | 43    |
      | Civic   | 43    |
      | BRZ     | 42    |
