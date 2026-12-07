# Status: DRAFT (not approved)

Feature: When police can act on a driving offence

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [TRACED]: a road-speed check keeps its accumulated time when it cannot find a lane.
  @PUR-OFF-ROAD-004
  Scenario: A gap in the road map pauses a speeding check
    Given police have watched a driver travel at 80 mph on a known road for seven speed checks
    When one check finds no lane near the driver
    And the next check finds the driver back on the road at the same speed
    Then the unrecognised stretch adds no speeding fine
    And police count the earlier speeding and start a pursuit when the driver returns

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [TRACED]: a speed reading cannot produce a road offence without a lane.
  @PUR-OFF-ROAD-005
  Scenario: Police need a known road to start a chase for speeding
    Given an officer is watching a driver travelling at 100 mph
    When the road map is unavailable
    Then speed alone never starts a pursuit

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [TRACED]: police check whether an officer has crashed before accepting a sighting.
  @PUR-TRG-SEE-006
  Scenario: A crashed officer cannot start watching a driver
    Given nobody is watching the driver and one police car has crashed
    When the crashed officer reports seeing the driver
    Then the driver remains unwatched
    When another officer spots the same driver
    Then that officer starts watching the driver

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [TRACED, OBSERVED]: the police manager reports the first watching officer and the triggering offence.
  @PUR-TRG-TRG-010
  Scenario: Police announce who started a pursuit and why
    Given two officers have spotted the same driver
    When the driver commits an offence that starts a pursuit
    Then the pursuit announcement names the driver, the first officer who spotted them and the offence
    And further sightings and offences in that pursuit leave it as the only start announcement
