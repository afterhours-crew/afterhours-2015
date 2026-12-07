# Status: APPROVED 2026-12-07 48f4e862c674ee97

Feature: Coordinate prologue movies and screen fades with the driver’s session

  # Evidence [OBSERVED]: Career start E1183 and the movie tests committed_activation_and_native_movie_gates_are_transactional_and_once_only
  # and movie_fade_waits_for_publication_and_capacity_failure_keeps_the_movie_unchanged cover client ownership and queued world updates.
  @PRO-MOV-001
  Scenario: Only the driver’s own game can start movie playback, and its fade waits for earlier world updates
    Given the driver has reached the story objective that starts its intro movie
    When the server starts the lead-in sequence and receives reports that it finished
    Then a completion report from another participant cannot start playback for the driver
    And the driver’s own completion report starts playback once
    And the server sends the movie’s fade instructions only after earlier world changes and messages have cleared the outgoing queues

  # Evidence [OBSERVED]: Intro Diner sequence, native completion report, and return-drive handoff in the prologue integration checks.
  @PRO-MOV-002
  Scenario: The Diner sequence hands off to the return drive only after playback completion
    Given the driver has completed the second prologue race and reached the Diner
    When the Diner sequence starts and its playback timer elapses
    Then the server stops the owned sequence and waits for its completion report before the return drive

  # Evidence [OBSERVED]: Career start E1183 and E1026. In crates/server/src/net/players/prologue/presentation.rs,
  # intro_states_carry_the_official_presentation_events checks the emitted messages. “Announce entry” and “announce exit”
  # notify the game of changes of state. The first drive's three HUD instructions are events 19, 17 and 12 in that order.
  @PRO-MOV-003
  Scenario Outline: The server sends the prologue HUD and screen instructions in transition order
    Given the driver’s prologue session has its driving HUD and screen-fade controls
    When <transition>
    Then the server sends instructions to <instructions>, in that order

    Examples:
      | transition | instructions |
      | the opening wait for rendering ends | clear the black screen, announce exit |
      | the driver enters the first drive | announce entry, send the three driving HUD instructions, show the world |
      | the driver finishes relocating | announce exit, show the world, hide the world, set the screen to black |
      | the garage starts loading | announce entry, set the screen to black, clear the black screen, set the screen to black |
      | the garage finishes loading | announce exit, clear the black screen, show the world |
      | the movie hands the driver directly to a race teleport | hide the world, set the screen to black, clear the black screen, set the screen to black, announce exit, announce entry |
      | the movie hands the driver directly to garage customization | hide the world, show the world, announce exit, announce entry |
      | the movie passes through an intermediate state before a race teleport | hide the world, set the screen to black, clear the black screen, set the screen to black, announce exit, announce entry, announce exit, announce entry |
      | the movie passes through an intermediate state before garage customization | hide the world, show the world, announce exit, announce entry, announce exit, announce entry |
      | the driver enters the first-drive teleport | announce entry, set the screen to black |
