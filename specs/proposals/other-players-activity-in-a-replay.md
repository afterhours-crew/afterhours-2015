# What another player's activity makes the host send, and a replay that hands it over

Proposed for the owner's review. No spec file is changed. It asks for new scenarios beside the
approved `specs/world/other-players.feature` (WLD-PEER) and `specs/world/players-and-slots.feature`
(WLD-PLR), and for a recorded input of the replay harness following `recorded-rival-cars-in-a-replay.md`
and `other-racers-pursuits.md`.

## Why

The official recordings come from a world with other human players. Some host rows the recorded
player P received were caused by those players, not by P. The keyed MRO narrative rows
`timetrial-020-nar` and `drifttrial-023-nar` (gating chain step K, kept so by the owner on 2026-12-11)
hold three kinds of them:

1. another participant's event route switched on or off: VolumeWaypoint method 0 / method 1 calls on
   an event scene P never entered;
2. another player's garage livery key: `liveryCacheUpdated` (garage sublevel selector 7 method 1)
   naming another persona;
3. a player who leaves: the same call with that player's persona and an empty key.

This server's world connections do not share a world (`WLD-PEER`: "A shared multi-driver session
remains unverified"; READ `crates/server/src/net/players.rs` `PlayerListener::new`: each connection
has its own `Players`, and a livery report is answered to its own connection only,
`livery_cache_update` pushes to that session's `responses`). So no second connection can make the
server send these rows today, and a replay of one recorded driver cannot either.

## Proposed rules

1. When another participant's event starts, every connected player receives the enable call
   (method 0) of each of that event's route waypoints, on the event's scene, in the event's route
   order; when that event ends, the disable call (method 1) of each, in the same order. The calls
   name the scene only (no requester, no participant).
   TRACED (research vault, Post-Amy takeover map appendix 5, host code in the client image): a
   waypoint emits method 0 when a listener is added while it has none (`0x4700f20`, `0x405b6db`)
   and method 1 when its last listener is removed (`0x4705800`, `0x4015630`, `0x405b402`); the
   release callers (`0x476d724`, `0x476db26`) carry no event key or requester. So a waypoint that
   another event already holds sends nothing more. NOT BUILT: that count across events; the
   built rule sends each handed action's calls whole (in both windows the other event's scene is
   not the scene of P's own event, so no waypoint is shared). What P's client does with the
   calls on its side (arming the volume for its crossing reports) is not traced in this round.
2. The event is the installed event of that scene whose route is exactly those waypoints. A world
   that has no such event, or no such scene, sends nothing for it.
3. When another player's garage livery editor reports a cache key, every other player receives
   `liveryCacheUpdated` with that player's persona and key on its own garage component. When a
   player leaves, every remaining player receives it with that player's persona and an empty key.
   A player is never sent its own persona by this rule (its own report is answered to it as today).
4. A server that is started to be played on reads no recorded peer actions: nothing a client sends
   and no option or file supplies them. Until connections share a world, rules 1 to 3 are reached
   only through rule 5.
5. Only a program that drives the server's world loop itself (the replay harness) can hand it, as
   RECORDED INPUT, other players' actions of a recording: "event of scene S with route waypoints W
   started / ended" and "player with persona X reported key K (empty: left)". The server applies
   rules 1 to 3 to them and counts what it did: actions that became route calls, the calls, actions
   with no installed route, liveries passed on, liveries not passed on. The harness reports the
   count.

## Proposed scenarios

    # Evidence [OBSERVED]: mro-easy (P = participant 377, persona 1010416473853) host rows:
    #   district03_sprintraces m1 x27 at 419.644/419.743 s, district06_sprintraces m0 x27 at
    #   457.544/457.643 s, district06_touge m0 x18 at 465.343/465.443 s (drift window), and
    #   district02_dragraces m0 x3 at 2926.778 s and m1 x3 at 3016.182 s (TT window); every call
    #   names the scene alone; P starts none of these events (P's own starts hold the launcher call
    #   naming P: 363.040, 2835.078, 2900.077, round 33 scope TRACE section 3). Peer drag cycles:
    #   research tools/conformance/peer_event_inputs.py (another human switches to a private
    #   location-map group at the Drag001 start line around the enable; E1291).
    #   TRACED (vault, Post-Amy takeover map appendix 5): client RVA 0x4700f20 emits method 0 when
    #   a listener is added to a waypoint that has none; the call carries no requester.
    @WLD-PEER-EVT-001
    Scenario: Another participant's event switches its route on for every player
      Given two players in one world
      And the second player starts a sprint race whose route has 27 waypoints
      Then the first player receives the 27 waypoint enable calls on that race's scene
      And they come in the race's route order and name no participant

    @WLD-PEER-EVT-002
    Scenario: The route goes off for every player when that event ends
      Given the second player's sprint race has its route switched on
      When that race ends
      Then the first player receives the 27 waypoint disable calls in the same order

    # Evidence [TRACED, OBSERVED]: TRACED - the client entity registers one host method of the
    #   garage livery editor (index 1, handler 0x1441e14c0); the handler reads a 64-bit persona and
    #   a string and returns without effect when the persona is the local player's (cmp at
    #   0x1441e14fd), otherwise it updates its livery cache (0x14436e100) (round 33 scope TRACE
    #   section 1). OBSERVED - all 33 host calls of mro-easy name a decoded player's persona, 31
    #   of another player; 383.944 and 385.343 s name persona 855928882 (player 464) with key
    #   BakedLivery_0X0; the 2 that name P follow P's own report by 93 to 125 ms; each of the 11
    #   empty keys names a player who leaves (9 in the row that deletes that player object, 2 within
    #   200 ms after it; 3054.700 s: player 5288, persona 1006560218264).
    @WLD-PEER-LIV-001
    Scenario: Another player's livery key reaches every other player
      Given two players in one world
      When the second player's garage livery editor reports the key "BakedLivery_0X0"
      Then the first player receives liveryCacheUpdated with the second player's persona and that key

    @WLD-PEER-LIV-002
    Scenario: A player who leaves is named with an empty key
      Given two players in one world
      When the second player leaves the world
      Then the first player receives liveryCacheUpdated with the second player's persona and an empty key

    @WLD-PEER-REC-001
    Scenario: A replay hands over a recording's other players and the server applies the rules
      Given a replay of the recorded player with the recorded peer actions of its window
      When an action's offset from the official mode creation has passed since the replay received its own mode
      Then the server sends that action's calls by rules 1 to 3
      And the replay's report holds each action handed and the server's count

    @WLD-PEER-REC-002
    Scenario: A server that is played on has no recorded peer actions
      Given a server started from its own command line
      Then it sends nothing by rule 5 whatever a client sends

