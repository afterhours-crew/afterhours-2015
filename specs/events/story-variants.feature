# Status: APPROVED 2026-12-07 9ddd55171c2adac3

Feature: Keep one race record for the story and ordinary versions of the same event

  # Evidence [OBSERVED]: E1282 and E1283 opening sprint results and records. The maintained ordinary Sprint 007 continuation starts from the saved story win.
  @EVT-NAR-001
  Scenario: The ordinary sprint remains playable after its story variant and shares its career record
    Given the driver has won the story version of In the Driver’s Seat
    When the driver enters and finishes the ordinary version after completing that story objective
    Then the ordinary finish adds an attempt to the existing record for the race
    And the repeat leaves the driver’s story invitations unchanged
