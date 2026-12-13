# Status: DRAFT (not approved)

# Planned feature files

The original plan names 163 feature paths. Each row describes the planned scope. The executable `.feature` files define the rules for the implemented portion. The [release inventory](evidence/server-release-inventory.md) records the disposition of the catalog, including client-owned behavior and areas still in development. Use the [regression review](REGRESSION-BASELINE.md) to review settled behavior by file.

## wire

| ID | File | Feature | What it covers |
|---|---|---|---|
| NET-FIRE | `specs/wire/blaze-framing.feature` | Blaze (Fire2) message framing | Every menu request reaches the server whole and is answered in a well-formed frame |
| NET-HEAT | `specs/wire/heat2-fields.feature` | Heat2 tagged fields | Request and reply bodies are read and written field for field (integers, strings, lists, maps, structs, object ids) |
| NET-CTL | `specs/wire/control-connection.feature` | Control connection rules | The game stays connected at the menu: requests answered in order, the save is committed before the reply, an unknown request never breaks later ones, keep-alive is echoed, errors use the official error frame |
| NET-RDR | `specs/wire/server-discovery.feature` | Server discovery (redirector) | The game asks where the server is and is told our address and port |
| NET-QOS | `specs/wire/latency-service.feature` | Latency (QoS) service | The game measures its connection (TLS GET + UDP echo probes) before it reports its network |
| NET-AUX | `specs/wire/auxiliary-http-records.feature` | Auxiliary HTTP record service | The addresses handed out after login accept and return the game's uploads (wrap records, snapshot images, telemetry/ticker) for the right owner only |

## lsx

| ID | File | Feature | What it covers |
|---|---|---|---|
| LSX-COD | `specs/lsx/launcher-socket-codec.feature` | Launcher socket framing, XML and cipher | The game opens its launcher socket (port 3216) and the encrypted XML exchange is readable both ways |
| LSX-SES | `specs/lsx/launcher-session.feature` | Launcher session answers | The game starts without the EA app: challenge/response, config, connected state, profile, auth code, settings, game info, presence, friends/achievements/block-list queries |

## login

| ID | File | Feature | What it covers |
|---|---|---|---|
| LOG-PRE | `specs/login/pre-login-configuration.feature` | Pre-login configuration (9/7 preAuth, 9/1 fetchClientConfig, 9/2 ping) | The first three exchanges after discovery; the game receives its service configuration and server time |
| LOG-AUTH | `specs/login/login-and-post-login.feature` | Login and post-login settings (1/10 login, 9/8 postAuth, UserAuthenticated/UserAdded/UserUpdated) | The player is signed in as the local driver; name and persona appear; telemetry/ticker addresses are handed out |
| LOG-USR | `specs/login/user-session-updates.feature` | User session updates and lookup (30722/8, 30722/20, 30722/12, 30722/1) | Hardware flags and network/NAT/latency reports are acknowledged then notified; the player's own lookup resolves, an unknown one gets not-found |
| LOG-ENT | `specs/login/entitlements-and-licences.feature` | Entitlements and licence declaration (1/29, 2052/19) | The game learns which editions/DLC the account owns and its licence report is accepted |
| LOG-CAT | `specs/login/startup-catalogs.feature` | Startup catalogs (7/15 key scopes, 2050/75 kill switches, 2050/78 time-limited features, 2055/1 speed-list types) | Feature switches and catalog lists the menu needs before it opens |
| LOG-UTL | `specs/login/client-state-telemetry-text-filter.feature` | Client state, telemetry report, text filter (9/28, 4/171, 9/20) | Menu/multiplayer state flags and telemetry are acknowledged and never forwarded; typed names and plates pass the text filter |
| LOG-SOC | `specs/login/friends-recommendations-news.feature` | Friends, recommendations, news (25/6, 2050/21, 2050/26, 2050/70, 2050/76, 2052/23, 2050/74) | Friend and follow lists, recent/random players, recommendations and community wraps are empty for a local account; the news feed answers "unavailable" |

## session

| ID | File | Feature | What it covers |
|---|---|---|---|
| GM-GRP | `specs/session/startup-group.feature` | Startup group lifecycle (4/1, 4/29, 4/15, 4/3, 4/100, 4/20 G1) | At the menu the game makes its own one-player group; a new one is made after leaving the world |
| GM-MM | `specs/session/matchmaking-and-world-setup.feature` | AllDrive matchmaking and world setup (4/13, 4/12, 4/20 G2) | "Play" finds the local world: acknowledgement, progress status, world roster and host |
| GM-RDY | `specs/session/connection-validation-and-readiness.feature` | Connection validation, readiness and attributes (4/29 self/host mesh, 4/11, 4/30, 4/116, 4/7, 4/80) | The loading screen proceeds only once the world connection has proved itself; then the join completes |
| GM-DEP | `specs/session/leaving-the-world.feature` | Leaving the world (4/22, 4/40, 4/29 disconnected, group renewal) | Quitting to the menu removes the player from the world game and the menu works again |

## saves

| ID | File | Feature | What it covers |
|---|---|---|---|
| SAV-ACC | `specs/saves/local-account.feature` | Local account and identity | A fresh local driver is created once and never overwrites an existing save; an imported account opens as a whole or not at all |
| SAV-STO | `specs/saves/atomic-changes-and-retries.feature` | Save storage: atomic changes and retries | A purchase or reward is saved completely or not at all; a repeated request never pays or charges twice |
| SAV-TBL | `specs/saves/persistent-tables.feature` | Persistent tables | The game's sixteen progress tables (events, activities, collectibles, messages, garage items ...) load with the account's rows |
| SAV-MIG | `specs/saves/save-upgrades-and-limits.feature` | Save upgrades and limits | An older save opens in a newer server (schema v1 to v5) without loss; a save can hold at most 8,192 records |
| SAV-MNT | `specs/saves/save-safety.feature` | Save safety: one writer, backup, reset, read-only view | Only one server or tool writes a save at a time; backups and resets are whole; the launcher reads without ever writing |
| SAV-RST | `specs/saves/restart-keeps-everything.feature` | Resume a saved career | Reload the same car, cash, REP, phone and story progress recorded at the end of the tested career. |

