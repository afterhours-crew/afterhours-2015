# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The supported cases use compatible individual parts. Story unlocks and nested or livery kits are outside this purchase scope.

Feature: Buying garage parts

  # Evidence [OBSERVED]: Lines 58–64. E882 live43/44 combined air-filter/cooling save and restart.
  @GAR-PRT-001
  Scenario: A supported upgrade charges its price and stays equipped
    Given the player owns an air filter and can afford a compatible cooling upgrade
    When the player equips the filter, buys the cooling upgrade and saves the edit
    Then both parts stay equipped through a drive, garage return and full restart
    And the balance falls by the cooling upgrade’s price once

  # Evidence [OBSERVED]: Lines 325–340. E882 live227 cancellation and live244/246 purchase, drive and restart.
  @GAR-PRT-002
  Scenario: Canceling an unlocked upgrade leaves it available for later purchase
    Given the SC-V2 is unlocked and available to buy
    When the player cancels its confirmation
    Then the balance stays the same
    When the player subsequently buys and fits it
    Then the player pays 10,900 once and the equipped upgrade and balance survive restart

  # Evidence [OBSERVED]: Lines 366–373. E933 2026-10-18 tire purchase receipt. REP-UNL-001 and REP-UNL-004 cover arrival and replacement of the offer.
  @GAR-PRT-003
  Scenario: Purchasing the unlocked tire debits the price shown
    Given the player has an unpurchased level-3 tire listed for 215 dollars
    When the player buys that tire
    Then the player owns the tire and the balance falls by exactly 215 dollars

  # Evidence [OBSERVED]: Lines 304–309. E882 live515 closed-run audit, 2026-10-15 15:17 UTC.
  @GAR-PRT-004
  Scenario: Insufficient funds leaves an unowned part unpurchased
    Given the player has no cash and does not own the offered sway bar
    When the player selects the offer in the garage
    Then the garage shows Insufficient Funds and the part remains unpurchased
    And the player’s balance and inventory stay the same

  # Evidence [OBSERVED]: Lines 197–205. E882 live439/446 fitment and spare audit.
  @GAR-PRT-005
  Scenario: A conflicting part can be bought as a spare
    Given a canard is already fitted and the offered canard conflicts with equipment on the car
    When the player buys the conflicting canard
    Then the price is deducted once and the new canard remains owned as a restricted spare
    And the fitted canard and saved finish stay the same

  # Evidence [OBSERVED]: Lines 525–534. E882 live808, closed audits 812/815, issue 80. SAV-RST-002 covers the subsequent restart 814.
  @GAR-PRT-006
  Scenario: A fuel-pump purchase survives the tested two-second interruption
    Given the player confirms a fuel-pump purchase and incoming packets are lost for two seconds
    When delivery resumes and the game retries the transfer
    Then the purchase completes and the garage shows the pump installed
    And the balance falls by the listed price once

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
  Scenario: The time-refill nitrous kit is a separate purchase
    Given the eight-upgrade purchase did not include nitrous
    When the player buys and fits the 5 lb time-refill kit for its listed price
    Then the kit is marked equipped and the price is deducted once
    And the equipped label and resulting balance survive a full restart
