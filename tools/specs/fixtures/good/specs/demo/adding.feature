# Status: DRAFT (not approved)
# Modules: demo::engine, demo

Feature: Adding numbers

  # Evidence [TRACED]: client 0x140000000 adds its two arguments.
  # Tests:
  #   - demo::tests::adds_two_numbers
  #       asserts 2 + 3 = 5.
  #   - demo::tests::nested::a_brace_in_a_string_does_not_end_the_module
  #       asserts nothing about adding; here to exercise the module path.
  #   - story: demo-case / sum row
  #       the case's sum equals the official one.
  @DEMO-ADD-001
  Scenario: Two numbers are added
    Given the numbers 2 and 3
    When they are added
    Then the result is 5

  # Evidence [OBSERVED, INFERRED]: capture demo rows 10-12; the sign rule is inferred.
  # Tests:
  #   - demo::tests::adds_a_negative_number
  #       asserts 2 + -3 = -1 only; the capture's larger values are not asserted.
  # Code differs: the code wraps at 32 bits; the capture shows 64-bit sums.
  @DEMO-ADD-002 @partial @code-differs
  Scenario Outline: A negative number is added
    Given the numbers <a> and <b>
    When they are added
    Then the result is <sum>

    Examples:
      | a | b  | sum |
      | 2 | -3 | -1  |

  # Evidence [TRACED]: client 0x140000100 returns 900.
  # Tests:
  #   - demo::engine::tests::idles_at_900_rpm [gated: DEMO_DIR]
  #       asserts 900 rpm.
  @DEMO-IDLE-001 @gated
  Scenario: The engine idles at 900 rpm
    When the engine idles
    Then it turns at 900 rpm

  # Evidence [TRACED]: client 0x140000200 clamps the sum at 1000.
  # Tests: none
  @DEMO-ADD-003 @untested
  Scenario: The sum is clamped
    When 600 and 600 are added
    Then the result is 1000

  # Evidence [CONSTRUCTED]: no evidence; a placeholder rule.
  # Tests: none
  @DEMO-ADD-004 @not-built
  Scenario: The sum is logged
    When two numbers are added
    Then one line is logged
