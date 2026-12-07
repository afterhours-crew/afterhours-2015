# Status: DRAFT (not approved)

Feature: Show the driver's recorded collectibles in My NFS

  # Evidence [OBSERVED]: E1130, 612a1c3 preview, 2026-10-23. The two records were
  # prepared on a stopped account and checked in the actual game. This run ended before restart.
  @COL-REC-001
  Scenario: The menu shows the donut spot and donor car already collected
    Given the driver's save records Donut_002 and DonorCar_001 as collected
    When the player opens My NFS and selects Collectibles
    Then both Donut_002 and DonorCar_001 are shown as collected
