# Status: APPROVED 2026-12-07 49e4ae3bb4e5344f

Feature: Apply each account change atomically

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The shared durable batch contract runs in memory and against SQLite.
  @SAV-STO-001
  Scenario: A failed change leaves both the save and its retry identifier available
    Given a driver has a committed garage and saved tables
    When a batch would leave a garage slot pointing to a removed car
    Then the entire batch is refused and its identifier can be used for a corrected batch
