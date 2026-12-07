# Status: DRAFT (not approved)

Feature: Stage drag races and pay the driver’s finishing place

  # Evidence [OBSERVED]: E1285 and E1288 drag staging and the two installed Drag Race 001 placement tiers. The loss is exercised with a constructed opponent crossing ahead of the driver.
  @EVT-DRG-001
  Scenario: A first Drag Race 001 uses the starter countdown and pays either finishing place
    Given a driver at REP level 5 enters their first Drag Race 001 against its single opponent
    When the entrants are directed to their lanes and the driver reports a burnout
    Then the start countdown begins thirty seconds after the start areas open
    When the driver finishes ahead of or behind the opponent
    Then first place earns $2,000 and 9,000 event REP and last place earns $500 and 1,500 event REP in addition to the driving award
