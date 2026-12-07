# Status: DRAFT (not approved)

Feature: Startup catalogs

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 7/15, 2050/75, 2050/78 and 2055/1 returned configured scope, disabled features, time-limited state and per-persona speed-list data.
  @LOG-CAT-001
  Scenario: Startup catalogs return configured capabilities and bind speed-list types to the requester
    Given the server has configured key scopes, disabled features and speed-list types
    When a local persona requests the four startup catalogs
    Then the server returns its key scopes, disabled feature list and empty time-limited feature reply
    And the speed-list reply contains the configured type and the requesting persona
