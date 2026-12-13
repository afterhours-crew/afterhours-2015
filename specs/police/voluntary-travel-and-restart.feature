# Status: DRAFT (not approved)

Feature: Voluntary travel, Restart and free-roam activities during a pursuit

  # Original capture evidence. The race Restart property switches on at chase
  # creation and off when the pursuit root releases the driver. On a free-roam
  # surrender the map permission returns on that release row as well.
  # Evidence [OBSERVED]: The Restart property flips at chase entry and root release in the Manu and MRO recordings.
  @PUR-CHOICE-001
  Scenario: Restart during a pursuit keeps the race and the pursuit running
    Given a road race is running and police hold its driver in a pursuit
    When the driver requests Restart
    Then the same race and pursuit continue with the same car and no relocation

  # Evidence [OBSERVED]: The Alive travel property switches off at chase creation and back on in the surrender release row in E1026.
  @PUR-CHOICE-002
  Scenario: A pursuit invalidates an outstanding map travel confirmation
    Given a free-roam driver has queued a map travel request
    When a pursuit starts before relocation
    Then the map disables travel and the driver keeps the car in free roam
    And after police release the driver only a fresh request can relocate the car

  # Evidence [TRACED]: The installed Collectibles gate includes Pursuits. A tester opened a donor prompt during a chase.
  @PUR-CHOICE-003
  Scenario: Donor part admission while pursued
    Given a driver has an outstanding donor part offer
    When police start a pursuit before the part is granted
    Then the pending request grants nothing and the offer is withdrawn
    And a new offer after release can be accepted

  # Evidence [TRACED]: The installed Activities gate includes Pursuits in the set that blocks starts.
  @PUR-CHOICE-004
  Scenario: A speed run can start when police release the driver
    Given a driver is held by a pursuit in free roam
    When the driver enters a speed run start area
    Then the speed run stays inactive and awards nothing
    And the driver can start the speed run on re-entry after release
