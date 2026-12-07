# Status: APPROVED 2026-12-07 81139ea333339a63

Feature: First run, server selection and updates in the Afterhours desktop app
  These scenarios describe the separate graphical launcher distributed with its own server.

  # Evidence [OBSERVED]: Desktop launcher v0.5.0, README, Run it, and the tagged
  # FirstRun screen: Find your game, file check, Make your driver, garage.
  @LCH-UPD-001
  Scenario: A first run outside the game folder takes the player to the launcher garage
    Given the installed desktop launcher has no completed first run
    When the player selects the supported game folder, completes the check and enters a driver name
    Then the first-run guide closes and the launcher garage opens

  # Evidence [OBSERVED]: Desktop launcher v0.5.0, README, A copy in the game folder,
  # and its tagged FirstRun screen.
  @LCH-UPD-002
  Scenario: A portable copy beside the game skips the folder picker
    Given the portable desktop launcher sits beside the supported NFS16.exe
    When the player opens it for the first time
    Then it goes directly to checking that installation

  # Evidence [OBSERVED]: E1128, 2026-10-23 server picker check, steps 10–11;
  # desktop launcher v0.5.0 release notes described the separate look and use actions.
  @LCH-UPD-003
  Scenario: Looking at a saved server leaves the current selection in use
    Given one server is in use and another is saved in the desktop launcher
    When the player selects the other server's row to inspect it
    Then its details open and the previously used server remains in use

  # Evidence [OBSERVED]: E1128, 2026-10-23 server picker check, add, Save and use,
  # profile with pictures, map and world; server v0.5.0 guide, Your server on another PC.
  @LCH-UPD-004
  Scenario: Saving and using a reachable server switches the player's records
    Given the desktop launcher has checked a second server's pairing code successfully
    When the player chooses Save and use and opens Profile
    Then the desktop launcher shows the selected server's driver profile and car pictures

  # Evidence [OBSERVED]: E1128, 2026-10-23 server picker check, loopback server stopped.
  @LCH-UPD-005
  Scenario: A stopped saved server becomes visibly unreachable
    Given a saved server was reachable in the desktop launcher
    When that server stops and the launcher checks it again
    Then its row reads "Not reachable"

  # Evidence [OBSERVED]: E1128, 2026-10-23 server picker check, close choices:
  # Keep running, Stop and close, Always do this and the remembered choice in Settings.
  @LCH-UPD-006
  Scenario: The owner can leave a shared server running when closing its window
    Given this PC's shared server is running and no close preference was saved
    When the player closes the desktop launcher and chooses Keep running
    Then the window closes and the shared server remains running

  # Evidence [OBSERVED]: Desktop launcher v0.5.0, release update-policy checks
  # for Ask, Auto, Off and a session still running; these check the update decisions.
  @LCH-UPD-007
  Scenario Outline: An installed launcher respects the player's update preference
    Given a compatible newer launcher is available and the player has not skipped it
    When the installed desktop launcher in <mode> mode considers an update <situation>
    Then <outcome>

    Examples:
      | mode | situation                       | outcome                                   |
      | Ask  | during a background check       | the player is offered the update          |
      | Auto | while a game session is running | the installation waits                    |
      | Off  | without a manual check          | the launcher makes no background check    |

  # Evidence [OBSERVED]: Desktop launcher v0.5.0, README, Without installing,
  # and tagged update-policy checks for portable copies and the download page.
  @LCH-UPD-008
  Scenario: A portable launcher offers a download for an available update
    Given the player is using the portable desktop launcher in Ask mode
    When the player chooses Download on an available update
    Then the launcher asks the default browser to open that release's download page

  # Evidence [OBSERVED]: Desktop launcher v0.5.0, first-run screen. E1268,
  # paired preview on a disposable Windows machine, 2026-10-29: both the
  # installed and extracted portable copy displayed these actual window labels.
  @LCH-UPD-009
  Scenario Outline: A fresh desktop launcher opens at the game-folder step
    Given the <copy> desktop launcher is outside the game folder on Windows
    And the player has not completed first run
    When the player opens the launcher
    Then the first-run guide asks the player to locate the game before checking the installation

    Examples:
      | copy               |
      | installed          |
      | extracted portable |

  # Evidence [OBSERVED]: E1268, 2026-10-29, successful paired-preview startup
  # receipt: normal exit 0 for each copy and no game started. The runner closed
  # the first-run window; it did not complete the guide or enter gameplay.
  @LCH-UPD-010
  Scenario Outline: A fresh launcher allows a normal window close without starting a game
    Given the <copy> Windows desktop launcher is showing the first-run game-folder step
    When the player closes that window
    Then the launcher permits the window to close normally without requesting a game or server session

    Examples:
      | copy               |
      | installed          |
      | extracted portable |
