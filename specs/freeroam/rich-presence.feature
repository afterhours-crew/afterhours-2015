# Status: DRAFT (not approved)

Feature: Show the correct desktop launcher activity in Discord

  # Evidence [OBSERVED]: owner comparison of 2026-10-30 in "Launcher Discord Rich
  # Presence feasibility", distinct-name comparison. This concerns the desktop launcher.
  @FRM-PRES-001
  Scenario: A playing session is published under the dedicated Afterhours 2015 identity
    Given the player has enabled Rich Presence in the desktop launcher
    When the local session reports that the game is running
    Then the launcher publishes a Playing activity for Afterhours 2015 to its dedicated Discord application
    And the installed and portable launchers use executable names distinct from the unrelated AfterHours game
