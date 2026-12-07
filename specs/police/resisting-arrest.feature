# Status: DRAFT (not approved)

Feature: Resisting arrest

  # Server: crates/server/src/pursuit/bust.rs::Meter::step
  # Server: crates/server/src/pursuit/session.rs::Session::walk_mode
  # Evidence [TRACED]: starting a new arrest attempt clears the previous attempt's resisting-arrest qualification.
  @PUR-BST-RES-004
  Scenario: A driver breaks free from two successive arrest attempts
    Given the police fill the arrest meter past halfway before the driver pulls away
    When the police try again while the meter is draining and the driver pulls away before it reaches halfway again
    Then the meter empties without a resisting-arrest fine or notification
