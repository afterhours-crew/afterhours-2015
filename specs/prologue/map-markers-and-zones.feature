# Status: DRAFT (not approved)

Feature: Publish prologue world areas when the driver can use them

  # Evidence [OBSERVED]: The same prologue session queue carries the Alive transition and the three configured activity-area subscriptions in the server integration check.
  @PRO-VOL-001
  Scenario: A movie withdraws the driving activity areas once the driver leaves active play
    Given the driving player is subscribed to the configured activity volumes
    When the prologue movie begins and the server publishes the driver’s departure from active play
    Then the server withdraws each activity volume after publishing the departure

  # Evidence [OBSERVED]: E1194 career start. Official event volumes and map notifications join on Leaving Opening, activities follow Alive, and loading the garage clears the start-area memberships.
  @PRO-VOL-002
  Scenario: Starting each prologue drive enables its event areas and loading the garage removes the subscriptions
    Given the prologue has configured event start volumes, activity volumes and start-area map notifications
    When the driver leaves the opening sequence for a prologue drive
    Then the server subscribes the driver to the event start areas and enables their map notifications
    When the driver leaves active play and the garage starts loading
    Then the server withdraws activity memberships first and the event start subscriptions at garage loading
