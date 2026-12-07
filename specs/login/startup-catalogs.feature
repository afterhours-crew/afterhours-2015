# Status: APPROVED 2026-12-07 94a3583069a382c4

Feature: Startup catalogs

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 7/15, 2050/75, 2050/78 and 2055/1 returned configured scope, disabled features, time-limited state and per-persona speed-list data.
  @LOG-CAT-001
  Scenario: The game can discover available features and SpeedList types at startup
    Given the server has configured stat groups, disabled features and SpeedList types
    When a signed-in driver requests the startup catalogs
    Then the stats catalog lists the configured key scopes used to group statistics
    And the disabled-features catalog lists the features the server has switched off
    And the time-limited features request receives an empty reply
    And the SpeedList catalog returns the configured type for the driver who requested it
