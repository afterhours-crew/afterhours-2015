# Status: APPROVED 2026-12-07 fa1f6b729c58d37c
# Release evidence and current server functions for each scenario are linked in specs/evidence/scenario-sources.md.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The early new rear-body mark could not be distinguished in free roam. Later windshield and rear-window checks cover the named decals.

Feature: Saving, applying and removing wraps

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live168/172 applied the saved yellow wrap with a rear-window stripe.
  @GAR-LIV-001
  Scenario: Both named wraps and the car’s selected wrap survive reopening the garage
    Given the player has saved two different wrap designs under different names
    When the player reopens the saved garage
    Then opening each name returns the exact design saved under it
    When the player equips the second wrap, saves its body paint and reopens the garage
    Then the car still has that same wrap equipped, with the second design selected and the body paint the player saved

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live374/379, original windshield decal and discarded additional decal/paint.
  @GAR-LIV-002
  Scenario: Leaving a wrap preview without saving keeps the original wrap and paint
    Given the player's car has a saved wrap design equipped and a saved body paint
    When the player previews a different wrap selection and body paint and leaves without saving
    Then the car keeps its original paint and selected wrap
    And reopening the garage returns the same saved design data, wrap selection and paint

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live458/478 changed body paint to green and moved a rear-window stripe while retaining the windshield logo.
  @GAR-LIV-003
  Scenario: Overwriting an equipped wrap keeps its name and original creation time
    Given the player has saved a named wrap and equipped it on the car
    When the player overwrites the design under that name and saves a new body paint
    Then after reopening the garage, that name returns the exact replacement design with the wrap's original creation time
    And the car still has the same wrap equipped and the newly saved paint

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live496/507 factory reset and restart, reset comparison 508.
  @GAR-LIV-004
  Scenario: Removing the equipped paint and wrap restores factory body paint
    Given the car has an equipped wrap, custom body paint, a wheel finish, plate text, a performance upgrade and nitrous
    When the player removes the equipped wrap, restores factory body paint and saves the car
    Then reopening the garage returns the car’s own factory paint and material with the wrap unequipped
    And the saved wheel finish, plate text, performance part and nitrous remain unchanged
