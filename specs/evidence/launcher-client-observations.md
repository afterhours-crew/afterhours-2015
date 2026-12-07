# Desktop launcher observations

These release observations supplement the draft contracts for the graphical launcher.

- **LCH-UPD-008.** The desktop v0.5.0 release guide documents the portable Download action. The launcher sends the version-specific release URL to the default browser.
- **LCH-UPD-009 and LCH-UPD-010.** E1268 records installed and extracted portable previews on a disposable Windows machine on 2026-10-29. Both displayed the folder prompt before checking the installation. Closing each first-run window produced a normal process exit with code 0 and no game startup.
- **FRM-PRES-001.** The owner's 2026-10-30 comparison in “Launcher Discord Rich Presence feasibility” observed live Afterhours 2015 presence and checked that a session with distinct executable names did not appear in the unrelated AfterHours game's Discord activity history. The codex/discord-identity-test revision records the application ID used for Rich Presence and the distinct Windows package names. Discord controls its own activity history.

## Running the desktop checks

Pass the executable at tools/specs/desktop_adapter.py to run_specs.py with the --desktop-adapter option. It reads the examples from the same feature files used by the reviewer. Set the following paths to local release inputs.

| Environment variable | Release input |
| --- | --- |
| AFTERHOURS_DESKTOP_SOURCE | Desktop v0.5.0 checkout, commit 51ca03f |
| AFTERHOURS_DISCORD_SOURCE | Discord identity checkout, commit 613b49f |
| AFTERHOURS_DESKTOP_DIST | Compiled desktop frontend directory containing index.html and assets/ |

The native checks compile the relevant functions from those checkouts using Cargo offline. Bun runs the release TypeScript checks. On macOS, Swift and WebKit render the compiled Svelte screens in an offscreen window and record their Tauri calls. Map tiles and car pictures come through the launcher's content handler over a loopback connection. The native presence check substitutes a recording Discord SDK, and the package check runs the portable layout builder and reads the installer configuration.

The local transfer contains the built desktop frontend used for the paired launcher work. Select a dist directory built from the changed frontend when testing a new desktop revision. A missing input leaves the affected scenario partially checked or unrun.
