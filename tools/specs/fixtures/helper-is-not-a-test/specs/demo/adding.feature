# Status: DRAFT (not approved)
Feature: Adding numbers

  # Evidence [TRACED]: client 0x140000000.
  # Tests:
  #   - demo::engine::tests::helper_that_is_not_a_test
  #       asserts 2 + 3 = 5.
  @DEMO-ADD-001
  Scenario: Two numbers are added
    When 2 and 3 are added
    Then the result is 5
