# Status: DRAFT (not approved)

Feature: Load the driver's committed inventory

  # Evidence [CONSTRUCTED]: November 2 inventory-load contract, with a durable item change and a byte-for-byte response comparison.
  @ITM-INV-001
  Scenario: The inventory response includes saved changes after reopening the account
    Given an owned item's price was changed and saved
    When the same account requests its inventory after a restart
    Then the returned item includes the changed price and the response matches the pre-restart inventory