## economy

| ID | File | Feature | What it covers |
|---|---|---|---|
| ECO-BNK | `specs/economy/bank-cash.feature` | Bank cash and the balance shown in the world | The cash balance changes only by purchases, sales, rewards and fines, never goes below zero, and the cash shown in the world follows the saved balance |
| ECO-OPS | `specs/economy/operator-cash-and-rep.feature` | Operator test cash and REP commands | A tester gives a local account cash or REP from the command line while the server is stopped |

## items

| ID | File | Feature | What it covers |
|---|---|---|---|
| ITM-INV | `specs/items/inventory-load.feature` | Inventory load and item records | Opening the garage loads everything the account owns, each item with its definition, owner, state and prices |
| ITM-OPS | `specs/items/item-transactions.feature` | Item transactions and change notices (ops 0x01 award, 0x02 purchase, 0x04 sell, 0x08 update, 0x10 load) | Every shop/garage action is answered with exactly the changed items; an action the server does not know is rejected instead of hanging the menu; awards announce the whole item tree |
| ITM-CLM | `specs/items/parts-inbox-claim.feature` | Parts inbox claim (op 0x20) | A reward part waiting in the inbox is claimed once and becomes an owned part |
| ITM-DSC | `specs/items/discounts.feature` | Discount records in inventory | Inventory loads retain a saved timed discount’s percentage, date fields and eligible items and tags. Automatic checkout discounts remain unverified. |

## menu

| ID | File | Feature | What it covers |
|---|---|---|---|
| MNU-SET | `specs/menu/player-settings.feature` | Player settings (9/10, 9/11, 9/12, 2050/72, 2050/73) | Options chosen in the menus are saved and come back after a restart; a missing key answers record-not-found |
| MNU-AWD | `specs/menu/statistics-and-awards.feature` | Menu statistics and awards (2050/71, 7/4, 7/16 + 7/50) | The profile/stat screens show the account's activities, collectibles, events, times and level |
| MNU-KBK | `specs/menu/snapshots.feature` | Snapshots (2053/2, 2053/8, 2053/9, 2053/17, 2053/22) | Snapshot counters, last week's winner tile, gallery tiles; a post-race screenshot gets a record and is committed once |
| MNU-CHL | `specs/menu/daily-challenges.feature` | Daily challenges (2054/1) | The daily challenge list for the current period is shown |
| MNU-KEY | `specs/menu/menu-back-key-guide.feature` | Client reference for the menu Back key | The local profile override and its reset on a clean game restart are documented in [the menu keybinding guide](../docs/MENU-KEYBINDING.md). |

## garage

| ID | File | Feature | What it covers |
|---|---|---|---|
| GAR-OWN | `specs/garage/buying-selecting-selling-cars.feature` | Buying, selecting and selling cars (five slots) | Buy a car into a free slot for its price, make another car active, sell a secondary car for its sale price |
| GAR-WHS | `specs/garage/warehouse.feature` | Warehouse | Move a car to the warehouse, retrieve it, swap it; 100 stored cars at most |
| GAR-PRT | `specs/garage/buying-parts.feature` | Buying parts | A performance or visual part is bought for its catalog price if it fits the car and the REP requirement is met; a repeat never charges twice |
| GAR-EQP | `specs/garage/equipping-parts.feature` | Equipping, replacing and restoring parts | Fit an owned part, replace it, remove it, restore stock; a part that conflicts with what stays on the car is refused; front and rear are separate |
| GAR-TUN | `specs/garage/tuning-stance-dyno.feature` | Handling tuning, stance and dyno | The 31 handling sliders, six stance controls and dyno figures are saved per car and reach the driven car |
| GAR-APP | `specs/garage/paint-plate-tint-rims.feature` | Paint, plate, tint, rim size | Colours and the plate text are previewed, saved on commit and discarded on cancel or car switch |
| GAR-SCN | `specs/garage/garage-scene.feature` | Garage scene: arriving after loading and the car display | Starting the game lands in the garage with the active car shown, in the official order of notifications; loading ends when the garage is ready; changed slots get new display cars |
| GAR-EXIT | `specs/garage/garage-exit.feature` | Leaving the garage: exit batch and car swap | Choosing Exit Garage removes the garage scene and swaps the garage car for a driveable world car |
| GAR-ARR | `specs/garage/exit-teleport-and-arrive.feature` | Exit teleport and the arrive sequence | The car is placed at the exit spot about 0.65 s after the exit (official 0.7–0.9 s window) and the roll-out plays before control is given |
| GAR-SPAWN | `specs/garage/spawn-points-and-entrance-prompt.feature` | Spawn points, garage zone and the garage entrance prompt | The car spawns at a free point by the garage; the "enter garage" prompt follows the official rule (none on the first exit of a session, shown on later ones) |
| GAR-RET | `specs/garage/return-to-garage.feature` | Returning to the garage from free roam | Return to garage is confirmed, the return-requested presentation comes first, the garage car is staged about 1.4 s later and the player lands back in the garage; three round trips work |
| GAR-DEST | `specs/garage/departure-choice-and-map-travel.feature` | Departure choice and map travel | Choosing where to start from the garage, and travelling to a chosen place from the map |
| GAR-KIT | `specs/garage/body-kits.feature` | Body kits | A body kit is bought as one item with its parts, equipped over the covered slots, and removed by restoring stock |
| GAR-LIV | `specs/garage/wraps.feature` | Wraps (liveries) | A saved wrap is stored, listed, re-equipped and shown on the car; wraps granted with a car are kept on sale |

