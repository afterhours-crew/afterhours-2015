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

No recording we hold shows a host declining a destination, in the rows that were opened.
Which destination requests had their following rows opened (READ, the round 21 trace
listings in scratch, read again for the fixup of 2026-12-09):

- the host's steps to the return to free roam: spike-easy 562.486, 611.659 and 784.750, and
  mro-easy 655.619 (chosen in the garage);
- the client's rows only: e1285 3844.562 (confirmation, teleport accepted, render report;
  section 3) and spike-easy 355.724 (chosen in the garage; the departure call);
- the client's confirmation only (the Alive entity 2 message within 0.08 s of the request):
  spike-easy 1065.954, 1452.160, 1882.085 and 2069.515, the seven in-world requests of
  manu-easy (184.546 to 1217.313), the ten in-world requests of mro-easy and the nine of
  outlaw-medium-long. Their host rows were not opened;
- nothing after the request row: the requests chosen in the garage manu-easy 84.912 row 4156,
  mro-easy 76.259 row 3639 and outlaw-medium-long 94.830 row 4358, and e1285 3172.460,
  3736.020 and 4165.961.

So "followed by a travel" is OBSERVED for the first four requests and INFERRED for the
others. The rule below is CONSTRUCTED either way and belongs on the list for the live run:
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
      Given the driver is in the garage and has chosen no destination from the list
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

    # Evidence [CONSTRUCTED]: as MAP-DEST-UNSERVED-001. RAN before the change: a destination of
    #   the list chosen during the crash cinematic refused the frame.
    @MAP-DEST-UNSERVED-005
    Scenario: A destination chosen while the driver's state takes no map choice changes nothing
      Given the driver is in a state other than the garage screen, a garage departure, free roam or a travel under way
      When the client chooses a map destination from the server's list
      Then the server accepts the frame and selects no destination
      And the driver's state is unchanged

Tests: `crates/server/src/net/players/destinations/tests.rs`
(`unserved_destination_in_free_roam_keeps_the_frame_and_the_racer`,
`unserved_destination_withdraws_an_unconfirmed_street_choice`,
`unserved_destination_in_the_garage_keeps_the_frame_and_selects_nothing`,
`impossible_destination_requests_are_still_refused`,
`served_destination_in_a_state_without_map_choice_keeps_the_frame`).

Still refused, as before and pinned by existing tests: a second, different destination chosen
after the garage departure was requested, and a request for a participant the session has in
no state.

One existing expectation was restated with this rule, in
`framed_selection_uses_current_selector_and_rolls_back_on_later_foreign_input`: the request
for the neighbouring selector was expected to refuse the frame
(`assert!(!send(&mut listener, &[wrong], 4))`). That selector is a published component of
the scene, so it is an unserved destination under `MAP-DEST-UNSERVED-003`: the frame is now
accepted, no refusal is counted, and the earlier choice is kept as before. The other
assertions of that test are unchanged.

A decision was made on 2026-12-09 for this restatement (round 21, decision d2): the restated
assertion (an unserved published destination is consumed and logged, the frame is not
refused) is allowed, provided no APPROVED scenario states that such a choice refuses the
frame. Checked on 2026-12-09 (READ): of the 143 APPROVED feature files under `specs/`, 21
name a destination, a departure or a refusal (`destination`, `departure`, `refus`,
`GAR-DEST`). Their matching scenarios were read. The only one about a map destination is
`GAR-DEST-001` (`specs/garage/departure-choice-and-map-travel.feature`, read whole), which
states the travel to Roadrunning and no refusal. The refusals the others state are of other
requests: a road car asked for too early or by another connection (`VEH-CRE-001`), another
connection's participant map (`WLD-PEER-001`), another group's clear after a departure
(`GM-DEP-002`), a removal with live dependants (`WLD-ENT-001`), a traffic update that does
not fit (`TRF-ORD-001`), and cash, save, licence, link and command-line requests. No APPROVED
scenario states that choosing an unserved or unknown destination refuses the frame or ends
the session.

Not settled, for a decision: an unserved choice in the garage after a served one. The server
keeps the earlier garage choice and the departure goes to it (RAN by the round 21 review
through `PlayerListener::frame`: both frames kept, unserved 1, the earlier selection still
held), where free roam withdraws the earlier choice (`MAP-DEST-UNSERVED-002`).
`MAP-DEST-UNSERVED-003` therefore states its precondition: no destination chosen earlier.
Withdrawing the garage choice as well would change an expectation that existed before this
lane: the last assertion of the restated test, that the earlier choice is still selected
after the unserved request (`position(participant) == Some(point(123.))`), would become
`None`. RAN in the fixup of 2026-12-09, not committed: with the garage choice withdrawn in
the garage screen, a new test of the withdrawal passes (it fails without it) and that
existing assertion fails (`left: None`, `destinations/tests.rs:183`). The decision above
covers the kept frame, not that value, so the code was left as it is and the withdrawal
waits for a decision.

