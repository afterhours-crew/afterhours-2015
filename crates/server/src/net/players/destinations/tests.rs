// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;
use nfs_world::{
    bits::BitWriter,
    participants::{Bindings, Outcome},
};
use std::sync::Arc;

fn point(x: f32) -> Destination {
    Destination {
        position: [x, 2., 3.],
        basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    }
}
fn request(
    scene: u16,
    selector: u16,
    method: u32,
    references: &[u16],
    arguments: &[bool],
) -> BitWriter {
    let mut payload = BitWriter::new();
    payload.put(selector.into(), 9).put(method.into(), 32);
    for &bit in arguments {
        payload.put_bool(bit);
    }
    payload.align();
    let mut body = BitWriter::new();
    body.put(0, 32)
        .put(0, 32)
        .put((references.len() + 1) as u64, 8)
        .put(scene.into(), 13);
    for &id in references {
        body.put(id.into(), 13);
    }
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}
fn fixture() -> (PlayerListener, u16, Definitions) {
    let (mut listener, participant, _) = super::super::prologue::tests::setup();
    listener.prologue = None;
    let records = listener.players.objects().snapshot();
    let item_key = listener.vehicles.as_ref().unwrap().layout.item_scene_key;
    let bindings = Bindings::from_records(&records, item_key, 909)
        .unwrap()
        .unwrap();
    let mut lifecycle = Lifecycle::default();
    lifecycle.bind(&records, item_key, 909).unwrap();
    lifecycle.begin(participant).unwrap();
    lifecycle.set_garage([None; 5]).unwrap();
    lifecycle
        .receive(
            request(
                bindings.inventory.scene,
                bindings.inventory.selector,
                3,
                &[participant],
                &[false; 7],
            )
            .span(),
            |_| true,
        )
        .unwrap();
    lifecycle.take_garage_bindings();
    lifecycle.finish_persistent(|_| true);
    assert!(lifecycle.begin_progression(participant));
    assert!(!lifecycle.enter_garage_loading(participant).is_empty());
    assert!(matches!(
        lifecycle.enter_customization(participant),
        Outcome::Advanced(_)
    ));
    listener.participants = lifecycle;
    let definitions = Definitions {
        manager: Some(Site {
            scene_key: 909,
            serializer: 4,
        }),
        locations: BTreeMap::from([(
            Site {
                scene_key: 909,
                serializer: 8,
            },
            vec![point(123.), point(456.)],
        )]),
    };
    let event = crate::event_logic::tests::content();
    let availability =
        crate::event_logic::availability::teleport_fixture(&event, definitions.clone());
    listener.events = Some(Arc::new(
        crate::event_logic::catalog::Catalog::new_gated(vec![event], availability).unwrap(),
    ));
    (listener, participant, definitions)
}
fn selection(
    listener: &PlayerListener,
    defs: &Definitions,
    participant: u16,
    selector_offset: u16,
) -> BitWriter {
    let world = listener.players.objects();
    let manager = defs.manager.unwrap();
    let (manager, method) = world
        .scene_endpoint(manager.scene_key, manager.serializer)
        .unwrap();
    let site = *defs.locations.keys().next().unwrap();
    let (scene, selector) = world
        .scene_endpoint(site.scene_key, site.serializer)
        .unwrap();
    assert_ne!(
        usize::from(selector),
        site.serializer,
        "fixture must distinguish selector from serializer"
    );
    let arguments = (0..9)
        .rev()
        .map(|i| ((selector + selector_offset) >> i) & 1 != 0)
        .chain([false; 6])
        .collect::<Vec<_>>();
    request(manager, method, 0, &[participant, scene], &arguments)
}
fn send(listener: &mut PlayerListener, inputs: &[BitWriter], sequence: u8) -> bool {
    let wire = frame::Builder::new()
        .messages(
            None,
            vec![frame::Group {
                channel: 0,
                sequence: Some(sequence),
                messages: inputs
                    .iter()
                    .map(|input| frame::Message::Opaque {
                        index: 47,
                        body: input.span(),
                    })
                    .collect(),
            }],
        )
        .build()
        .unwrap();
    listener.frame(Queued {
        advertised: None,
        frame: 0,
        data: wire.span(),
    })
}
#[test]
fn framed_selection_uses_current_selector_and_rolls_back_on_later_foreign_input() {
    let (mut listener, participant, defs) = fixture();
    let valid = selection(&listener, &defs, participant, 0);
    let foreign = selection(&listener, &defs, 8000, 0);
    assert!(!send(&mut listener, &[valid, foreign], 1));
    assert!(listener.selected_destinations.selected.is_empty());
    assert!(listener.selected_destinations.cursors.is_empty());
    let valid = selection(&listener, &defs, participant, 0);
    assert!(send(&mut listener, &[valid], 2));
    assert_eq!(
        listener.selected_destinations.position(participant),
        Some(point(123.))
    );
    assert_eq!(listener.unsupported_rpcs, 0);
    let repeat = selection(&listener, &defs, participant, 0);
    assert!(send(&mut listener, &[repeat], 3));
    assert_eq!(
        listener.selected_destinations.position(participant),
        Some(point(123.))
    );
    // Restated on 2026-12-09 (#409, map travel): the neighbouring selector is
    // a published RPC of the scene, an installed destination this server does
    // not serve. It was `assert!(!send(..))`, a refused frame, which stalls a
    // live connection (E838). The frame is now kept and the earlier choice
    // stays, as it did.
    // A decision was made for this restatement on 2026-12-09 (round 21, d2):
    // allowed, provided no APPROVED scenario states that such a choice
    // refuses the frame. None does; the check is recorded in
    // specs/proposals/map-travel-destinations.md, section 1.
    let wrong = selection(&listener, &defs, participant, 1);
    let refused = listener.refused;
    assert!(send(&mut listener, &[wrong], 4));
    assert_eq!(listener.refused, refused);
    assert_eq!(listener.selected_destinations.unserved, 1);
    assert_eq!(
        listener.selected_destinations.position(participant),
        Some(point(123.))
    );
}
#[test]
fn owned_selection_rejects_foreign_account_and_wrong_phase_without_mutation() {
    let (listener, participant, defs) = fixture();
    let input = selection(&listener, &defs, participant, 0);
    let mut state = State::default();
    assert!(
        state
            .receive(
                Some(&defs),
                &[],
                &listener.players,
                &listener.participants,
                listener.persona + 1,
                0,
                input.span()
            )
            .is_err()
    );
    assert!(
        state
            .receive(
                Some(&defs),
                &[],
                &listener.players,
                &Lifecycle::default(),
                listener.persona,
                0,
                input.span()
            )
            .is_err()
    );
    assert!(state.selected.is_empty() && state.cursors.is_empty());
}
#[test]
fn selection_is_per_participant_repeat_safe_and_cleared_after_departure() {
    let site = Site {
        scene_key: 123,
        serializer: 8,
    };
    let points = [point(1.), point(2.)];
    let mut state = State::default();
    state
        .select(20, site, Some(Stage::Customization), &points)
        .unwrap();
    state
        .select(20, site, Some(Stage::ExitingGarage), &points)
        .unwrap();
    state
        .select(21, site, Some(Stage::Customization), &points)
        .unwrap();
    assert_eq!(state.position(20), Some(point(1.)));
    assert_eq!(state.position(21), Some(point(2.)));
    assert_eq!(state.position(22), None);
    assert!(
        state
            .select(
                20,
                Site {
                    serializer: 9,
                    ..site
                },
                Some(Stage::ExitingGarage),
                &points
            )
            .is_err()
    );
    state.retain(&Lifecycle::default());
    assert_eq!(state.position(20), None);
    assert_eq!(state.position(21), None);
}