## world

| ID | File | Feature | What it covers |
|---|---|---|---|
| WLD-LINK | `specs/world/link-cipher.feature` | World link cipher and authentication | The game's UDP connection to the world is accepted only with the right session key; tampered or foreign packets are dropped |
| WLD-HSK | `specs/world/handshake.feature` | World handshake | Joining the world: request, reply, confirm; a repeated request gets the same reply; a wrong key is refused |
| WLD-APP | `specs/world/application-layer.feature` | Application layer: window, fragments, acknowledgements, timing | The connection survives packet loss and stays in step with the game clock (32-frame window, 8,056-bit fragments, timing exchange) |
| WLD-RPC | `specs/world/entity-calls.feature` | Entity calls and logic events | Calls between the game and world objects (RPC envelope, Reached, Fire) arrive in order and exactly once |
| WLD-FILE | `specs/world/file-transfer.feature` | File transfer: world content and the Items channel | The loading screen's content (sub-level list, registrations, level to load) and every inventory or shop transaction travel as file transfers in chunks with receipts and deadlines that survive packet loss and back-pressure |
| SES-ENT | `specs/world/session-entry.feature` | Joining the session and first-player entry | A player enters the world once: after the link is up and the player creation is accepted |
| SES-QUE | `specs/world/send-order-and-pacing.feature` | Send order, pacing and backpressure | Nothing arrives out of order or late when the connection is busy: 50 ms replication, 100 ms clock and movement, bounded queues, held output released in production order |
| WLD-POLL | `specs/world/level-poll.feature` | Level poll | The host asks the level root about every 1.1 s and each game answers; spawn assignments ride this tick |
| WLD-CLI | `specs/world/client-reports.feature` | Client reports: client info, performance profile, challenges, recommendations | The game's own periodic reports (view, performance profile, challenge progress, recommendation sync) are accepted and never stall play |
| WLD-PLR | `specs/world/players-and-slots.feature` | Players and slots | Each connected player gets one player object and slot (runtime index = connection − 1) with its own view |
| WLD-ENT | `specs/world/replicated-objects.feature` | Replicated objects and scene state | World objects appear, update and disappear on the game exactly as the host holds them (ghost creation, updates, deletion, reconnect snapshots) |
| WLD-FRM | `specs/world/frame-and-message-codec.feature` | Frame and message codec | Every message the game and server exchange in the world is read and written in the game's own layout; unknown messages never break the session |
| WLD-LOAD | `specs/world/level-loading.feature` | Level and sub-level loading | The world loads: every sub-level is created in the right order with its parent, and play starts only after the game reports the levels loaded |
| SES-END | `specs/world/leaving-and-reconnecting.feature` | Leaving, disconnecting and coming back | Quitting or losing the connection ends the session cleanly; the next session restores the player where the save says |
| WLD-PEER | `specs/world/other-players.feature` | Isolation of participant location maps | A map belongs to its connection. Each connection can change its own map and cannot replace another driver’s markers. A shared multi-driver session remains unverified. |
| SES-SOLO | `specs/world/play-alone.feature` | Play Alone in the official client | The official Play Alone route selects a private group and SINGLEPLAYER matchmaking. The local server covers private group creation and renewal in [GM-GRP](session/startup-group.feature) and installs a PUBLIC world matchmaking policy. |

## vehicle

| ID | File | Feature | What it covers |
|---|---|---|---|
| VEH-CRE | `specs/vehicle/world-car-creation.feature` | World car ownership and lifetime | World creation requires the driver’s own garage car. Exit and return replace the selected car’s world object through [GAR-EXIT](garage/garage-exit.feature) and [GAR-RET](garage/return-to-garage.feature). |
| VEH-LOOK | `specs/vehicle/car-looks.feature` | Driven-car appearance | Road-car creation sends the saved body, rims and plate finish. The selected wrap carries its owner and data key. Driven-car handling and performance use the saved [tuning and equipment](garage/tuning-stance-dyno.feature). |
| VEH-MOVE | `specs/vehicle/driving-movement.feature` | Driving: movement authority, position and car callbacks | The game drives the car and the host accepts and echoes its motion; movement grants repeat every 100 ms; horn, wheels, glass and drift-exit reports are handled |
| VEH-NOS | `specs/vehicle/nitrous.feature` | Nitrous in free roam | The nitrous tank empties while used and refills at the installed rates; taps are acknowledged |
| VEH-DIST | `specs/vehicle/driving-distance.feature` | Driving distance (odometer) | Distance driven counts from the car's first report, is saved, only grows, and is not double-counted on retries or reconnects |
| VEH-CRASH | `specs/vehicle/crash-and-reset.feature` | Crash, rollover and reset | After a wreck or rollover the crash camera plays and the car is put back on the road |
| VEH-AUD | `specs/vehicle/car-audio-state.feature` | Vehicle audio state | Opening, ordinary player and rival cars receive their respective recorded audio flags. |

## freeroam

