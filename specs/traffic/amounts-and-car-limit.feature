# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Changing traffic and rival amounts during a drive

  # Evidence [OBSERVED]: E1000 owner run on the v0.4.0 ancestor with 300% to 0% to 300%; roads emptied while driving, then traffic spawned again.
  @AI-LIM-001
  Scenario: Turning traffic off and back on changes the roads in the same drive
    Given the player is driving with ordinary traffic enabled
    When the player disables traffic and drives away from the existing traffic cars
    Then the roads empty of ordinary traffic
    When the player enables traffic again during the same drive
    Then ordinary traffic begins to appear again

  # Evidence [OBSERVED]: E1000 owner map observation on the v0.4.0 ancestor; the server counted five rivals after lowering and eight to thirteen as the count rose.
  @AI-LIM-002
  Scenario: Changing the rival amount changes the map during the same drive
    Given the active rival population has reached its current limit in free roam
    When the player lowers the rival limit and drives clear of nearby racers
    Then the number of rival markers falls to the new limit
    When the player raises the limit again during the same drive
    Then more rival markers appear on the map
