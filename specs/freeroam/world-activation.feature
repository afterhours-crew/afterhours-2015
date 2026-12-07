# Status: APPROVED 2026-12-07 27e1949f1a11d733
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Tracking the driver's car on the minimap

  # Evidence [OBSERVED]: E870, first and second exits with a moving own-car marker and three ordinary garage round trips; docs/LOCAL-LAUNCHER.md at v0.3.0.
  @FRM-ACT-001
  Scenario: The driver’s map location tracks the active car on successive trips
    Given the driver has left the garage and has a location on the map
    When the client reports the car moving along the road
    Then the server publishes that participant’s new car coordinates on the map
    When the driver returns to the garage, drives out again and moves along the road
    Then the map publishes the new position of the same participant on the second drive
