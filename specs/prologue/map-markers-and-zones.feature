# Status: APPROVED 2026-12-07 8c32aee1b2721563

Feature: Publish prologue world areas when the driver can use them

  # Evidence [OBSERVED]: The same prologue session queue carries the Alive transition and the three configured activity-area subscriptions in the server integration check.
  @PRO-VOL-001
  Scenario: A movie stops monitoring driving activity areas after the driver leaves active play
    Given the server is monitoring the configured driving activity areas for this driver
    When a prologue movie begins and the driver leaves active play
    Then the server tells the game the driver has left active play before it withdraws each monitored activity area

  # Evidence [OBSERVED]: E1194 career start. Official event volumes and map notifications join on Leaving Opening, activities follow Alive, and loading the garage clears the start-area memberships.
  @PRO-VOL-002
  Scenario: Starting a prologue drive enables its event areas and loading the garage clears them
    Given the prologue has event start areas with map notifications and driving activity areas to monitor
    When the driver leaves the opening sequence for a prologue drive
    Then the server starts monitoring the event start areas for that driver and enables their map notifications
    When the driver leaves active play to return to the garage
    Then the server stops monitoring the driving activity areas first
    And it stops monitoring the event start areas when garage loading begins
