# Status: DRAFT (not approved)

Feature: Play Build 01's and Build 02's chapter-end garage videos on one server, each ended by the driver's game

  # Evidence [OBSERVED]: installed game content read on issue #409 round 37: the build01 chapter's video mission holds cinematics/build02statedemogaragecompositestatesequence and its Enabled is main progression field 150; the build02 chapter's holds cinematics/build03statedemogaragecompositestatesequence and its Enabled is field 169; their completions are entity 64 and entity 71, event 21758796. A server experiment on that round registered both videos and kept only field 169, so the Build 01 video was lost. Official Amy Medium flow 21 adds the Build 02 garage invitation (flat 804) at row 53974 and the client reads it at row 61410.
  @STY-GVD-001
  Scenario: One server keeps both chapters' garage videos and plays the chapter that was enabled when the driver entered the garage
    Given the server has prepared the Build 01 and the Build 02 garage videos together
    And the driver's save shows one chapter's garage invitation read and that chapter's video objective active
    When the driver enters the garage
    Then the server holds that chapter's video, not the other chapter's
    And it keeps that chapter's video until the video completes, even if the saved state changes during the video
    And only that chapter's completion signal, sent by the driver's game after the video, queues that chapter's objective

  # Evidence [OBSERVED]: official Amy Medium flows 9 and 21 (issue #409 round 37). Build 01: the client reports entity 1 event 17944838 on the held sequence 93.411 s after Composite State Enter, the host stops it 93.500 s after Enter, the client acknowledges 44 ms later, the host leaves Composite State and the client sends entity 64 event 21758796. Build 02: entity 1 event 6772889 at Enter + 80.872 s, host stop at + 80.996 s, acknowledgement 43 ms later, leave, then entity 71 event 21758796. [CONSTRUCTED]: the installed sequence timing gives a 300 s fallback; a decision was made to keep it only for a game that never reports the end.
  @STY-GVD-002
  Scenario: The driver's game reporting the video's end stops the video; the fallback applies only when no end is reported
    Given the server holds a chapter's garage video for the driver
    When the driver's game reports that chapter's video end
    Then the server stops the video at once instead of waiting for its fallback timer
    And after the game acknowledges the stop the driver leaves the video and the chapter can complete
    When the driver's game never reports the video end
    Then the server stops the video after its 300 s fallback, and the chapter can still complete after the acknowledgement
