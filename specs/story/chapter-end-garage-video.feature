# Status: DRAFT (not approved)

Feature: Play and complete an earned chapter-end garage sequence

  # Evidence [OBSERVED]: E1288 build01 composite, main-root completion event 21758796 and garage state transitions.
  @STY-CMP-001
  Scenario: The garage selects the chapter-end sequence from its saved gate and accepts its completion once
    Given the driver’s saved chapter-end invitation and objective open the garage video gate
    When the driver loads the garage and completes the selected composite sequence
    Then the server holds the garage in its composite state through playback
    And the owned completion queues one objective completion and repeating that report cannot queue a second
