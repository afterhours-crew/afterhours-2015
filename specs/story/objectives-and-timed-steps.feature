# Status: APPROVED 2026-12-07 ed7ba724d7826d05

Feature: Advance only eligible story objectives

  # Evidence [CONSTRUCTED]: November 2 story persistence inventory and the main story branching contract.
  @STY-OBJ-001
  Scenario: Completing one story branch leaves unrelated objectives active
    Given two story objectives are active on different branches
    When the player completes one of them
    Then its successor becomes active and the unrelated objective keeps its prior state

  # Evidence [TRACED]: Installed Outlaw 01 FMV gate, as described in the progression delay regression.
  @STY-OBJ-002
  Scenario: A gated story timer starts when its prerequisite completes
    Given a timed objective is active while its prerequisite is incomplete
    When that prerequisite completes
    Then the objective runs its full delay starting when the gate opens