| ID | File | Feature | What it covers |
|---|---|---|---|
| FRM-ACT | `specs/freeroam/world-activation.feature` | World activation and presentation | Once in the world the player becomes "alive": HUD and world triggers switch on in the official order (Alive released within 5 s; presentation after memberships or 3 s) |
| FRM-VOL | `specs/freeroam/world-volumes.feature` | World volume memberships and crossing reports | Driving into a start area, activity or spot is noticed; late or foreign reports are dropped |
| FRM-LAUN | `specs/freeroam/launchers.feature` | Launchers (start markers) | Event and activity start markers are switched on for what the player has unlocked |
| MAP-PNT | `specs/freeroam/map-markers.feature` | Map markers: new and seen | Map icons show as new until seen, and stay seen after a restart |
| FRM-PRES | `specs/freeroam/rich-presence.feature` | Rich presence state and Discord Rich Presence | The game's status (free roam, racing, drifting) follows what the player is doing; the launcher shows it on Discord |
| FRM-TMR | `specs/freeroam/driving-and-customization-timers.feature` | Driving and customization timers | The server measures elapsed local driving time for the currently owned car. New garage timer lifetimes start with a fresh customization measurement. |
| MUS-DIR | `specs/freeroam/music.feature` | Garage and free-roam audio scene order | [WLD-LOAD-001](world/level-loading.feature) checks that the server registers the participant state machine before its Audio sibling. The game selects songs, plays them and draws the now-playing toast. |

## rep

| ID | File | Feature | What it covers |
|---|---|---|---|
| REP-MATH | `specs/rep/score-maths.feature` | Score maths identical to the game | Scores come out to the same last digit as the official game on any host computer |
| REP-ENG | `specs/rep/score-engine.feature` | Driving-score engine | The installed score graphs run per driver: timers, delays, gates, counters and events behave as in the game |
| REP-CREW | `specs/rep/matching-speed.feature` | Matching speed with a rival | Driving beside a rival earns the same Crew REP when updates arrive late |
| REP-LIVE | `specs/rep/live-rep-banking.feature` | Live REP while driving: popups, banking and saving | REP popups appear while driving, bank into the five categories and are saved once |
| REP-LVL | `specs/rep/levels.feature` | REP levels and level-ups | Crossing a threshold raises the REP level, shows the level-up and survives a restart |
| REP-UNL | `specs/rep/shop-unlocks.feature` | Shop unlocks by REP level and their notices | Reaching a REP level or category threshold opens its parts, wraps and offers in the shop, announced once in the same session and still there after a restart |
| REP-STY | `specs/rep/style-rep.feature` | Style REP: drift, donut, burnout, airtime | Drifting, donuts and burnouts pay Style REP by the game's rules |
| REP-SPD | `specs/rep/speed-and-outlaw-rep.feature` | Speed and Outlaw REP in free roam: speed, drafting, near misses, collisions, road use | High speed, slipstreaming, near misses and hits pay as in the game |

## traffic

| ID | File | Feature | What it covers |
|---|---|---|---|
| TRF-POP | `specs/traffic/ambient-traffic.feature` | Ambient traffic population | Traffic appears on roads around the player (300 m inner, 450 m outer region), thins out behind, and follows the game's spawn interval at 100 % |
| TRF-GOAL | `specs/traffic/traffic-goals-and-paths.feature` | Traffic road goals and simulation authority | Each created car receives the spline from its road scene. Its controlling connection may report motion until retirement. The supported local world binds traffic to its session. |
| TRF-ORD | `specs/traffic/delivery-order-and-removal.feature` | Traffic delivery order and removal | Traffic never pops in before it exists or lingers after removal: creation first, Leave before deletion, at most 15 calls per reliable group |
| AI-LIM | `specs/traffic/amounts-and-car-limit.feature` | Traffic and rival amounts and the client's car limit | Traffic 0-300 % and rivals 0-15 are set in the launcher and applied by the running server without a restart; the game never gets more AI cars than it can hold |
| AI-LIFE | `specs/traffic/ai-participants.feature` | AI participants in the shared world | AI cars are participants without a player or inventory; traffic and rivals share serials but keep separate lifecycles |

## rivals

| ID | File | Feature | What it covers |
|---|---|---|---|
| RIV-POP | `specs/rivals/roaming-rivals.feature` | Roaming rival population | Rival racers roam the map: a chosen count is kept filled near the player (fill in 3,500 m, out 4,500 m), with the installed personas and cars |
| RIV-WAND | `specs/rivals/wandering.feature` | Rival wandering on the road graph | Rivals drive believable routes: road graph, junction choice, the game's own random sequence |
| RIV-DEL | `specs/rivals/hand-over-and-map-dots.feature` | Rival hand-over and map positions | The server drives distant rivals, delegates a moving car within 790 m and takes it back beyond 800 m. The same rival keeps its map identity across both handovers. |

## collectibles

| ID | File | Feature | What it covers |
|---|---|---|---|
| COL-DON | `specs/collectibles/donut-spots.feature` | Donut spots | Doing a donut inside a donut spot collects it: HUD, sound and the collected notice in the official order |
| COL-CIN | `specs/collectibles/vista-and-urbex-spots.feature` | Vista points and urbex spots (cinematic spots) | Stopping at a vista or urbex spot offers a prompt, plays its cinematic and marks it collected |
| COL-CAR | `specs/collectibles/donor-cars.feature` | Donor cars (free parts) | Finding a donor car and accepting gives one claimable part and its phone message, once |
| COL-REC | `specs/collectibles/records-and-restore.feature` | Collectible records, counters and restore | Collected spots stay collected after a restart, counters and menu records match, and nothing pays twice |

## activities

