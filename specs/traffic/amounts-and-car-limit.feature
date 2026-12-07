# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Changing traffic and rival amounts during a drive

  # Evidence [OBSERVED]: E1000 owner run on the v0.4.0 ancestor with 300% to 0% to 300%; roads emptied while driving, then traffic spawned again.
  @AI-LIM-001
  Scenario: Turning traffic off and back on changes the roads in the same drive
    Given the player is driving with traffic set to 300%
    When the traffic setting is changed to 0% and the player drives on
    Then the roads empty of ordinary traffic
    When traffic is set back to 300% during the same drive
    Then ordinary traffic begins to appear again

  # Evidence [OBSERVED]: E1000 owner map observation on the v0.4.0 ancestor; the server counted five rivals after lowering and eight to thirteen as the count rose.
  @AI-LIM-002
  Scenario: Changing the rival amount changes the map during the same drive
    Given the player is in free roam with 15 rivals active
    When the rival setting is reduced to 5
    Then the map shows about five rival markers
    When the setting is returned to 15 during the same drive
    Then more rival markers appear on the map
