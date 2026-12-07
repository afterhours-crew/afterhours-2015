# Status: APPROVED 2026-12-07 541f1632444b46e3

Feature: Acknowledge changes to an account's inventory

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The server emits one change notification for the root and its awarded children.
  @ITM-OPS-001
  Scenario: A story reward announces its complete item tree
    Given a story reward contains a root item and child items
    When the server announces the award
    Then one change notification contains the complete awarded item tree

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. Each unsupported items operation is submitted to the exchange.
  @ITM-OPS-002
  Scenario: An unrecognized inventory action receives a rejection
    Given a driver has an open inventory session
    When the driver sends an unsupported inventory operation
    Then the server returns a rejected transaction
