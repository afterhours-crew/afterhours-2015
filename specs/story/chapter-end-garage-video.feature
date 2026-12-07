# Status: APPROVED 2026-12-07 0119c791ebd65cec

Feature: Play and complete an earned chapter-end garage sequence

  # Evidence [OBSERVED]: E1288 build01 composite, main-root completion event 21758796 and garage state transitions.
  @STY-CMP-001
  Scenario: The chapter-end video plays on garage entry and the driver can complete its objective only once
    Given the driver’s save shows the chapter-end invitation has been read and its objective is active
    When the driver enters the garage
    Then the server starts the chapter-end video and keeps the driver in the video until their game reports that playback has finished
    When that driver’s game reports the chapter-end objective complete after the video
    Then the server queues one completion for the objective
    And a report for another player or a repeated completion cannot queue another
