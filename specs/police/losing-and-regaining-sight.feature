# Status: DRAFT (not approved)

Feature: Losing and regaining sight of a driver

  # Server: crates/server/src/pursuit.rs::Pursuit::respotted_now
  # Server: crates/server/src/pursuit/session.rs::Session::run_walks
  # Evidence [TRACED]: police close the pull-over request when the driver leaves their sight long enough for cooldown. Finding the driver again activates the chase.
  @PUR-COOL-FIRST-001
  Scenario: Police find a driver who slipped away before surrendering
    Given police have asked a driver with no outstanding fines to pull over
    When the driver enters cooldown before surrendering
    Then the pull-over prompt closes
    When police spot the driver again
    Then the chase starts immediately
    And police charge $100 for spotting the driver and $400 for ignoring the pull-over request

  # Server: crates/server/src/pursuit/session.rs::Session::decide_fines
  # Evidence [TRACED]: the pursuit changes state before the road-speed check on the same update.
  @PUR-COOL-FIN-001
  Scenario: A road-speed check stops charging when cooldown begins
    Given a driver is being chased
    When police lose the driver long enough for cooldown to begin
    Then a road-speed fine from just before cooldown counts
    And a road-speed check as cooldown begins or just afterwards adds no fine

  # Server: crates/server/src/pursuit/session.rs::Session::decide_fines
  # Evidence [TRACED]: police regain sight before the road-speed check on the same update.
  @PUR-COOL-FIN-002
  Scenario: Road-speed fines resume as soon as police spot the driver
    Given a driver is in cooldown
    When police spot the driver again
    Then a road-speed check just before the sighting adds no fine
    And road-speed fines count from the moment police regain sight
