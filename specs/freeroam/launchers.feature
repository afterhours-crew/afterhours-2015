# Status: DRAFT (not approved)

Feature: Enable a bound start marker for its requesting driver

  # Evidence [OBSERVED]: Native launcher request and reply in the world launcher codec and November 2 world inventory. Event progression gates are specified under EVT-MAP.
  @FRM-LAUN-001
  Scenario: The owner can repeat a launcher request and receive the same enable reply
    Given the server has a bound launcher that has not been enabled for this driver
    When the driver requests that launcher
    Then the server sends the enable reply for that launcher and repeats the reply when asked again
    And a request from a connection that does not own the driver cannot enable the launcher
