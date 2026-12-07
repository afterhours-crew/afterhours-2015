# Status: DRAFT (not approved)

Feature: When police can charge an offence

  # Server: crates/server/src/pursuit/tracker.rs::FineClock::advance
  # Server: crates/server/src/pursuit/tracker.rs::Tracker::limited
  # Evidence [TRACED]: police accumulate each simulation update in single precision and compare the elapsed time since the last racing fine with ten seconds.
  @PUR-FIN-LIM-003
  Scenario: Repeat racing fines follow the police clock in a long-running world
    Given a driver receives a racing fine after the world has been running for about eighteen hours
    When the driver keeps racing for another ten and a half seconds
    Then police have still issued only the first racing fine
    When ten seconds have elapsed on the police clock since that fine
    Then police can issue the next racing fine

  # Server: crates/server/src/pursuit.rs::Pursuit::activate_now
  # Server: crates/server/src/net/players/pursuits.rs::Racer::accepts_fine
  # Evidence [TRACED]: starting the chase reports IgnoredSurrender through the driver's once-per-chase offence limit.
  @PUR-FIN-LIM-007
  Scenario: Ignoring a pull-over request adds one fine per chase
    Given police have asked a driver with a $150 collision fine to pull over
    When the driver speeds away instead of pulling over
    Then police add a $350 fine for ignoring the request and the driver owes $500
    And a second report of ignoring the request adds nothing to that chase

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Server: crates/server/src/pursuit/tracker.rs::Tracker::limited
  # Evidence [TRACED]: the police scene starts its clock at zero and a new driver's first collision needs five seconds on that clock.
  @PUR-FIN-LIM-010
  Scenario: A police collision can start a pursuit once police have been on duty for five seconds
    Given police have just come on duty
    When an officer sees a driver hit a police car three seconds later
    Then the collision starts no pursuit
    When the officer sees the driver hit a police car after five seconds on the police clock
    Then the collision starts a pursuit and the driver owes the collision fine
