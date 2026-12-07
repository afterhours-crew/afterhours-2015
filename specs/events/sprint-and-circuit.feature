# Status: APPROVED 2026-12-07 9ae0b48756bfdfb2

Feature: Count route checkpoints and laps in sprints and circuits

  # Evidence [OBSERVED]: E1282 sprint races and E1284 Circuit 005. The installed-event test drives each supported sprint and circuit variant through the server.
  @EVT-SPR-001
  Scenario: The finish comes after the last checkpoint of the final authored lap
    Given the driver can enter the installed sprint and circuit routes
    When the driver crosses the checkpoints of each route in order through its final lap
    Then the server reports each checkpoint and lap in sequence and credits one finish per completed route
