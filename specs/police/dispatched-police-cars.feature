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

  # Server: crates/server/src/net/players/traffic.rs::PlayerListener::advance_traffic_instance
  # Evidence [CONSTRUCTED]: the time trial's installed patrol request is retried against a full model queue.
  @PUR-CAR-MODEL-003
  Scenario: A requested patrol arrives even when its car has to wait
    Given the time trial requests a patrol while the server is busy sending car models
    When there is room to send the patrol car
    Then one officer arrives on the requested route without the racer requesting the patrol again

  # Server: crates/server/src/traffic_content/population.rs::Population::advance_with_models
  # Evidence [TRACED]: dispatch checks open spots before removing officers from the world.
  @PUR-CAR-MODEL-004
  Scenario: A replacement officer takes a parking spot on the next dispatch update
    Given a patrol officer is due to leave and their parking spot is clear of the racer
    When dispatch removes the officer
    Then the spot stays empty for the rest of that update
    And a different officer arrives at that spot on the next update

  # Server: crates/server/src/traffic_content/population.rs::Population::advance_with_models
  # Evidence [TRACED]: dispatch checks eligible parking spots and patrol routes before the first driver has a view.
  @PUR-CAR-MODEL-005
  Scenario: Police take up their posts before the first driver leaves the garage
    Given the open world's police districts are ready and the first driver is still in the garage
    When dispatch assigns officers to the available parking spots and routes
    Then the officers keep those posts while the driver is in the garage
    And when the driver enters free roam near an occupied spot, the officer is already there
