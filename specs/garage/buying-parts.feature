# Status: APPROVED 2026-12-07 4e610bee5cef3c7d
# Release evidence and current server functions for each scenario are linked in specs/evidence/scenario-sources.md.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The supported cases use compatible individual parts. Story unlocks and nested or livery kits are outside this purchase scope.

Feature: Buying garage parts

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live43/44 combined a previously owned air filter and a newly bought cooling upgrade.
  @GAR-PRT-001
  Scenario: Equipping an owned part and buying a second upgrade charges only for the purchase
    Given the player owns an unequipped part and can afford a compatible upgrade in another slot
    When the player fits the owned part, buys and fits the upgrade and saves the edit
    Then both parts remain fitted when the server reloads the account
    And the balance falls by the purchased upgrade’s listed price once

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live227 canceled the SC-V2, and live244/246 purchased it for $10,900 and verified the restarted drive.
  @GAR-PRT-002
  Scenario: Reading an unlocked offer leaves it available for a later purchase
    Given a compatible upgrade is unlocked and available to buy
    When the game requests the available upgrades again without buying this one
    Then the offer remains available and neither the owned parts nor the balance changes
    When the player subsequently buys the upgrade, fits it and saves
    Then the player pays its listed price once and the equipped upgrade and balance survive restart

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E933 tested the level-3 tire for $215. The installed catalog also supplies the level-2 air-filter example.
  @GAR-PRT-003
  Scenario Outline: Buying an unlocked part debits its listed price
    Given the car has an unpurchased <part> offer unlocked at REP level <level>
    When the player buys the part at its listed price of <price> dollars
    Then the purchased part belongs to that car
    And the balance falls by exactly <price> dollars

    Examples:
      | part       | level | price |
      | tire       | 3     | 215   |
      | air filter | 2     | 920   |

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live515 selected a sway bar with a zero balance.
  @GAR-PRT-004
  Scenario: Trying to buy a part without enough cash leaves the car and balance unchanged
    Given the player does not own the offered part and has less cash than its listed price
    When the player tries to buy the part for this car
    Then the purchase is rejected for insufficient funds and the part remains unpurchased
    And the player’s balance and inventory stay the same

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live439/446 purchased a conflicting canard as a spare.
  @GAR-PRT-005
  Scenario: A conflicting part can be bought as a spare
    Given an offered part is compatible with the car but conflicts with its installed equipment
    When the player buys the conflicting part
    Then its price is deducted once and it remains owned as a spare that cannot be fitted alongside the conflicting equipment
    And the installed equipment and saved finish stay the same

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0 documents one debit and the return of the original part on a purchase retry. E882 live808 records a fuel-pump purchase during two seconds of packet loss and a retransmitted file-transfer start. SAV-RST-002 covers the subsequent restart.
  @GAR-PRT-006
  Scenario: Retrying the same part purchase gives the player one part for one payment
    Given the player owns a car and can afford a compatible part on offer
    When the server receives the purchase and the game retries that same purchase
    Then the player owns one new instance of the selected part for that car
    And the player's balance falls by the listed price once
    And the car's fitted equipment stays the same until the player equips the part

  # Evidence [CONSTRUCTED]: Garage Upgrades v0.3.0. Shipped installed-catalog compatibility rule, verified by purchase scope regressions.
  @GAR-PRT-008
  Scenario: A part intended only for another car cannot be purchased for this one
    Given the offered part is incompatible with the active car
    When the player attempts to buy it for this car
    Then the balance and owned parts stay the same

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live478 audit 487 found no nitrous in the eight-upgrade batch. The separate kit purchase and restart are recorded in live489/496.
  @GAR-PRT-009
  Scenario: Nitrous is acquired and fitted independently of other performance upgrades
    Given the car has other performance upgrades and no installed nitrous kit
    When the player buys a compatible nitrous kit at its listed price and saves it as equipped
    Then the kit is fitted to the car and its price is deducted once
    And the equipped kit and resulting balance survive an account reload
