# Status: APPROVED 2026-12-07 054a3acb742d611b

Feature: Show the correct desktop launcher activity in Discord

  # Evidence [OBSERVED]: owner comparison of 2026-10-30 in "Launcher Discord Rich
  # Presence feasibility", distinct-name comparison. This concerns the desktop launcher.
  @FRM-PRES-001
  Scenario: Discord distinguishes an Afterhours 2015 session from the unrelated AfterHours game
    Given the player has enabled Rich Presence in the desktop launcher
    When the local session reports that the game is running
    Then the launcher publishes a Playing activity for Afterhours 2015 to its dedicated Discord application
    And both packages name the launcher Afterhours2015Launcher.exe so Discord can distinguish it from the unrelated AfterHours game
