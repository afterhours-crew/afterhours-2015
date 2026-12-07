# Review of previously verified behaviour

Open the [local spec reviewer](README.md#read-and-approve-locally) to read these files in order, starting with [buying, selecting and selling cars](garage/buying-selecting-selling-cars.feature). The first scenario records what the player saw on the successful run after an earlier build charged for the car without displaying it. Review each file’s starting state, action and expected outcome. You can approve the displayed version in the tool or name the exact file in chat.

## Garage and garage purchases

| What to review | Drafts |
| --- | --- |
| Buying, switching, selling and storing cars | [Garage slots and ownership](garage/buying-selecting-selling-cars.feature) · [Warehouse](garage/warehouse.feature) |
| What a purchase charges and which part ends up on the car | [Buying parts](garage/buying-parts.feature) · [Equipping parts and restoring stock](garage/equipping-parts.feature) |
| What the player sees after editing, returning and restarting | [Paint, plates, tint and rims](garage/paint-plate-tint-rims.feature) · [Body kits](garage/body-kits.feature) · [Wraps](garage/wraps.feature) · [Tuning, stance and dyno](garage/tuning-stance-dyno.feature) |

The tagged car-ownership and garage-upgrade guides carry the October garage runs forward from server v0.3.0 through v0.5.0. They distinguish actual purchases and restarts from catalog comparisons across the available models. The garage drafts cite the tagged guide sections and individual successful or failed runs.

## A drive out of the garage

| What to review | Drafts |
| --- | --- |
| Opening the saved garage and taking the same car out and back | [Saved garage](garage/garage-scene.feature) · [Exit Garage](garage/garage-exit.feature) · [Roll-out and driving HUD](garage/exit-teleport-and-arrive.feature) · [Entrance prompt](garage/spawn-points-and-entrance-prompt.feature) · [PageDown return](garage/return-to-garage.feature) |
| What the driver sees and can do on the road | [Car movement](vehicle/driving-movement.feature) · [Own-car minimap marker](freeroam/world-activation.feature) · [Nitrous](vehicle/nitrous.feature) · [Crash recovery](vehicle/crash-and-reset.feature) |
| Who else is on the road | [Traffic](traffic/ambient-traffic.feature) · [Traffic amount and limits](traffic/amounts-and-car-limit.feature) · [Roaming rivals](rivals/roaming-rivals.feature) |
| Music and map destinations | [Garage and free-roam music](freeroam/music.feature) · [Level order needed for audio](world/level-loading.feature) · [Travel to Roadrunning](garage/departure-choice-and-map-travel.feature) |
| Earning REP and unlocking items | [Banking REP](rep/live-rep-banking.feature) · [Style](rep/style-rep.feature) · [Speed and Outlaw](rep/speed-and-outlaw-rep.feature) · [Level increases](rep/levels.feature) · [Unlocked shop offers](rep/shop-unlocks.feature) |

E866–E870 cover ordinary garage trips. E1136 and E1137 are later music playtests. Roadrunning has a November replay on a two-win save. The earlier failed Jump to Garage action and the missing garage prompt after an in-race Restart have separate records.

## Starting, saving and completing the early story

| What to review | Drafts |
| --- | --- |
| Offline startup on a previously activated Windows installation | [Project launcher and splash](lsx/launcher-session.feature) · [Local sign-in and return to the saved garage](login/login-and-post-login.feature) |
| Whose save changes, how to recover it and what survives a restart | [Account reuse and isolation](saves/local-account.feature) · [Save protection and backup](saves/save-safety.feature) · [Restart with earned progress](saves/restart-keeps-everything.feature) · [Operator cash and REP](economy/operator-cash-and-rep.feature) |
| Playing the prologue or explicitly editing a career | [Opening drive and both races](prologue/drive-sequence.feature) · [Starter choice](prologue/starter-car-choice.feature) · [Completed career on restart](prologue/checkpoints-and-resume.feature) · [Skip and full-career Restart](story/save-tools.feature) |
| Amy’s first two races | [Opening call](phone/invitations-and-calls.feature) · [Races and next story step](story/amy-opening-races.feature) · [In-race Restart](events/restart.feature) · [World update timing](world/send-order-and-pacing.feature) |
| What happens at a finish | [Outro driving instructions](events/finish-results-outro.feature) · [Standard race Speedwall](events/records-and-speed-walls.feature) · [Snapshot allocation](menu/snapshots.feature) |
| Collectibles and rewards already in a save | [My NFS collectible records](collectibles/records-and-restore.feature) · [Donor part in the inbox](items/parts-inbox-claim.feature) |

The v0.5.0 tester account started after the prologue with test resources. The later E1261/E1263 career played the opening with the Civic and resumed it after restarting. The Mustang and BRZ have replay and saved-equipment checks. E1282 recorded the second Amy race finishing after the driver let Amy pass on a retry. The stall while leading, finished-event medal, visual outro control, post-race tweet and completed snapshot upload still lack a successful player check in that record. E1130 showed a donor reward from a prepared save and recorded a hang on claim.

## Launcher and hosting

| What to review | Drafts |
| --- | --- |
| Installation, first run, commands and normal exit | [Windows bundle](launcher/single-file-bundle.feature) · [Preflight and setup](launcher/preflight-and-setup.feature) · [Commands and exit codes](launcher/commands-and-exit-codes.feature) · [Local session readiness](launcher/routing-the-game.feature) · [Session supervision and recovery](launcher/session-supervision.feature) |
| Selecting the correct server, driver and world | [Session API](launcher/session-api.feature) · [Profiles and session history](launcher/profile-story-view-sessions.feature) · [Live map](launcher/live-map.feature) · [Playing through a relay](launcher/server-on-another-pc.feature) |
| Desktop app | [First run, server picker and updater](launcher/updater-and-server-picker.feature) · [Discord activity](freeroam/rich-presence.feature) |

The server and desktop launcher have independent version histories. The Windows terminal bundle shipped as `Afterhours.exe` in server v0.3.0–v0.5.0. The relay run used two roles on one physical PC. The desktop first-run receipts and update-preference checks name the app version or preview they exercised.

## Evidence and approval

The feature comments identify the release guide, playtest, replay or portable check behind each scenario. The private research index is *Feature inventory — implemented and regression-tested* (2026-11-02). Its fourth appendix, *Live validation ledger*, links directly to the primary run records and later failures. The [full feature catalog](FEATURES.md) also lists protocol details and planned systems. Police has a separate draft review.

Approval applies to the exact feature file reviewed. After approval, an implementation or optimisation must preserve its scenarios. A proposed change to an approved outcome goes back to the owner. The [spec guide](README.md) explains the approval stamp, the CI check and how to find the test assertions for a scenario.
