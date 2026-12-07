# Status: APPROVED 2026-12-07 a45fe16f5af894e1

Feature: Driving and customization time measured by the server

  # Evidence [CONSTRUCTED]: The installed CarDrivingTelemetryTimer graph and server driving_timer regression.
  @FRM-TMR-001
  Scenario: Each stop records time since the last start for the driver's current owned car
    Given the driver starts the driving timer in an owned car
    When the timer receives two stop signals without a new start
    Then each stop records the time since that same start against the car the driver owns and is using at the stop
    When the timer receives a new start and another stop
    Then it records only the time since the new start against the currently owned car
    And a borrowed car, a stop from an old timer or a clock that goes backwards cannot add a measurement

  # Evidence [OBSERVED]: E680 customization timer and primary saved garage item, with the listener recreation regression.
  @FRM-TMR-002
  Scenario: Each garage visit measures its own customization time
    Given the driver has timed customization during a garage visit
    When the driver leaves and returns to the garage with a newly created timer
    Then stopping the timer before starting it on this visit records no time
    And starting and stopping it on this visit produces one measurement for this visit alone
