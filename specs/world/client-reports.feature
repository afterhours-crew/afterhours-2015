# Status: APPROVED 2026-12-07 36db69759d69dfbe

Feature: Receiving client world reports

  # Evidence [CONSTRUCTED]: The player listener receives a frame containing both records, checks the rejected and accepted transfer state, and checks another listener independently.
  @WLD-CLI-001
  Scenario: Client information and an accompanying file start commit together
    Given a frame contains client information followed by a file start
    When the server receives a frame with trailing invalid data and then its complete valid form
    Then the rejected frame starts no transfer and saves no client information
    And the valid frame starts one transfer and subsequent updates use that connection's client information
