# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The live check used this Mustang kit. Nested kits, bundled library liveries and direct selection of kit-owned children are outside its scope.

Feature: Buying, fitting and removing the Mustang Race Kit

  # Evidence [OBSERVED]: Lines 26–49. E882 live554 canceled successfully (audit 561), then crashed on purchase. Live574 passed the corrected purchase (inventory 575).
  @GAR-KIT-001
  Scenario: The Mustang Race Kit is one purchase for the kit and its parts
    Given the Mustang Race Kit is offered for the player’s car
    When the player cancels the purchase
    Then the inventory and cash stay the same
    When the player confirms the purchase
    Then the player owns the kit and its nine included parts for the displayed kit price alone

  # Evidence [OBSERVED]: Lines 35–49. E882 live574 screenshots 28/35 and restarted live576.
  @GAR-KIT-002
  Scenario: Fitting the kit preserves the selected wheels and plate
    Given the car has the tested wheels and accepted plate text
    When the player fits the Mustang Race Kit
    Then the kit is visible in free roam and after garage return and restart
    And the existing wheels and plate text remain

  # Evidence [OBSERVED]: Lines 34–49. E882 live574 kit-covered Hood menu, live576 stock reset and audit 581.
  @GAR-KIT-003
  Scenario: Restoring stock allows individual parts to be changed and leaves the kit owned
    Given the Mustang Race Kit is fitted
    When the player opens its covered Hood menu
    Then the game offers to restore stock before the hood can be changed
    When the player restores stock except wheels
    Then the kit comes off and the previously owned hood can be fitted
    And the player can refit the owned kit without paying again
