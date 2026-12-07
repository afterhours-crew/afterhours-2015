# Status: APPROVED 2026-12-07 e054586e357896a2

Feature: Reading and upgrading older local careers

  # Evidence [OBSERVED]: E1288, Post-Amy takeover appendix 70 (2026-11-07). The owner’s version-5 save exposed a read/write compatibility regression in bundle qualification. 41b5025e repaired old-save inspection and migration.
  @SAV-MIG-001
  Scenario: An existing version-5 career can be inspected unchanged and upgraded without losing progress
    Given a stopped version-5 account contains a car, a garage slot, saved tables, account documents and a wrap record
    When the server inspects the account read-only
    Then it reports version 5 and returns the saved contents without changing the database file
    When a writer upgrades the account and opens it again
    Then the current schema retains the same inventory, slots, tables, account documents and wrap record
    And a second upgrade leaves the current account unchanged

  # Evidence [OBSERVED]: E1288, Post-Amy takeover appendix 70, version checks. Read-only inspection and migration refuse an unknown newer schema.
  @SAV-MIG-002
  Scenario: A save from an unsupported newer schema stays untouched
    Given a stopped local career uses a newer schema than this server supports
    When the server attempts to inspect and upgrade the career
    Then both operations report an unsupported version and the database bytes stay unchanged

  # Evidence [CONSTRUCTED]: Nov 2 release inventory, appendix 3, documents the successive SQLite inventory migrations and retained batch history.
  @SAV-MIG-003
  Scenario Outline: Opening a legacy inventory preserves its items and previous writes
    Given a local account has a committed item in a version <version> save
    When a new writer opens the account
    Then its original item and generation survive the upgrade
    And retrying the original write returns its saved receipt and leaves the inventory unchanged
    Examples:
      | version |
      | 1       |
      | 2       |
      | 3       |
      | 4       |

  # Evidence [CONSTRUCTED]: The storage contract at dd364dc bounds an account at 8,192 inventory items. Both storage adapters have an independent fill-to-limit regression.
  @SAV-MIG-004
  Scenario: A full inventory rejects an additional item without disturbing the account
    Given an account contains 8192 inventory items
    When the server tries to add one more item
    Then the change is refused and all original items and the saved generation remain
