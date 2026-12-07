# Status: APPROVED 2026-12-07 850e4d738c0ad95d

Feature: Reliable application messages on a world link

  # Evidence [CONSTRUCTED]: The receive test extracts assembled bytes and the following message from the real channel receiver.
  @WLD-APP-001
  Scenario: A fragmented message is delivered once across retries and sequence wrap
    Given an application message spans several reliable sequences
    When the first fragment repeats and the following sequences cross the sequence-number boundary
    Then the receiver delivers the complete original message followed by the next message in order
    And another copy of the sequence delivers nothing
