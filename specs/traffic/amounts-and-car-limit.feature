# Status: APPROVED 2026-12-07 44895a2f18d26ff0
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Changing traffic and rival amounts during a drive

  # Evidence [OBSERVED]: E1000 owner run on the v0.4.0 ancestor with 300% to 0% to 300%; roads emptied while driving, then traffic spawned again.
  @AI-LIM-001
  Scenario: Changing traffic density changes the cars in the current world
    Given the server has spawned ordinary traffic around a driver in free roam
    When traffic is disabled and the driver leaves those cars behind
    Then the server removes those traffic cars from the world and spawns none
    When traffic is enabled again during the same drive
    Then the server spawns ordinary traffic in the driver’s world again

  # Evidence [OBSERVED]: E1000 owner map observation on the v0.4.0 ancestor; the server counted five rivals after lowering and eight to thirteen as the count rose.
  @AI-LIM-002
  Scenario: Changing the rival limit changes the current driver’s map updates
    Given the server is sending this driver as many rival positions as the current limit allows
    When the rival limit is lowered and the driver moves clear of the existing racers
    Then the number of rival positions the server sends this driver falls to the new limit
    When the limit is raised again while the same driver stays in free roam
    Then the server sends this driver more rival positions up to the raised limit