## What is built (round 34, lane peer)

- Server `crates/server/src/peers.rs`: the rules of 1 to 3 as pure functions (`pick_route`,
  `livery`) with tests citing this proposal; `net/players/peers.rs` `apply_peer_actions` applies
  them to this connection and counts; `net::WorldIo::recorded_peer_actions` (default `None`, the live
  socket's answer) and `peer_actions_account`, read once per world pass before the input wait, as
  the recorded rival cars are.
- Not built: rules 1 to 3 between two real connections (connections do not share a world; that is
  the WLD-PEER gap, a larger change). The scenarios WLD-PEER-EVT-* and WLD-PEER-LIV-* describe the
  shared-world behaviour and have no test of two connections yet; their rule functions are tested.
- Research `tools/conformance/recorded_peer_actions.py` writes
  `fixtures/recorded-peer-actions-mro-drift023.json` (5 actions) and `-mro-tt020.json` (3 actions)
  from the official decode's host rows. Refplay `reactive_story::recorded_peers`
  (`--story-recorded-peers <fixture>`, capability `recorded-peer-actions`) hands them over.

## OBSERVED and CONSTRUCTED parts of the input

- OBSERVED (host rows of `ref-mro-3f39bf73-56722cea-20261210T182601Z/world.json`): each action's
  scene, method, selectors in the host's order, persona and key, and its rows' times and frames.
- CONSTRUCTED, labelled in the files and the report: the moment of hand-over, the official offset
  from P's mode creation (drift 362.151 s, TT 2899.198 s) applied to the replay's receipt of its own
  mode of the case's event; and which installed event stands for the official one (the event of that
  scene whose route is exactly those waypoints).
- Not reproduced: the other participants themselves (their players, cars, AI opponents, goals).
  The `scriptedinputgoal` creations of participant 99 and of the AI participants 2051 to 2054
  (465.155 to 476.648 s) need those participants in P's world; this input does not give them.

## RAN (round 34, lane peer, 2026-12-11)

Server `9b3e2190`, research `8e4151c55`, refplay `3ae7890ba722`, the two narrative cases with the
case input `--story-recorded-peers mro-drift023` / `mro-tt020` added to their args (and
`requires_harness` `recorded-peer-actions`); run `cache/scratch/post-prologue/r34/peer/runs/r1`:
both cases pass. The reports' `script.recorded_peers`: drift 5 of 5 actions handed (server: 3
events, 72 route calls, 2 liveries, nothing unknown or refused), TT 3 of 3 (2 events, 6 calls,
1 livery). Keyed rows (the round 33 `before.sh` commands on these decodes, `r34/peer/after`):

- `drifttrial-023-nar`: 21 -> 15 failing classes. Closed: the district03_sprintraces,
  district06_sprintraces and three district06_touge VolumeWaypoint classes, and the garage
  sublevel. None added.
- `timetrial-020-nar`: 16 -> 15. Closed: district02_dragraces VolumeWaypoint. None added. The
  garage sublevel still misses the leaver's empty key: it is handed at 241.134 s, the official
  offset from P's mode creation (155.502 s), 3.9 s after this row's window end (237.251 s, the
  pursuit cooldown end plus 10 s; ours ends 141.651 s after the mode creation, the official one
  154.183 s after it). Which landmark the hand-over of an action after the mode's deletion follows
  is a CONSTRUCTED choice left to the owner; it is not made here.
- `scriptedinputgoal` (drift) still misses 10 tokens: the other participants' goals (participant
  99, AI 2051 to 2054) and the event's own intro-goal order
  (`opponent-intro-goals-follow-their-cars.md`).