| ID | File | Feature | What it covers |
|---|---|---|---|
| ACT-SPD | `specs/activities/speed-runs.feature` | Speed runs | Starting a speed run from its start area, crossing its checkpoints inside the target time passes it, once |
| ACT-DRF | `specs/activities/drift-corners.feature` | Drift corners | Sliding through a drift corner above its target score passes it; a disqualifying hit or a miss does not |

## prologue

| ID | File | Feature | What it covers |
|---|---|---|---|
| PRO-FLOW | `specs/prologue/drive-sequence.feature` | Prologue drive sequence | A new career plays the opening in order: opening scene, drive to the club, the first races with the story opponents, the drive back and the stops between them, each step starting only when the one before has ended |
| PRO-MOV | `specs/prologue/videos-fades-screens.feature` | Prologue videos, fades and screens | The prologue's videos play at the right moments (diner video included), the screen fades to black and back at each stop, and the free-roam HUD shows on the first drive |
| PRO-CAR | `specs/prologue/starter-car-choice.feature` | Starter car choice and prologue garage visits | The player picks one of the three starter cars in the garage, keeps it, and the garage scenes of the prologue (preview cars, composite scene, leaving the garage) behave as in the official game; picking again on a replay never swaps or duplicates the car |
| PRO-VOL | `specs/prologue/map-markers-and-zones.feature` | Map markers and world zones during the prologue | During the prologue the map shows only what the story allows: the Club and Garage markers, the garage entry box and prompt, event start areas switched on per drive and off at loading screens, activities live only while driving |
| PRO-SAVE | `specs/prologue/checkpoints-and-resume.feature` | Prologue checkpoints, completion and resume | Progress through the prologue is saved step by step; quitting mid-prologue resumes at the right step (without a car: from the start; with the starter car: finished), and finishing it hands over to free roam and the first Amy invitation exactly once |
| TUT-PRM | `specs/prologue/tutorial-prompts.feature` | Tutorial prompts | Tutorial pop-ups appear once each when their condition holds (reminder to the club, earning reputation, reminder to the garage, phone tutorials 40 s and 90 s later, nine more 5 s after the intro) and never again once seen |

## phone

| ID | File | Feature | What it covers |
|---|---|---|---|
| PHO-BOX | `specs/phone/inbox.feature` | Phone inbox: restore, new message, read | On entering the world the phone holds the messages the account already had with their read marks; a new message is saved first and then shown as a toast and inbox entry; reading a message is remembered. Both inboxes (normal and underground) work this way |
| PHO-INV | `specs/phone/invitations-and-calls.feature` | Story invitations and calls | Each chapter's invitation arrives when its objective becomes active (after its authored wait), in the right variant: low-REP or normal tier, good-result or bad-result follow-up, one member of a group only; it is sent once and restored after a restart |
| PHO-REM | `specs/phone/reminders.feature` | Reminders and out-driving messages | If the player has read an invitation but not gone to the event, a reminder arrives 1,200 to 1,800 s of world time later; messages that need the player to be out driving count only driving time and start over after a garage visit, loading screen or reset |
| PHO-LIC | `specs/phone/licence-messages.feature` | Licence (pre-order/edition) messages | An account whose game reports a licence gets that licence's intro message |

## story

| ID | File | Feature | What it covers |
|---|---|---|---|
| STY-OBJ | `specs/story/objectives-and-timed-steps.feature` | Story objectives, chapters and timed steps | Each story objective becomes active, completes and opens the next one as authored, including the waits between them (5 s, 60 s, 120 s, 840 s of world time), and all of it survives a server restart without repeating a reward |
| STY-SYN | `specs/story/synced-switches.feature` | Story switches the game reads (synced bools) | The on/off story switches the game reads from the server (an invitation was read and its objective is active) are correct when the player enters the world, flip once when the player reads the message, and close when the objective completes |
| STY-RWD | `specs/story/reward-parts.feature` | Story reward parts in the shop and the parts inbox | Completing a story objective that awards a part puts that part in the shop as buyable once, with its unlock message; an older save that lacks the offer is repaired at login once; nothing is granted twice across restarts |
| STY-CMP | `specs/story/chapter-end-garage-video.feature` | Chapter-end garage video (build01) | When the build01 chapter ends, entering the garage plays the chapter's composite video once, and the garage then behaves normally |
| STY-GVD | `specs/story/garage-videos-of-both-chapters.feature` | Both chapters' garage videos (DRAFT) | One server keeps the Build 01 and Build 02 chapter-end garage videos; each garage entry plays the chapter enabled at that entry until its completion, and the driver's game reporting the video's end stops it (the 300 s fallback only without that report) |
| STY-EDIT | `specs/story/save-tools.feature` | Story save tools | Skip Prologue selects a starter. An explicit full-career Restart backs up the old career and clears cars, cash and story progress. |
| AMY-RACE | `specs/story/amy-opening-races.feature` | The two opening Amy races | After the prologue the player leaves the garage, drives the two Amy sprints, and whether each is won or lost the story moves on as authored: the result is recorded, the right follow-up invitation arrives, and the garage return works |
| CRW-01 | `specs/story/crew-01-chapter-start.feature` | Crew 01 chapter start | Completing the Style Diner mission starts an 840 s delay before the Crew drift-trial objective activates. With the alternate invitation gate closed, the ordinary invitation follows five seconds later. Reading it opens story Drift Trial 023 with one opponent. |
| STY-B02 | `specs/story/build-02-already-powerful-car.feature` | Build 02 start with an already-powerful car | Two minutes after the Build 01 garage video, a car with at least 350 horsepower completes Amy's power objectives at once; ten seconds later her already-powerful invitation to the first Build 02 race arrives. Below 350 the chapter waits (the lower-power path is not built). |
| STY-B03 | `specs/story/build-03-gymkhana.feature` | Build 03 opening with the story gymkhana | Two minutes after the Build 02 garage video Amy invites the driver to the story gymkhana; only its first place completes her objective, and ten seconds later her invitation to the next two races arrives. |
| STY-B3M | `specs/story/build-03-race-markers.feature` | Build 03 race switches after invitation 309 | Reading Amy's invitation to Sprint 037 and Touge 010 turns on the Build 03 switch and both race switches; each race's win turns off only its own switch, in either order; completing the combined objective turns off the Build 03 switch. The same rule covers the nine installed pairs of race switches. |
| STY-B3D | `specs/story/build-03-dual-race.feature` | Build 03 combined Sprint 037 / Touge 010 objective and garage movie | After invitation 309 each narrative race saves its own leg; the combined objective completes one second after both are saved, in either order, and the ordinary and Prestige races count for neither; two minutes later Amy's garage invitation 200 leads to Build 03's garage movie, and ten seconds after it Amy's first Build 04 invitation (681) arrives. |
| FMV-LOC | `specs/story/videos-at-map-locations.feature` | Story videos at map locations | A story video location (Diner and others) shows its marker and prompt only while its mission is open; accepting plays the video, which can be watched or skipped; afterwards the mission is complete and the player is back in free roam |

