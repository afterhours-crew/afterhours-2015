# Status: DRAFT (not approved)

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
  Scenario: Retiring a rival leaves independently owned traffic active
    Given two connections each have an AI car in the shared world
    When the server assigns one a traffic goal and the other a wandering goal
    Then both goals use the same allocation sequence across its wrap point
    And retiring the wandering connection removes only its goal and leaves the traffic goal active
