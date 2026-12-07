# Status: DRAFT (not approved)

Feature: Coordinate prologue movies and screen fades with the driver’s session

  # Evidence [OBSERVED]: Native intro movie sequence completion and fade flow from the prologue integration checks.
  @PRO-MOV-001
  Scenario: The server holds the movie transition until the owning client completes its sequence
    Given the driver has reached the story objective that starts its intro movie
    When the server starts the movie transition and receives its sequence reports
    Then a report from another participant cannot complete the movie
    And the server advances the owned sequence once and sends the fade after its preceding publication

  # Evidence [OBSERVED]: Intro Diner sequence, native completion report, and return-drive handoff in the prologue integration checks.
  @PRO-MOV-002
  Scenario: The Diner sequence hands off to the return drive only after playback completion
    Given the driver has completed the second prologue race and reached the Diner
    When the Diner sequence starts and its playback timer elapses
    Then the server stops the owned sequence and waits for its completion report before the return drive

  # Evidence [OBSERVED]: Career-start presentation captures and the release check for the first-drive HUD, scene fades, and return driving presentation.
  @PRO-MOV-003
  Scenario: The server publishes the first-drive HUD and the authored fades at the prologue state transitions
    Given the prologue session has its driving HUD and screen-fade logic
    When the driver transitions through opening, first drive, relocation and the movie
    Then the server sends the first-drive HUD and the fade events in the order defined for those transitions
