# Status: DRAFT (not approved)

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
  Scenario: An equipped custom wrap carries the driver’s resource
    Given the car equips a dynamic wrap with an active data identifier
    When the server prepares the vehicle appearance for its owner
    Then the wrap state includes the data identifier, version, active flag and owner resource
    And a wrap without an assigned data identifier has no active wrap reference
