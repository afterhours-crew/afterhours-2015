# Status: DRAFT (not approved)

Feature: Keep earned story part offers available to the driver

  # Evidence [TRACED]: E1288 story-save comparison of earned Amy objectives, shop parts and inbox rows.
  @STY-RWD-001
  Scenario: A returning driver receives missing earned offers exactly once
    Given the driver completed two objectives that unlock shop parts and those offers are missing
    When the server restores the driver and reconciles the earned offers again
    Then both offers and their notification rows are present once and another driver's account is unaffected
