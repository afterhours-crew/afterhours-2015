# Status: APPROVED 2026-12-07 04ca938510eea07f

Feature: Enable event start markers for the requesting driver

  # Evidence [OBSERVED]: Native launcher request and reply in the world launcher codec and November 2 world inventory. Event progression gates are specified under EVT-MAP.
  @FRM-LAUN-001
  Scenario: Only the driver's game can ask to enable an event start marker for that driver
    Given the server knows the event start marker and has not enabled it for this driver
    When the driver's game asks to enable that marker for its driver
    Then the server tells the requesting game to enable that marker and repeats the same reply if asked again
    And a different connection cannot enable the marker on this driver's behalf
