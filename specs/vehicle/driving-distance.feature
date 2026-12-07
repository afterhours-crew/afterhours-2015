# Status: APPROVED 2026-12-07 814609df77c1e844

Feature: The driver’s saved odometer

  # Evidence [OBSERVED]: E1293 and E1301 compared the first movement of an owned car against the prologue replay. The host creation pose preceded the first client report.
  @VEH-DIST-001
  Scenario: The odometer starts at the active car’s first report
    Given the server has created the owned car away from its first driven position
    When that car sends its first position report
    Then the distance between where the car appeared and its first reported position adds nothing to the odometer
    When that car drives between reported positions and the server saves the distance
    Then the server adds the driven metres to the account and reports the total to the game in both whole kilometres and whole miles

  # Evidence [OBSERVED]: The November 2 persistence review records durable distance checkpoints. E1301 verifies the new vehicle anchor in the prologue replay.
  @VEH-DIST-002
  Scenario: Restart and retries preserve each drive’s distance once
    Given the server has committed an odometer checkpoint for this drive
    When the server restarts and the same cumulative checkpoint is retried
    Then the driver keeps the committed distance exactly once
    When another drive adds a new checkpoint
    Then its distance is added to the saved total
