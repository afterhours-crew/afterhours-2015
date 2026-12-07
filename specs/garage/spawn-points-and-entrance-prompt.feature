# Status: APPROVED 2026-12-07 8922b27bff77bb4b
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: The entrance prompt on a return visit to the garage

  # Evidence [OBSERVED]: E866 and E867, drive-away and reverse approach after an ordinary garage visit. E1282 recorded a separate failure after an in-race Restart.
  @GAR-SPAWN-001
  Scenario: The garage entrance offers entry only while the driver occupies it
    Given the free-roam participant is assigned the garage entrance
    And the client reports entering it and the server enables the entry prompt
    When the client reports leaving the entrance
    Then the server disables the entry prompt
    When the client reports entering the same entrance again
    Then the server enables the entry prompt again
