# Status: APPROVED 2026-12-07 4e763503e08d63fc

Feature: Preserve typed lists in control requests and replies

  # Evidence [CONSTRUCTED]: November 2 control inventory and independent Heat2 wire examples covering empty, repeated and non-UTF-8 values.
  @NET-HEAT-001
  Scenario: A list of strings preserves element identity and order
    Given a control field contains a list of strings
    When the server encodes or decodes the list
    Then it preserves every element's original bytes and order, including empty and repeated strings

  # Evidence [CONSTRUCTED]: November 2 control inventory and independently encoded struct-list example.
  @NET-HEAT-002
  Scenario: A list of structures preserves its empty entries
    Given a control field contains a list of structures including an empty structure
    When the server encodes and decodes that field
    Then the original element order and the empty structure are preserved
