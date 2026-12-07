# Status: DRAFT (not approved)

Feature: Show the correct desktop launcher activity in Discord

  # Evidence [OBSERVED]: owner comparison of 2026-10-30 in "Launcher Discord Rich
  # Presence feasibility", distinct-name comparison. This concerns the desktop launcher.
  @FRM-PRES-001
  Scenario: Playing through the desktop launcher does not update the unrelated AfterHours game
    Given Discord desktop is running and Rich Presence is enabled
    When the player runs Need for Speed through the Afterhours 2015 desktop launcher
    Then the live presence shows Afterhours 2015 as the game being played
    And Discord does not record this session in the unrelated AfterHours game's activity history
