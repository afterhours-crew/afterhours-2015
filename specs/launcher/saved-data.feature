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
    Then the selection is cleared and no other account is promoted
    And saved copies, other drivers and settings survive
    And an interrupted deletion resumes for the originally confirmed account

  # Evidence [CONSTRUCTED]: Owner's launcher service contract, 2026-12-13.
  @LCH-SAV-003
  Scenario: Supervise only the assigned career
    Given the launcher supplies an opaque career ID and a local data directory
    When setup explicitly permits initialisation in an unused directory
    Then the server creates that ID and subsequent launches use it
    And profile, story and play for this assignment cannot choose a different account
    When the assigned database is missing during ordinary play
    Then the server reports the missing career without creating a replacement

  # Evidence [CONSTRUCTED]: Owner's requirement to reset all progress for one game.
  @LCH-SAV-004
  Scenario: Reset progress and restore a matching standalone copy
    Given the player confirmed the assigned account and its displayed generation
    When Reset acquires exclusive ownership and creates the recovery copy
    Then it atomically installs the fresh prologue inventory, garage and story
    And it resets earned persistent values, liveries, entitlements, speedwall, kickback and replay history
    And account identity and preferences survive while the generation advances
    When Restore receives a standalone copy from version 0.6.3 or later for this account
    Then it saves another recovery copy and installs the progress from that copy
    And a mismatching account, invalid copy or stale generation leaves current progress intact

  # Evidence [CONSTRUCTED]: Owner's idle-host maintenance requirements and the supervisor's idle stop request.
  @LCH-SAV-005
  Scenario: Release a private idle writer for a confirmed replacement
    Given a caller identifies its live supervisor and the exact confirmed account
    When that private host is idle and has no pending play request
    Then it may stop and the replacement waits for exclusive ownership
    And the generation is rechecked under the account writer lease
    When active play, a shared listener, another owner or timeout prevents the operation
    Then no career is replaced and a fresh attempt can be made later
