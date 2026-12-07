# Status: DRAFT (not approved)

Feature: Driving and customization time measured by the server

  # Evidence [CONSTRUCTED]: The installed CarDrivingTelemetryTimer graph and server driving_timer regression.
  @FRM-TMR-001
  Scenario: The driving timer samples the currently owned car
    Given the driver has a running driving timer and an owned car
    When the server receives successive stop signals and then starts the timer again
    Then each stop samples elapsed driving time from the latest start and attributes it to the currently owned car
    And a borrowed car, stale timer or backwards clock cannot add a measurement

  # Evidence [OBSERVED]: E680 customization timer and primary saved garage item, with the listener recreation regression.
  @FRM-TMR-002
  Scenario: Each garage customization timer starts with a fresh measurement
    Given a driver starts and stops the customization timer in the garage
    When the driver leaves and returns to a newly created garage timer
    Then stopping before starting gives no measurement and a new start and stop completes one measurement for the new lifetime
