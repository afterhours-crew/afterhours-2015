# Status: APPROVED 2026-12-07 c0205e394d881d29

Feature: Serve the returning local driver's saved identity and garage

  # Evidence [OBSERVED]: E875, verified Windows reboot with game and server external
  # connections blocked; E879, disconnected reboot reported by the owner. Both retained
  # the installation's earlier activation. E875 checked the same garage again on restart.
  @LOG-AUTH-001
  Scenario: A local login reopens the same saved driver and garage after restart
    Given a saved local driver has an owned car in a particular garage slot
    When the server opens that career and handles local login and inventory requests
    Then it returns the saved account, driver name, persona, owned inventory and garage slot
    And handling a new session after reopening the account returns the same saved driver and garage
