# Status: APPROVED 2026-12-07 aea8ad6394d5147e

Feature: Leaving, disconnecting and coming back

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. The world session retired pending deliveries and ignored a repeated disconnect.
  @SES-END-001
  Scenario: Closing a world session retires outstanding deliveries and delayed traffic stays inert
    Given the connected player has an outstanding entry delivery
    When the player sends an application disconnect
    Then the host reports the disconnect and closes the session without the pending delivery
    And a duplicate disconnect and later polling produce no further delivery or output

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. The reconnect returned the same active car and fitted equipment. Earlier garage restarts were observed in E882 and E940.
  @SES-END-002
  Scenario: Reconnecting the local driver reloads the previously active vehicle and fittings
    Given the driver has saved an active vehicle with custom equipment
    When a fresh session for the same account requests its garage
    Then the server reports the same active garage slot and returns the same car with its saved equipment fitted
