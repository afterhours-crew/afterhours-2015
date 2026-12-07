# Status: APPROVED 2026-12-07 0c30ad22c72eba0e

Feature: AI participants in the shared world

  # Evidence [OBSERVED]: E981 and E986; November 2 world inventory, shared AI namespace.
  @AI-LIFE-001
  Scenario: An AI participant has no player identity or owned inventory
    Given a driver’s world connection is available to host an AI car
    When the server creates an AI participant and its vehicle
    Then the participant has no player identity and the car cannot be addressed as player inventory
    And repeating that spawn creates no second AI participant

  # Evidence [OBSERVED]: E981 and E986, November 2 world inventory, traffic and wandering goals.
  @AI-LIFE-002
  Scenario: Removing a rival’s connection leaves the other connection’s traffic car on its route
    Given one connection controls a traffic car on a route and another controls a roaming rival
    When the rival’s connection leaves the world
    Then the server removes the rival’s driving instruction and keeps the traffic car’s instruction active

  # Evidence [OBSERVED]: E981 and E986, November 2 world inventory, shared traffic and wandering goal allocation.
  @AI-LIFE-003
  Scenario: Traffic and rival driving instructions share one numbering sequence
    Given the last driving instruction used number 62
    When the server assigns a route to a traffic car and then a wandering instruction to a rival
    Then the traffic instruction receives number 63 and the rival instruction receives number 0