fn arrive_at_selected_destination() -> (PlayerListener, u16, Definitions) {
    use nfs_world::replication::sublevel;
    let (mut listener, participant, defs) = fixture();
    let input = selection(&listener, &defs, participant, 0);
    assert!(send(&mut listener, &[input], 1));
    let mut kinds = vec![sublevel::Kind::Rpc; 10];
    kinds[0] = sublevel::Kind::Noop;
    let scenes =
        sublevel::Content::new(vec![(910, sublevel::Profile::new(false, &kinds).unwrap())])
            .unwrap();
    let creation = sublevel::passive::creation(
        3000,
        910,
        nfs_protocol::world::rpc::Serial::new(1).unwrap(),
        &scenes,
    )
    .unwrap();
    listener
        .players
        .create_scenes(&[3000], vec![creation], &scenes)
        .unwrap();
    listener
        .participants
        .bind_exit(&listener.players.objects().snapshot(), 909, 910)
        .unwrap();
    let exit = listener.participants.exit_bindings().unwrap();
    for (endpoint, method, stage) in [
        (exit.exit_request, 0, Stage::ExitingGarage),
        (exit.state_77, 3, Stage::EnteringWorld),
        (exit.ready_request, 0, Stage::Arriving),
    ] {
        let input = request(
            endpoint.scene,
            endpoint.selector,
            method,
            &[participant],
            &[false; 7],
        );
        assert!(
            !listener
                .selected_destinations
                .request_street(
                    input.span(),
                    &listener.players,
                    &listener.participants,
                    listener.persona,
                )
                .unwrap(),
            "the garage must retain its own departure, render and arrival requests"
        );
        assert!(matches!(
            listener
                .participants
                .receive(input.span(), |id| id == participant)
                .unwrap(),
            Outcome::Advanced(_)
        ));
        assert_eq!(listener.participants.stage(participant), Some(stage));
        listener
            .selected_destinations
            .retain(&listener.participants);
        assert_eq!(
            listener.selected_destinations.position(participant),
            Some(point(123.))
        );
    }
    assert!(matches!(
        listener.participants.arrived(participant),
        Outcome::Advanced(_)
    ));
    assert_eq!(
        listener.participants.stage(participant),
        Some(Stage::FreeRoam)
    );
    listener
        .selected_destinations
        .retain(&listener.participants);
    assert_eq!(listener.selected_destinations.position(participant), None);
    (listener, participant, defs)
}

