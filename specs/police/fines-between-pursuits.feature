# Status: DRAFT (not approved)

Feature: Fines when a new pursuit starts

  # Server: crates/server/src/pursuit/tracker.rs::Tracker::pursuit_ended
  # Evidence [TRACED]: releasing the chased racer clears that racer's offence history.
  @PUR-FIN-LIM-006
  Scenario: Hitting a police car can start a fresh pursuit after the previous chase closes
    Given the driver was fined for hitting a police car two seconds before police closed the chase
    And another officer has since spotted the driver
    When the driver hits a police car two seconds after the previous chase closed
    Then the new collision starts a pursuit and counts toward its fine
