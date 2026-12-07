# Status: APPROVED 2026-12-07 7dab85ce15a085e0

Feature: Collecting donut spots

  # Evidence [OBSERVED]: E1285 donut samples and E1288 appendix 33. The server scorer consumes chassis samples.
  @COL-DON-001
  Scenario: A sustained donut in a donut spot qualifies the driver
    Given the server is scoring a driver inside a donut spot
    When the car completes a sustained sliding turn
    Then the server signals completion and stops scoring that attempt
    And straight driving at the same spot earns no completion

  # Evidence [OBSERVED]: E1285 official donut completion and revisit sequences; E1288 appendix 33.
  @COL-DON-002
  Scenario: A donut spot counts once and a revisit repeats its success sound
    Given the driver's game is ready to play sounds at an uncollected donut spot
    When the driver completes the spot for the first time
    Then once the completion is saved, the server sends that driver's game the success sound, collection notice, updated donut count and HUD change
    When the driver revisits the collected spot
    Then the server sends the success sound again without a new completion or another donut-count update
    When the driver leaves an attempt unfinished
    Then the server sends no success sound
