# Status: APPROVED 2026-12-07 4d5517f74a42c7cf

Feature: Stage drag races and pay the driver’s finishing place

  # Evidence [OBSERVED]: E1285 and E1288 drag staging and both replays of the installed Drag Race 001.
  @EVT-DRG-001
  Scenario: The first Drag Race 001 countdown starts thirty seconds after the start areas open
    Given a driver at REP level 5 enters their first Drag Race 001 against its single opponent
    When the entrants are directed to their lanes and the driver reports a burnout
    Then the start countdown begins thirty seconds after the start areas open

  # Evidence [OBSERVED]: The E1288 Drag Race 001 replays verify the installed placement payouts. The second-place replay uses a constructed opponent crossing ahead of the driver.
  @EVT-DRG-002
  Scenario Outline: Drag Race 001 pays cash and event REP for the driver's finishing place
    Given a driver at REP level 5 enters their first Drag Race 001 against its single opponent
    When the driver finishes <place>
    Then the driver earns <cash> and <rep> event REP in addition to the driving award

    Examples:
      | place  | cash   | rep   |
      | first  | $2,000 | 9,000 |
      | second | $500   | 1,500 |
