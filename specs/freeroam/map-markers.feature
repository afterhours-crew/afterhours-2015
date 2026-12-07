# Status: APPROVED 2026-12-07 d95595214cfc4782

Feature: Remember the driver’s seen map locations

  # Evidence [OBSERVED]: E1278’s map replay and the November 2 world and persistence inventory cover the seen-ID exchange and durable seen set.
  @MAP-PNT-001
  Scenario: Only committed map locations are acknowledged and restored
    Given the driver has never marked the location as seen
    When the driving client reports that location as seen
    Then the server waits for the account write before acknowledging the location
    When the same seen report is repeated and the driver reconnects
    Then the server sends a fresh seen list containing that location once
