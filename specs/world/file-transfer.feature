# Status: APPROVED 2026-12-07 16e369a0ff4dd8b9

Feature: Completing a world file transfer

  # Evidence [CONSTRUCTED]: The Items transfer test checks the exact assembled bytes, a conflicting block batch and a repeated finish.
  @WLD-FILE-001
  Scenario: Out-of-order blocks and retries produce one complete file
    Given the receiver has started an Items file transfer
    When blocks arrive out of order, a batch conflicts with earlier bytes and transfer messages repeat
    Then a finish with missing blocks cannot deliver the file
    And the receiver rejects the conflicting batch as a whole
    And once all blocks arrive the receiver delivers the original file exactly once
