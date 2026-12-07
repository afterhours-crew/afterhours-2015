# Status: DRAFT (not approved)

Feature: Earning Crew REP for matching speed

  # Evidence [CONSTRUCTED]: An installed sprint runs twice with the same driver and rival movements. The server delays publication on the second drive.
  # Server: crates/server/src/net/players/scoring.rs::posed
  # Server: crates/server/src/net/players/scoring.rs::PlayerListener::advance_scoring
  @REP-CREW-001
  Scenario: Delayed updates preserve the Crew REP earned for matching speed
    Given a driver and an AI rival keep matching speed within scoring distance in a solo sprint
    When the driver repeats the same drive with some updates delivered late
    Then the driver earns the same matching-speed score and banks the same Crew REP as with timely updates
    And on a separate drive at the same speed, an AI rival outside scoring distance earns the driver no matching-speed REP
