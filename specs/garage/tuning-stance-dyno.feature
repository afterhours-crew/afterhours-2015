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
    Given the tested car has extreme-grip tires and has not earned the required Amy suspension unlock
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

  # Evidence [OBSERVED]: Lines 311–323. E882 live210 automatic/manual comparison and live244 restarted manual drive.
  @GAR-TUN-004
  Scenario: Manual gears hold first when the player accelerates without shifting
    Given the player has selected automatic gears on the tested car
    When the player accelerates from rest for two seconds
    Then the car shifts into second gear
    When the player saves manual gears, restarts and accelerates for two seconds without shifting
    Then the car holds first gear

  # Evidence [OBSERVED]: Lines 58–73, 311–323. E882 live43/44 item save and restarted garage dyno display.
  @GAR-TUN-005
  Scenario: The garage retains the figures for the saved performance setup
    Given the player fits the tested air filter and cooling upgrade
    When the player saves the performance edit and restarts the game and server
    Then the garage still shows 268 hp, 5.53 seconds from 0 to 60 and 147 mph for that setup

  # Evidence [OBSERVED]: Lines 66–87. E882 live478 owner driving comparisons and eight-upgrade purchase audit.
  @GAR-TUN-006
  Scenario: The tested upgrade and grip setups change how the car feels
    Given the player drives the tested car before and after the documented setup changes
    When the player compares the stock-performance full-grip setup with the preceding setup
    Then the player observes less sliding
    When the player drives with the eight performance upgrades installed
    Then the player observes a faster car

  # Evidence [CONSTRUCTED]: Lines 311–315, 517–523. Shipped driving inputs, checked by rebuilding the free-roam car with two display caches.
  @GAR-TUN-007
  Scenario: Changing only the stored dyno figures leaves the driving setup alone
    Given the same car keeps its installed parts and saved tuning
    When only its stored garage dyno figures change
    Then the car enters free roam with the same performance and tuning settings