#[test]
fn selected_destination_survives_loading_and_arrival_then_clears_in_free_roam() {
    arrive_at_selected_destination();
}

#[test]
fn map_travel_requires_the_selected_site_both_owner_inputs_and_a_ready_car() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    listener.world_cars.insert(812, (p, true));
    let choice = selection(&listener, &defs, p, 0);
    assert!(send(&mut listener, &[choice], 2));
    let mut state = listener.selected_destinations.clone();
    let (scene, selector) = listener.players.objects().scene_endpoint(909, 97).unwrap();
    let transition = request(scene, selector, 0, &[p], &[false; 7]);
    let cars = BTreeMap::from([(812, (p, true)), (813, (p + 1, true))]);
    let confirmed = BTreeSet::from([p]);
    assert!(state.ready(&confirmed, &cars, |_| true).is_empty());
    let foreign = request(scene, selector, 0, &[p + 1], &[false; 7]);
    assert!(
        state
            .request_street(
                foreign.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .is_err()
    );
    let malformed = request(scene, selector, 0, &[p], &[true; 7]);
    assert!(
        state
            .request_street(
                malformed.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .is_err()
    );
    assert!(
        state
            .request_street(
                transition.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .unwrap()
    );
    let mut stale = state.clone();
    assert!(stale.ready(&confirmed, &cars, |_| false).is_empty());
    assert!(stale.street.is_empty());
    for changed in [
        BTreeMap::from([(812, (p, false))]),
        BTreeMap::from([(819, (p, true))]),
        BTreeMap::from([(812, (p, true)), (819, (p, true))]),
    ] {
        let mut stale = state.clone();
        assert!(stale.ready(&confirmed, &changed, |_| true).is_empty());
        assert!(stale.street.is_empty());
    }
    let sent = state.ready(&confirmed, &cars, |_| true);
    assert!(
        matches!(sent.as_slice(), [events::Input::MapTravel { participant, car: 812, site, destination }] if *participant == p && *destination == point(456.) && Some(site) == state.street.get(&p).map(|s| &s.site))
    );
    assert!(
        state
            .request_street(
                transition.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .unwrap()
    );
    assert!(state.ready(&confirmed, &cars, |_| true).is_empty());
    let mut stale = State::default();
    assert!(
        stale
            .request_street(
                transition.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .unwrap()
    );
    assert!(stale.street.is_empty());
    let mut expired = listener.selected_destinations.clone();
    expired.retain_street(
        &listener.participants,
        listener.world_ms.saturating_add(CHOICE_MS),
    );
    assert!(expired.street.is_empty());
}

// An installed map destination the server does not serve: a published RPC
// selector of a live scene that is no entry of the destination list (in the
// fixture, serializer 20 of scene 909; the served location is serializer 8).
const UNSERVED_OFFSET: u16 = 12;

// Proposal: specs/proposals/map-travel-destinations.md, MAP-DEST-UNSERVED-001.
// Before this change the frame was refused (`UnknownObject` at the client
// RPC): `send` returned false, `refused` counted 1, and the resent reliable
// message was refused again in the next frame (2), the E838 stall.
#[test]
fn unserved_destination_in_free_roam_keeps_the_frame_and_the_racer() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    listener.world_cars.insert(812, (p, true));
    let refused = listener.refused;
    let unserved = selection(&listener, &defs, p, UNSERVED_OFFSET);
    assert!(
        send(&mut listener, &[unserved], 2),
        "a destination the server does not serve must not refuse the frame"
    );
    assert_eq!(listener.refused, refused);
    assert_eq!(listener.selected_destinations.unserved, 1);
    assert!(listener.selected_destinations.street.is_empty());
    assert_eq!(listener.selected_destinations.position(p), None);
    assert_eq!(listener.participants.stage(p), Some(Stage::FreeRoam));
    // The client's confirmation and STARTUP request that follow the choice
    // are consumed and move nothing.
    let (scene, selector) = listener.players.objects().scene_endpoint(909, 97).unwrap();
    let transition = request(scene, selector, 0, &[p], &[false; 7]);
    assert!(send(&mut listener, &[transition], 3));
    assert_eq!(listener.refused, refused);
    let mut state = listener.selected_destinations.clone();
    let cars = BTreeMap::from([(812, (p, true))]);
    assert!(
        state
            .ready(&BTreeSet::from([p]), &cars, |_| true)
            .is_empty()
    );
    assert_eq!(listener.participants.stage(p), Some(Stage::FreeRoam));
    // A served destination chosen afterwards is still taken.
    let served = selection(&listener, &defs, p, 0);
    assert!(send(&mut listener, &[served], 4));
    assert_eq!(
        listener
            .selected_destinations
            .street
            .get(&p)
            .map(|c| c.destination),
        Some(point(456.))
    );
    assert_eq!(listener.selected_destinations.unserved, 1);
}

// Proposal: MAP-DEST-UNSERVED-002. An earlier served choice that was never
// confirmed must not be travelled to when the racer then confirms a
// destination the server does not serve.
#[test]
fn unserved_destination_withdraws_an_unconfirmed_street_choice() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    listener.world_cars.insert(812, (p, true));
    let served = selection(&listener, &defs, p, 0);
    assert!(send(&mut listener, &[served], 2));
    assert!(listener.selected_destinations.street.contains_key(&p));
    let unserved = selection(&listener, &defs, p, UNSERVED_OFFSET);
    assert!(send(&mut listener, &[unserved], 3));
    assert!(listener.selected_destinations.street.is_empty());
    let (scene, selector) = listener.players.objects().scene_endpoint(909, 97).unwrap();
    let transition = request(scene, selector, 0, &[p], &[false; 7]);
    let mut state = listener.selected_destinations.clone();
    assert!(
        state
            .request_street(
                transition.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .unwrap()
    );
    let cars = BTreeMap::from([(812, (p, true))]);
    assert!(
        state
            .ready(&BTreeSet::from([p]), &cars, |_| true)
            .is_empty()
    );
}

// Proposal: MAP-DEST-UNSERVED-003. In the garage, with no destination chosen
// earlier, the unserved choice is consumed and selects nothing, so the
// departure that follows uses the garage's ordinary exit. An earlier garage
// choice is kept (the last assertion of
// `framed_selection_uses_current_selector_and_rolls_back_on_later_foreign_input`).
#[test]
fn unserved_destination_in_the_garage_keeps_the_frame_and_selects_nothing() {
    let (mut listener, p, defs) = fixture();
    let refused = listener.refused;
    let unserved = selection(&listener, &defs, p, UNSERVED_OFFSET);
    assert!(send(&mut listener, &[unserved], 1));
    assert_eq!(listener.refused, refused);
    assert_eq!(listener.selected_destinations.unserved, 1);
    assert_eq!(listener.selected_destinations.position(p), None);
    assert!(listener.selected_destinations.cursors.is_empty());
    assert_eq!(listener.participants.stage(p), Some(Stage::Customization));
}

// What stays refused: a request that is not a possible client choice. A
// selector that no serializer of the named scene publishes, a reference that
// is no live scene, and another account's participant. These refusals
// existed before the unserved rule; the test pins them and does not fail
// without the change.
#[test]
fn impossible_destination_requests_are_still_refused() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    let world = listener.players.objects();
    let manager = defs.manager.unwrap();
    let (manager, method) = world
        .scene_endpoint(manager.scene_key, manager.serializer)
        .unwrap();
    let arguments = |selector: u16| {
        (0..9)
            .rev()
            .map(|i| (selector >> i) & 1 != 0)
            .chain([false; 6])
            .collect::<Vec<_>>()
    };
    let (scene, selector) = world.scene_endpoint(909, 8).unwrap();
    // Scene 909 has 117 serializers: no RPC selector 400.
    let unpublished = request(manager, method, 0, &[p, scene], &arguments(400));
    // The participant itself is a live object but no scene.
    let no_scene = request(manager, method, 0, &[p, p], &arguments(selector));
    let foreign = selection(&listener, &defs, 8000, UNSERVED_OFFSET);
    let refused = listener.refused;
    assert!(!send(&mut listener, &[unpublished], 2));
    assert!(!send(&mut listener, &[no_scene], 2));
    assert!(!send(&mut listener, &[foreign], 2));
    assert_eq!(listener.refused, refused + 3);
    assert_eq!(listener.selected_destinations.unserved, 0);
}

fn story_place() -> nfs_content::narrative::Teleport {
    nfs_content::narrative::Teleport {
        location: (909, 20),
        points: vec![point(777.)],
    }
}
fn catalog_with_place() -> nfs_content::narrative::Catalog {
    let mut with = crate::narrative::tests::location(40, 6);
    with.teleport = Some(story_place());
    nfs_content::narrative::Catalog {
        // A location without a teleport location offers no destination.
        locations: vec![crate::narrative::tests::location(30, 5), with],
        missions: vec![],
        spawn_points: vec![],
    }
}

// Proposal: MAP-DEST-PLACE-001. A story place of the narrative catalog is a
// destination in free roam: the same choice, confirmation and STARTUP
// request as an event start travel to its teleport location's point in the
// racer's own car. Without the catalog the same request is not served.
#[test]
fn story_place_is_travelled_to_from_free_roam() {
    let (listener, p, defs) = arrive_at_selected_destination();
    let catalog = catalog_with_place();
    let places = State::places(&catalog);
    let place = Site {
        scene_key: 909,
        serializer: 20,
    };
    assert_eq!(places, [(place, [point(777.)].as_slice())]);
    // The spawn-points scene's teleport locations follow the story places.
    let mut with_spawn = catalog.clone();
    with_spawn.spawn_points = vec![nfs_content::narrative::Teleport {
        location: (909, 30),
        points: vec![point(888.)],
    }];
    assert_eq!(
        State::places(&with_spawn),
        [
            (place, [point(777.)].as_slice()),
            (
                Site {
                    scene_key: 909,
                    serializer: 30
                },
                [point(888.)].as_slice()
            )
        ]
    );
    let choice = selection(&listener, &defs, p, UNSERVED_OFFSET);
    let mut without = State::default();
    assert!(
        without
            .receive(
                Some(&defs),
                &[],
                &listener.players,
                &listener.participants,
                listener.persona,
                0,
                choice.span()
            )
            .unwrap()
    );
    assert_eq!((without.unserved, without.street.len()), (1, 0));
    let mut state = State::default();
    assert!(
        state
            .receive(
                Some(&defs),
                &places,
                &listener.players,
                &listener.participants,
                listener.persona,
                0,
                choice.span()
            )
            .unwrap()
    );
    assert_eq!(state.unserved, 0);
    let (scene, selector) = listener.players.objects().scene_endpoint(909, 97).unwrap();
    let transition = request(scene, selector, 0, &[p], &[false; 7]);
    assert!(
        state
            .request_street(
                transition.span(),
                &listener.players,
                &listener.participants,
                listener.persona
            )
            .unwrap()
    );
    let cars = BTreeMap::from([(812, (p, true))]);
    let sent = state.ready(&BTreeSet::from([p]), &cars, |_| true);
    assert!(
        matches!(sent.as_slice(), [events::Input::MapTravel { participant, car: 812, site, destination }] if *participant == p && *site == place && *destination == point(777.))
    );
    // An event start of the list keeps its own points beside the places.
    let event = selection(&listener, &defs, p, 0);
    let mut state = State::default();
    assert!(
        state
            .receive(
                Some(&defs),
                &places,
                &listener.players,
                &listener.participants,
                listener.persona,
                0,
                event.span()
            )
            .unwrap()
    );
    assert_eq!(
        state.street.get(&p).map(|c| c.destination),
        Some(point(123.))
    );
}

// Proposal: MAP-DEST-PLACE-002. Chosen in the garage, the story place is the
// position the departure's car is created at.
#[test]
fn story_place_chosen_in_the_garage_is_the_departure_position() {
    let (listener, p, defs) = fixture();
    let catalog = catalog_with_place();
    let places = State::places(&catalog);
    let choice = selection(&listener, &defs, p, UNSERVED_OFFSET);
    let mut state = State::default();
    assert!(
        state
            .receive(
                Some(&defs),
                &places,
                &listener.players,
                &listener.participants,
                listener.persona,
                0,
                choice.span()
            )
            .unwrap()
    );
    assert_eq!(state.unserved, 0);
    assert_eq!(state.position(p), Some(point(777.)));
}

// Proposal: MAP-DEST-UNSERVED-005. A destination of the list chosen while the
// racer's state takes no map choice (here the crash cinematic) is consumed
// like an unserved one. Before this change it refused the frame (`Shape`).
#[test]
fn served_destination_in_a_state_without_map_choice_keeps_the_frame() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    listener.participants.crashed(p).unwrap();
    assert_eq!(listener.participants.stage(p), Some(Stage::Crashing));
    let refused = listener.refused;
    let cursors = listener.selected_destinations.cursors.clone();
    let served = selection(&listener, &defs, p, 0);
    assert!(send(&mut listener, &[served], 2));
    assert_eq!(listener.refused, refused);
    assert_eq!(listener.selected_destinations.unserved, 1);
    assert!(listener.selected_destinations.street.is_empty());
    assert_eq!(listener.selected_destinations.position(p), None);
    // No point of the destination's rotation is used up.
    assert_eq!(listener.selected_destinations.cursors, cursors);
    assert_eq!(listener.participants.stage(p), Some(Stage::Crashing));
}

// Proposal: MAP-DEST-PLACE-001. The session's destination list takes the
// story places from the narrative content attached to its progression: the
// choice arrives in a client frame and is kept for the travel. The test ends
// at the kept choice; the confirmation, the travel input and the teleport
// are not driven in this session (see the proposal, section 2, on tests).
#[test]
fn a_story_place_of_the_attached_narrative_is_chosen_through_the_session() {
    let (mut listener, p, defs) = arrive_at_selected_destination();
    listener.world_cars.insert(812, (p, true));
    let content = crate::narrative::Content::new(catalog_with_place(), vec![]).unwrap();
    listener.progression = Some(Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_narrative(content)
            .unwrap(),
    ));
    let refused = listener.refused;
    let choice = selection(&listener, &defs, p, UNSERVED_OFFSET);
    assert!(send(&mut listener, &[choice], 2));
    assert_eq!(listener.refused, refused);
    assert_eq!(listener.selected_destinations.unserved, 0);
    assert_eq!(
        listener
            .selected_destinations
            .street
            .get(&p)
            .map(|c| (c.site, c.destination)),
        Some((
            Site {
                scene_key: 909,
                serializer: 20
            },
            point(777.)
        ))
    );
}

