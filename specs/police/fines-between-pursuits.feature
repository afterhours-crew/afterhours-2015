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

  # Server: crates/server/src/pursuit/host.rs::Host::host_frame
  # Server: crates/server/src/pursuit/session.rs::fold_into_creation
  # Evidence [TRACED, OBSERVED]: heat escalation activates the chase on its own update.
  @PUR-ACT-NEW-005
  Scenario: High heat starts a chase and adds the ignored-surrender fine once
    Given a driver at heat 5 starts a pursuit with a $95 excessive-speeding fine
    When police start the chase because of the driver's heat
    Then the driver owes $500 including a single $405 ignored-surrender fine
    And if the driver already received the $95 fine, the $405 arrives with the chase notification
    And if the chase is already active at the first update, the driver immediately sees the chase and cannot surrender
