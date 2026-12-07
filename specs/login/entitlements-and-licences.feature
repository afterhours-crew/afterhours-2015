# Status: APPROVED 2026-12-07 3671df1bb06048e6

Feature: Account entitlements and game licence declarations

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 1/29 filtered the returned grants by the current account, persona and requested entitlement groups.
  @LOG-ENT-001
  Scenario: Entitlement queries return only the driver’s grants in the requested groups
    Given two local accounts have different grants in the same entitlement group
    When each signed-in driver requests grants in that group
    Then each reply contains only that account’s matching grant
    And a query for a different persona or account is refused

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2052/19 acknowledged the configured game licence declaration without returning awarded items.
  @LOG-ENT-002
  Scenario: The game’s configured licence declaration acknowledges existing ownership
    Given the server has a configured game item system and licence declaration
    When the game submits that declaration twice
    Then both replies acknowledge the request without awarding items
    And a declaration with a missing licence is refused