## 2. Story places are map destinations

Reason: the official drivers reach every story video by map travel to its place, in free roam
or as the garage departure choice. The server's destination list held event starts only.

What is established:

- OBSERVED - the destination request names the NarrativeLocations sublevel and the RPC
  selector after the place's map-marker selector: spike-easy 562.486 row 27553 selector 7
  (SpeedFMV01); mro-easy 655.619 row 33387 selector 11 (chosen in the garage; StyleFMV02) and
  1821.291 row 94051 selector 15 (Crew02FMV); manu-easy 84.912 row 4156 (chosen in the garage)
  and 365.912 row 18149, outlaw-medium-long 566.332 row 29757, selector 19 (the Diner). The
  markers are selectors 10, 14 and 18 (mro-easy 436.744 row 21832, 1818.758 row 93917;
  outlaw-medium-long 564.895 row 29676; taken from the round 21 trace review, these three
  rows were not opened again).
- READ - the installation: each of the six narrative location instances holds exactly one
  `TeleportLocationEntityData`, at the serializer after its marker notification, linking one
  upright `LocatorEntityData` (`crates/content/src/narrative.rs`, checked by
  `installed_narrative_missions_resolve_to_their_official_locations_and_wire`). Serializer 8 is
  the place of `speed_01_cin_noncomp`, 12 of `style_02_cin_noncomp`, 16 of
  `crew_02_cin_noncomp`, 20 of `style_01_cin_noncomp` and `outlaw_01_cin_noncomp`; serializers
  3 and 24 belong to the two instances whose intro is `narrativeintrosequence`. NarrativeLocations
  publishes a selector on every serializer after the first, so serializer n is selector n - 1.
- OBSERVED and READ together - the official host's teleport to the Speed place (spike-easy
  565.329 row 27698, ParticipantStateMachine selector 76 method 2, references [state machine,
  participant, the same car]) starts with x `c4cb776d`, y `42f7778d`, z `4516....`: the
  position of that installed locator, (-1627.732, 123.7335, 2404.9692). The first 80 argument
  bits are all the decode in hand prints; the rotation and speed bits were not compared.
- RAN - the 165 argument bits of that teleport against the 205 of an event-start teleport
  (spike-easy 611.659, 784.750) are one layout: position 96 bits, rotation 1 + 3 x (2 or 25)
  bits, speed 32 bits, padded to a whole byte after the 51-bit route. A rotation about the
  vertical axis has two zero components (158 bits, padded 165); a tilted start grid has none
  (204, padded 205). The server's encoder writes the installed Speed locator as 165 argument
  bits whose first 80 equal the official row's, and a tilted pose as 205
  (`crates/world/src/teleport.rs`,
  `a_story_place_teleport_has_the_official_size_and_leading_bits`).
- OBSERVED - the host steps of a story-place travel and of an event-start travel are the same
  steps in the same order (spike-easy 562.486 to 573.929 against 611.659 and 784.750): input
  lock, loading screen and voice suppression created and the free-roam logic deleted; the
  teleport of the same car; the client's acceptance and render report; fade in; free-roam
  logic created again. No game mode is created.
