# Status: DRAFT (not approved)

Feature: Earning Crew REP for matching speed

  # Evidence [CONSTRUCTED]: An installed sprint runs twice with the same driver and rival movements. The server delays publication on the second drive.
  # Server: crates/server/src/net/players/scoring.rs::posed
  @REP-CREW-001
  Scenario: Delayed updates preserve the Crew REP earned for matching speed
    Given a driver and a rival keep matching speed within scoring distance
    When the server delivers updates late during the same drive
    Then the driver banks the same Crew REP for matching speed
    And a rival who stays outside scoring distance earns the driver no matching-speed REP
