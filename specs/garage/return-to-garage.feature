# Status: APPROVED 2026-12-07 08467b1bf3aa49b8
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Returning to the garage during an ordinary drive

  # Evidence [OBSERVED]: E866 and E867, three ordinary exits and returns with the same Mustang.
  # E879, E883's second Windows launcher run and the v0.3.0 Local Launcher guide corroborate the PageDown return.
  @GAR-RET-001
  Scenario: Returning on successive trips restores the active garage car
    Given the garage has an active car assigned to the driver
    When the driver takes that car out and the server handles their return
    Then the garage has loaded the same selected model for the same driver
    When the driver leaves and returns again in the same session
    Then the second return restores the car to its active garage slot
