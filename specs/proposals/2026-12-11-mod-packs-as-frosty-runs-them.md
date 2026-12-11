# Proposal: start a mod pack as Frosty Mod Manager does

Status: ACCEPTED in chat 2026-12-11 (LCH-MOD-006, 010 and 011), applied to
`specs/launcher/mod-packs.feature`, which stays DRAFT. LCH-MOD-012 and 013:
not taken up for now.

Frosty Mod Manager's own source was compared with what `--mod-pack` does.
Two differences are fixed in code with this proposal (LCH-MOD-006 changed,
LCH-MOD-010 and LCH-MOD-011 new), because they let the game start from a
broken or stale pack. Two more would change what a modded start does to files and
arguments (LCH-MOD-012 and LCH-MOD-013); they are not taken up for now.

## Evidence

Read from CadeEvs/FrostyToolsuite at branch 1.0.6.3, the source of the
released v1.0.6.3 (2023-09-29) most players run; line numbers are its. The
unreleased branch 1.0.6.4 (2024-06-28) has the same logic a few lines later
(for example `mods.json` at 1056 and 1779, `user.cfg` at 1809).

- **Built marker.** `Run` treats a pack as needing a build when
  `Update\Patch\Data\mods.json` is missing (lines 1051-1052). It writes that
  file last, after every container (1774). A rebuild deletes every `.cat`,
  `.toc`, `.sb`, `mods.txt` and `mods.json` under the pack's
  `Update\Patch\Data` but keeps `layout.toc` (`DeleteSelectFiles`,
  2190-2205). So a pack with `layout.toc` and no `mods.json` is interrupted
  or being rebuilt. [CONSTRUCTED from source]
- **Game version.** `IsSamePatch` (2143-2175) compares the `head` integer of
  the game's `Update\Patch\Data\layout.toc` with the pack's, and rebuilds the
  pack when they differ or either cannot be read. A game update changes
  `head`. [CONSTRUCTED from source]
- **`user.cfg`.** Before every start, Frosty copies the game folder's
  `user.cfg` to `<pack>\user.cfg` when the pack's copy is missing, older or a
  different size (`CopyFileIfRequired`, 1797). [CONSTRUCTED from source; that
  the game reads `user.cfg` from the `-dataPath` folder is inferred from
  Frosty copying it there, not observed]
- **Launch arguments.** Frosty starts `NFS16.exe` with
  `-dataPath "<game>\ModData\<pack>"` followed by the player's
  "Command Line Arguments" from its Options
  (`Games.NFS16.Options.CommandLineArgs` in
  `%LOCALAPPDATA%\Frosty\manager_config.json`), plus any arguments given to
  Frosty's own `-launch` (`MainWindow.xaml.cs` 708-710, `LaunchGame`
  1843-1859). [CONSTRUCTED from source]
- **Already running.** Frosty refuses to start when any process named
  `NFS16` runs (1037-1046). Our session already refuses a second game of its
  own; a copy started outside it is not looked for. Not proposed here.

## Changed and new scenarios (built with this proposal)

```gherkin
  @LCH-MOD-006
  Scenario: An unfinished pack is refused
    Given the pack "Half" in the game's ModData folder has no Update\Patch\Data\mods.json or no Update\Patch\Data\layout.toc
    When the player starts a session with the mod pack "Half"
    Then the start is refused with exit code 1 and a message saying Frosty Mod Manager did not finish building the pack
    And neither the server nor the game is started

  @LCH-MOD-010
  Scenario: A pack Frosty Mod Manager is rebuilding is refused
    Given the pack "Night Drive" keeps its Update\Patch\Data\layout.toc but has no Update\Patch\Data\mods.json
    When the player starts a session with the mod pack "Night Drive"
    Then the start is refused with exit code 1 and a message saying Frosty Mod Manager did not finish building the pack
    And neither the server nor the game is started

  @LCH-MOD-011
  Scenario: A pack built for an earlier version of the game is refused
    Given the head of the pack's Update\Patch\Data\layout.toc differs from the head of the game's own, or either cannot be read
    When the player starts a session with the mod pack "Night Drive"
    Then the start is refused with exit code 1 and a message saying the pack was built for an earlier version of the game, or that this cannot be told
    And neither the server nor the game is started
```

The launcher shows the same: a pack without `mods.json` is "Build not
finished", one whose `head` differs or cannot be read is "Built for an
earlier game version", and neither can be played.

## Not now (decided 2026-12-11)

Neither of the two below is built or planned for now: a modded start keeps
passing only `-dataPath` and the pack's full path, and copies no `user.cfg`.
They stay here as the record of what Frosty Mod Manager does, for when
this is taken up again.

```gherkin
  @LCH-MOD-012
  Scenario: The game's user.cfg goes with it into the pack
    Given the game folder has a user.cfg
    When the player starts a session with the mod pack "Night Drive"
    Then the game folder's user.cfg is copied to the pack's folder when the pack's copy is missing, older or a different size
    And no other file of the game or the pack is changed
```

This contradicts LCH-MOD-001's "no file of the installed game or of the
pack is changed". Options: (a) adopt it, and narrow LCH-MOD-001 to "no file
other than the pack's user.cfg"; (b) keep packs untouched, and accept that a
player's `user.cfg` settings are missing when they play with mods, as
they are now.

```gherkin
  @LCH-MOD-013
  Scenario: Frosty's command line arguments go with the pack
    Given Frosty Mod Manager's options for NFS16 have the Command Line Arguments "-Window.Fullscreen false"
    When the player starts a session with the mod pack "Night Drive"
    Then the game is started with -dataPath, the pack's full path, and then those arguments
```

Options: (a) the desktop launcher reads them from Frosty's settings and
passes them to the server (a new option such as repeated `--game-arg`, each
argument checked); (b) the server reads Frosty's settings itself; (c) keep
only `-dataPath`, as now: a player's Frosty arguments are then not used when
the game is started from Afterhours.

Decided for now: LCH-MOD-012 (b) and LCH-MOD-013 (c).
