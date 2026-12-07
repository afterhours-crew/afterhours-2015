# Status: DRAFT (not approved)

Feature: The fine total when police announce a pursuit

  # Server: crates/world/src/session/pursuit_opening.rs::Host::update_unpublished_pursuits
  # Evidence [OBSERVED, TRACED]: In Stanley Shakedown the opening total includes charges already incurred when the host publishes it.
  @PUR-FIN-OPEN-001
  Scenario: A pursuit announced after the driver ignores police includes both fines
    Given the driver owes $150 for hitting a police car
    When the driver ignores the police before the server announces the pursuit
    Then the announcement shows an active chase and a total fine of $500
    And the $350 charge for ignoring the police appears only once

  # Server: crates/world/src/session/pursuit_opening.rs::Host::update_unpublished_pursuits
  # Evidence [OBSERVED]: The second Stanley Shakedown pursuit first shows the driving offence, then adds the charge for ignoring the police.
  @PUR-FIN-OPEN-002
  Scenario: Ignoring police after the pursuit is announced adds the charge once
    Given the driver owes $150 for hitting a police car
    When the server announces the pursuit while the driver can still pull over
    Then the opening total is $150
    When the driver ignores the police and the chase becomes active
    Then the driver receives one additional charge of $350, bringing the total to $500
