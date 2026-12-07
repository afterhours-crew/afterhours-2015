# Status: DRAFT (not approved)

Feature: Arithmetic in driving-score graphs

  # Evidence [CONSTRUCTED]: The score program executes the native rounding operator for positive and negative fractional inputs including half steps, and checks the integer conversion limit.
  @REP-MATH-001
  Scenario: Score rounding adds one half and truncates toward zero
    Given a driving-score expression rounds a finite in-range value
    When the score engine evaluates its rounding instruction
    Then it adds one half and truncates the result toward zero, including for negative inputs
