# Status: APPROVED 2026-12-07 6f8c06aa5467625e

Feature: Donor cars and their rewards

  # Evidence [OBSERVED]: E1285 donor accept, state-8 part with owner 0, collected notice and underground message. E1288 appendix 33.
  @COL-CAR-001
  Scenario: Accepting a donor car grants its part and message once
    Given a driver with an uncollected donor car is offered its reward
    When the driver accepts the donor car and the server commits the collection
    Then the inventory change identifies one unclaimed part and the account has one unread donor message
    And the server marks the car collected, withdraws its offer and announces the message
    And replaying the collection leaves the save unchanged

  # Evidence [OBSERVED]: E1130 originally hung on claim. E1285 records three official claim replies; the later server regression submits and decodes that operation.
  @COL-CAR-002
  Scenario: The parts inbox can claim a donor reward for an owned car
    Given the driver has a claimable part in the inbox and an owned car
    When the driver sends a claim for that part to the owned car
    Then the server commits the part to the car and replies with that owned part alone
    And claiming the same part again receives a refusal and leaves the inventory unchanged
