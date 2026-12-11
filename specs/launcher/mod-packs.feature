# Status: DRAFT (not approved)

Feature: Playing with a Frosty mod pack

  # Evidence [CONSTRUCTED]: Frosty Mod Manager 1.0.6.3 (FrostyModSupport/FrostyModExecutor.cs,
  # Run and LaunchGame) builds a pack into <game>\ModData\<pack> and starts NFS16.exe from the
  # game folder with only `-dataPath "<game>\ModData\<pack>"` added; for this game it changes no
  # executable and adds no library. Research finding "UNITE and Frosty architecture leads" and
  # the 2026-10-08 blueprint pipeline note record the `dataPath` string in the client; its
  # parser is untraced. Owner decision 2026-12-10: Afterhours starts the game with a pack the
  # player picks.
  @LCH-MOD-001
  Scenario: Starting with a built pack hands its folder to the game
    Given Frosty Mod Manager built the pack "Night Drive" in the game's ModData folder from this installation
    When the player starts a session with the mod pack "Night Drive"
    Then the game is started from the game folder with the arguments -dataPath and the full path of that pack's folder
    And no file of the installed game or of the pack is changed

  # Evidence [CONSTRUCTED]: the launcher's game start before this feature passed no arguments
  # (supervisor start_game, SpawnSpec arguments empty); this keeps an unmodded start the same.
  @LCH-MOD-002
  Scenario: Starting without a pack starts the game without mods
    Given the game's ModData folder holds a built pack
    When the player starts a session without naming a mod pack
    Then the game is started with no arguments

  # Evidence [CONSTRUCTED]: a pack is one folder directly inside ModData; Frosty names it after
  # the pack. A name that is a path could point the game at any folder.
  @LCH-MOD-003
  Scenario Outline: A pack name that is not a plain folder name is refused before anything starts
    Given the player selected a game folder
    When the player starts a session with the mod pack "<name>"
    Then the start is refused with exit code 1
    And neither the server nor the game is started

    Examples:
      | name           |
      | ..\Other       |
      | Packs/Night    |
      | C:\Mods\Night  |
      | ..             |

  # Evidence [CONSTRUCTED]: Frosty Mod Manager creates the pack on its first launch; an
  # unknown name is a typing error or a pack built for another installation.
  @LCH-MOD-004
  Scenario: A pack that does not exist is refused before anything starts
    Given the game's ModData folder has no pack named "Missing"
    When the player starts a session with the mod pack "Missing"
    Then the start is refused with exit code 1 and a message naming the pack
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: FrostyModExecutor links the pack's Data folder to the Data folder
  # of the installation it was built from. The owner's PC kept a pack whose Data link leads to
  # another drive (research finding "Inherited ModData link", E010).
  @LCH-MOD-005
  Scenario: A pack built from another copy of the game is refused
    Given the pack "Editor" in the game's ModData folder has a Data folder that leads to another copy of the game, or to one that is gone
    When the player starts a session with the mod pack "Editor"
    Then the start is refused with exit code 1 and a message saying the pack was built for another copy of the game
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: FrostyModExecutor.cs (Frosty Mod Manager v1.0.6.3, Run, lines
  # 1051 and 1774) writes the pack's Update\Patch\Data\mods.json last, after its layout.toc
  # and containers; a pack without either is one Frosty did not finish building.
  # Changed with specs/proposals/2026-12-11-mod-packs-as-frosty-runs-them.md (accepted in chat).
  @LCH-MOD-006
  Scenario: An unfinished pack is refused
    Given the pack "Half" in the game's ModData folder has no Update\Patch\Data\mods.json or no Update\Patch\Data\layout.toc
    When the player starts a session with the mod pack "Half"
    Then the start is refused with exit code 1 and a message saying Frosty Mod Manager did not finish building the pack
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: a rebuild deletes the pack's .cat, .toc, .sb, mods.txt and
  # mods.json under Update\Patch\Data and keeps layout.toc (DeleteSelectFiles, line 2198);
  # mods.json comes back only when the rebuild finished.
  @LCH-MOD-010
  Scenario: A pack Frosty Mod Manager is rebuilding is refused
    Given the pack "Night Drive" keeps its Update\Patch\Data\layout.toc but has no Update\Patch\Data\mods.json
    When the player starts a session with the mod pack "Night Drive"
    Then the start is refused with exit code 1 and a message saying Frosty Mod Manager did not finish building the pack
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: IsSamePatch (line 2143) compares the "head" of the game's
  # Update\Patch\Data\layout.toc with the pack's and rebuilds the pack when they differ or
  # either cannot be read; a game update changes the game's head.
  @LCH-MOD-011
  Scenario: A pack built for an earlier version of the game is refused
    Given the head of the pack's Update\Patch\Data\layout.toc differs from the head of the game's own, or either cannot be read
    When the player starts a session with the mod pack "Night Drive"
    Then the start is refused with exit code 1 and a message saying the pack was built for an earlier version of the game, or that this cannot be told
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: a serve session with game support starts the game on a play request
  # (LCH-SES); the pack is part of the session's request, so every game the session starts uses it.
  @LCH-MOD-007
  Scenario: A serve session started with a pack starts each game with it
    Given a serve session with game support was started with the mod pack "Night Drive"
    When the player asks that session to play
    Then the game is started with the arguments -dataPath and the full path of that pack's folder

  # Evidence [CONSTRUCTED]: a server-only serve session never starts the game here, so a pack
  # would never be used.
  @LCH-MOD-008
  Scenario: A server-only session refuses a mod pack
    Given Frosty Mod Manager built the pack "Night Drive" in the game's ModData folder from this installation
    When the player serves without game support and with the mod pack "Night Drive"
    Then the start is refused with exit code 1 and a message saying the session does not start the game
    And neither the server nor the game is started

  # Evidence [CONSTRUCTED]: desktop front ends gate screens on `version --json` capabilities
  # (LCH-CLI); the desktop launcher shows its pack choice only with this capability.
  @LCH-MOD-009
  Scenario: The version report names mod pack support
    When a front end reads the version report
    Then its capabilities include "mod-packs"
