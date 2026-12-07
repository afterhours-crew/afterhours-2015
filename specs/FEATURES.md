# Status: DRAFT (not approved)

# Feature table: every planned behaviour spec

This is the list of the spec files the server is to have, one row per file. It is a
draft plan: nothing here is approved, and no row is a spec. The rules for the specs
themselves are in `specs/README.md`.

How it was made (2026-12-07): three area lists (platform, world, story) were compiled by
reading the server source at `dab0a0bd` and the private research notes; nothing was built
or run. They named 179 features; after merging duplicates this table has 163 rows.

## How to read the table

- **#** is the proposed writing order. Features that are built and have tests come first,
  because their evidence and tests already exist; inside each group the order follows the
  game from start-up to the police. The police and REP rows of group 2 belong to the batch
  being built now, so their specs may be wanted before the rest of group 1; that order is a
  decision still to be made.
- **ID** is the prefix of the feature's scenario tags (`@PUR-ESC-003`). Every prefix is
  unique and none is the start of another.
- **Code** is the state of the code as read from source, tests and the latest round
  results: *built* means code and tests exist (no test was run for this table); *failing
  checks* means a story case or comparison against the official game fails today; *partly
  built* and *not built* name what is missing. The detail column says what.
- **Spec** is the state of the spec file: *not written* or *draft*. No spec is approved.


## Group 1. Built, with tests

