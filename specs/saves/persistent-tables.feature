# Status: APPROVED 2026-12-07 ed59d272670dc904

Feature: Keep each driver's saved career progress separate

  # Evidence [CONSTRUCTED]: November 2 persistence inventory and the persistent table service's account restore contract.
  @SAV-TBL-001
  Scenario: A driver keeps their saved REP values when a different driver starts a career
    Given one driver has a saved REP value, with other REP values unset and no saved tutorial progress
    When the server reopens that career and initializes a different driver’s career
    Then the first driver keeps the saved REP value, the unset values read as zero and the tutorial history stays empty
    And the new driver starts with zero in the same REP field
