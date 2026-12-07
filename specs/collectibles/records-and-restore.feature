# Status: DRAFT (not approved)

Feature: Show the driver's recorded collectibles in My NFS

  # Evidence [OBSERVED]: E1130, 612a1c3 preview, 2026-10-23. Donut_002 and
  # DonorCar_001 were prepared on a stopped account and checked in the game.
  @COL-REC-001
  Scenario: My NFS shows the driver's collected donut spots and donor cars
    Given the driver has saved records for collected donut spots and donor cars
    When My NFS requests the driver's collectible records
    Then the response identifies the collected spots and cars as completed for that driver
