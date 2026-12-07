# Status: APPROVED 2026-12-07 bd29307facf3230e

Feature: Keep request framing independent of network packet boundaries

  # Evidence [CONSTRUCTED]: November 2 control inventory and independent Fire2 stream fixtures.
  @NET-FIRE-001
  Scenario: Splitting or combining incoming bytes preserves frame boundaries
    Given the client sends a sequence of complete control frames
    When the connection splits or combines their bytes across reads
    Then the receiver returns those frames once in the original order
