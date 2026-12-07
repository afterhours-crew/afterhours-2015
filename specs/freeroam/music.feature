# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Music in the garage and on the road

  # Evidence [OBSERVED]: E1136 run 2, October 24 following v0.5.0. The owner heard music in the garage, in free roam and again after returning.
  @MUS-DIR-001
  Scenario: Music plays across an ordinary garage round trip
    Given the player is in the garage with music playing
    When the player leaves the garage and drives in free roam
    Then music plays during the drive
    When the player returns to the garage
    Then music plays in the garage again

  # Evidence [OBSERVED]: E1137 main garage view, October 24 following v0.5.0. The observation was at a song change.
  @MUS-DIR-002
  Scenario: A song change shows the now-playing notification in the garage
    Given the player is at the main garage view with music playing
    When the next song starts
    Then the now-playing notification appears
