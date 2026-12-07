# Status: DRAFT (not approved)

Feature: Enter the saved garage as the local driver

  # Evidence [OBSERVED]: E875, verified Windows reboot with game and server external
  # connections blocked; E879, disconnected reboot reported by the owner. Both retained
  # the installation's earlier activation. E875 checked the same garage again on restart.
  @LOG-AUTH-001
  Scenario: A returning driver can sign in to a local session offline
    Given an already activated Windows installation has an existing post-intro local career
    And the PC has restarted with the game and server unable to reach external services
    When the player signs in locally and enters the world with EA Desktop closed
    Then the game loads that driver's inventory and opens their saved garage
    And after restarting the game and server the same driver can enter the same garage
