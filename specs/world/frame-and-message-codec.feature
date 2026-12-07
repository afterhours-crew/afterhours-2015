# Status: APPROVED 2026-12-07 d1ea96158f5d29be

Feature: Reading world frames

  # Evidence [CONSTRUCTED]: The production frame reader rejects an unsupported message shape, truncated fields and empty input.
  @WLD-FRM-001
  Scenario: An incomplete world frame cannot count as a valid message
    Given the server is reading a client world frame
    When the frame is truncated or names an unsupported message shape
    Then the reader rejects it without returning a decoded frame
