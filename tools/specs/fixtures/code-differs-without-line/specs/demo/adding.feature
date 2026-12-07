# Status: DRAFT (not approved)
Feature: Adding numbers

  # Evidence [TRACED]: client 0x140000000.
  # Tests:
  #   - demo::tests::adds_two_numbers
  #       asserts 2 + 3 = 5.
  @DEMO-ADD-001 @code-differs
  Scenario: Two numbers are added
    When 2 and 3 are added
    Then the result is 5
