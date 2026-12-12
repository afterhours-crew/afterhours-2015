# Status: DRAFT (not approved)

Feature: Show the size of each collectible family on the HUD

  # Evidence [OBSERVED]: The official world sends a shared total at family scene creation.
  @COL-TOT-001
  Scenario: A new driver sees how many spots exist before collecting one
    Given two donut spots and one vista in the installed roster
    When the server creates the two family scenes for a fresh career
    Then the donut scene carries a total of two and the vista scene carries a total of one
    And collecting one donut changes only the driver's collected count
