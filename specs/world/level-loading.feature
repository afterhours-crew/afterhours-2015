# Status: APPROVED 2026-12-07 15314a78122e069b

Feature: Load world scenes in the installation's order

  # Evidence [OBSERVED]: E771 installation and parent comparison; E847 run-03 official
  # registrations and E1136 run 2, Free-roam music silence. The Audio scene missed the
  # garage state changes when those two sibling scenes loaded in the opposite order.
  @WLD-LOAD-001
  Scenario: Load the garage state machine before its audio scene
    Given the game installation lists ParticipantStateMachine before Audio among the automatically loaded Gameplay scenes
    When the server prepares and registers those scenes for the game
    Then both have Gameplay as their parent and ParticipantStateMachine is registered before Audio
