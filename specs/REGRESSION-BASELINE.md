# Review of previously verified behaviour

The owner approved these previously verified features on 2026-12-07. Open the [local spec reviewer](README.md#read-and-approve-locally) to read the rules, starting with [buying, selecting and selling cars](garage/buying-selecting-selling-cars.feature). The evidence notes record the releases, test cases or player observations behind each rule.

## Garage and garage purchases

| What to review | Specs |
| --- | --- |
| Buying, switching, selling and storing cars | [Garage slots and ownership](garage/buying-selecting-selling-cars.feature) · [Warehouse](garage/warehouse.feature) |
| What a purchase charges and which part ends up on the car | [Buying parts](garage/buying-parts.feature) · [Equipping parts and restoring stock](garage/equipping-parts.feature) |
| What the player sees after editing, returning and restarting | [Paint, plates, tint and rims](garage/paint-plate-tint-rims.feature) · [Body kits](garage/body-kits.feature) · [Wraps](garage/wraps.feature) · [Tuning, stance and dyno](garage/tuning-stance-dyno.feature) |

The tagged car-ownership and garage-upgrade guides carry the October garage runs forward from server v0.3.0 through v0.5.0. They distinguish actual purchases and restarts from catalog comparisons across the available models. The garage specs cite the tagged guide sections and individual successful or failed runs.

## A drive out of the garage

| What to review | Specs |
| --- | --- |
| Opening the saved garage and taking the same car out and back | [Saved garage](garage/garage-scene.feature) · [Exit Garage](garage/garage-exit.feature) · [Roll-out and driving HUD](garage/exit-teleport-and-arrive.feature) · [Entrance prompt](garage/spawn-points-and-entrance-prompt.feature) · [PageDown return](garage/return-to-garage.feature) |
| What the driver sees and can do on the road | [Car movement](vehicle/driving-movement.feature) · [Own-car minimap marker](freeroam/world-activation.feature) · [Nitrous](vehicle/nitrous.feature) · [Crash recovery](vehicle/crash-and-reset.feature) |
| Who else is on the road | [Traffic](traffic/ambient-traffic.feature) · [Traffic amount and limits](traffic/amounts-and-car-limit.feature) · [Roaming rivals](rivals/roaming-rivals.feature) |
| Music and map destinations | [Music heard in the client](evidence/driving-client-observations.md) · [Level order needed for audio](world/level-loading.feature) · [Travel to Roadrunning](garage/departure-choice-and-map-travel.feature) |
| Voluntary choices while police hold the driver (draft awaiting owner approval) | [Map travel and race Restart](police/voluntary-travel-and-restart.feature) |
| Earning REP and unlocking items | [Banking REP](rep/live-rep-banking.feature) · [Style](rep/style-rep.feature) · [Speed and Outlaw](rep/speed-and-outlaw-rep.feature) · [Level increases](rep/levels.feature) · [Unlocked shop offers](rep/shop-unlocks.feature) |

The regression run also checks [matching speed with an AI rival in a solo sprint](rep/matching-speed.feature). This additional Crew REP scenario is a draft awaiting owner review.

E866–E870 cover ordinary garage trips. E1136 and E1137 are later music playtests. Roadrunning has a November replay on a two-win save. The earlier failed Jump to Garage action and the missing garage prompt after an in-race Restart have separate records.

## Starting, saving and completing the early story

| What to review | Specs |
| --- | --- |
| Offline startup on a previously activated Windows installation | [Project launcher and splash](lsx/launcher-session.feature) · [Local sign-in and return to the saved garage](login/login-and-post-login.feature) |
| Whose save changes, how to recover it and what survives a restart | [Account reuse and isolation](saves/local-account.feature) · [Save protection and backup](saves/save-safety.feature) · [Restart with earned progress](saves/restart-keeps-everything.feature) · [Operator cash and REP](economy/operator-cash-and-rep.feature) |
| Playing the prologue or explicitly editing a career | [Opening drive and both races](prologue/drive-sequence.feature) · [Starter choice](prologue/starter-car-choice.feature) · [Completed career on restart](prologue/checkpoints-and-resume.feature) · [Skip and full-career Restart](story/save-tools.feature) |
| Amy’s first two races | [Opening call](phone/invitations-and-calls.feature) · [Races and next story step](story/amy-opening-races.feature) · [In-race Restart](events/restart.feature) · [World update timing](world/send-order-and-pacing.feature) |
| What happens at a finish | [Outro driving instructions](events/finish-results-outro.feature) · [Standard race Speedwall](events/records-and-speed-walls.feature) · [Snapshot allocation](menu/snapshots.feature) |
| Collectibles and rewards already in a save | [My NFS collectible records](collectibles/records-and-restore.feature) · [Donor part in the inbox](items/parts-inbox-claim.feature) |

The v0.5.0 tester account started after the prologue with test resources. The later E1261/E1263 career played the opening with the Civic and resumed it after restarting. The Mustang and BRZ have replay and saved-equipment checks. E1282 recorded the second Amy race finishing after the driver let Amy pass on a retry. The stall while leading, finished-event medal, visual outro control, post-race tweet and completed snapshot upload still lack a successful player check in that record. E1130 showed a donor reward from a prepared save and recorded a hang on claim.

The regression run also checks [Amy's Build 02 with a car that already has the power](story/build-02-already-powerful-car.feature), [the time attack that ends on its timer](events/time-attack.feature) and [both chapters' garage videos on one server](story/garage-videos-of-both-chapters.feature). These three drafts await owner approval.

## Launcher and hosting

| What to review | Specs |
| --- | --- |
| Installation, first run, commands and normal exit | [Windows bundle](launcher/single-file-bundle.feature) · [Preflight and setup](launcher/preflight-and-setup.feature) · [Commands and exit codes](launcher/commands-and-exit-codes.feature) · [Local session readiness](launcher/routing-the-game.feature) · [Session supervision and recovery](launcher/session-supervision.feature) |
| Selecting the correct server, driver and world | [Session API](launcher/session-api.feature) · [Profiles and session history](launcher/profile-story-view-sessions.feature) · [Live map](launcher/live-map.feature) · [Playing through a relay](launcher/server-on-another-pc.feature) |
| Desktop app | [First run, server picker and updater](launcher/updater-and-server-picker.feature) · [Discord activity](freeroam/rich-presence.feature) |

The [tester diagnostics scenarios](launcher/preview-diagnostics.feature) cover early refusals, race results, paid rewards, phone saves and retained output. The draft awaits owner review.

The server and desktop launcher have independent version histories. The Windows terminal bundle shipped as `Afterhours.exe` in server v0.3.0–v0.5.0. The relay run used two roles on one physical PC. The desktop first-run receipts and update-preference checks name the app version or preview they exercised.

## More settled server contracts

These files cover the remaining released server operations and the underlying rules exercised by the local regression fixtures. Start with the area affected by a change.

### Activities

- [Drift corner results](activities/drift-corners.feature)
- [Speed run results](activities/speed-runs.feature)

### Collectibles

- [Donor cars and their rewards](collectibles/donor-cars.feature)
- [Collecting donut spots](collectibles/donut-spots.feature)
- [Vista and urbex cinematics](collectibles/vista-and-urbex-spots.feature)
- [Show the size of each collectible family on the HUD](collectibles/family-totals.feature) (draft awaiting owner approval)

### Economy

- [Keep the driver's bank balance consistent](economy/bank-cash.feature)

### Events

- [Offer road starts for available events](events/availability-and-start-areas.feature)
- [Stage drag races and pay the driver’s finishing place](events/drag-races.feature)
- [Score drift trials and rank drift contests](events/drift-trials-and-contests.feature)
- [Drive a gymkhana for score to its finish](events/gymkhana.feature) (draft awaiting owner approval)
- [Leave a race or resume it after a crash](events/leaving-timeout-crash.feature)
- [Populate the event grid with the event’s opponents](events/opponents.feature)
- [Award a payout on each completed race](events/payouts.feature)
- [Count route checkpoints and laps in sprints and circuits](events/sprint-and-circuit.feature)
- [Start racing after the intro and countdown](events/start-sequence.feature)
- [Keep one race record for the story and ordinary versions of the same event](events/story-variants.feature)
- [Judge solo time trials against the course clock](events/time-trials.feature)
- [Resolve a touge result after its holding period](events/touge.feature)

### Freeroam

- [Driving and customization time measured by the server](freeroam/driving-and-customization-timers.feature)
- [Enable a bound start marker for its requesting driver](freeroam/launchers.feature)
- [Remember the driver’s seen map locations](freeroam/map-markers.feature)
- [Track world-area membership for each driver](freeroam/world-volumes.feature)

### Items

- [Saved discount records in inventory](items/discounts.feature)
- [Load the driver's committed inventory](items/inventory-load.feature)
- [Acknowledge changes to an account's inventory](items/item-transactions.feature)

### Login

- [Client state, telemetry report, text filter](login/client-state-telemetry-text-filter.feature)
- [Account entitlements and game licence declarations](login/entitlements-and-licences.feature)
- [Friends, recommendations, news](login/friends-recommendations-news.feature)
- [Pre-login configuration](login/pre-login-configuration.feature)
- [Startup catalogs](login/startup-catalogs.feature)
- [User session updates and lookup](login/user-session-updates.feature)

### Launcher socket

- [Deliver complete launcher messages in stream order](lsx/launcher-socket-codec.feature)

### Menu

- [Daily challenges for the local driver](menu/daily-challenges.feature)
- [Read and save local driver settings](menu/player-settings.feature)
- [Menu statistics and awards](menu/statistics-and-awards.feature)

### Phone

- [Deliver and restore the driver's phone inboxes](phone/inbox.feature)
- [Resolve messages granted by a reported licence](phone/licence-messages.feature)
- [Remind the driver about an outstanding invitation](phone/reminders.feature)

### Prologue

- [Publish prologue world areas when the driver can use them](prologue/map-markers-and-zones.feature)
- [Offer tutorial prompts to the eligible driver](prologue/tutorial-prompts.feature)
- [Coordinate prologue movies and screen fades with the driver’s session](prologue/videos-fades-screens.feature)

### REP

- [Driver-owned scoring state](rep/score-engine.feature)
- [Arithmetic in driving-score graphs](rep/score-maths.feature)

### Rivals

- [Keep a roaming rival on the map across changes of driving authority](rivals/hand-over-and-map-dots.feature)
- [Guide wandering rivals along the road network](rivals/wandering.feature)

### Saves

- [Apply each account change atomically](saves/atomic-changes-and-retries.feature)
- [Restore only the current account's career tables](saves/persistent-tables.feature)
- [Reading and upgrading older local careers](saves/save-upgrades-and-limits.feature)

### Server

- [Start the server with an owned local deployment](server/command-line-and-deployment.feature)
- [Prepare the server from the installed game](server/content-from-installation.feature)
- [Protect traffic in default diagnostics](server/recording-privacy-and-refusals.feature)

### Session

- [Connection validation, readiness and attributes](session/connection-validation-and-readiness.feature)
- [Leaving the world](session/leaving-the-world.feature)
- [AllDrive matchmaking and world setup](session/matchmaking-and-world-setup.feature)
- [Local one-driver group lifecycle](session/startup-group.feature)

### Story

- [Open Build 03 with the story gymkhana](story/build-03-gymkhana.feature) (draft awaiting owner approval)
- [Turn Build 03's race switches on at Amy's invitation and off at each race win](story/build-03-race-markers.feature) (draft awaiting owner approval)
- [Complete Build 03's combined Sprint 037 / Touge 010 objective and reach the Build 03 garage movie](story/build-03-dual-race.feature) (draft awaiting owner approval)
- [Play and complete an earned chapter-end garage sequence](story/chapter-end-garage-video.feature)
- [Open Crew 01 after the Style Diner mission](story/crew-01-chapter-start.feature)
- [Advance only eligible story objectives](story/objectives-and-timed-steps.feature)
- [Keep earned story part offers available to the driver](story/reward-parts.feature)
- [Publish story gates from the driver’s saved invitation and objective state](story/synced-switches.feature)
- [Offer story videos at their unlocked locations](story/videos-at-map-locations.feature)

### Traffic

- [AI participants in the shared world](traffic/ai-participants.feature)
- [Traffic delivery order and removal](traffic/delivery-order-and-removal.feature)
- [Traffic road goals](traffic/traffic-goals-and-paths.feature)

### Vehicle

- [Vehicle audio state sent by the server](vehicle/car-audio-state.feature)
- [Saved finishes on the driven car](vehicle/car-looks.feature)
- [The driver’s saved odometer](vehicle/driving-distance.feature)
- [World car ownership and lifetime](vehicle/world-car-creation.feature)

### Network services

- [Store and retrieve each driver's uploaded records](wire/auxiliary-http-records.feature)
- [Keep request framing independent of network packet boundaries](wire/blaze-framing.feature)
- [Preserve request ordering on the control connection](wire/control-connection.feature)
- [Preserve typed lists in control requests and replies](wire/heat2-fields.feature)
- [Measure latency on the advertised service](wire/latency-service.feature)
- [Find the control server](wire/server-discovery.feature)

### World

- [Reliable application messages on a world link](world/application-layer.feature)
- [Receiving client world reports](world/client-reports.feature)
- [Delivering world-object calls](world/entity-calls.feature)
- [Completing a world file transfer](world/file-transfer.feature)
- [Reading world frames](world/frame-and-message-codec.feature)
- [World session handshake](world/handshake.feature)
- [Leaving, disconnecting and coming back](world/leaving-and-reconnecting.feature)
- [Polling the active level](world/level-poll.feature)
- [Starting an authenticated world link](world/link-cipher.feature)
- [Isolation of participant location maps](world/other-players.feature)
- [Player objects and runtime slots](world/players-and-slots.feature)
- [Lifetimes of replicated world objects](world/replicated-objects.feature)
- [Entering the world session](world/session-entry.feature)

## Evidence and approval

The feature comments identify the release guide, playtest, replay or portable check behind each scenario. The private research index is *Feature inventory — implemented and regression-tested* (2026-11-02). Its fourth appendix, *Live validation ledger*, links directly to the primary run records and later failures. The [full feature catalog](FEATURES.md) also lists protocol details and planned systems. Police has a separate draft review.

For the full disposition of the original catalog, see the [release inventory](evidence/server-release-inventory.md). Release observations of client presentation are retained for [garage](evidence/garage-client-observations.md), [driving](evidence/driving-client-observations.md) and [launcher](evidence/launcher-client-observations.md) behavior.

Approval applies to the exact feature file reviewed. After approval, an implementation or optimisation must preserve its scenarios. A proposed change to an approved outcome goes back to the owner. The [spec guide](README.md) explains the approval stamp, the CI check and how to find the test assertions for a scenario.
