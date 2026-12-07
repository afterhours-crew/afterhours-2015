# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The early new rear-body mark could not be distinguished in free roam. Later windshield and rear-window checks cover the named decals.

Feature: Saving, applying and removing wraps

  # Evidence [OBSERVED]: Lines 141–157. E882 library saves and live168/172 apply, garage return and restart.
  @GAR-LIV-001
  Scenario: Saved wraps can be selected again from the library
    Given the player saved one body-paint wrap and another with a rear-window stripe
    When the player restarts and opens the library
    Then both entries are available
    When the player applies and saves the stripe wrap and restarts again
    Then the garage shows the saved yellow body paint and the rear-window stripe is visible in free roam

  # Evidence [OBSERVED]: Lines 177–185. E882 live374/379, original windshield decal and discarded additional decal/paint.
  @GAR-LIV-002
  Scenario: Discarding a wrap edit restores the last saved appearance
    Given the player has saved a wrap with a windshield decal
    When the player previews an extra decal and different paint and chooses to lose the changes
    Then the car returns to its saved paint and windshield decal
    And the saved decal is still visible after restart in the garage and free roam

  # Evidence [OBSERVED]: Lines 185–191. E882 live458 overwrite, storage comparison 470, live478 editor and world after restart.
  @GAR-LIV-003
  Scenario: Overwriting a wrap saves the edited stripe in the same library entry
    Given a saved wrap contains a windshield logo and a rear-window stripe
    When the player moves the stripe, changes the paint and overwrites that library entry
    Then after restart the entry restores the new green paint, original logo and moved stripe
    And reopening the decal editor shows the saved stripe position and scale

  # Evidence [OBSERVED]: Lines 98–103 and 185–191. E882 live496/507 factory reset and restart, reset comparison 508.
  @GAR-LIV-004
  Scenario: Removing the equipped paint and wrap restores factory body paint
    Given the car has a saved wrap with decals, custom body paint and a green rear wheel finish
    When the player chooses Remove in the paint library
    Then the gray factory body and cleared windshield remain through a drive, garage return and restart
    And the green rear wheel finish, plate text, performance parts and nitrous remain
