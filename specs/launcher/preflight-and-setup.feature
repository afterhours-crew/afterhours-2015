# Status: APPROVED 2026-12-07 bfcebbeed631d567

Feature: Checking the installation and preparing a local save

  # Evidence [OBSERVED]: Server v0.3.0 and v0.5.0 tester quickstarts, supported installation;
  # launcher command check using an ordinary user's missing folder and a different game build.
  @LCH-PRE-001
  Scenario: Checking an unsupported game leaves a new data folder uncreated
    Given an ordinary user selected a folder containing a different build of NFS16.exe
    And the selected data folder does not yet exist
    When the player runs the installation check
    Then the check reports an unsupported installed file and exits with code 1
    And the data folder still does not exist

  # Evidence [OBSERVED]: E884, Windows setup01 on 2026-10-16; server v0.5.0
  # local launcher guide, developer validation. The release-era tester starting resources
  # were subsequently replaced by a fresh prologue; this scenario only covers preparation.
  @LCH-PRE-002
  Scenario: Preparing for the first time creates a save without starting play
    Given the player selected a fresh data folder and the supported installed game
    When standalone setup completes
    Then a separate local driver save exists
    And neither the game nor the server is running

  # Evidence [OBSERVED]: Server v0.3.0 and v0.5.0 tester quickstarts, existing saves;
  # the later launcher setup checks also exercise reuse of an existing post-intro account.
  @LCH-PRE-003
  Scenario: Running setup again keeps the existing driver
    Given the player already has a local driver and a saved game in this data folder
    When setup runs again against the same folder
    Then the same driver stays selected and the existing saved progress is preserved

  # Evidence [OBSERVED]: Server v0.3.0 and v0.5.0 tester quickstarts, first extraction
  # and verification on later starts.
  @LCH-PRE-004
  Scenario: A repeat launch tells the player when extraction can be skipped
    Given content from this game installation was prepared on a previous run
    When a later terminal launch verifies that the prepared content can be reused
    Then it reports that extraction was skipped

  # Evidence [OBSERVED]: E885, Windows on 2026-10-16. The owner reported completing
  # the installation's activation prompt; the recorded session reached ready and the
  # game showed the normal splash. Server v0.5.0 docs/LOCAL-LAUNCHER.md, validation.
  @LCH-PRE-005
  Scenario: The launcher waits for the installation to complete its own activation
    Given the installation reports that its activation window is open during local startup
    When the activation window closes and the game reports its local connection is ready
    Then the launcher leaves activation, reports ready and tells the player when to continue
