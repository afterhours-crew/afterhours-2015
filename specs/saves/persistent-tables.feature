# Status: DRAFT (not approved)

Feature: Restore only the current account's career tables

  # Evidence [CONSTRUCTED]: November 2 persistence inventory and the persistent table service's account restore contract.
  @SAV-TBL-001
  Scenario: Loading an existing save preserves its sparse career progress
    Given two local accounts and saved progress on one of them
    When their career tables are initialized or loaded again
    Then saved progress survives and each account receives only its own rows
