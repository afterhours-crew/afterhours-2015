# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The supported cases use compatible individual parts. Story unlocks and nested or livery kits are outside this purchase scope.

Feature: Buying garage parts

  # Evidence [OBSERVED]: Lines 58–64. E882 live43/44 combined a previously owned air filter and a newly bought cooling upgrade.
  @GAR-PRT-001
  Scenario: Equipping an owned part and buying a second upgrade charges only for the purchase
    Given the player owns an unequipped part and can afford a compatible upgrade in another slot
    When the player fits the owned part, buys and fits the upgrade and saves the edit
    Then both parts stay equipped through a drive, garage return and full restart
    And the balance falls by the purchased upgrade’s listed price once

  # Evidence [OBSERVED]: Lines 325–340. E882 live227 canceled the SC-V2, and live244/246 purchased it for $10,900 and verified the restarted drive.
  @GAR-PRT-002
  Scenario: Canceling an unlocked upgrade leaves it available for later purchase
    Given a compatible upgrade is unlocked and available to buy
    When the player cancels its purchase confirmation
    Then the offer remains available and neither the owned parts nor the balance changes
    When the player subsequently buys the upgrade, fits it and saves
    Then the player pays its listed price once and the equipped upgrade and balance survive restart

  # Evidence [OBSERVED]: Lines 366–373. E933 tested the level-3 tire for $215. The installed catalog also supplies the level-2 air-filter example.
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

  # Evidence [OBSERVED]: Lines 304–309. E882 live515 selected a sway bar with a zero balance.
  @GAR-PRT-004
  Scenario: Insufficient funds leaves an unowned part unpurchased
    Given the player does not own the offered part and has less cash than its listed price
    When the player selects the offer in the garage
    Then the garage shows Insufficient Funds and the part remains unpurchased
    And the player’s balance and inventory stay the same

  # Evidence [OBSERVED]: Lines 197–205. E882 live439/446 purchased a conflicting canard as a spare.
  @GAR-PRT-005
  Scenario: A conflicting part can be bought as a spare
    Given an offered part is compatible with the car but conflicts with its installed equipment
    When the player buys the conflicting part
    Then its price is deducted once and it remains owned as a spare that cannot be fitted alongside the conflicting equipment
    And the installed equipment and saved finish stay the same

  # Evidence [OBSERVED]: docs/GARAGE-UPGRADES.md lines 567–575 specify one debit, returning the original part on retry, and a separate equip action. In E882 live808 a fuel-pump purchase and equip completed after two seconds of incoming packet loss (lines 525–534, audits 812/815, issue 80). SAV-RST-002 covers restart 814.
  @GAR-PRT-006
  Scenario: Retrying the same part purchase gives the player one part for one payment
    Given the player owns a car and can afford a compatible part on offer
    When the server receives the purchase and the game retries that same purchase
    Then the player owns one new instance of the selected part for that car
    And the player's balance falls by the listed price once
    And the car's fitted equipment stays the same until the player equips the part

  # Evidence [OBSERVED]: Lines 536–542. E882 ordinary-spare menu census 753, issue 76.
  @GAR-PRT-007
  Scenario: An ordinary purchased spare has no Sell action
    Given the player owns an ordinary spare part
    When the player opens that spare’s garage menu
    Then the menu offers no action to sell it

  # Evidence [CONSTRUCTED]: Lines 3–15. Shipped installed-catalog compatibility rule, verified by purchase scope regressions.
  @GAR-PRT-008
  Scenario: A part intended only for another car cannot be purchased for this one
    Given the offered part is incompatible with the active car
    When the player attempts to buy it for this car
    Then the balance and owned parts stay the same

  # Evidence [OBSERVED]: Lines 78–87. E882 live478 audit 487 found no nitrous in the eight-upgrade batch. The separate kit purchase and restart are recorded in live489/496.
  @GAR-PRT-009
  Scenario: Nitrous is acquired and fitted independently of other performance upgrades
    Given the car has other performance upgrades and no installed nitrous kit
    When the player buys a compatible nitrous kit at its listed price and saves it as equipped
    Then the kit is marked equipped and its price is deducted once
    And the equipped label and resulting balance survive a full restart