| # | ID | Area | File | Feature | Scope | Code | Code detail | Spec |
|---|---|---|---|---|---|---|---|---|
| 1 | NET-FIRE | wire | `specs/wire/blaze-framing.feature` | Blaze (Fire2) message framing | Every menu request reaches the server whole and is answered in a well-formed frame | built |  | not written |
| 2 | NET-HEAT | wire | `specs/wire/heat2-fields.feature` | Heat2 tagged fields | Request and reply bodies are read and written field for field (integers, strings, lists, maps, structs, object ids) | built |  | not written |
| 3 | NET-CTL | wire | `specs/wire/control-connection.feature` | Control connection rules | The game stays connected at the menu: requests answered in order, the save is committed before the reply, an unknown request never breaks later ones, keep-alive is echoed, errors use the official error frame | built |  | not written |
| 4 | NET-RDR | wire | `specs/wire/server-discovery.feature` | Server discovery (redirector) | The game asks where the server is and is told our address and port | built |  | not written |
| 5 | NET-QOS | wire | `specs/wire/latency-service.feature` | Latency (QoS) service | The game measures its connection (TLS GET + UDP echo probes) before it reports its network | built |  | not written |
| 6 | NET-AUX | wire | `specs/wire/auxiliary-http-records.feature` | Auxiliary HTTP record service | The addresses handed out after login accept and return the game's uploads (wrap records, snapshot images, telemetry/ticker) for the right owner only | built |  | not written |
| 7 | LSX-COD | lsx | `specs/lsx/launcher-socket-codec.feature` | Launcher socket framing, XML and cipher | The game opens its launcher socket (port 3216) and the encrypted XML exchange is readable both ways | built |  | not written |
| 8 | LSX-SES | lsx | `specs/lsx/launcher-session.feature` | Launcher session answers | The game starts without the EA app: challenge/response, config, connected state, profile, auth code, settings, game info, presence, friends/achievements/block-list queries | built |  | not written |
| 9 | LOG-PRE | login | `specs/login/pre-login-configuration.feature` | Pre-login configuration (9/7 preAuth, 9/1 fetchClientConfig, 9/2 ping) | The first three exchanges after discovery; the game receives its service configuration and server time | built |  | not written |
| 10 | LOG-AUTH | login | `specs/login/login-and-post-login.feature` | Login and post-login settings (1/10 login, 9/8 postAuth, UserAuthenticated/UserAdded/UserUpdated) | The player is signed in as the local driver; name and persona appear; telemetry/ticker addresses are handed out | built | built (auth code is shape-checked only: local identity) | not written |
| 11 | LOG-USR | login | `specs/login/user-session-updates.feature` | User session updates and lookup (30722/8, 30722/20, 30722/12, 30722/1) | Hardware flags and network/NAT/latency reports are acknowledged then notified; the player's own lookup resolves, an unknown one gets not-found | built | built; official notification 30722/3 is never sent (not built, unnamed) | not written |
| 12 | LOG-ENT | login | `specs/login/entitlements-and-licences.feature` | Entitlements and licence declaration (1/29, 2052/19) | The game learns which editions/DLC the account owns and its licence report is accepted | built | built (read-only grants) | not written |
| 13 | LOG-CAT | login | `specs/login/startup-catalogs.feature` | Startup catalogs (7/15 key scopes, 2050/75 kill switches, 2050/78 time-limited features, 2055/1 speed-list types) | Feature switches and catalog lists the menu needs before it opens | built |  | not written |
| 14 | LOG-UTL | login | `specs/login/client-state-telemetry-text-filter.feature` | Client state, telemetry report, text filter (9/28, 4/171, 9/20) | Menu/multiplayer state flags and telemetry are acknowledged and never forwarded; typed names and plates pass the text filter | built |  | not written |
| 15 | GM-GRP | session | `specs/session/startup-group.feature` | Startup group lifecycle (4/1, 4/29, 4/15, 4/3, 4/100, 4/20 G1) | At the menu the game makes its own one-player group; a new one is made after leaving the world | built |  | not written |
| 16 | GM-MM | session | `specs/session/matchmaking-and-world-setup.feature` | AllDrive matchmaking and world setup (4/13, 4/12, 4/20 G2) | "Play" finds the local world: acknowledgement, progress status, world roster and host | built | built (local single-player admission) | not written |
| 17 | GM-RDY | session | `specs/session/connection-validation-and-readiness.feature` | Connection validation, readiness and attributes (4/29 self/host mesh, 4/11, 4/30, 4/116, 4/7, 4/80) | The loading screen proceeds only once the world connection has proved itself; then the join completes | built |  | not written |
| 18 | GM-DEP | session | `specs/session/leaving-the-world.feature` | Leaving the world (4/22, 4/40, 4/29 disconnected, group renewal) | Quitting to the menu removes the player from the world game and the menu works again | built | built; 4/113 getGameDataByUser is refused and official notification 4/21 is never sent (not built) | not written |
| 19 | SAV-ACC | saves | `specs/saves/local-account.feature` | Local account and identity | A fresh local driver is created once and never overwrites an existing save; an imported account opens as a whole or not at all | built | built (single account) | not written |
| 20 | SAV-STO | saves | `specs/saves/atomic-changes-and-retries.feature` | Save storage: atomic changes and retries | A purchase or reward is saved completely or not at all; a repeated request never pays or charges twice | built | built (crash and power-loss behaviour explicitly untested) | not written |
| 21 | SAV-TBL | saves | `specs/saves/persistent-tables.feature` | Persistent tables | The game's sixteen progress tables (events, activities, collectibles, messages, garage items ...) load with the account's rows | built |  | not written |
| 22 | SAV-MIG | saves | `specs/saves/save-upgrades-and-limits.feature` | Save upgrades and limits | An older save opens in a newer server (schema v1 to v5) without loss; a save can hold at most 8,192 records | built |  | not written |
| 23 | SAV-MNT | saves | `specs/saves/save-safety.feature` | Save safety: one writer, backup, reset, read-only view | Only one server or tool writes a save at a time; backups and resets are whole; the launcher reads without ever writing | built |  | not written |
| 24 | SAV-RST | saves | `specs/saves/restart-keeps-everything.feature` | Restart keeps everything | After the game and server restart, cars, cash, REP, unlocks, records, phone and progress are exactly as left | built |  | not written |
| 25 | ECO-BNK | economy | `specs/economy/bank-cash.feature` | Bank cash and the balance shown in the world | The cash balance changes only by purchases, sales, rewards and fines, never goes below zero, and the cash shown in the world follows the saved balance | built |  | not written |
| 26 | ECO-OPS | economy | `specs/economy/operator-cash-and-rep.feature` | Operator test cash and REP commands | A tester gives a local account cash or REP from the command line while the server is stopped | built | built (our own tooling: scenarios will be CONSTRUCTED) | not written |
| 27 | ITM-INV | items | `specs/items/inventory-load.feature` | Inventory load and item records | Opening the garage loads everything the account owns, each item with its definition, owner, state and prices | built |  | not written |
| 28 | ITM-OPS | items | `specs/items/item-transactions.feature` | Item transactions and change notices (ops 0x01 award, 0x02 purchase, 0x04 sell, 0x08 update, 0x10 load) | Every shop/garage action is answered with exactly the changed items; an action the server does not know is rejected instead of hanging the menu; awards announce the whole item tree | built |  | not written |
| 29 | ITM-CLM | items | `specs/items/parts-inbox-claim.feature` | Parts inbox claim (op 0x20) | A reward part waiting in the inbox is claimed once and becomes an owned part | built |  | not written |
| 30 | MNU-SET | menu | `specs/menu/player-settings.feature` | Player settings (9/10, 9/11, 9/12, 2050/72, 2050/73) | Options chosen in the menus are saved and come back after a restart; a missing key answers record-not-found | built |  | not written |
| 31 | MNU-AWD | menu | `specs/menu/statistics-and-awards.feature` | Menu statistics and awards (2050/71, 7/4, 7/16 + 7/50) | The profile/stat screens show the account's activities, collectibles, events, times and level | built | built (server wiring `--owned-menu-awards` has no test) | not written |
| 32 | MNU-KBK | menu | `specs/menu/snapshots.feature` | Snapshots (2053/2, 2053/8, 2053/9, 2053/17, 2053/22) | Snapshot counters, last week's winner tile, gallery tiles; a post-race screenshot gets a record and is committed once | built |  | not written |
| 33 | GAR-OWN | garage | `specs/garage/buying-selecting-selling-cars.feature` | Buying, selecting and selling cars (five slots) | Buy a car into a free slot for its price, make another car active, sell a secondary car for its sale price | built |  | not written |
| 34 | GAR-WHS | garage | `specs/garage/warehouse.feature` | Warehouse | Move a car to the warehouse, retrieve it, swap it; 100 stored cars at most | built |  | not written |
| 35 | GAR-PRT | garage | `specs/garage/buying-parts.feature` | Buying parts | A performance or visual part is bought for its catalog price if it fits the car and the REP requirement is met; a repeat never charges twice | built | built; selling a spare part is not built (the tested client offers no Sell there, issue #76) | not written |
| 36 | GAR-EQP | garage | `specs/garage/equipping-parts.feature` | Equipping, replacing and restoring parts | Fit an owned part, replace it, remove it, restore stock; a part that conflicts with what stays on the car is refused; front and rear are separate | built |  | not written |
| 37 | GAR-TUN | garage | `specs/garage/tuning-stance-dyno.feature` | Handling tuning, stance and dyno | The 31 handling sliders, six stance controls and dyno figures are saved per car and reach the driven car | built | built (which sliders change physics is the world area's question) | not written |
| 38 | GAR-APP | garage | `specs/garage/paint-plate-tint-rims.feature` | Paint, plate, tint, rim size | Colours and the plate text are previewed, saved on commit and discarded on cancel or car switch | built |  | not written |
| 39 | GAR-SCN | garage | `specs/garage/garage-scene.feature` | Garage scene: arriving after loading and the car display | Starting the game lands in the garage with the active car shown, in the official order of notifications; loading ends when the garage is ready; changed slots get new display cars | built |  | not written |
| 40 | GAR-EXIT | garage | `specs/garage/garage-exit.feature` | Leaving the garage: exit batch and car swap | Choosing Exit Garage removes the garage scene and swaps the garage car for a driveable world car | built |  | not written |
| 41 | GAR-ARR | garage | `specs/garage/exit-teleport-and-arrive.feature` | Exit teleport and the arrive sequence | The car is placed at the exit spot about 0.65 s after the exit (official 0.7–0.9 s window) and the roll-out plays before control is given | built |  | not written |
| 42 | GAR-SPAWN | garage | `specs/garage/spawn-points-and-entrance-prompt.feature` | Spawn points, garage zone and the garage entrance prompt | The car spawns at a free point by the garage; the "enter garage" prompt follows the official rule (none on the first exit of a session, shown on later ones) | built |  | not written |
| 43 | GAR-RET | garage | `specs/garage/return-to-garage.feature` | Returning to the garage from free roam | Return to garage is confirmed, the return-requested presentation comes first, the garage car is staged about 1.4 s later and the player lands back in the garage; three round trips work | built |  | not written |
| 44 | GAR-DEST | garage | `specs/garage/departure-choice-and-map-travel.feature` | Departure choice and map travel | Choosing where to start from the garage, and travelling to a chosen place from the map | built | built (few tests; map travel has one) | not written |
| 45 | WLD-LINK | world | `specs/world/link-cipher.feature` | World link cipher and authentication | The game's UDP connection to the world is accepted only with the right session key; tampered or foreign packets are dropped | built |  | not written |
| 46 | WLD-HSK | world | `specs/world/handshake.feature` | World handshake | Joining the world: request, reply, confirm; a repeated request gets the same reply; a wrong key is refused | built |  | not written |
| 47 | WLD-APP | world | `specs/world/application-layer.feature` | Application layer: window, fragments, acknowledgements, timing | The connection survives packet loss and stays in step with the game clock (32-frame window, 8,056-bit fragments, timing exchange) | built |  | not written |
| 48 | WLD-RPC | world | `specs/world/entity-calls.feature` | Entity calls and logic events | Calls between the game and world objects (RPC envelope, Reached, Fire) arrive in order and exactly once | built |  | not written |
| 49 | WLD-FILE | world | `specs/world/file-transfer.feature` | File transfer: world content and the Items channel | The loading screen's content (sub-level list, registrations, level to load) and every inventory or shop transaction travel as file transfers in chunks with receipts and deadlines that survive packet loss and back-pressure | built |  | not written |
| 50 | SES-ENT | world | `specs/world/session-entry.feature` | Joining the session and first-player entry | A player enters the world once: after the link is up and the player creation is accepted | built |  | not written |
| 51 | SES-QUE | world | `specs/world/send-order-and-pacing.feature` | Send order, pacing and backpressure | Nothing arrives out of order or late when the connection is busy: 50 ms replication, 100 ms clock and movement, bounded queues, held output released in production order | built |  | not written |
| 52 | WLD-POLL | world | `specs/world/level-poll.feature` | Level poll | The host asks the level root about every 1.1 s and each game answers; spawn assignments ride this tick | built |  | not written |
| 53 | WLD-CLI | world | `specs/world/client-reports.feature` | Client reports: client info, performance profile, challenges, recommendations | The game's own periodic reports (view, performance profile, challenge progress, recommendation sync) are accepted and never stall play | built | built (challenges and recommendations are consumed, no gameplay behind them) | not written |
| 54 | WLD-PLR | world | `specs/world/players-and-slots.feature` | Players and slots | Each connected player gets one player object and slot (runtime index = connection − 1) with its own view | built |  | not written |
| 55 | WLD-ENT | world | `specs/world/replicated-objects.feature` | Replicated objects and scene state | World objects appear, update and disappear on the game exactly as the host holds them (ghost creation, updates, deletion, reconnect snapshots) | built |  | not written |
| 56 | VEH-CRE | vehicle | `specs/vehicle/world-car-creation.feature` | World car creation and lifetime | The car you drive out with is the car you own: built from your items and the installed profiles, created once, removed when you leave | built |  | not written |
| 57 | VEH-LOOK | vehicle | `specs/vehicle/car-looks.feature` | Car looks in the world | Body parts, paint/wrap, wheels, stance and tuning show on the driven car as set in the garage | built |  | not written |
| 58 | VEH-MOVE | vehicle | `specs/vehicle/driving-movement.feature` | Driving: movement authority, position and car callbacks | The game drives the car and the host accepts and echoes its motion; movement grants repeat every 100 ms; horn, wheels, glass and drift-exit reports are handled | built | built (world/src/vehicle_reports.rs and vehicle_wheels.rs have no test of their own) | not written |
| 59 | VEH-NOS | vehicle | `specs/vehicle/nitrous.feature` | Nitrous in free roam | The nitrous tank empties while used and refills at the installed rates; taps are acknowledged | built |  | not written |
| 60 | VEH-DIST | vehicle | `specs/vehicle/driving-distance.feature` | Driving distance (odometer) | Distance driven counts from the car's first report, is saved, only grows, and is not double-counted on retries or reconnects | built |  | not written |
| 61 | VEH-CRASH | vehicle | `specs/vehicle/crash-and-reset.feature` | Crash, rollover and reset | After a wreck or rollover the crash camera plays and the car is put back on the road | built |  | not written |
| 62 | FRM-ACT | freeroam | `specs/freeroam/world-activation.feature` | World activation and presentation | Once in the world the player becomes "alive": HUD and world triggers switch on in the official order (Alive released within 5 s; presentation after memberships or 3 s) | built |  | not written |
| 63 | FRM-VOL | freeroam | `specs/freeroam/world-volumes.feature` | World volume memberships and crossing reports | Driving into a start area, activity or spot is noticed; late or foreign reports are dropped | built |  | not written |
| 64 | FRM-LAUN | freeroam | `specs/freeroam/launchers.feature` | Launchers (start markers) | Event and activity start markers are switched on for what the player has unlocked | built | built (server/src/net/players/launchers.rs has no test of its own) | not written |
| 65 | MAP-PNT | freeroam | `specs/freeroam/map-markers.feature` | Map markers: new and seen | Map icons show as new until seen, and stay seen after a restart | built |  | not written |
| 66 | FRM-PRES | freeroam | `specs/freeroam/rich-presence.feature` | Rich presence state and Discord Rich Presence | The game's status (free roam, racing, drifting) follows what the player is doing; the launcher shows it on Discord | built | built (server presence state); the launcher's Discord publishing is not built | not written |
| 67 | FRM-TMR | freeroam | `specs/freeroam/driving-and-customization-timers.feature` | Driving and customization timers | Time spent driving and customizing is measured locally; nothing is sent outside | built |  | not written |
| 68 | MUS-DIR | freeroam | `specs/freeroam/music.feature` | Free-roam and garage music | Music plays in the garage and in free roam (the Audio sub-level is registered after the participant state machine, in the parent root's object order) and the now-playing toast shows on a song change | built | built (open in the research notes: the music director leaving its lists after a garage exit; the toast has no test) | not written |
| 69 | REP-MATH | rep | `specs/rep/score-maths.feature` | Score maths identical to the game | Scores come out to the same last digit as the official game on any host computer | built |  | not written |
| 70 | REP-ENG | rep | `specs/rep/score-engine.feature` | Driving-score engine | The installed score graphs run per driver: timers, delays, gates, counters and events behave as in the game | built |  | not written |
| 71 | REP-LIVE | rep | `specs/rep/live-rep-banking.feature` | Live REP while driving: popups, banking and saving | REP popups appear while driving, bank into the five categories and are saved once | built |  | not written |
| 72 | REP-LVL | rep | `specs/rep/levels.feature` | REP levels and level-ups | Crossing a threshold raises the REP level, shows the level-up and survives a restart | built |  | not written |
| 73 | REP-UNL | rep | `specs/rep/shop-unlocks.feature` | Shop unlocks by REP level and their notices | Reaching a REP level or category threshold opens its parts, wraps and offers in the shop, announced once in the same session and still there after a restart | built |  | not written |
| 74 | TRF-POP | traffic | `specs/traffic/ambient-traffic.feature` | Ambient traffic population | Traffic appears on roads around the player (300 m inner, 450 m outer region), thins out behind, and follows the game's spawn interval at 100 % | built |  | not written |
| 75 | TRF-GOAL | traffic | `specs/traffic/traffic-goals-and-paths.feature` | Traffic cars on the wire: goals, paths and client driving | Traffic cars follow road splines and speed limits, driven by the game that is nearest | built |  | not written |
| 76 | TRF-ORD | traffic | `specs/traffic/delivery-order-and-removal.feature` | Traffic delivery order and removal | Traffic never pops in before it exists or lingers after removal: creation first, Leave before deletion, at most 15 calls per reliable group | built |  | not written |
| 77 | AI-LIM | traffic | `specs/traffic/amounts-and-car-limit.feature` | Traffic and rival amounts and the client's car limit | Traffic 0-300 % and rivals 0-15 are set in the launcher and applied by the running server without a restart; the game never gets more AI cars than it can hold | built | built (the amounts are host policy, CONSTRUCTED; the limit is OBSERVED) | not written |
| 78 | AI-LIFE | traffic | `specs/traffic/ai-participants.feature` | AI participants in the shared world | AI cars are participants without a player or inventory; traffic and rivals share serials but keep separate lifecycles | built |  | not written |
| 79 | RIV-POP | rivals | `specs/rivals/roaming-rivals.feature` | Roaming rival population | Rival racers roam the map: a chosen count is kept filled near the player (fill in 3,500 m, out 4,500 m), with the installed personas and cars | built |  | not written |
| 80 | RIV-WAND | rivals | `specs/rivals/wandering.feature` | Rival wandering on the road graph | Rivals drive believable routes: road graph, junction choice, the game's own random sequence | built |  | not written |
| 81 | RIV-DEL | rivals | `specs/rivals/hand-over-and-map-dots.feature` | Rival hand-over, damage reports and map dots | The host drives a far rival and hands the car to the game within 790 m, takes it back beyond 800 m; rivals show on the minimap and recover after a crash | built |  | not written |
| 82 | COL-DON | collectibles | `specs/collectibles/donut-spots.feature` | Donut spots | Doing a donut inside a donut spot collects it: HUD, sound and the collected notice in the official order | built |  | not written |
| 83 | COL-CIN | collectibles | `specs/collectibles/vista-and-urbex-spots.feature` | Vista points and urbex spots (cinematic spots) | Stopping at a vista or urbex spot offers a prompt, plays its cinematic and marks it collected | built |  | not written |
| 84 | COL-CAR | collectibles | `specs/collectibles/donor-cars.feature` | Donor cars (free parts) | Finding a donor car and accepting gives one claimable part and its phone message, once | built |  | not written |
| 85 | COL-REC | collectibles | `specs/collectibles/records-and-restore.feature` | Collectible records, counters and restore | Collected spots stay collected after a restart, counters and menu records match, and nothing pays twice | built |  | not written |
| 86 | ACT-SPD | activities | `specs/activities/speed-runs.feature` | Speed runs | Starting a speed run from its start area, crossing its checkpoints inside the target time passes it, once | built |  | not written |
| 87 | ACT-DRF | activities | `specs/activities/drift-corners.feature` | Drift corners | Sliding through a drift corner above its target score passes it; a disqualifying hit or a miss does not | built |  | not written |
| 88 | PRO-FLOW | prologue | `specs/prologue/drive-sequence.feature` | Prologue drive sequence | A new career plays the opening in order: opening scene, drive to the club, the first races with the story opponents, the drive back and the stops between them, each step starting only when the one before has ended | built |  | not written |
| 89 | PRO-MOV | prologue | `specs/prologue/videos-fades-screens.feature` | Prologue videos, fades and screens | The prologue's videos play at the right moments (diner video included), the screen fades to black and back at each stop, and the free-roam HUD shows on the first drive | built |  | not written |
| 90 | PRO-CAR | prologue | `specs/prologue/starter-car-choice.feature` | Starter car choice and prologue garage visits | The player picks one of the three starter cars in the garage, keeps it, and the garage scenes of the prologue (preview cars, composite scene, leaving the garage) behave as in the official game; picking again on a replay never swaps or duplicates the car | built |  | not written |
| 91 | PRO-VOL | prologue | `specs/prologue/map-markers-and-zones.feature` | Map markers and world zones during the prologue | During the prologue the map shows only what the story allows: the Club and Garage markers, the garage entry box and prompt, event start areas switched on per drive and off at loading screens, activities live only while driving | built |  | not written |
| 92 | PRO-SAVE | prologue | `specs/prologue/checkpoints-and-resume.feature` | Prologue checkpoints, completion and resume | Progress through the prologue is saved step by step; quitting mid-prologue resumes at the right step (without a car: from the start; with the starter car: finished), and finishing it hands over to free roam and the first Amy invitation exactly once | built |  | not written |
| 93 | TUT-PRM | prologue | `specs/prologue/tutorial-prompts.feature` | Tutorial prompts | Tutorial pop-ups appear once each when their condition holds (reminder to the club, earning reputation, reminder to the garage, phone tutorials 40 s and 90 s later, nine more 5 s after the intro) and never again once seen | built | built (drag tutorial result on DNF/Restart/abandon untraced) | not written |
| 94 | PHO-BOX | phone | `specs/phone/inbox.feature` | Phone inbox: restore, new message, read | On entering the world the phone holds the messages the account already had with their read marks; a new message is saved first and then shown as a toast and inbox entry; reading a message is remembered. Both inboxes (normal and underground) work this way | built | built (underground preorder message needs the client's licence report; not checked) | not written |
| 95 | PHO-INV | phone | `specs/phone/invitations-and-calls.feature` | Story invitations and calls | Each chapter's invitation arrives when its objective becomes active (after its authored wait), in the right variant: low-REP or normal tier, good-result or bad-result follow-up, one member of a group only; it is sent once and restored after a restart | built |  | not written |
| 96 | PHO-REM | phone | `specs/phone/reminders.feature` | Reminders and out-driving messages | If the player has read an invitation but not gone to the event, a reminder arrives 1,200 to 1,800 s of world time later; messages that need the player to be out driving count only driving time and start over after a garage visit, loading screen or reset | built |  | not written |
| 97 | STY-OBJ | story | `specs/story/objectives-and-timed-steps.feature` | Story objectives, chapters and timed steps | Each story objective becomes active, completes and opens the next one as authored, including the waits between them (5 s, 60 s, 120 s, 840 s of world time), and all of it survives a server restart without repeating a reward | built | built (chapters after the post-Amy batch are not built) | not written |
| 98 | STY-SYN | story | `specs/story/synced-switches.feature` | Story switches the game reads (synced bools) | The on/off story switches the game reads from the server (an invitation was read and its objective is active) are correct when the player enters the world, flip once when the player reads the message, and close when the objective completes | built | built (21 of 129 roles - persisters, inverters, root And - not modelled) | not written |
| 99 | STY-RWD | story | `specs/story/reward-parts.feature` | Story reward parts in the shop and the parts inbox | Completing a story objective that awards a part puts that part in the shop as buyable once, with its unlock message; an older save that lacks the offer is repaired at login once; nothing is granted twice across restarts | built |  | not written |
| 100 | STY-CMP | story | `specs/story/chapter-end-garage-video.feature` | Chapter-end garage video (build01) | When the build01 chapter ends, entering the garage plays the chapter's composite video once, and the garage then behaves normally | built |  | not written |
| 101 | STY-EDIT | story | `specs/story/save-tools.feature` | Story save tools (skip prologue, jump, rewind, repair, new career) | From the launcher the player can skip the prologue, move the story forward or back to a chosen point, or start a fresh career; money, cars and earned rewards are kept, a backup is made first, and a retry changes nothing | built |  | not written |
| 102 | AMY-RACE | story | `specs/story/amy-opening-races.feature` | The two opening Amy races | After the prologue the player leaves the garage, drives the two Amy sprints, and whether each is won or lost the story moves on as authored: the result is recorded, the right follow-up invitation arrives, and the garage return works | built | built (offline; the live run after the E1282 fixes is still to come) | not written |
| 103 | CRW-01 | story | `specs/story/crew-01-chapter-start.feature` | Crew 01 chapter start | After watching or skipping the Style video at the Diner, 840 s of world time later the Crew 01 invitation arrives, and reading it puts the story drift trial (Drift Trial 023, story variant with one opponent) on the map | built |  | not written |
| 104 | FMV-LOC | story | `specs/story/videos-at-map-locations.feature` | Story videos at map locations | A story video location (Diner and others) shows its marker and prompt only while its mission is open; accepting plays the video, which can be watched or skipped; afterwards the mission is complete and the player is back in free roam | built | built (whether an unskipped video also sends VideoSkipped is not traced) | not written |
| 105 | EVT-MAP | events | `specs/events/availability-and-start-areas.feature` | Events on the map and at their start areas | The map and the road show exactly the events the player may start: story variants only while their objective is open and its invitation read, REP-gated events from their level, new/played icons, the start prompt when driving into a start area, and map travel to an event | built |  | not written |
| 106 | EVT-START | events | `specs/events/start-sequence.feature` | Event start: accept, intro, grid, countdown | Accepting an event removes free roam around the start, plays the intro, lines up the cars, runs the countdown and starts the race clock, in the official order and timing for every event type | built |  | not written |
| 107 | EVT-AI | events | `specs/events/opponents.feature` | Event opponents | The right opponents appear on the grid with their cars, race the route at their authored pace, and after the player leaves they drive off for 30.0 s before disappearing | built |  | not written |
| 108 | EVT-FIN | events | `specs/events/finish-results-outro.feature` | Event finish, results screen and outro | Crossing the line fixes the player's place, shows the results screen with the right standings and award, drives the car through the outro, and returns the player to free roam; an outro the game never confirms still ends after 30 s | built |  | not written |
| 109 | EVT-PAY | events | `specs/events/payouts.feature` | Event payouts: cash, REP and awards | Finishing an event pays the authored cash and REP for the finishing place plus the award shown; a repeat pays the same again; a failed trial pays the failed amount; a retried save never pays twice | built |  | not written |
| 110 | EVT-REC | events | `specs/events/records-and-speed-walls.feature` | Event records and speed walls | Each event keeps one record per player: attempts go up by one per finish (a lost story race counts), the best place and best time/score are kept and only replaced by a better one, story and normal variants share the row, and the speed wall shows it | built |  | not written |
| 111 | EVT-RST | events | `specs/events/restart.feature` | Restart during an event | Choosing Restart in a race clears the race and nearby traffic, fades, puts the car back at the start and offers the event again with no payout and no record row; it can be done twice in a row, and the garage prompt still works afterwards | built |  | not written |
| 112 | EVT-QUIT | events | `specs/events/leaving-timeout-crash.feature` | Leaving, timing out or crashing in an event | Quitting an event, running out its DNF timer or leaving free roam mid-race ends it cleanly with no payout and no record; a crash during a race resets the car without losing place, checkpoints or opponents | built |  | not written |
| 113 | EVT-SPR | events | `specs/events/sprint-and-circuit.feature` | Sprint and circuit races | Sprints and circuits count checkpoints and laps, rank the player against the opponents live, and finish at the last checkpoint | built |  | not written |
| 114 | EVT-TT | events | `specs/events/time-trials.feature` | Time trials | A time trial is driven alone against the clock: countdown, timed run, result against the target time, no standings; leaving it early releases it at once | built |  | not written |
| 115 | EVT-DRF | events | `specs/events/drift-trials-and-contests.feature` | Drift trials and drift contests | Drift events score the player's drifting: a trial passes or fails against its target score, a contest ranks everyone by score when its timer ends, and the standings board shows the opponents and the player | built |  | not written |
| 116 | EVT-TOU | events | `specs/events/touge.feature` | Touge | In a touge the first car across the line starts a holding timer; when it runs out everyone is placed by drift score whether or not the player has crossed; 80 s without progress ends the run as not finished | built |  | not written |
| 117 | EVT-NAR | events | `specs/events/story-variants.feature` | Story variants of events | A story event is offered instead of the normal one while its objective is open; finishing it with the required result completes the objective and brings the result message, finishing below it does not, and afterwards the normal event takes its place with the shared record | built |  | not written |
| 118 | PUR-TRG | police | `specs/police/pursuit-start.feature` | How a pursuit starts | A cop that sees the player starts watching; an offence committed while watched (or a refusing cop being rammed) turns it into a pursuit; if every watching cop loses the player for 1.0 s first, nothing happens | built | built (a second pursuit while one lives and a pursuit without a sighting are not built) | not written |
| 119 | PUR-HEAT | police | `specs/police/pursuit-heat.feature` | Heat level | The heat level follows the fine total within the allowed range; the top heat is capped by how many Outlaw chapters are done (maximum 4 before Outlaw 01 is complete, 8 after, in the official Manu run); higher heat allows more chasing cops (1,1,2,2,2,3,3,4,4,4) | built |  | not written |
| 120 | PUR-SUR | police | `specs/police/pursuit-surrender.feature` | Surrendering | Accepting the pull-over ends the pursuit as surrendered: the full fine leaves the bank, the cops stand down and the pursuit is gone 1.2 s later | built | built (a fine above the balance: the client's debt is not built) | not written |
| 121 | LCH-CLI | launcher | `specs/launcher/commands-and-exit-codes.feature` | Commands, JSON output and exit codes | `check`, `setup`, `serve`, `start`, `status`, `stop`, `play`, `api`, `sessions`, `settings`, `profile`, `story`, `recover`, `relay`, `version` behave and report as documented | built |  | not written |
| 122 | LCH-PRE | launcher | `specs/launcher/preflight-and-setup.feature` | Preflight and setup | Before starting, the launcher verifies the supported game build, paths, registration, the server copy, and that no other process (the real EA app on port 3216) is in the way | built |  | not written |
| 123 | LCH-SES | launcher | `specs/launcher/session-supervision.feature` | Session supervision and recovery | Start prepares content and account, starts the server, waits for readiness, starts the game; stop closes the game then the server; a crashed session is recovered; logs and old sessions are bounded | built |  | not written |
| 124 | LCH-RTE | launcher | `specs/launcher/routing-the-game.feature` | Routing the game to the server | The game is pointed at the server through a reversible 13-byte endpoint change (10-byte host, flag, port) and a dated launch marker; everything is undone on stop | built | built (Windows only for the game side) | not written |
| 125 | LCH-API | launcher | `specs/launcher/session-api.feature` | Session API | A desktop front end drives a session over 127.0.0.1 with a token: state, events stream, profile, settings, remote start | built |  | not written |
| 126 | LCH-PRF | launcher | `specs/launcher/profile-story-view-sessions.feature` | Driver profile, story view and session list | The launcher shows the driver's level, cars, images, story progress and past sessions without ever writing the save | built |  | not written |
| 127 | LCH-MAP | launcher | `specs/launcher/live-map.feature` | Live map | The launcher map shows where the player, traffic and rivals are while playing, read-only | built | built (own feature, no official counterpart: CONSTRUCTED scenarios) | not written |
| 128 | LCH-RLY | launcher | `specs/launcher/server-on-another-pc.feature` | Server on another PC (relay) | The game on one PC plays on a server on another: address + token, through a loopback relay because the game's host field holds 10 bytes | built | built (one-PC check passed; the two-PC live check is recorded as deferred) | not written |
| 129 | LCH-BND | launcher | `specs/launcher/single-file-bundle.feature` | Single-file bundle | `Afterhours2015Server.exe` is launcher + server + setup; started directly it runs `start` for the game folder it sits in | built |  | not written |
| 130 | SRV-CLI | server | `specs/server/command-line-and-deployment.feature` | Server command line and deployment | The server starts from one command with a root, listen address and ports; refuses bad or conflicting options; stops on its stop file; serves a LAN address | built |  | not written |
| 131 | SRV-CNT | server | `specs/server/content-from-installation.feature` | Content from the player's own installation | Nothing from the game is shipped: content is built from the installed game, cached, digest-checked and rebuilt when the build changes; an unsupported build is refused | built |  | not written |
| 132 | SRV-REC | server | `specs/server/recording-privacy-and-refusals.feature` | Recording privacy, unsupported requests and refusals | A protocol recording or log never holds login codes, account identifiers, bodies or free text; something the server does not support is refused or logged by route only, and the session goes on | built |  | not written |

## Group 2. Built, with checks that fail today

| # | ID | Area | File | Feature | Scope | Code | Code detail | Spec |
|---|---|---|---|---|---|---|---|---|
| 133 | REP-STY | rep | `specs/rep/style-rep.feature` | Style REP: drift, donut, burnout, airtime | Drifting, donuts and burnouts pay Style REP by the game's rules | built, failing checks | built, failing checks (round 12 result: drift Hooning 26 against 25 on the MRO episode-3 comparison; airtime has no test named for it) | not written |
| 134 | REP-SPD | rep | `specs/rep/speed-and-outlaw-rep.feature` | Speed and Outlaw REP in free roam: speed, drafting, near misses, collisions, road use | High speed, slipstreaming, near misses and hits pay as in the game | built, failing checks | built, failing checks (round 12 result: ObeyingSpeedLimit 21 against 22 on the same comparison) | not written |
| 135 | PUR-OFF | police | `specs/police/pursuit-offences.feature` | Offences the police fine | While watched or chased, the player is fined for speeding, excessive speeding, driving the wrong way, street racing, donuts, burnouts, drifting, near misses, hitting cops and roadblocks, each at its authored moment and repeat interval (a donut or burnout held past its authored time is fined four times for a donut and twice for a burnout, and again every 2 s; a drift on its 61st update and every 60 after) | built, failing checks |  | not written |
| 136 | PUR-FIN | police | `specs/police/pursuit-fines.feature` | Fine amounts and the running total | Every fine adds its authored amount to the pursuit's total, raised when cops are close; the same offence is not charged again within its limit time; no fines are charged during the pull-over prompt or while the cops have lost the player | built, failing checks |  | not written |
| 137 | PUR-ACT | police | `specs/police/pursuit-pull-over-and-activation.feature` | Pull-over prompt and the chase going live | At the start of a low-heat pursuit the player is offered to pull over; after the prompt's time or once the player drives off, the chase goes live; a pursuit that starts above heat 1 is live from the start | built, failing checks |  | not written |
| 138 | PUR-ESC | police | `specs/police/pursuit-sight-escape-cooldown.feature` | Losing the cops: sight, cooldown, re-spot and escape | The cooldown starts once no cop has had the player in view for 4.0 s (not within the first 5.0 s, not within 40 m of a roadblock, not while a chasing cop is within 250 m and any cop still sees the player); a cop spotting the player in cooldown restarts the chase; surviving the cooldown ends the pursuit as escaped | built, failing checks |  | draft |
| 139 | PUR-BST | police | `specs/police/pursuit-bust.feature` | Getting busted | Stopping (5 mph or less) with a stopped cop within 15 m fills the busting meter; one cop busts a stopped player in 4 s, more cops faster; driving off (20 mph or 20 m) drains it at 0.5 per second; a full meter ends the pursuit as busted, the car is held, the busted sequence plays and the fine (at most the bank balance) is taken | built, failing checks | built, failing checks (busting next to a roadblock and a bust inside an event are not built) | not written |
| 140 | PUR-COP | police | `specs/police/pursuit-cops-joining-and-dropping.feature` | Cops joining and dropping out of a chase | A cop that sees the chased player joins the chase (with a fine for the extra cop while below the heat's cop limit); the farthest cops beyond the limit drop out 2.0 s after a join and every 2.0 s after; a cop held by the chase keeps its car beyond 400 m until it is dropped | built, failing checks |  | not written |
| 141 | PUR-RBL | police | `specs/police/roadblocks.feature` | Roadblocks | During a chase roadblocks are set up ahead of the player, 100 to 600 m away, more often at higher heat; each one deployed and each one smashed through is fined once; a roadblock no player is near is removed after 15 s | built, failing checks |  | not written |
| 142 | PUR-OBJ | police | `specs/police/outlaw-objectives.feature` | Outlaw objectives completed by pursuits | Outlaw 01 and 02 advance through pursuits: a pursuit with at least 750 in fines, a chase of at least 120 s that is escaped, an escape with at least 2,500 in fines, and an escape after smashing 2 roadblocks, each only once its invitation is read and its objective active | built, failing checks |  | not written |
| 143 | PUR-EVT | police | `specs/police/pursuit-inside-events.feature` | Pursuits inside an event (Time Trial 020 story run) | The Outlaw time trial has its own police: its own patrol cars and its own heat range, a pursuit for racing starts during the run, and the pursuit lives and ends with the event | built, failing checks |  | not written |

## Group 3. Partly built

| # | ID | Area | File | Feature | Scope | Code | Code detail | Spec |
|---|---|---|---|---|---|---|---|---|
| 144 | LOG-SOC | login | `specs/login/friends-recommendations-news.feature` | Friends, recommendations, news (25/6, 2050/21, 2050/26, 2050/70, 2050/76, 2052/23, 2050/74) | Friend and follow lists, recent/random players, recommendations and community wraps are empty for a local account; the news feed answers "unavailable" | partly built | partly built (explicit empty/unavailable answers only; populated lists refused) | not written |
| 145 | ITM-DSC | items | `specs/items/discounts.feature` | Discounts and derived prices | A discounted item shows and charges the discounted price | partly built | partly built (derived values are encoded; no discount rule or timed discount found in services) — verify when writing the spec | not written |
| 146 | MNU-CHL | menu | `specs/menu/daily-challenges.feature` | Daily challenges (2054/1) | The daily challenge list for the current period is shown | partly built | partly built (reads only: no progress, completion or reward) | not written |
| 147 | GAR-KIT | garage | `specs/garage/body-kits.feature` | Body kits | A body kit is bought as one item with its parts, equipped over the covered slots, and removed by restoring stock | partly built | partly built (nested kits and kits containing liveries unsupported; one kit live-validated) | not written |
| 148 | GAR-LIV | garage | `specs/garage/wraps.feature` | Wraps (liveries) | A saved wrap is stored, listed, re-equipped and shown on the car; wraps granted with a car are kept on sale | partly built | partly built (own wraps only; sharing and community wraps are empty lists, see LOG-SOC) | not written |
| 149 | WLD-FRM | world | `specs/world/frame-and-message-codec.feature` | Frame and message codec | Every message the game and server exchange in the world is read and written in the game's own layout; unknown messages never break the session | partly built | partly built (client messages 23/51/67/70/89, 26/35 and 60/95 are logged, not modelled: inventory s.15) | not written |
| 150 | WLD-LOAD | world | `specs/world/level-loading.feature` | Level and sub-level loading | The world loads: every sub-level is created in the right order with its parent, and play starts only after the game reports the levels loaded | partly built | partly built (sub-level unload request/ack 60/95 only for prologue preview slots) | not written |
| 151 | SES-END | world | `specs/world/leaving-and-reconnecting.feature` | Leaving, disconnecting and coming back | Quitting or losing the connection ends the session cleanly; the next session restores the player where the save says | partly built | partly built (player-connect messages 26/35 logged only; no test names the plain mid-drive disconnect) | not written |
| 152 | WLD-PEER | world | `specs/world/other-players.feature` | Other players in the same world and the minimap location map | Two players on one server see each other's cars and map dots, and one player's actions never change the other's state | partly built | partly built (isolation and the location map are tested; no two-game live check is recorded) | not written |
| 153 | VEH-AUD | vehicle | `specs/vehicle/car-audio-state.feature` | Car audio state | Rival and intro cars carry the official audio state so engines sound right | partly built | partly built (meaning of the individual audio flags is unknown) | not written |
| 154 | EVT-DRG | events | `specs/events/drag-races.feature` | Drag races | A drag race lines both cars up in their lanes, has each do its burnout, counts down and runs to the line; the account's first drag has a 30 s start countdown instead of 20 s, a lost drag pays last place (cash 500, REP 1,500 on Drag Race 001) | partly built | partly built (false start ends as an immediate DNF; leaving the lane before the burnout and the opponent's false start are not built; no official lost or false-start drag exists) | not written |
| 155 | PUR-RES | police | `specs/police/pursuit-results.feature` | Pursuit results: outcome, REP and score rows | A finished pursuit reports how it ended (busted, surrendered, escaped) with its fine total, time and roadblock count; an escape pays its REP 3.5 s after the escape; the result feeds the story objectives | partly built | partly built (result feedback messages not built; score values inferred) | not written |
| 156 | PUR-DSP | police | `specs/police/police-patrol-and-dispatch.feature` | Police cars on patrol and dispatch | Police cars appear at their authored spawn points and patrol routes, patrol until they see something, may tail a racing rival up to 800 m, and disappear when free and farther than 400 m from players | partly built |  | not written |
| 157 | PUR-WIRE | police | `specs/police/pursuit-wire.feature` | The pursuit as the game receives it | Everything the game needs to show a pursuit arrives in the official order and form: the pursuit and its helpers are created together, each change (fine, heat, cooldown, re-spot, outcome) arrives as one update, and everything is removed at the end | partly built, failing checks |  | not written |
| 158 | PUR-INT | police | `specs/police/pursuit-cut-short.feature` | Pursuits cut short | What happens to a running pursuit when the player enters the garage, travels by map, starts or restarts an event, disconnects, or a second player is pursued at the same time | partly built | partly built (containment only; official behaviour untraced) | not written |

## Group 4. Built without a test, or not built

| # | ID | Area | File | Feature | Scope | Code | Code detail | Spec |
|---|---|---|---|---|---|---|---|---|
| 159 | SES-SOLO | world | `specs/world/play-alone.feature` | Play Alone (go solo inside a session) | Choosing "Play Alone" moves the player to a private session | not built |  | not written |
| 160 | PHO-LIC | phone | `specs/phone/licence-messages.feature` | Licence (pre-order/edition) messages | An account whose game reports a licence gets that licence's intro message | built, untested |  | not written |
| 161 | PUR-HUD | police | `specs/police/pursuit-hud-and-map.feature` | Pursuit HUD and map feeds | The live gauges of a pursuit: busting meter, cooldown progress bar, how well the cops see the player, distance to the closest cop, the police loudhailer lines and the pursuit markers on the map | not built |  | not written |

## Group 5. Needs a decision before a spec is planned

| # | ID | Area | File | Feature | Scope | Code | Code detail | Spec |
|---|---|---|---|---|---|---|---|---|
| 162 | LCH-UPD | launcher | `specs/launcher/updater-and-server-picker.feature` | Updater and server picker (desktop launcher) | The desktop launcher offers updates (Ask/Auto/Off) and a server picker | not built | not built here: lives in the separate desktop launcher repository. Decide whether specs/ in the server repo covers it | not written |
| 163 | MNU-KEY | menu | `specs/menu/menu-back-key-guide.feature` | Menu Back key binding guide | Player changes the menu Back key in the game's own files | not a server feature | not a server feature; listed so it is not lost. Decide whether it gets a spec | not written |

## Rows merged from the area lists

The area lists overlapped where two readers met the same feature from two sides. Each
pair below became one row; the first ID is the one kept.

| Kept | Merged in (list: ID) | Why |
|---|---|---|
| ECO-BNK | platform: ECO-BNK, world: FRM-BANK | the balance notice in the world is the same balance; one rule set |
| GAR-SCN | platform: GAR-SCN, world: GAR-JOIN | both describe landing in the garage after loading (control side and world side of one arrival) |
| GAR-RET | world: GAR-RET, platform: GAR-RET | same feature listed twice under the same ID; the garage-zone rule moved to GAR-SPAWN, the exit to GAR-EXIT and GAR-ARR |
| WLD-FILE | world: WLD-FILE, platform: ITM-FIL | the Items channel and the world content use one file transport (same tests in `world-core::files`); what the Items files carry stays in ITM-INV and ITM-OPS |
| VEH-DIST | world: VEH-DIST, platform: SAV-DST | the saved odometer total and the distance measured in the world are one counter |
| MAP-PNT | world: MAP-PNT, platform: MNU-MAP | same feature (seen map markers) listed from the save side and the world side |
| FRM-PRES | world: FRM-PRES, platform: LCH-RPC | the launcher's Discord presence publishes the server's presence state; the unbuilt launcher half becomes `@not-built` scenarios |
| REP-UNL | world: REP-UNL, platform: SHP-UNL | the unlock by REP level and its notice in play are one behaviour |
| AI-LIM | world: AI-LIM, platform: LCH-SET | the launcher setting and the amounts it sets are one behaviour |
| TUT-PRM | story: TUT, platform: MNU-TUT | same feature in the platform and story lists |
| PHO-BOX | story: PHO-BOX, platform: PHN-MSG | same feature in the platform and story lists; the timed chapter messages belong to PHO-INV |
| STY-RWD | story: STY-RWD, platform: SHP-STY | same feature in the platform and story lists |
| STY-EDIT | story: STY-EDIT, platform: SAV-STY | same tools in the platform and story lists; resuming an interrupted intro belongs to PRO-SAVE |
| EVT-REC | story: EVT-REC, platform: MNU-SPW | the speed wall shows the event record; one row for both |
| LCH-MAP | platform: LCH-MAP, world: MAP-FEED | the launcher map and the server's map feed are the two ends of one feature |
| SRV-REC | platform: SRV-REC, world: WLD-DIAG | the same tests (`record_privacy`, `diagnostics`, `observation`, `refusal`) were listed under both |

Renamed so that every tag prefix is unique and fits the checker's tag pattern: TUT became
TUT-PRM; WLD-SES-ENT, WLD-SES-QUE, WLD-SES-END and WLD-SES-SOLO became SES-ENT, SES-QUE,
SES-END and SES-SOLO; PHN-LIC became PHO-LIC. The platform list's areas `platform/...` and
the single `world` area were split into the folders of the Area column.

## Overlaps left as two files, and which file owns what

| Files | Split |
|---|---|
| GM-DEP / SES-END | GM-DEP is the menu (control) connection's side of leaving; SES-END is the world connection's side and the next session |
| NET-CTL / SRV-REC | NET-CTL owns the rule that an unknown menu request never breaks later ones; SRV-REC owns what may be logged or recorded |
| FRM-VOL / PRO-VOL / EVT-MAP | FRM-VOL owns how a volume membership and a crossing report work; PRO-VOL owns which zones are on at each prologue step; EVT-MAP owns which event start areas are on |
| FRM-LAUN / EVT-MAP | FRM-LAUN owns how a start marker is switched on for the game; EVT-MAP owns which events are offered |
| MAP-PNT / EVT-MAP | MAP-PNT owns the new and seen state of a map icon and its saving; EVT-MAP owns which icons exist |
| GAR-DEST / EVT-MAP | GAR-DEST owns map travel and the departure choice; EVT-MAP only says an event can be travelled to |
| GAR-SPAWN / GAR-RET | GAR-SPAWN owns the spawn point, the garage zone and the entrance prompt; GAR-RET starts at the confirmed return |
| VEH-CRASH / EVT-QUIT | VEH-CRASH owns the crash reset; EVT-QUIT owns what a race keeps across it |
| FRM-TMR / STY-OBJ | FRM-TMR owns the driving and customization timers; STY-OBJ owns the story waits that read them |
| STY-OBJ / PUR-OBJ | STY-OBJ owns how any objective opens and completes; PUR-OBJ owns the pursuit conditions of Outlaw 01 and 02 |
| PHO-INV / CRW-01 / AMY-RACE | PHO-INV owns the invitation rules; CRW-01 and AMY-RACE own their chapters' own steps |
| EVT-NAR / AMY-RACE | EVT-NAR owns the rule for any story variant; AMY-RACE owns the two opening races end to end |
| EVT-REC / SAV-RST | EVT-REC owns the record row; SAV-RST owns the statement that everything is unchanged after a restart, proved by the restart story cases |
| ITM-CLM / COL-CAR / STY-RWD | ITM-CLM owns the claim itself; COL-CAR and STY-RWD own what puts a part in the inbox |
| MNU-CHL, LOG-SOC / WLD-CLI | the menu reads are in MNU-CHL and LOG-SOC; the reports the game sends inside the world are in WLD-CLI |
| WLD-LOAD / MUS-DIR | WLD-LOAD owns the loading order; MUS-DIR owns the one ordering rule music depends on and the toast |
| PUR-HEAT / PUR-EVT | PUR-HEAT owns the free-roam heat rules; PUR-EVT owns an event's own heat range and patrol cars |
| LCH-PRF / STY-EDIT | LCH-PRF only reads the save; STY-EDIT is the one launcher feature that writes it |

## Crates and modules against the table

Every crate under `crates/` has at least one row. Modules that none of the three lists
named were looked up by their module summary and belong to these rows:

| Crate | Rows that cover it | Modules the lists did not name, and their row |
|---|---|---|
| bundle | LCH-BND, LCH-MAP |  |
| content | SRV-CNT and most gameplay rows (each reads its own installed data) | `builds`, `cache`, `prepared_cache`, `executable`, `fingerprint`, `scan`, `installed_fixture`: SRV-CNT; `licenses`: LOG-ENT and PHO-LIC; `participant_logic`: GAR-SCN; `rich_presence`: FRM-PRES; `vehicle_parts`, `vehicle_profiles`: VEH-CRE; `world_services`: FRM-ACT |
| fire2 | NET-FIRE |  |
| frostbite | SRV-CNT (no list gave this crate a row of its own; its tests were not counted) | `cas`, `dbobject`, `ebx`, `install`: SRV-CNT; `textdb`, `texture`: LCH-PRF (names and images) |
| heat2 | NET-HEAT | `view`, `schema` have no test |
| launcher, launcher-sys | LCH-CLI, LCH-PRE, LCH-SES, LCH-RTE, LCH-API, LCH-PRF, LCH-MAP, LCH-RLY, AI-LIM, STY-EDIT | `terminal`, `clock`: LCH-CLI |
| lsx, lsx-codec | LSX-SES, LSX-COD |  |
| protocol | the login, session, menu and events rows by route | `association`: NET-CTL; `gamemanager`: GM-GRP to GM-DEP; `metadata`, `util`: LOG-PRE, LOG-UTL; `speedlist`: LOG-CAT; `users`: LOG-USR |
| server | SRV-CLI, SRV-CNT, SRV-REC and the gameplay rows | `matchmaking_session`: GM-MM; `world_post_readiness`: GM-RDY; `identity`: SAV-ACC; `limits`: SRV-CLI |
| server-support | NET-RDR, NET-QOS |  |
| services | the login, session, menu, saves, garage, phone and story rows | `association`: NET-CTL; `user_session`: LOG-USR |
| storage | SAV-STO, SAV-TBL, SAV-MIG, SAV-MNT, SAV-ACC, NET-AUX | `model`: SAV-STO |
| world | the world, vehicle, freeroam, rep, traffic, rivals and police rows | `participant_states`: GAR-SCN; `race_pacing`: EVT-AI; `race_progress`: EVT-SPR |
| world-core | WLD-LINK, WLD-HSK, WLD-APP, WLD-RPC, WLD-FILE, ITM-INV, ITM-OPS, ITM-CLM, GAR-TUN |  |

The check was by module name against the three lists and by reading the summaries of the
unnamed modules; `server::identity` and `server::limits` carry no summary and were placed
by name only.

## Counts

| Area | built | built, failing checks | partly built | partly built, failing checks | built, untested | not built | not a server feature | Rows |
|---|---|---|---|---|---|---|---|---|
| wire | 6 |  |  |  |  |  |  | 6 |
| lsx | 2 |  |  |  |  |  |  | 2 |
| login | 6 |  | 1 |  |  |  |  | 7 |
| session | 4 |  |  |  |  |  |  | 4 |
| saves | 6 |  |  |  |  |  |  | 6 |
| economy | 2 |  |  |  |  |  |  | 2 |
| items | 3 |  | 1 |  |  |  |  | 4 |
| menu | 3 |  | 1 |  |  |  | 1 | 5 |
| garage | 12 |  | 2 |  |  |  |  | 14 |
| world | 11 |  | 4 |  |  | 1 |  | 16 |
| vehicle | 6 |  | 1 |  |  |  |  | 7 |
| freeroam | 7 |  |  |  |  |  |  | 7 |
| rep | 5 | 2 |  |  |  |  |  | 7 |
| traffic | 5 |  |  |  |  |  |  | 5 |
| rivals | 3 |  |  |  |  |  |  | 3 |
| collectibles | 4 |  |  |  |  |  |  | 4 |
| activities | 2 |  |  |  |  |  |  | 2 |
| prologue | 6 |  |  |  |  |  |  | 6 |
| phone | 3 |  |  |  | 1 |  |  | 4 |
| story | 8 |  |  |  |  |  |  | 8 |
| events | 13 |  | 1 |  |  |  |  | 14 |
| police | 3 | 9 | 3 | 1 |  | 1 |  | 17 |
| launcher | 9 |  |  |  |  | 1 |  | 10 |
| server | 3 |  |  |  |  |  |  | 3 |
| **all** | 132 | 11 | 14 | 1 | 1 | 3 | 1 | 163 |

Spec state: 1 draft (`specs/police/pursuit-sight-escape-cooldown.feature`), 162 not written, 0 approved.
