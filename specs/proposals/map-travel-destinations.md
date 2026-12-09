# Map destinations: the ones the server does not serve, and story places

Proposed for the owner's approval as additions to
`specs/garage/departure-choice-and-map-travel.feature` after `GAR-DEST-001`. That file is
APPROVED and unchanged. `GAR-DEST-001` stays as written for the Roadrunning start.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## 1. A destination the server does not serve

Reason: the client names a map destination by one component of the destination's sublevel
(OBSERVED spike-easy 562.486 row 27553: references [Gameplay, participant,
NarrativeLocations], 15 argument bits = a 9-bit RPC selector and 6 zero bits; the same form
names an event start, 611.659 row 30140). The server answered a destination outside its list
by refusing the frame (READ before the change: `crates/server/src/net/players/destinations.rs`
`UnknownObject`, `crates/server/src/net/players.rs` `refuse_rpc`). A refused frame is not
acknowledged, the client resends the reliable call in every later frame and each is refused
in turn (READ `crates/server/src/net/players/refusal.rs:5-9`, E838). RAN before the change:
the three scenarios below fail at the first frame (`send` false, one refusal counted), in
the garage and in free roam.

No recording we hold shows a host declining a destination: every destination request of
spike-easy (8), e1285 (4), manu-easy, mro-easy and outlaw-medium-long is followed by a
travel. The rule below is therefore CONSTRUCTED and belongs on the list for the live run:
what the client shows after it confirmed a travel that does not happen is not known.

    # Evidence [CONSTRUCTED]: no official sample of a declined destination. READ - a refused
    #   frame stalls the connection (refusal.rs:5-9, E838).
    @MAP-DEST-UNSERVED-001
    Scenario: Choosing an installed destination the server does not serve in free roam changes nothing
      Given the driver is in free roam with their car
      When the client chooses a map destination that is a component of a loaded sublevel but is not in the server's destination list
      Then the server accepts the frame
      And the driver stays in free roam where they are
      When the client then confirms the travel
      Then the server does not teleport the car
      And a destination from the list chosen afterwards is travelled to as usual

    # Evidence [CONSTRUCTED]: as MAP-DEST-UNSERVED-001. The last thing the driver chose is the
    #   unserved destination, so an earlier choice must not be travelled to instead.
    @MAP-DEST-UNSERVED-002
    Scenario: An unserved choice withdraws an earlier choice that was not yet confirmed
      Given the driver is in free roam and chose a destination from the list without confirming it
      When the client chooses a destination the server does not serve and confirms the travel
      Then the server does not teleport the car

    # Evidence [CONSTRUCTED]: as MAP-DEST-UNSERVED-001. OBSERVED - in the garage the choice and the
    #   departure request come together (spike-easy 355.724 row 17361, departure call 67 ms later).
    @MAP-DEST-UNSERVED-003
    Scenario: Choosing an unserved destination in the garage leaves through the ordinary exit
      Given the driver is in the garage
      When the client chooses a map destination the server does not serve
      Then the server accepts the frame and selects no destination
      And the departure that follows uses the garage's ordinary exit

    # Evidence [CONSTRUCTED]: a client can only name a published component of a sublevel the
    #   host created for it. A request that names anything else is not a client's map choice.
    @MAP-DEST-UNSERVED-004
    Scenario Outline: A destination request no client map can make is refused
      Given the driver is in free roam with their car
      When a destination request names <what>
      Then the server refuses the frame

      Examples:
        | what                                                   |
        | a selector that no component of the sublevel publishes |
        | an object that is not a sublevel                       |
        | another account's participant                          |

Tests: `crates/server/src/net/players/destinations/tests.rs`
(`unserved_destination_in_free_roam_keeps_the_frame_and_the_racer`,
`unserved_destination_withdraws_an_unconfirmed_street_choice`,
`unserved_destination_in_the_garage_keeps_the_frame_and_selects_nothing`,
`impossible_destination_requests_are_still_refused`).

One existing expectation was restated with this rule, in
`framed_selection_uses_current_selector_and_rolls_back_on_later_foreign_input`: the request
for the neighbouring selector was expected to refuse the frame
(`assert!(!send(&mut listener, &[wrong], 4))`). That selector is a published component of
the scene, so it is an unserved destination under `MAP-DEST-UNSERVED-003`: the frame is now
accepted, no refusal is counted, and the earlier choice is kept as before. The other
assertions of that test are unchanged.
