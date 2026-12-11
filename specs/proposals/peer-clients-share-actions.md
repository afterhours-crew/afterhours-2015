# World connections of one server tell each other their players' actions

Proposed for the owner's review (round 37, lane peers). No spec file is changed. It extends the
draft `other-players-activity-in-a-replay.md` (rules 1 to 3, WLD-PEER-EVT / WLD-PEER-LIV) from a
replay's handed actions to real connections, beside the approved `specs/world/other-players.feature`
(WLD-PEER-001, each connection owns its participant location map, which stays as it is).

## Why

The official recordings come from a world with other human players. Rows the recorded player P
received were caused by them (the draft above lists them, OBSERVED mro-easy). This server gives every
control connection its own world host with its own `Players` (READ `crates/server/src/net.rs`
`run_control`: one `world_host` per control connection; `PlayerListener::new` per world), so a second
real client could never cause those rows: only a replay could hand them over as RECORDED INPUT
(`net::WorldIo::recorded_peer_actions`). A question raised on 2026-12-11 was whether the work would be
easier with multiplayer built in, as the real server expects. This is the first piece: the world connections
of one running server share the three actions the server already has rules for.

## Proposed rules

1. Every world connection of one running server sits at one hub while its world host runs. An action
   of that connection's player that the draft's rules 1 to 3 describe reaches every other connection
   seated at that moment, once, in the order it happened; that connection applies the same rules to it
   as to a replay's handed action (its own persona is never passed on to it, a world without the event
   or the garage component sends nothing).
   Built today: the player's accepted garage livery report (the key the server answers to that player,
   `liveryCacheUpdated`). OBSERVED (draft rule 3 evidence): every host call of mro-easy names a decoded
   player's persona; 31 of 33 name another player.
2. When a connection's world host ends (the client left, went idle or was refused), every connection
   still seated receives that player's persona with an empty key. OBSERVED (draft): each of the 11
   empty-key calls of mro-easy names a player who leaves, 9 in the row that deletes that player object.
3. A connection that was not seated when an action happened never receives it later (a newcomer is not
   sent past keys). INFERRED: the official calls come at the action's moment; no official row replays
   earlier keys to a joining player was looked for in this round.
4. A program that embeds the server (the replay harness) seats no connection: its world hears and tells
   nothing through the hub, and a replay's handed actions keep the draft's rule 5.

NOT BUILT: a connection's own event start and end as an action (draft rule 1 for real clients: the
started event's route waypoints, picked from the connection's own event, published as scene and
selectors); hosting another connection's event objects (game mode, AI participants, cars, goals) in
this connection's world; a shared world of player objects. Two connections that log in with the same
persona (one deployment identity) pass nothing to each other by the draft's own-persona rule.

## Proposed scenarios

    # Evidence [OBSERVED]: draft other-players-activity-in-a-replay WLD-PEER-LIV-001 rows.
    @WLD-PEER-HUB-001
    Scenario: A second connection's livery report reaches the first connection
      Given two connections of one server in their worlds with different personas
      When the second player's garage livery editor reports the key "BakedLivery_0X0"
      Then the first connection receives liveryCacheUpdated with the second player's persona and that key
      And the second connection receives only its own answer

    # Evidence [OBSERVED]: draft WLD-PEER-LIV-002 rows (11 empty keys, each a leaving player).
    @WLD-PEER-HUB-002
    Scenario: A connection that ends is named with an empty key to the others
      Given two connections of one server in their worlds with different personas
      When the second connection's world host ends
      Then the first connection receives liveryCacheUpdated with the second player's persona and an empty key

    @WLD-PEER-HUB-003
    Scenario: A replay seats no connection
      Given a replay that embeds the server's world loop
      Then nothing reaches its world through the hub and nothing it does is told to another connection

## Tests (server, round 37)

- `crate::peers::tests::a_seated_players_action_reaches_every_other_seated_connection_once`
- `crate::peers::tests::a_connection_that_ends_is_named_with_an_empty_key_to_those_still_seated`
- `net::players::deployment_tests::a_connections_livery_report_and_its_leave_reach_the_other_connection_through_the_hub`
- `net::players::deployment_tests::garage_livery_cache_update_uses_owned_scene_and_reliable_reply_queue`
  (each accepted report once, the repeat and the refused frame add none)
- `tests/world_endpoint.rs` `world_host_handshakes_syncs_publishes_the_proof_and_closes` (the running
  world host takes what another seated connection published, and that connection is told of the leave
  once)
