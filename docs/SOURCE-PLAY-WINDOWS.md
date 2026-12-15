# Windows source play helpers

Convenience scripts and a small save tool for building and running this checkout
on Windows. They do not replace the [local launcher guide](LOCAL-LAUNCHER.md);
they wrap the same `nfs-server` / `nfs-afterhours` binaries.

## Scripts in the repo root

| Script | Purpose |
| --- | --- |
| `build.bat` | Release-build `nfs-server`, `nfs-afterhours`, and `nfs-save-edit` into `target\release\` (forces `CARGO_TARGET_DIR` to this checkout) |
| `start.bat` | Saves **open events on** and 50% traffic, then runs `nfs-afterhours start` with those options |
| `save-edit.bat` | Opens `nfs-save-edit` against `%LOCALAPPDATA%\Afterhours2015` |

Edit `GAME_DIR` at the top of `start.bat` if the game is not under the default
Steam path. The script uses delayed expansion so `Program Files (x86)` paths work.

Typical loop:

1. Install the [build tools](LOCAL-LAUNCHER.md#install-the-build-tools) once.
2. Run `build.bat`.
3. Stop any running game/server, then optionally `save-edit.bat` (cash / REP).
4. Run `start.bat`. Quit the game normally to stop the server.

## Open events (unlock ordinary races)

Open events is a **local Afterhours setting**, not official game behaviour. Off
(the default) matches the original REP-level gates. On, every ordinary event's
authored REP-level range is treated as met; story / Prestige rules and
unsupported modes are unchanged. Draft behaviour: [`specs/events/open-events.feature`](../specs/events/open-events.feature).

Saved in `<data>\settings.json` and applied by the running server. Prefer
`start.bat`, or:

```bat
nfs-afterhours settings --open-events on
nfs-afterhours start --game-dir "..." --open-events on
```

## Save editor (`nfs-save-edit`)

Offline editor for the local SQLite account under the data directory. Uses the
same operator bank / REP writes the services already own. **Stop the game and
server first**; a live writer lease is refused.

| Action | Effect |
| --- | --- |
| Set cash | Absolute bank balance |
| Set REP level | Total score from installed thresholds; style scores unchanged |
| Unlock-all preset | `$9999999` cash and maximum installed REP level |

Map race markers still need **open events** (above). Story mission progress is
not rewritten by this tool; use `nfs-afterhours story` for supported checkpoints.

```bat
save-edit.bat
save-edit.bat show
save-edit.bat set-cash 500000
save-edit.bat set-rep 40
save-edit.bat unlock-all
```

## Race leave / checkpoint backlog fix

When open events (or other producers) fill the listener section queue, an
in-race DNF or leave that needed more than one free section could roll back
every tick (Spike `circuitrace_005_nar`: `TimedOut` chosen repeatedly, driver
stuck). The server now:

- Holds catalog invitation writes while a race owns the driver
- Batches invitation publishes in free roam
- Reserves section headroom for race leave/checkpoint frames
- Makes room for a newly chosen exit when the queue is nearly full

Regression: `a_dnf_exit_commits_when_the_section_queue_has_only_one_free_slot`.
