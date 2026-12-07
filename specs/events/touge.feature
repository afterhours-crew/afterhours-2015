# Status: APPROVED 2026-12-07 f43b69c07e429d0f

Feature: Resolve a touge result after its holding period

  # Evidence [OBSERVED]: E1288 touge result order and the installed holding delay on Touge 014. The maintained run earns driving-style REP. Its tied contest scores do not establish the tie-break rule.
  @EVT-TOU-001
  Scenario: Crossing the line starts the holding period before the server publishes touge results
    Given the driver is competing against the installed opponent field in Touge 014
    When the sliding driver crosses the finish line first
    Then the server starts the holding state and waits five seconds before publishing the result
    And the result includes the awarded cash and total REP, including the driver’s banked driving-style REP

  # Evidence [OBSERVED]: E1288 MRO and the drift-prestige captures. Unequal scores in the real installed event distinguish rank by score from road order.
  @EVT-TOU-002
  Scenario: An opponent crossing first starts the timer while the human can still win on score
    Given the driver has the highest banked score but is still racing their Touge route
    When one opponent reaches the line before the driver
    Then at the end of the holding timer the driver finishes first on score without crossing the line
