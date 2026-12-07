# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The two visual reset choices and the stock-performance reset are separate garage actions.

Feature: Fitting parts and restoring stock

  # Evidence [OBSERVED]: Lines 105–124. E882 live60 front-only rim purchase and live71/72 tire-change check.
  @GAR-EQP-001
  Scenario: Changing a front rim preserves the rear selection
    Given both axles have their stock rims
    When the player fits a compatible replacement to the front axle
    Then the front shows the new rim in free roam and on garage return
    And the rear keeps its stock rim

  # Evidence [OBSERVED]: Lines 11–15 and 197–212. E882 live439/446 fitment and spare audit.
  @GAR-EQP-002
  Scenario: Conflicting equipment stays in the spares until it fits
    Given the player owns a restricted canard as a spare
    When the player checks whether it can be fitted alongside the conflicting equipment
    Then it remains restricted and the installed canard stays fitted

  # Evidence [OBSERVED]: Lines 177–185 and 268–281. E882 live374/379 plate-fitting removal, garage and free roam.
  @GAR-EQP-003
  Scenario: Removing plate fittings keeps the accepted text
    Given the plate has a separately fitted frame and background and accepted text
    When the player removes those fittings and saves
    Then the stock plate appearance returns with the accepted text
    And the removed fittings remain owned

  # Evidence [OBSERVED]: Lines 66–73 and 293–302. E882 live515 reset, audit 523 and live519 restarted garage. The operator adjusted cash between runs.
  @GAR-EQP-004
  Scenario: Returning to stock performance keeps paid upgrades as spares
    Given the car carries eight performance upgrades and the 5 lb nitrous kit
    When the player restores stock performance
    Then the purchases become spares and the reset leaves cash and appearance unchanged
    When the player restarts the game and server
    Then the garage retains the stock performance parts and the owned spares
    And the garage displays 257 hp, 5.66 seconds from 0 to 60 and 144 mph for this setup

  # Evidence [OBSERVED]: Lines 89–96, 268–274. E882 live496, reset comparison 508.
  @GAR-EQP-005
  Scenario: Restoring stock visuals except wheels keeps the wheels and finish
    Given the car has customized body parts and wheels
    When the player chooses stock visual parts except wheels
    Then the body parts return to stock
    And the chosen wheels and their finish stay on the car in free roam and on garage return

  # Evidence [OBSERVED]: Lines 89–103. E882 live496/507 wheel-inclusive reset and restarted garage.
  @GAR-EQP-006
  Scenario: Restoring stock visuals including wheels restores stock wheel parts
    Given the car has aftermarket wheel parts
    When the player chooses stock visual parts including wheels
    Then the garage restores the stock rims, tires and calipers
    And the stock parts remain through a drive, garage return and full restart

  # Evidence [CONSTRUCTED]: Lines 11–15. Shipped staged-fitment rule, verified by equipment regression.
  @GAR-EQP-007
  Scenario: Removing the conflict allows the new part in the same edit
    Given a fitted part blocks an owned replacement elsewhere on the car
    When the player removes the blocking part and then selects the replacement in the same edit
    Then the replacement can be fitted
    And the removed part remains owned as a spare

  # Evidence [OBSERVED]: Lines 105–114. E882 live58 outdoor hood/headlight check and live60 restarted garage.
  @GAR-EQP-008
  Scenario: The raised hood and taped headlights stay on the car
    Given the raised hood and taped headlights are available on the tested car
    When the player buys and fits them
    Then both appear in free roam and on garage return
    And both remain fitted after a full restart

  # Evidence [OBSERVED]: Lines 197–212. E882 live439/446 equip and restart, live478 owner outdoor checks.
  @GAR-EQP-009
  Scenario: Compatible canards and a rear caliper appear on the equipped car
    Given the player owns a Type III canard and an Endless rear caliper for the tested car
    When the player fits them, drives, returns to the garage and restarts
    Then both parts are still marked as equipped
    When the player later fits red calipers and rims with larger openings and goes for a drive
    Then the player can see the canards and the red calipers outdoors
