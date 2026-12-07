# Status: APPROVED 2026-12-07 19d1772a9c169cc9
# Release evidence and current server functions for each scenario are linked in specs/evidence/scenario-sources.md.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The live check used the Mustang Race Kit. These scenarios cover supported kits with visual leaf parts.

Feature: Buying, fitting and removing supported body kits

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live554 canceled, then crashed on purchase. Live574 bought the corrected Mustang Race Kit with nine included parts.
  @GAR-KIT-001
  Scenario: A body kit and its included parts are one purchase
    Given the car has an offer for a compatible body kit that includes visual parts
    When the game requests the same kit offer again without buying it
    Then the inventory and cash stay the same
    When the player buys the kit
    Then the car owns the body kit together with every part included in it
    And the player pays the kit’s listed price once

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live574 screenshots 28/35 and restarted live576.
  @GAR-KIT-002
  Scenario: Fitting the kit preserves the selected wheels and plate
    Given the car has selected wheels and accepted plate text outside the new kit’s covered slots
    When the player fits the compatible body kit
    Then the reloaded vehicle retains the fitted body kit
    And the existing wheels and plate text remain

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live574 kit-covered Hood menu, live576 stock reset and audit 581.
  @GAR-KIT-003
  Scenario: Fitting a body kit replaces the hood until the player restores stock
    Given the player has fitted a kit that covers the hood and still owns the previous hood
    When the player reopens the garage with the kit fitted
    Then the car uses the kit’s hood and the previous hood is unequipped
    When the player restores stock except wheels
    Then the kit comes off and the player can fit the hood they already own
    And the player can refit the owned kit without paying again