- RAN - our server's travel on the wire against those three official travels: the story case
  `amy-won-map-travel-roadrunning` (research `tools/conformance/story-cases.json`; travel to
  the Roadrunning start, replay world 70.700 to 80.400) decoded with the same decoder and
  listed with the same script as the official rows. Client: destination request, Alive entity
  2 and the departure call (selector 96), teleport accepted (76 method 3), render report (80
  method 0), fade-in answer. Host, in this order in ours and in all three official travels:
  voice suppression, input lock and loading screen created; state machine 1 (method 1), 84 (0,
  1), 76 (0), 76 method 2 with the teleport (205 argument bits in ours and at 611.659 and
  784.750; 165 at 562.486), 76 (1) after the client's acceptance, 82 (0, 1), 77 (0); after
  the render report the fade-in is created, 77 (1), 78 (0); the driver-details and
  free-drive logic are created in the row of 78 (1); then 1 (0) (spike-easy 575.128 row
  28209, 624.238 row 30802, 796.230 row 40001). The step that is not the same in all three
  is the creation of the Alive logic, the third difference below. Three differences:
  1. the official client sends the departure call before the Alive event in one datagram and
     the replay client sends them in the other order;
  2. our host creates `gameplay/driverdetails/freeroamstatslogic` 50 ms after the three
     presentation entities (replay row 3048, an entity id allocated before them), which no
     official travel shows. Its cause was not determined; it is in the travel to an event
     start that `GAR-DEST-001` already replays, not in this change;
  3. `gameplay/alivestateplb` is created one row after 78 (1) in both official travels to an
     event start (78 method 1 at 623.026 row 30735, the Alive logic at 623.126 row 30741; 78
     method 1 at 795.030 row 39934, the Alive logic at 795.130 row 39940), and in the row of
     78 (1) in the official travel to the story place (573.929 row 28144) and in ours (the
     round 21 review's run of the same case, replay world 80.250 row 3504). Our travel to an
     event start therefore follows the story-place row, not the two event-start rows. Found by
     the round 21 review; the rows were opened again for this fixup. Not caused by this
     change and not corrected here.
- OBSERVED - chosen in the garage (mro-easy 655.619 row 33387; departure call 655.719 row
  33392): the host deletes the garage logic and creates the lock, loading screen and voice
  suppression at 655.849 row 33398; the client accepts the teleport at 661.161 and reports
  the render at 666.283; fade in 666.547; free-roam logic 667.656; the place's video trigger
  follows at 671.049.

    # Evidence [OBSERVED, READ]: as listed above.
    @MAP-DEST-PLACE-001
    Scenario Outline: Travelling to a story place from free roam brings the driver's car to the place
      Given the driver is in free roam with their car
      When the client chooses the map destination of <place> and confirms the travel
      Then the server teleports the same car to the place's installed teleport locator, standing
      And the host steps are those of a travel to an event start, in the same order
      And no game mode is created

      Examples:
        | place                                  |
        | the Speed video place (the pool hall)  |
        | the Style 02 video place (the warehouse) |
        | the Crew 02 video place (RiskyDevil)   |
        | the Diner                              |

    # Evidence [OBSERVED]: mro-easy 655.619 to 667.656; manu-easy 84.912 row 4156.
    @MAP-DEST-PLACE-002
    Scenario: Choosing a story place as the garage departure leaves the garage at the place
      Given the driver is in the garage
      When the client chooses the map destination of a story place and requests the departure
      Then the car of the departure is placed at the place's installed teleport locator
      And the driver arrives in free roam there

    # Evidence [OBSERVED]: mro-easy, after the arrival of 667.656: the host sends the place
    #   memberships (NarrativeLocations selectors 3, 8, 12, 16, 20, 24 method 0, 669.046 to
    #   669.149 rows 34094 and 34100), the client reports the place's volume entered (selector 12
    #   method 2, 669.193 row 34103), the trigger's prompt rows [4, 6] follow (670.348 row 34162),
    #   the client accepts (event 1793430, 670.960 row 34194) and the style sequence is created
    #   (671.049 row 34199). spike-easy: prompt 576.729 after the arrival of 573.929; the
    #   576.729 row is taken from the round 21 trace report and was not opened (the listing
    #   read here holds no row of that time).
    @MAP-DEST-PLACE-003
    Scenario: Arriving at a story place by map travel offers its enabled video
      Given a story video is enabled at a place
      When the driver arrives at that place by map travel and the game reports the car inside the place's volume
      Then the server offers the video prompt as it does for an arrival by road

Tests: `crates/content/src/narrative/tests.rs` (the installed list, selectors and positions);
`crates/server/src/net/players/destinations/tests.rs`
(`story_place_is_travelled_to_from_free_roam`,
`story_place_chosen_in_the_garage_is_the_departure_position`,
`a_story_place_of_the_attached_narrative_is_chosen_through_the_session`: the choice in a
client frame of a session whose progression carries the narrative content);
`crates/server/src/net/players/events/tests/restart.rs`
(`free_roam_travel_to_a_story_place_follows_the_official_host_steps`: the state-machine calls
of the travel in the official order, with the teleport of the same car to the Speed locator).

What these tests do and do not prove (RAN by the round 21 review with every non-test change
of the lane reverted to its base): `free_roam_travel_to_a_story_place_follows_the_official_host_steps`
and `a_story_place_teleport_has_the_official_size_and_leading_bits`
(`crates/world/src/teleport.rs`) pass on the base code. They pin behaviour that existed at
the base, the host steps of a map travel given to the event layer and the teleport encoder,
for the pose of a story place; they are not tests of the new feature.
`impossible_destination_requests_are_still_refused` (section 1) likewise pins refusals that
existed before: it passed under each mutation of the lane's change the review made. No test
drives a story place from the
destination request to the teleport in one session. The chain is proven in three pieces:
the choice in a client frame to the kept street choice
(`a_story_place_of_the_attached_narrative_is_chosen_through_the_session`), the kept choice
with its confirmation and STARTUP request to the travel input
(`story_place_is_travelled_to_from_free_roam`), and the travel input to the host steps (the
host-step test). A one-session test was not added in the fixup, because no existing fixture
carries the whole chain: the destination tests give the client's confirmation to
`State::ready` as a constructed set and read the travel input from a copy of the state (no
fixture of theirs produces the confirmation message of the garage logic or runs the event
layer), and the event harness takes travel inputs directly (`Harness::run`), without client
frames. The tests of a travel to an event start that existed at the base are split at the
same two points; that travel is driven end to end only by the story replay.

`MAP-DEST-PLACE-003` has no
test: no replay drives a story-place travel yet (the harness chooses two event starts only).
The story case `amy-won-map-travel-roadrunning` replays a travel to an event start from the
batch's own save.

Not established, for the live run: whether the map offers a place whose marker is off (the
server serves all six at any time); a row-for-row comparison of our host steps with the
official story-place travels, which needs a harness step that chooses a story place.

## 3. The spawn-points scene's teleport locations

OBSERVED - e1285 3844.562 row 198006: a destination request naming SpawnPoints selector 2,
confirmed like every in-world travel (Alive entity 2 at 3844.620, departure call in the same
datagram, teleport accepted 3848.619, render 3853.786). After it the client reports the
SpawnPoints selector 0 volume entered at 3847.096 and left at 3859.720.

READ - the installed spawn-points scene (serializers noop, rpc, rpc_bool, rpc, rpc, rpc, rpc)
holds two `TeleportLocationEntityData`, each linking one locator: serializer 3, which carries
selector 2, at (855.3909, 102.064064, -544.4624), and serializer 4 at (965.21, 101.98035,
-548.5083). INFERRED - serializer 3 is the garage's own spawn point on the map: selector 0 of
that scene is the garage-entry box (`crates/world/src/participants.rs`), which the client
entered 2.5 s after choosing it. The host's teleport row of that travel was not opened.

    # Evidence [OBSERVED, READ, INFERRED]: as above.
    @MAP-DEST-SPAWN-001
    Scenario: Travelling to the garage's spawn point on the map brings the driver's car there
      Given the driver is in free roam with their car
      When the client chooses the spawn-points destination and confirms the travel
      Then the server teleports the same car to that location's installed locator
      And the driver returns to free roam there

Tests: `crates/content/src/narrative/tests.rs` (the two installed locations);
`story_place_is_travelled_to_from_free_roam` (they join the list after the story places).

## 4. Jump to Garage (not built; open)

OBSERVED - the official garage entry from the map is one client message with no destination
request and no state-machine call before it: "Reached" on the driver's
`gameplay/alivestateplb`, entity 3, event 10474570 (spike-easy 2223.020 row 108999; mro-easy
3219.051 row 167389; outlaw-medium-long 2790.905 row 156652; e1285 1463.053 row 74162,
2347.158 row 121273, 3879.922 row 199681, 4513.893 row 228762, whose surroundings were not
opened). The host answers in one row 0.13 s later (mro-easy 3219.183 row 167398) by creating
the garage car, the input lock, the loading screen, voice suppression, the garage stats logic
and `gameplay/waitingforgaragesequence`, and deleting the free-roam logic; the client answers
the waiting sequence at 3228.722 and the customization screen follows at 3228.880.

READ - the server begins a return only from the client's return request in the garage zone
(`crates/world/src/participants.rs`, `return_route`) and uses the entity-3 signal only to
confirm a return already pending (`crates/server/src/net/players/returning.rs`,
`PendingReturn::confirm`). With none pending the message is not consumed as a return; the
earlier player check saw the menu close to free roam (E971). The frame is not refused.

RAN - what our server sends for the return from the garage zone, from the story case
`amy-won-map-travel-roadrunning` (replay world 94.300 to 118.700, same decoder and script):
the client's return request (state machine selector 100) at 94.300 and its entity-3 signal at
94.550; the host creates `gameplay/tests/garageentrysequence` at 95.150 and the garage car at
95.800; after the client has answered the entry sequence (102.150) the host creates, in one
row at 102.250, the input lock, the loading screen, voice suppression and
`gameplay/stats/garagestatslogic`, and at 102.400 `gameplay/waitingforgaragesequence`; the
client answers the waiting sequence at 118.300. The official Jump to Garage row (mro-easy
3219.183 row 167398) creates exactly the second group together with the garage car, and no
entry sequence. So the official answer to Jump to Garage is the second half of the zone
return, begun by the entity-3 signal alone; the host's state-machine calls of the two were
not compared (official: selectors 61, 63, 65, 73, 67, 68, 70, 60, then 94 and 89, mro-easy
3220.281 to 3220.381).

Proposed rule, to be built with a replay step that sends the message from free roam:

    # Evidence [OBSERVED]: as above; the waiting sequence is in the installed sequence catalog.
    @GAR-JUMP-001
    Scenario: Jump to Garage from the map enters the garage without driving to it
      Given the driver is in free roam with their car, outside the garage zone
      When the client reports the garage return signal with no return pending
      Then the server begins the garage entry with the waiting sequence
      And the driver reaches the customization screen with the active garage car