## events

| ID | File | Feature | What it covers |
|---|---|---|---|
| EVT-MAP | `specs/events/availability-and-start-areas.feature` | Events on the map and at their start areas | The map and the road show exactly the events the player may start: story variants only while their objective is open and its invitation read, REP-gated events from their level, new/played icons, the start prompt when driving into a start area, and map travel to an event |
| EVT-START | `specs/events/start-sequence.feature` | Event start: accept, intro, grid, countdown | Accepting an event removes free roam around the start, plays the intro, lines up the cars, runs the countdown and starts the race clock, in the official order and timing for every event type |
| EVT-AI | `specs/events/opponents.feature` | Event opponents | The right opponents appear on the grid with their cars, race the route at their authored pace, and remain under post-race control for 30 seconds after departure. The roaming director may keep eligible cars in the world |
| EVT-FIN | `specs/events/finish-results-outro.feature` | Event finish, results screen and outro | Crossing the line fixes the player's place, shows the results screen with the right standings and award, drives the car through the outro, and returns the player to free roam; an outro the game never confirms still ends after 30 s |
| EVT-PAY | `specs/events/payouts.feature` | Event payouts: cash, REP and awards | Finishing an event pays the authored cash and REP for the finishing place plus the award shown; a repeat pays the same again; a failed trial pays the failed amount; a retried save never pays twice |
| EVT-REC | `specs/events/records-and-speed-walls.feature` | Event records and speed walls | Each event keeps one record per player: attempts go up by one per finish (a lost story race counts), the best place and best time/score are kept and only replaced by a better one, story and normal variants share the row, and the speed wall shows it |
| EVT-RST | `specs/events/restart.feature` | Restart during an event | Choosing Restart in a race clears the race and nearby traffic, fades, puts the car back at the start and offers the event again with no payout and no record row; it can be done twice in a row, and the garage prompt still works afterwards |
| EVT-QUIT | `specs/events/leaving-timeout-crash.feature` | Leaving, timing out or crashing in an event | Quitting an event, running out its DNF timer or leaving free roam mid-race ends it cleanly with no payout and no record; a crash during a race resets the car without losing place, checkpoints or opponents |
| EVT-SPR | `specs/events/sprint-and-circuit.feature` | Sprint and circuit races | Sprints and circuits count checkpoints and laps, rank the player against the opponents live, and finish at the last checkpoint |
| EVT-TT | `specs/events/time-trials.feature` | Time trials | A time trial is driven alone against the clock: countdown, timed run, result against the target time, no standings; leaving it early releases it at once |
| EVT-DRF | `specs/events/drift-trials-and-contests.feature` | Drift trials and drift contests | Drift events score the player's drifting: a trial passes or fails against its target score, a contest ranks everyone by score when its timer ends, and the standings board shows the opponents and the player |
| EVT-TAK | `specs/events/time-attack.feature` | Time attacks | A time attack (Amy's Build 02 story race and its ordinary version) is lapped until its 180 s timer runs out; then everyone still racing is placed by best completed lap and the results and awards are presented in that frame |
| EVT-GYM | `specs/events/gymkhana.feature` | Gymkhanas | A gymkhana (Amy's Build 03 story event and its ordinary version) is driven for score to its last checkpoint; each keeps its own record, both file under the ordinary event's speed wall |
| EVT-TOU | `specs/events/touge.feature` | Touge | In a touge the first car across the line starts a holding timer; when it runs out everyone is placed by drift score whether or not the player has crossed; 80 s without progress ends the run as not finished |
| EVT-NAR | `specs/events/story-variants.feature` | Story variants of events | A story event is offered instead of the normal one while its objective is open; finishing it with the required result completes the objective and brings the result message, finishing below it does not, and afterwards the normal event takes its place with the shared record |
| EVT-DRG | `specs/events/drag-races.feature` | Drag races | A drag race lines both cars up in their lanes, has each do its burnout, counts down and runs to the line; the account's first drag has a 30 s start countdown instead of 20 s, a lost drag pays last place (cash 500, REP 1,500 on Drag Race 001) |

## police

| ID | File | Feature | What it covers |
|---|---|---|---|
| PUR-TRG | `specs/police/pursuit-start.feature` | How a pursuit starts | A cop that sees the player starts watching; an offence committed while watched (or a refusing cop being rammed) turns it into a pursuit; if every watching cop loses the player for 1.0 s first, nothing happens |
| PUR-TRG-SIR | `specs/police/police-siren-warnings.feature` | Siren warnings | When a watching officer warns a driver before a pursuit. |
| PUR-TRG / PUR-OFF | `specs/police/watching-for-a-driving-offence.feature` | When police can act on a driving offence | Which officers can start watching a driver and how a missing lane affects a speeding check. |
| PUR-HEAT | `specs/police/pursuit-heat.feature` | Heat level | Starting and active heat, the allowed range, its relationship to fines and the number of chasing cops. |
| PUR-HEAT | `specs/police/heat-after-outlaw-chapters.feature` | Police heat after Outlaw chapters | The heat available to a driver in free roam as the Outlaw story progresses. |
| PUR-SUR | `specs/police/pursuit-surrender.feature` | Surrendering | When the player can accept a pull-over, what the client receives and how the bank balance changes in the recorded surrenders. |
| PUR-OFF | `specs/police/pursuit-offences.feature` | Offences the police fine | While watched or chased, the player is fined for speeding, excessive speeding, driving the wrong way, street racing, donuts, burnouts, drifting, near misses, hitting cops and roadblocks, each at its authored moment and repeat interval (a donut or burnout held past its authored time is fined four times for a donut and twice for a burnout, and again every 2 s; a drift on its 61st update and every 60 after) |
| PUR-FIN | `specs/police/pursuit-fines.feature` | Fine amounts and the running total | How the host selects a fine amount, applies the limiter and updates the total during a pursuit. |
| PUR-FIN | `specs/police/fines-between-pursuits.feature` | Fines between pursuits | How releasing a driver at the end of one chase affects the next offence. |
| PUR-FIN | `specs/police/fine-limits.feature` | When police can charge an offence | How police time repeat racing fines, the first collision fine and the penalty for ignoring a pull-over request. |
| PUR-FIN-OPEN | `specs/police/opening-fine-total.feature` | The fine total when police announce a pursuit | When the driver sees the charge for ignoring the police. |
| PUR-ACT | `specs/police/pursuit-pull-over-and-activation.feature` | Pull-over prompt and the chase going live | The pull-over prompt and the conditions for a waiting or newly created pursuit to go live. |
| PUR-ACT | `specs/police/pull-over-time-limits.feature` | Time to pull over | How long police wait for a moving or stopped driver to surrender before the chase starts. |
| PUR-ESC | `specs/police/pursuit-sight-escape-cooldown.feature` | Losing the cops: sight, cooldown, re-spot and escape | The cooldown starts once no cop has had the player in view for 4.0 s (not within the first 5.0 s, not within 40 m of a roadblock, not while a chasing cop is within 250 m and any cop still sees the player); a cop spotting the player in cooldown restarts the chase; surviving the cooldown ends the pursuit as escaped |
| PUR-COOL | `specs/police/losing-and-regaining-sight.feature` | Losing and regaining sight | What happens to a pull-over request and to driving fines when the police lose or regain sight of the driver. |
| PUR-BST | `specs/police/pursuit-bust.feature` | Getting busted | Stopping (5 mph or less) with a stopped cop within 15 m fills the busting meter; one cop busts a stopped player in 4 s, more cops faster; driving off (20 mph or 20 m) drains it at 0.5 per second; a full meter ends the pursuit as busted, the car is held, the busted sequence plays and the fine (at most the bank balance) is taken |
| PUR-BST | `specs/police/resisting-arrest.feature` | Resisting arrest | When a driver breaks free from successive arrest attempts. |
| PUR-BST, PUR-WIRE | `specs/police/closing-a-pursuit.feature` | Closing a pursuit | When the last participant leaves and the driver can close the pursuit. |
| PUR-CAR | `specs/police/police-car-searchlights.feature` | Police car searchlights | How each equipped police car switches its own searchlight on and off. |
| PUR-CAR-MODEL | `specs/police/dispatched-police-cars.feature` | Cars assigned to police officers | Districts assign each officer a police model and keep parking spots empty when no car is assigned. |
| PUR-BST | `specs/police/driver-control-after-an-arrest.feature` | Driver control after an arrest | How an arrest takes control of a driver’s car during a race. |
| PUR-BST | `specs/police/patrol-after-an-arrest.feature` | Returning to patrol after an arrest | When the arresting officer releases the handbrake and resumes patrol. |
| PUR-COP | `specs/police/pursuit-cops-joining-and-dropping.feature` | Cops joining and dropping out of a chase | How new cops join or leave a chase, how the heat limit affects those decisions and when a cop keeps its vehicle. |
| PUR-COP | `specs/police/extra-police-cars.feature` | Extra police cars in a pursuit | When distant police cars stop chasing a driver. |
| PUR-RBL | `specs/police/roadblocks.feature` | Roadblocks | How a roadblock is chosen, deployed, crossed, hit and removed. A hit roadblock can clear early if nobody is within 100 m; with a nearby player it clears after the 15 s deadline. |
| PUR-RBL | `specs/police/roadblock-pursuit-lifecycle.feature` | Roadblocks during a pursuit | When police deploy and clear roadblocks, how cooldown affects a pursuit, and which roads stay clear for races. |
| PUR-OBJ | `specs/police/outlaw-objectives.feature` | Outlaw objectives completed by pursuits | Invitation and objective gates, chase time, fine-total and roadblock requirements in Outlaw 01 and 02. |
| PUR-OBJ-RBL | `specs/police/outlaw-roadblock-objective.feature` | Escape after smashing two roadblocks | How roadblock smashes and an escape or arrest affect the driver’s Outlaw 02 objective. |
| PUR-OBJ-SOLO | `specs/police/solo-outlaw-chapter.feature` | Finishing Outlaw 01 alone | Complete all three pursuit objectives, meet at the Diner, and unlock Outlaw 02. |
| PUR-OBJ-MSG | `specs/police/outlaw-pursuit-messages.feature` | Outlaw messages after a pursuit | Escape and retry messages for the racer’s active Outlaw objective. |
| PUR-EVT | `specs/police/pursuit-inside-events.feature` | Pursuits inside an event (Time Trial 020 story run) | Patrol sightings and heat ranges during the Outlaw time trial, including a pursuit that continues after the event. |
| PUR-RES | `specs/police/pursuit-results.feature` | Pursuit results: outcome, REP and score rows | Outcome and story thresholds, the count of roadblocks smashed and the REP awarded for an escape. |
| PUR-DSP | `specs/police/police-patrol-and-dispatch.feature` | Police cars on patrol and dispatch | How the host selects police spawn points, dispatches cops, assigns patrol goals and retires vehicles. |
| PUR-WIRE | `specs/police/pursuit-wire.feature` | The pursuit as the game receives it | How state changes, list membership, timers and removal reach the client, including transitions split across several updates. |
| PUR-CHOICE | `specs/police/voluntary-travel-and-restart.feature` | Map travel and road-race Restart | Eligibility while the pursuit holds the driver and after release. |
| PUR-INT | `specs/police/pursuit-cut-short.feature` | Pursuits cut short | Evidence for overlapping pursuits and late calls after deletion; garage travel, event restarts and disconnects remain open. |
| PUR-HUD-DST, PUR-HUD-FAR | `specs/police/distance-to-pursuing-police.feature` | Distance to pursuing police | The nearest officer and the number of police outside the siren radius. |
| PUR-HUD-MTR | `specs/police/arrest-meter.feature` | The arrest meter | What the racer sees as police close in, lose their grip or make the arrest. |
| PUR-HUD-LHE-004/005 | `specs/police/arrest-announcements.feature` | Police loudhailer during an arrest | Which pursuing officer warns the racer during an arrest and announces the bust. |
| PUR-HUD-CDP | `specs/police/cooldown-progress.feature` | The cooldown bar | How the bar fills while the racer stays hidden and clears when the chase resumes or ends. |
| PUR-HUD | `specs/police/pursuit-hud-and-map.feature` | Pursuit HUD and map feeds | The initial pursuit gauges, police loudhailer lines and pursuit markers on the map |
| PUR-HUD-MAP | `specs/police/police-on-the-minimap.feature` | Police on the minimap | Which pursuing police the location service's police map lists, under which group, and when its updates go. |

## launcher

| ID | File | Feature | What it covers |
|---|---|---|---|
| LCH-CLI | `specs/launcher/commands-and-exit-codes.feature` | Commands, JSON output and exit codes | `check`, `setup`, `serve`, `start`, `status`, `stop`, `play`, `api`, `sessions`, `settings`, `profile`, `story`, `recover`, `relay`, `version` behave and report as documented |
| LCH-PRE | `specs/launcher/preflight-and-setup.feature` | Preflight and setup | Before starting, the launcher verifies the supported game build, paths, registration, the server copy, and that no other process (the real EA app on port 3216) is in the way |
| LCH-SES | `specs/launcher/session-supervision.feature` | Session supervision and recovery | Start prepares content and account, starts the server, waits for readiness, starts the game; stop closes the game then the server; a crashed session is recovered; logs and old sessions are bounded |
| LCH-RTE | `specs/launcher/routing-the-game.feature` | Routing the game to the server | The game is pointed at the server through a reversible 13-byte endpoint change (10-byte host, flag, port) and a dated launch marker; everything is undone on stop |
| LCH-API | `specs/launcher/session-api.feature` | Session API | A desktop front end drives a session over 127.0.0.1 with a token: state, events stream, profile, settings, remote start |
| LCH-PRF | `specs/launcher/profile-story-view-sessions.feature` | Driver profile, story view and session list | The launcher shows the driver's level, cars, images, story progress and past sessions without ever writing the save |
| LCH-MAP | `specs/launcher/live-map.feature` | Live map | The launcher map shows where the player, traffic and rivals are while playing, read-only |
| LCH-RLY | `specs/launcher/server-on-another-pc.feature` | Server on another PC (relay) | The game on one PC plays on a server on another: address + token, through a loopback relay because the game's host field holds 10 bytes |
| LCH-BND | `specs/launcher/single-file-bundle.feature` | Single-file bundle | The release bundle (Afterhours.exe in v0.3.0–v0.5.0, now Afterhours2015Server.exe) contains launcher, server and setup and starts from the game folder. |
| LCH-UPD | `specs/launcher/updater-and-server-picker.feature` | Updater and server picker (desktop launcher) | The desktop launcher offers updates (Ask/Auto/Off) and a server picker |

## server

| ID | File | Feature | What it covers |
|---|---|---|---|
| SRV-CLI | `specs/server/command-line-and-deployment.feature` | Server command line and deployment | The server starts from one command with a root, listen address and ports; refuses bad or conflicting options; stops on its stop file; serves a LAN address |
| SRV-CNT | `specs/server/content-from-installation.feature` | Content from the player's own installation | Nothing from the game is shipped: content is built from the installed game, cached, digest-checked and rebuilt when the build changes; an unsupported build is refused |
| SRV-REC | `specs/server/recording-privacy-and-refusals.feature` | Recording privacy, unsupported requests and refusals | A protocol recording or log never holds login codes, account identifiers, bodies or free text; something the server does not support is refused or logged by route only, and the session goes on |
