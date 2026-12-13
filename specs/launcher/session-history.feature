# Status: DRAFT (not approved)

Feature: Session storage and evidence

  # Evidence [CONSTRUCTED]: Requested layout and existing UUID-only playtest sessions.
  @LCH-HIS-001
  Scenario: Retain the identity of new and historical sessions
    Given new sessions are stored under the server build and UTC timestamp plus unique ID
    When sessions are listed, opened by ID or pruned
    Then both the new layout and existing flat session folders are recognised
    And the listing preserves known profile, build and start time for each run

  # Evidence [CONSTRUCTED]: Separate client access violation and server-only playtest records.
  @LCH-HIS-002
  Scenario: Report the actual game exit separately from server shutdown
    Given the supervisor observed the game process exit with code 0xC0000005
    Then the session records that game exit even if the server later stops cleanly
    When there is no evidence of a game exit
    Then the game outcome is unknown regardless of the server's final state
