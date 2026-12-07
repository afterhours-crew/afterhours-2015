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
    Then all three settings remain selected after free roam, garage return and a game/server restart

  # Evidence [OBSERVED]: Lines 499–507. E882 live592 screens 46–48 and the extreme-grip tire check.
  @GAR-TUN-002
  Scenario: The installed tire and story progress limit the controls the player can change
    Given the installed extreme-grip tire fixes the traction setting and the player has not earned the required Amy suspension unlock
    When the player opens handling tuning
    Then the tire’s traction setting stays fixed and spring stiffness remains locked

  # Evidence [OBSERVED]: Lines 509–523. E882 live592 highway check and live619/822 reverse-camber restart and outdoor views.
  @GAR-TUN-003
  Scenario: Front and rear stance can be set independently
    Given the stance menu offers height, rake, front and rear track, and front and rear camber
    When the player saves a lowered car with negative front and neutral rear camber
    Then the car shows the lowered stance and angled front wheels outdoors
    When the player reverses which axle has negative camber and restarts
    Then the front wheels appear upright and the rear wheels angled outdoors

  # Evidence [OBSERVED]: Lines 311–323. E882 live210 compared two-second launches in automatic and manual. Live244 checked manual after restart.
  @GAR-TUN-004
  Scenario: The saved transmission mode controls automatic upshifts
    Given the player has selected automatic gears
    When the player holds the throttle through the car’s normal first-gear upshift point
    Then the car enters second gear without a manual shift
    When the player saves manual gears, restarts and repeats the same acceleration without shifting
    Then the car stays in first gear

  # Evidence [OBSERVED]: Lines 58–73, 311–323. E882 live43/44 displayed 268 hp, 5.53 seconds from 0 to 60 and 147 mph after saving air-filter and cooling upgrades.
  @GAR-TUN-005
  Scenario: The garage retains the dyno figures saved with the performance setup
    Given the garage shows horsepower, acceleration and top speed for a changed performance setup
    When the player saves the performance edit and restarts the game and server
    Then the garage shows the saved horsepower, acceleration and top speed for that car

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
