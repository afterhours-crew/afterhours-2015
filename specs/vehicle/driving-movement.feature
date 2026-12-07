# Status: APPROVED 2026-12-07 f1f0a12b0cdb27a7
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Driving an owned car on the road

  # Evidence [OBSERVED]: E827, fresh post-intro garage and first drive on October 11, movement samples and a 34 MPH driving HUD screenshot.
  @VEH-MOVE-001
  Scenario: The server tracks the driving player’s car
    Given the driver has left the garage in their active car
    When the client reports forward movement for that car
    Then the server updates the owned car’s position along the road
    And the speed and direction the server shares for that car match the reported movement
