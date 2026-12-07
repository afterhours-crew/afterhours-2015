# Status: DRAFT (not approved)

Feature: Collecting donut spots

  # Evidence [OBSERVED]: E1285 donut samples and E1288 appendix 33. The server scorer consumes chassis samples.
  @COL-DON-001
  Scenario: A sustained donut in a donut spot qualifies the driver
    Given the server is scoring a driver inside a donut spot
    When the car completes a sustained sliding turn
    Then the server signals completion and stops that scoring query
    And straight driving at the same spot earns no completion

  # Evidence [OBSERVED]: E1285 official donut completion and revisit sequences; E1288 appendix 33.
  @COL-DON-002
  Scenario: The result follows the committed spot and a revisit adds no credit
    Given a driver enters a donut spot with an active sound receiver
    When the driver completes the spot and the account write commits
    Then the server sends the success sound, collected notice, family count and HUD change for the same driver
    And a revisit repeats the result sound without another completion or family count
    And leaving an unfinished spot sends no success sound
