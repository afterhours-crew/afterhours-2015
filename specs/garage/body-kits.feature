# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The live check used the Mustang Race Kit. These scenarios cover supported kits with visual leaf parts.

Feature: Buying, fitting and removing supported body kits

  # Evidence [OBSERVED]: Lines 26–49. E882 live554 canceled, then crashed on purchase. Live574 bought the corrected Mustang Race Kit with nine included parts.
  @GAR-KIT-001
  Scenario: A body kit and its included parts are one purchase
    Given the car has an offer for a compatible body kit that includes visual parts
    When the compatible kit offer is read again without submitting a purchase
    Then the inventory and cash stay the same
    When the server accepts the kit purchase
    Then the car owns the kit and the kit owns each included part
    And the account is debited once for the listed kit price

  # Evidence [OBSERVED]: Lines 35–49. E882 live574 screenshots 28/35 and restarted live576.
  @GAR-KIT-002
  Scenario: Fitting the kit preserves the selected wheels and plate
    Given the car has selected wheels and accepted plate text outside the new kit’s covered slots
    When the player fits the compatible body kit
    Then the reloaded vehicle retains the fitted body kit
    And the existing wheels and plate text remain

  # Evidence [OBSERVED]: Lines 34–49. E882 live574 kit-covered Hood menu, live576 stock reset and audit 581.
  @GAR-KIT-003
  Scenario: Restoring stock allows individual parts to be changed and leaves the kit owned
    Given the car has a body kit that covers the hood slot
    When the account loads the fitted kit and its included parts
    Then the kit supplies the hood and the individual hood is outside the car’s fitted parts
    When the player restores stock except wheels
    Then the kit comes off and the previously owned hood can be fitted
    And the player can refit the owned kit without paying again
