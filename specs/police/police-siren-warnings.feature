# Status: DRAFT (not approved)

Feature: Siren warnings before a pursuit

  # Server: crates/server/src/pursuit/tracker.rs::Tracker::offence
  # Server: crates/world/src/replication/players/vehicles.rs::Players::ai_siren_blip
  # Evidence [TRACED]: A warning pulses the first watching officer's siren when an offence is recorded without starting a chase.
  @PUR-TRG-SIR-001
  Scenario: A watching officer warns the driver after a collision
    Given two officers see the driver and neither is in pursuit
    When the driver collides with another vehicle
    Then the first officer sounds one short siren warning
    And the second officer stays quiet and no pursuit starts

  # Server: crates/server/src/pursuit/tracker.rs::Tracker::offence
  # Evidence [TRACED]: The driving offence settings suppress the warning for obeying the speed limit.
  @PUR-TRG-SIR-002
  Scenario: A driver obeying the speed limit receives no siren warning
    Given an officer is watching the driver
    When the police record the driver obeying the speed limit
    Then the officer stays quiet and no pursuit starts
