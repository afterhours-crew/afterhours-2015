# Status: APPROVED 2026-12-07 f9e50f71e3802a5c
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Driving the selected garage car into the world

  # Evidence [OBSERVED]: E866 and E867, three exits with the same Mustang on October 13; v0.3.0 garage loop.
  @GAR-EXIT-001
  Scenario: Garage exit hands the active car to the driver
    Given the garage has spawned the driver’s selected car
    When the server handles the garage exit for that driver
    Then the driver takes control of that same car model on the road and the server accepts its movement
