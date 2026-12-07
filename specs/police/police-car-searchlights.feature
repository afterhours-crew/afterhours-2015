# Status: DRAFT (not approved)

Feature: Police car searchlights

  # Server: crates/world/src/vehicle_switches.rs::receive
  # Evidence [OBSERVED]: two pursuing Chargers switch their searchlights on and off.
  @PUR-CAR-LIGHT-001
  Scenario: Each police car can switch its own searchlight on and off
    Given two police cars have searchlights and their lights are off
    When one police car switches its searchlight on
    Then the server shows that light on and leaves the other car's light off
    When the same car switches its searchlight off
    Then the server shows both lights off
