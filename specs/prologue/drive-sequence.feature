# Status: APPROVED 2026-12-07 6c627b9a15b3f737

Feature: Drive the opening career through to free roam

  # Evidence [OBSERVED]: E1261, owner drive on 03b856a with the Civic, 2026-10-28.
  # "Complete prologue plays offline" names the opening, loaner drive, club and selection
  # as phases 1–4. This is the fresh-career build after the v0.5.0 tester preset.
  @PRO-FLOW-001
  Scenario: The loaner drive leads to the first garage
    Given a new career is at the opening
    When the opening finishes
    Then the player can drive the loaner Mustang to the club
    And entering the club garage leads to the starter car choice

  # Evidence [OBSERVED]: E1261, same run, phases 5–11 in "Complete prologue plays offline".
  @PRO-FLOW-002
  Scenario: Both opening races can be finished in one career
    Given the player chose a starter and started House Calls
    When the player finishes House Calls and continues through Manu's scene
    Then the player can start Diner Dash with the selected car
    And finishing Diner Dash leads through the diner scene to the return drive

  # Evidence [OBSERVED]: E1261, same run, phases 12–13, confirmed same-session re-entry.
  @PRO-FLOW-003
  Scenario: The final garage hands the player over to ordinary play
    Given the player finished Diner Dash and drove back to the garage
    When the final garage scene finishes
    Then the player can leave the garage in their selected starter car
    And can drive in free roam and return to the garage in that session
