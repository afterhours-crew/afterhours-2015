# Status: APPROVED 2026-12-07 4c7307c56ff77dd5

Feature: Deliver complete launcher messages in stream order

  # Evidence [CONSTRUCTED]: November 2 local launcher socket inventory and the released framing contract.
  @LSX-COD-001
  Scenario: Partial messages wait for their terminator
    Given two complete launcher messages followed by an unfinished message
    When their bytes arrive across different socket reads
    Then the receiver returns both complete messages in order and retains the unfinished tail
