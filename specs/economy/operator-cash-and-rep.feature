# Status: DRAFT (not approved)

Feature: Set test cash or REP on a stopped local account

  # Evidence [OBSERVED]: v0.5.0 Garage Upgrades guide, Give a local test account cash,
  # and the release's stopped-account command check for stale edits.
  @ECO-OPS-001
  Scenario: A stale cash edit cannot overwrite a successful adjustment
    Given an operator reads the current save generation of a stopped test driver
    When the operator sets the balance to 2,500 using that generation
    And tries to set it to 9,000 using the same old generation
    Then the second change is refused and the saved balance is 2,500

  # Evidence [OBSERVED]: v0.5.0 Garage Upgrades guide, Give a local test account REP.
  # The portable check supplied a three-level table with thresholds of 0, 10 and 25 REP.
  @ECO-OPS-002
  Scenario: Setting a test REP level uses its score threshold
    Given the operator selects a valid level for a stopped test driver
    When the operator applies that level against the current save generation
    Then total REP equals the starting score for the selected level
    And the driver's Build, Crew, Outlaw, Speed and Style scores keep their previous values
