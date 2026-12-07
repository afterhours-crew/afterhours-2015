# Status: APPROVED 2026-12-07 196aac5cc8d80f90

Feature: Saved finishes on the driven car

  # Evidence [OBSERVED]: E882 garage customization and the November 2 world inventory for race vehicle appearance and wheel palette replication.
  @VEH-LOOK-001
  Scenario: The driven car carries the saved body and separate front and rear rim finishes
    Given the driver's car has a body finish, tinted windows, plate text and two different rim finishes
    When the server constructs the road car from the saved inventory
    Then its encoded appearance carries the saved body color, material, tint and plate text
    And the front and rear wheel palettes carry their respective colors

  # Evidence [OBSERVED]: E882 saved liveries; November 2 world inventory for race vehicle appearance, plus the appearance projection regression.
  @VEH-LOOK-002
  Scenario: The equipped wrap identifies the owner’s saved design
    Given the car has an equipped custom wrap with an active saved design identifier
    When the server prepares the car’s appearance for its owner
    Then the wrap includes the saved design identifier, its version, its active flag and the owner’s reference to that design
    And an equipped wrap without a design identifier has no active design reference