/// Spec: none (proposal `teleport-location-rotation.md`, TEL-ROT-001).
/// OBSERVED E994 81.480 / 141.082 / 248.588: one location's slots 0, 1, 2;
/// mro 867.451 / 1137.652 / 1484.957: slots 2, 3, 4.
#[test]
fn a_location_rotates_by_one_per_use_shared_by_every_participant() {
    let site = Site {
        scene_key: 123,
        serializer: 8,
    };
    let other = Site {
        serializer: 9,
        ..site
    };
    let points = [point(1.), point(2.), point(3.)];
    let mut state = State::default();
    let taken: Vec<_> = (0..4)
        .map(|_| state.next_point(site, &points).unwrap().position[0])
        .collect();
    assert_eq!(taken, [1., 2., 3., 1.]);
    // Another location keeps its own rotation, from its first locator.
    assert_eq!(state.next_point(other, &points).unwrap(), point(1.));
    // A garage choice and a street choice of two participants share it.
    state
        .select(20, site, Some(Stage::Customization), &points)
        .unwrap();
    assert_eq!(state.position(20), Some(point(2.)));
    state.select_street(21, site, &points, 0).unwrap();
    assert_eq!(state.street[&21].destination, point(3.));
}

/// Spec: none (proposal `teleport-location-rotation.md`, TEL-ROT-002).
/// OBSERVED mro 2858.079: TT020's location took slot 1 at the recorded
/// driver's first use; 276.246: drift023's took slot 4.
#[test]
fn a_recorded_first_locator_is_taken_once_and_the_rotation_continues_after_it() {
    let site = Site {
        scene_key: 123,
        serializer: 8,
    };
    let other = Site {
        serializer: 9,
        ..site
    };
    let points = [point(1.), point(2.), point(3.)];
    let mut state = State::default();
    state.recorded(&[crate::net::RecordedLocator {
        location: site,
        position: point(3.).position,
    }]);
    let taken: Vec<_> = (0..4)
        .map(|_| state.next_point(site, &points).unwrap().position[0])
        .collect();
    assert_eq!(taken, [3., 1., 2., 3.]);
    assert!(state.recorded.is_empty());
    // A location the input does not name rotates from its first locator.
    assert_eq!(state.next_point(other, &points).unwrap(), point(1.));
}

