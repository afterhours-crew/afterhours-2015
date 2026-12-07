# Status: APPROVED 2026-12-07 31a2abb9bd424f08

Feature: Keep earned story part offers available to the driver

  # Evidence [TRACED]: E1288 story-save comparison of earned Amy objectives, shop parts and inbox rows.
  @STY-RWD-001
  Scenario: Reopening a career restores each missing earned part offer and its unread notification once
    Given the driver has completed two objectives that unlock shop parts but both offers are missing from the save
    When the server restores the career
    Then each earned part is available in the shop with one saved unread notification
    And restoring the career again adds no offer or notification and the other driver’s account stays unchanged
