# Status: DRAFT (not approved)

Feature: Managing a selected local career

  # Evidence [CONSTRUCTED]: Player request for independent save copies and the storage repository's verified SQLite backup.
  @LCH-SAV-001
  Scenario: Save one career as a usable copy
    Given an idle data folder with a selected local driver
    When the player chooses a destination for a copy
    Then a new folder contains the account selection and a standalone database of that driver
    And the profile command can open that folder after the original is removed
    And another copy leaves the earlier copy intact

  # Evidence [CONSTRUCTED]: Player request for scoped deletion and the server's data directory and account writer locks.
  @LCH-SAV-002
  Scenario: Delete exactly the confirmed active career
    Given the player's confirmation identifies the active account
    When a running session holds the folder or the selection has changed
    Then deletion is refused and both careers stay intact
    When the confirmed idle career is deleted
    Then the next remaining saved account becomes active, or setup can create a fresh driver
    And saved copies, other drivers and settings survive
    And an interrupted deletion resumes for the originally confirmed account
