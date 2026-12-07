# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The early new rear-body mark could not be distinguished in free roam. Later windshield and rear-window checks cover the named decals.

Feature: Saving, applying and removing wraps

  # Evidence [OBSERVED]: Lines 141–157. E882 live168/172 applied the saved yellow wrap with a rear-window stripe.
  @GAR-LIV-001
  Scenario: Saved livery records and the equipped selection survive reloading the account
    Given the account has saved two distinct wrap recipe records
    When the server reloads the account
    Then the account can retrieve both recipes by their original names
    When the server commits the second wrap selection and its body paint and reloads the account
    Then the car retains the selected library item, recipe identifier and body paint

  # Evidence [OBSERVED]: Lines 177–185. E882 live374/379, original windshield decal and discarded additional decal/paint.
  @GAR-LIV-002
  Scenario: A discarded wrap edit leaves the saved recipe selection and body paint intact
    Given the car has a saved wrap selection, recipe and body paint
    When the server prepares a different wrap selection and body paint without committing them
    Then the saved car still has the original paint and selected recipe
    And the same recipe bytes and appearance are returned after the account reloads

  # Evidence [OBSERVED]: Lines 185–191. E882 live458/478 changed body paint to green and moved a rear-window stripe while retaining the windshield logo.
  @GAR-LIV-003
  Scenario: Overwriting a wrap recipe replaces its bytes under the original name
    Given the account has saved a wrap recipe and equipped it on a car
    When the account replaces that recipe under the same name and commits a new body paint
    Then after reload that name returns the replacement bytes with its original creation time
    And the same wrap is equipped and the car has its updated body paint

  # Evidence [OBSERVED]: Lines 98–103 and 185–191. E882 live496/507 factory reset and restart, reset comparison 508.
  @GAR-LIV-004
  Scenario: Removing the equipped paint and wrap restores factory body paint
    Given the car has an equipped wrap, custom body paint, a wheel finish, plate text, a performance upgrade and nitrous
    When the server commits removal of the equipped wrap and restoration of factory paint
    Then the reloaded car has its own factory paint and material and no longer equips that wrap
    And the saved wheel finish, plate text, performance part and nitrous remain unchanged
