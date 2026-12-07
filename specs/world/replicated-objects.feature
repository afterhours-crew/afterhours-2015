# Status: APPROVED 2026-12-07 046d56e4d219e6c5

Feature: Lifetimes of replicated world objects

  # Evidence [CONSTRUCTED]: The world-state test compares snapshots after refused removals and then removes the same objects in dependency order.
  @WLD-ENT-001
  Scenario: A replicated object survives until its dependants retire
    Given replicated objects refer to a scene, parent and child in the same world
    When the server tries to remove an object while another live object still depends on it
    Then every live world object keeps the same state after the server refuses the removal
    And removing dependants first allows the whole group to retire
