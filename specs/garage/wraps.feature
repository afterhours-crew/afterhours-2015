# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The early new rear-body mark could not be distinguished in free roam. Later windshield and rear-window checks cover the named decals.

Feature: Saving, applying and removing wraps

  # Evidence [OBSERVED]: Lines 141–157. E882 live168/172 applied the saved yellow wrap with a rear-window stripe.
  @GAR-LIV-001
  Scenario: Saved wraps can be selected again from the library
    Given the player saved two distinct library wraps, one with body paint and one with body paint and a decal
    When the player restarts and opens the library
    Then both entries are available
    When the player applies the wrap with the decal, saves and restarts again
    Then the garage shows that wrap’s body paint and its saved decal appears in free roam

  # Evidence [OBSERVED]: Lines 177–185. E882 live374/379, original windshield decal and discarded additional decal/paint.
  @GAR-LIV-002
  Scenario: Discarding a wrap edit restores the last saved appearance
    Given the player has saved a wrap with body paint and a decal
    When the player previews an extra decal and different paint and chooses to lose the changes
    Then the car returns to the saved body paint and original decal without the previewed changes
    And the saved decal is still visible after restart in the garage and free roam

  # Evidence [OBSERVED]: Lines 185–191. E882 live458/478 changed body paint to green and moved a rear-window stripe while retaining the windshield logo.
  @GAR-LIV-003
  Scenario: Overwriting a wrap updates that entry and preserves its other decals
    Given a saved wrap contains multiple decals
    When the player moves one decal, changes the body paint and overwrites that library entry
    Then after restart the same entry restores the new paint, the moved decal and the unchanged decals
    And reopening the decal editor shows the saved position and scale

  # Evidence [OBSERVED]: Lines 98–103 and 185–191. E882 live496/507 factory reset and restart, reset comparison 508.
  @GAR-LIV-004
  Scenario: Removing the equipped paint and wrap restores factory body paint
    Given the car has an equipped wrap with decals, custom body paint and a saved wheel finish
    When the player chooses Remove in the paint library
    Then the car’s own factory body paint and removal of the equipped decals persist through a drive, garage return and restart
    And the saved wheel finish, plate text, performance parts and nitrous remain
