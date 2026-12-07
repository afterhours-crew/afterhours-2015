# Status: DRAFT (not approved)

Feature: Cars assigned to police officers

  # Server: crates/server/src/traffic_content/population.rs::Population::spawn
  # Evidence [OBSERVED]: original patrols use the police Crown Victoria and Charger.
  @PUR-CAR-MODEL-001
  Scenario: Each officer arrives in the car assigned by the district
    Given the district assigns a Crown Victoria to one officer and Chargers to two others
    When those officers enter the racer's view
    Then the racer sees each officer in the assigned police car with its siren and searchlight fitted
    And the second Charger uses the same model as the first and belongs to a different officer

  # Server: crates/server/src/traffic_content/population.rs::Population::has_cop_vehicle
  # Evidence [TRACED]: dispatch leaves a parking spot vacant when its vehicle provider supplies no car.
  @PUR-CAR-MODEL-002
  Scenario: A police parking spot stays empty when no car is assigned
    Given a police parking spot has no car assigned
    When the racer reaches the required heat and gives police enough room to park
    Then the spot stays empty while a nearby patrol enters the racer's view
