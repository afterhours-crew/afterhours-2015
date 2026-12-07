# Status: DRAFT (not approved)

Feature: Extra police cars in a pursuit

  # Server: crates/server/src/pursuit/chase.rs::Chase::frame
  # Evidence [TRACED]: the chase checks its current cars before choosing which cars are surplus.
  @PUR-COP-EXC-007
  Scenario: A distant police car leaves on the update after police mark it as surplus
    Given one police car is chasing the driver at heat 2 from 310 metres away
    When a second police car joins 80 metres from the driver
    Then both cars keep chasing until police mark the distant car as surplus
    And both cars are still chasing on the update that marks it
    And only the closer car is chasing after the next update
