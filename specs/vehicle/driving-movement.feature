# Status: DRAFT (not approved)
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Driving an owned car on the road

  # Evidence [OBSERVED]: E827, fresh post-intro garage and first drive on October 11, movement samples and a 34 MPH driving HUD screenshot.
  @VEH-MOVE-001
  Scenario: A fresh post-intro driver can accelerate and drive away
    Given a fresh driver with the intro already completed has driven out of the garage
    When the driver accelerates along the road
    Then the car moves away from its starting point
    And the driving HUD shows a speed above zero
