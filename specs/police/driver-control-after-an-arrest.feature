# Status: DRAFT (not approved)

Feature: Driver control after an arrest

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [OBSERVED]: the arrest removes the driver's race orders and applies the handbrake in the same update.
  @PUR-BST-OUT-004
  Scenario: An arrest holds the driver's car during a race
    Given a driver is following the race route
    When police arrest the driver
    Then the driver's race orders end immediately and the car is held on the handbrake alone
    And the driver cannot take control of the car during the arrest
    When the arrest results close while the race is still running
    Then the driver regains control and receives the same race route again
