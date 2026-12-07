# Status: APPROVED 2026-12-07 9ce9ea3f317a8eb1

Feature: Starting the Windows terminal bundle

  # Evidence [OBSERVED]: The v0.3.0 and v0.5.0 server release quickstarts name Afterhours.exe
  # beside NFS16.exe. The v0.5.0 desktop release records the same executable in server-pin.json.
  @LCH-BND-001
  Scenario: The bundle defaults to starting the game installed beside it
    Given the terminal bundle is located in the game installation folder
    When the player runs the bundle without arguments
    Then it selects the start command with the bundle folder as the game installation

  # Evidence [OBSERVED]: Server v0.5.0, TESTER-QUICKSTART, steps 3–5 and explicit commands.
  @LCH-BND-002
  Scenario: An interactive automatic invocation keeps its terminal open to read the outcome
    Given the bundle was opened without arguments in an interactive terminal
    When the launch attempt returns a result
    Then the terminal displays the outcome and remains open until the player presses Enter

  # Evidence [OBSERVED]: Server v0.3.0 and v0.5.0 tester quickstarts, explicit commands;
  # v0.5.0 bundle dispatch check for an unknown command.
  @LCH-BND-003
  Scenario: A mistyped explicit command returns control to the caller
    When the player runs Afterhours.exe with an unknown command from a terminal
    Then it exits with code 2 without asking the player to press Enter
