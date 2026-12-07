# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The shipped menu models 31 handling categories. The driving checks measured neither every slider’s effect nor suspension angles.

Feature: Saving handling, stance and dyno figures

  # Evidence [OBSERVED]: Lines 58–64, 499–507. E882 live43/44, live592 and live822 final garage.
  @GAR-TUN-001
  Scenario: Saved handling settings return with the car
    Given the car has the required parts for front and rear tire pressure and steering response
    When the player saves different front and rear pressures and changes steering response
    Then the reloaded car retains both tire pressures and the saved steering response

  # Evidence [OBSERVED]: Lines 509–523. E882 live592 highway check and live619/822 reverse-camber restart and outdoor views.
  @GAR-TUN-003
  Scenario: Front and rear stance can be set independently
    Given the car has an installed control arm with independently stored front and rear camber
    When the player saves a lowered car with negative front and neutral rear camber
    Then the saved control arm records the lowered height, negative front camber and neutral rear camber
    When the player reverses which axle has negative camber and the server reloads the account
    Then the stored height is unchanged and the front and rear camber settings are reversed

  # Evidence [OBSERVED]: Lines 311–323. E882 live210 compared two-second launches in automatic and manual. Live244 checked manual after restart.
  @GAR-TUN-004
  Scenario: The saved transmission selection survives changing modes and reloading the account
    Given the car has saved automatic transmission
    When the server reloads the selected car
    Then the car retains automatic transmission
    When the player saves manual transmission and the server reloads the car again
    Then the same car now has manual transmission

  # Evidence [OBSERVED]: Lines 58–73, 311–323. E882 live43/44 displayed 268 hp, 5.53 seconds from 0 to 60 and 147 mph after saving air-filter and cooling upgrades.
  @GAR-TUN-005
  Scenario: The car retains the supplied dyno figures with its performance setup
    Given the player owns a performance upgrade and supplies new dyno figures for that car
    When the server commits the performance and dyno changes and reloads the account
    Then the car retains the fitted upgrade and the supplied horsepower, acceleration and top speed

  # Evidence [OBSERVED]: Lines 66–87, 311–315 and 517–523. E882 live478 compared grip setups and eight upgrades. The driver reported less sliding and a faster car; no acceleration delta was measured.
  @GAR-TUN-006
  Scenario: A free-roam car uses its saved handling settings and installed performance parts
    Given the player has changed a handling setting and fitted a performance upgrade
    When the player saves the setup and takes the car into free roam
    Then the driving car uses the saved handling value and the installed part’s performance contribution

  # Evidence [CONSTRUCTED]: Lines 311–315, 517–523. Shipped driving inputs, checked by rebuilding the free-roam car with two display caches.
  @GAR-TUN-007
  Scenario: Changing only the stored dyno figures leaves the driving setup alone
    Given the same car keeps its installed parts and saved tuning
    When only its stored garage dyno figures change
    Then the car enters free roam with the same performance and tuning settings
