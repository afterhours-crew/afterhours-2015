# Status: DRAFT (not approved)
Feature: Adding numbers

  # Evidence [TRACED]: client 0x140000000.
  # Tests:
  #   - demo::tests::a_test_that_was_renamed
  #       asserts 2 + 3 = 5.
  @DEMO-ADD-001
  Scenario: Two numbers are added
    When 2 and 3 are added
    Then the result is 5
