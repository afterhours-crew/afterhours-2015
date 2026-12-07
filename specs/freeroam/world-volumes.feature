# Status: DRAFT (not approved)

Feature: Track world-area membership for each driver

  # Evidence [OBSERVED]: World activation crossing protocol and per-participant subscription in the November 2 world inventory.
  @FRM-VOL-001
  Scenario: Repeated, stale or foreign crossings cannot move the driver to another side of a volume
    Given the server has subscribed two drivers to the same world volume
    When one driver reports entering, enters again, then reports leaving
    Then a late entry leaves that driver outside the volume
    And an entry naming the other driver is rejected and leaves their membership untouched
