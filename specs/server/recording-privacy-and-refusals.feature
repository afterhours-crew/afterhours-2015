# Status: APPROVED 2026-12-07 d8299347d58593cc

Feature: Protect traffic in default diagnostics

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The default recorder is exercised with a marked private payload.
  @SRV-REC-001
  Scenario: Default diagnostics omit message bodies
    Given the server uses its default diagnostics
    When it receives a message containing private data
    Then the log records the message size and creates no copy of its payload

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The opt-in recorder writes the accepted bytes and emits a limit marker.
  @SRV-REC-002
  Scenario: An explicit raw recording respects its event limit
    Given raw protocol recording is explicitly enabled with a finite event limit
    When traffic continues after the limit is reached
    Then only the accepted bytes are stored and the recording records that the limit stopped it
