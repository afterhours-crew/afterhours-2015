# Status: APPROVED 2026-12-07 6d2cba7258db4154
# Shipped emulator regression. Line references are to docs/CAR-OWNERSHIP.md at v0.3.0, unchanged through v0.5.0.
# E936–E940 and E942–E943 are the 2026-10-18 local garage and warehouse acceptance receipts.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# Only transfer, retrieval, full-garage swap and restart were exercised live. Capacity uses portable evidence.

Feature: Storing and retrieving garage cars

  # Evidence [OBSERVED]: Lines 31–36, 104–110. E942 storage, retrieval and replacement purchase.
  @GAR-WHS-001
  Scenario: Storing a car frees a slot while keeping the car
    Given a customized MX-5 occupies a secondary garage slot
    When the player moves it to the warehouse
    Then its garage slot becomes available for another car
    And the MX-5 remains owned with the same parts, appearance and tuning
    And the balance stays the same

  # Evidence [OBSERVED]: Lines 31–36, 104–110. E942 empty-slot collection and full-garage swap.
  @GAR-WHS-002
  Scenario: Retrieving into an empty slot restores the stored car
    Given the warehouse holds the customized MX-5 and the garage has a free secondary slot
    When the player retrieves the MX-5 into that slot
    Then the same customized car occupies the selected slot
    And it leaves the warehouse without a charge

  # Evidence [OBSERVED]: Lines 34–39, 104–111. E942 full-garage MX-5/Volvo swap.
  @GAR-WHS-003
  Scenario: Swapping with the warehouse keeps both cars when the garage is full
    Given all five slots are filled and the Volvo occupies a secondary slot
    When the player swaps the stored MX-5 for the Volvo
    Then the MX-5 occupies the Volvo’s slot and the Volvo is in the warehouse
    And both cars keep their inventory and the balance stays the same

  # Evidence [OBSERVED]: Lines 104–113. E943 fresh game/server restart, collection and active-car check.
  @GAR-WHS-004
  Scenario: Stored cars and their customization survive restart
    Given the MX-5 and Volvo were both stored before the game and server stopped
    When the player reopens the warehouse after restart
    Then both cars appear in the list
    When the player retrieves the MX-5 and makes it active
    Then its green wrap, installed parts and tuning are retained while the Volvo stays stored

  # Evidence [CONSTRUCTED]: Lines 31–39, 99–103 and 111–113. Local 100-car warehouse limit and capacity regression.
  @GAR-WHS-005
  Scenario: A full warehouse accepts a swap but no additional car
    Given the warehouse already holds 100 cars
    When the player tries to store another secondary car
    Then that car stays in its slot and the warehouse count stays at 100
    When the player swaps the car for one already in the warehouse
    Then the two cars exchange places and the warehouse still holds 100 cars

  # Evidence [CONSTRUCTED]: Lines 24–26, 31–39. Shipped active-slot restriction and garage/warehouse validation.
  @GAR-WHS-006
  Scenario: The active car must be switched out before storage or sale
    Given the player has an active car and another owned garage car
    When the player attempts to store or sell the active car
    Then the active car stays in the garage and the balance stays the same
    When the player selects the other garage car
    Then the former active car occupies a secondary slot eligible for storage or sale
