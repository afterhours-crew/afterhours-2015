# Status: APPROVED 2026-12-07 1fdac7e334c6b3b8
# Release evidence and current server functions for each scenario are linked in specs/evidence/scenario-sources.md.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The two visual reset choices and the stock-performance reset are separate garage actions.

Feature: Fitting parts and restoring stock

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live60 front-only rim purchase and live71/72 tire-change check.
  @GAR-EQP-001
  Scenario: Changing a front rim preserves the rear selection
    Given both axles have their stock rims
    When the player fits a compatible replacement to the front axle
    Then the reloaded car has the replacement installed on its front axle
    And the rear keeps its stock rim

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live439/446 fitment and spare audit.
  @GAR-EQP-002
  Scenario: Conflicting equipment stays in the spares until it fits
    Given the player owns a spare that conflicts with a part currently fitted to the car
    When the player attempts to fit the spare alongside the conflicting part
    Then the player keeps the spare and the previously installed equipment stays fitted

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live374/379 plate-fitting removal, garage and free roam.
  @GAR-EQP-003
  Scenario: Removing plate fittings keeps the accepted text
    Given the plate has a separately fitted frame and background and accepted text
    When the player removes those fittings and saves
    Then the car has no fitted frame or background and retains its accepted plate text
    And the removed fittings remain owned

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live515/519 reset eight upgrades and a 5 lb nitrous kit. The stock setup displayed 257 hp, 5.66 s 0–60 and 144 mph.
  @GAR-EQP-004
  Scenario: Returning to stock performance keeps paid upgrades as spares
    Given the car has purchased performance upgrades and an aftermarket nitrous kit installed
    When the player restores stock performance and the game supplies the dyno figures for that setup
    Then the paid upgrades and nitrous kit stay in the garage as spares, and the player's cash and the car's finish stay the same
    When the player reopens the saved garage
    Then the car has its stock performance parts fitted and the player still owns the spares
    And the saved horsepower, top speed and 0–60 time match the figures the game supplied for the stock setup

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live496, reset comparison 508.
  @GAR-EQP-005
  Scenario: Restoring stock visuals except wheels keeps the wheels and finish
    Given the car has customized body parts and wheels
    When the player chooses stock visual parts except wheels
    Then the body parts return to stock
    And the reloaded car retains the selected wheels and their saved finish

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live496/507 wheel-inclusive reset and restarted garage.
  @GAR-EQP-006
  Scenario: Restoring stock visuals including wheels restores stock wheel parts
    Given the car has aftermarket wheel parts
    When the player chooses stock visual parts including wheels
    Then the garage restores the stock rims, tires and calipers
    And the reloaded car retains the stock parts on both axles

  # Evidence [CONSTRUCTED]: Garage Upgrades v0.3.0. Shipped staged-fitment rule, verified by equipment regression.
  @GAR-EQP-007
  Scenario: Removing the conflict allows the new part in the same edit
    Given a fitted part blocks an owned replacement elsewhere on the car
    When the player removes the blocking part and then selects the replacement in the same edit
    Then the replacement can be fitted
    And the removed part remains owned as a spare

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live58/60 verified a raised hood and taped headlights outdoors, on garage return and after restart.
  @GAR-EQP-008
  Scenario: Compatible visual parts fitted in separate slots persist together
    Given the car has compatible aftermarket hood and headlight options
    When the player buys and fits both parts and saves
    Then the saved car contains both the purchased hood and the headlights
    And both remain fitted after a full restart

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live439/446 used Type III canards and an Endless rear caliper. In live478 the owner viewed red calipers through more open rims.
  @GAR-EQP-009
  Scenario: Fitted canards and a rear caliper survive reloading the car
    Given the player owns compatible canards and rear calipers for the car
    When the player fits both parts, saves the car and reopens the garage
    Then the car still owns both parts
    And the canards and rear caliper remain fitted in the slots the player selected
