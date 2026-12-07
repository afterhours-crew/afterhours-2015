# Status: APPROVED 2026-12-07 7a97de12e2682470

Feature: Polling the active level

  # Evidence [CONSTRUCTED]: The poll test decodes the scene reference, selector and method, then advances the real world clock across consecutive deadlines and a stall.
  @WLD-POLL-001
  Scenario: The host polls the level root at 1.1-second intervals
    Given the host has bound the active level root's poll field
    When world time advances across a poll deadline
    Then the host emits one poll to the bound scene
    And after a stall the next poll is due 1.1 seconds after the last emission