/// Spec: none (proposal `teleport-location-rotation.md`, TEL-ROT-002).
#[test]
fn a_recorded_locator_that_is_not_installed_is_refused_and_nothing_is_used() {
    let site = Site {
        scene_key: 123,
        serializer: 8,
    };
    let points = [point(1.), point(2.)];
    let mut state = State::default();
    let mut near = point(2.).position;
    near[1] += 0.001;
    state.recorded(&[crate::net::RecordedLocator {
        location: site,
        position: near,
    }]);
    assert!(matches!(
        state.next_point(site, &points),
        Err(replication::Error::Shape)
    ));
    assert!(state.cursors.is_empty());
    assert_eq!(state.recorded.get(&site), Some(&near));
}

/// Spec: none (proposal `teleport-location-rotation.md`, TEL-ROT-002).
#[test]
fn a_recorded_locator_given_to_the_session_is_the_garage_choice() {
    let (listener, participant, defs) = fixture();
    let site = *defs.locations.keys().next().unwrap();
    let mut listener = listener.with_recorded_locators(Some(&[crate::net::RecordedLocator {
        location: site,
        position: point(456.).position,
    }]));
    let valid = selection(&listener, &defs, participant, 0);
    assert!(send(&mut listener, &[valid], 1));
    assert_eq!(
        listener.selected_destinations.position(participant),
        Some(point(456.))
    );
    // No input: the first locator, as before.
    let (listener, participant, defs) = fixture();
    let mut listener = listener.with_recorded_locators(None);
    let valid = selection(&listener, &defs, participant, 0);
    assert!(send(&mut listener, &[valid], 1));
    assert_eq!(
        listener.selected_destinations.position(participant),
        Some(point(123.))
    );
}
