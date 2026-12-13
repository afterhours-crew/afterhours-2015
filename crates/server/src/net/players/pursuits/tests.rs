// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::traffic_content::population::COPS_SCENE;
use nfs_protocol::world::BitSpan;
use nfs_world::{bits::BitWriter, replication::sublevel};

/// A client call body as the client sends it (selector 9 bits, method 32
/// bits, then the arguments; outlaw-drag row 39630: Cops selector 4 method
/// 0 `[252, 13, 401]` with 7 argument bits).
fn client(refs: &[u16], selector: u16, method: u32, argument_bits: usize) -> BitWriter {
    let mut payload = BitWriter::new();
    payload.put(selector.into(), 9).put(method.into(), 32);
    // Zero argument bits, at most 64 per write (the near-miss has 135).
    let mut left = argument_bits;
    while left > 0 {
        let n = left.min(64);
        payload.put(0, n);
        left -= n;
    }
    let mut body = BitWriter::new();
    body.put(0, 32).put(0, 32).put(refs.len() as u64, 8);
    for r in refs {
        body.put((*r).into(), 13);
    }
    body.put(payload.bytes().len() as u64, 9)
        .put_span(payload.span());
    body
}

fn world() -> (Players, u16, u16) {
    let mut world = Players::default();
    let player = world
        .create(
            1,
            100,
            nfs_world::replication::players::Request {
                name: b"Owner".to_vec(),
                flag: false,
                slot: 0,
            },
        )
        .unwrap()
        .unwrap();
    let participant = world.join(1, 100, player.id).unwrap().unwrap().id;
    let profile = sublevel::Profile::new(
        false,
        &std::iter::once(sublevel::Kind::Noop)
            .chain(std::iter::repeat_n(sublevel::Kind::Rpc, 5))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let scenes = sublevel::Content::new(vec![(COPS_SCENE, profile.clone())]).unwrap();
    let creation = sublevel::ordinary::creation(
        1,
        COPS_SCENE,
        None,
        nfs_protocol::world::rpc::Serial::new(0).unwrap(),
        &sublevel::ordinary::unpopulated(&profile).unwrap(),
        &scenes,
    )
    .unwrap();
    world.create_scenes(&[1], vec![creation], &scenes).unwrap();
    let cops = world.objects().scene(COPS_SCENE).unwrap();
    (world, participant, cops)
}

fn span(w: &BitWriter) -> BitSpan<'_> {
    BitSpan::new(w.bytes(), 0, w.len()).unwrap()
}

/// The sighting report names a cop of the session and one of its players'
/// participants; a report naming anything else is not the lane's. With a
/// live pursuit, calls on its ghosts are claimed by role.
#[test]
fn sightings_and_calls_on_the_pursuit_ghosts_are_claimed_by_role() {
    let (players, pursued, cops) = world();
    let cop = 4046;
    let report = client(&[cops, cop, pursued], 4, 0, 7);
    assert_eq!(
        claim(&players, &[cop], &[], None, span(&report)),
        Some(Claim::Sighting { cop, pursued })
    );
    assert_eq!(claim(&players, &[], &[], None, span(&report)), None);
    // Selector 11 method 0 `[Cops, cop, vehicle]` is the dispatch
    // manager's soft-chase request.
    let soft = client(&[cops, cop, 999], 11, 0, 7);
    assert_eq!(
        claim(&players, &[cop], &[], None, span(&soft)),
        Some(Claim::SoftChase { cop, vehicle: 999 })
    );
    assert_eq!(claim(&players, &[], &[], None, span(&soft)), None);
    // A session cop's other Cops reports are accepted without effect: a
    // sighting of a non-player, another method, and selector 0 method 8
    // (`[Cops, cop]`, 39 argument bits) and selector 11's other methods.
    for other in [
        client(&[cops, cop, 999], 4, 0, 7),
        client(&[cops, cop, pursued], 4, 1, 7),
        client(&[cops, cop], 0, 8, 39),
        client(&[cops, cop, 999], 11, 1, 7),
    ] {
        assert_eq!(
            claim(&players, &[cop], &[], None, span(&other)),
            Some(Claim::Dropped)
        );
        assert_eq!(claim(&players, &[], &[], None, span(&other)), None);
    }
    // A departed cop (car gone, participant held): its reports are
    // accepted without effect, as a retired cop's (police-r12 run1: drag
    // ep2's `s0 m8` on a departed cop was an unsupported operation).
    for report in [
        client(&[cops, cop], 0, 8, 39),
        client(&[cops, cop, pursued], 4, 0, 7),
        client(&[cops, cop, 999], 11, 0, 7),
    ] {
        assert_eq!(
            claim(&players, &[], &[cop], None, span(&report)),
            Some(Claim::Dropped)
        );
    }
    let unknown = client(&[cops, cop], 9, 0, 7);
    assert_eq!(claim(&players, &[cop], &[], None, span(&unknown)), None);
    // No pursuit: calls on unknown ghosts are not claimed.
    let visibility = client(&[2381, cop], 46, 2, 7);
    assert_eq!(claim(&players, &[cop], &[], None, span(&visibility)), None);
    let live = wire::Live {
        ids: [(Ghost::Mode, 2381), (Ghost::IllegalActivity, 2373)].into(),
    };
    assert_eq!(
        claim(&players, &[cop], &[], Some(&live), span(&visibility)),
        Some(Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: cop
        }))
    );
    let root = client(&[2381, pursued], 0, 0, 7);
    assert_eq!(
        claim(&players, &[cop], &[], Some(&live), span(&root)),
        Some(Claim::Input(ClientInput::ModeRoot { method: 0 }))
    );
    let smash = client(&[2373], 4, 0, 7);
    assert_eq!(
        claim(&players, &[cop], &[], Some(&live), span(&smash)),
        Some(Claim::Input(ClientInput::IllegalActivity { selector: 4 }))
    );
    let unmodelled = client(&[2373], 9, 0, 7);
    assert_eq!(
        claim(&players, &[cop], &[], Some(&live), span(&unmodelled)),
        Some(Claim::Dropped)
    );
}

/// The surrender request (mode entity 2, a LOGIC event reached on the
/// mode) is the session's logic input while the mode lives; a reach on
/// another ghost, or with no pursuit, is not the lane's.
#[test]
fn logic_events_reached_on_the_live_mode_are_claimed() {
    use nfs_world::logic::{EntityRef, Message};
    let reached = |ghost| Message::Reached {
        event: 77,
        target: EntityRef { ghost, entity: 2 },
        player: 0,
    };
    let live = wire::Live {
        ids: [(Ghost::Mode, 2381)].into(),
    };
    assert_eq!(
        logic(Some(&live), &reached(2381)),
        Some(Claim::Input(ClientInput::Logic {
            entity: 2,
            event: 77
        }))
    );
    assert_eq!(logic(Some(&live), &reached(2382)), None);
    assert_eq!(logic(None, &reached(2381)), None);
}

/// A constructed Racing category (the world-loop tests hold no event).
const RACING_CATEGORY: u32 = 0x5241_4345;

/// A listener hosting pursuits over a traffic population of `cops` cops
/// (`cop_fixture`), the pursued being its player's participant.
fn hosted(cops: usize) -> (PlayerListener, nfs_content::traffic::Content, u16, Vec<u16>) {
    hosted_with(cops, None)
}

/// [`hosted`] with the RoadblockManager's content.
fn hosted_with(
    cops: usize,
    roadblocks: Option<std::sync::Arc<nfs_content::pursuit::roadblocks::Roadblocks>>,
) -> (PlayerListener, nfs_content::traffic::Content, u16, Vec<u16>) {
    use crate::traffic_content::population::tests::{cop_fixture, fill};
    let connection = HOST_SELECTOR as u8;
    let (mut traffic, mut world, content) = cop_fixture(connection);
    let placed = fill(&mut traffic, &mut world, &content, connection, 100, cops);
    let pursued = world.player_participants().next().unwrap();
    let mut listener = PlayerListener::new(100);
    listener.players = world;
    host_pursuits(&mut listener, roadblocks);
    listener.traffic_population = Some(traffic);
    let cops = placed.iter().map(|ids| ids.participant).collect();
    (listener, content, pursued, cops)
}

/// Host pursuits on `listener` as [`hosted_with`] does: the constructed
/// hosting and the shared police clock of an established world. The
/// listener's world must already hold the Cops sub-level.
pub(in crate::net::players) fn host_pursuits(
    listener: &mut PlayerListener,
    roadblocks: Option<std::sync::Arc<nfs_content::pursuit::roadblocks::Roadblocks>>,
) {
    let hosting = pursuit::Hosting {
        rules: crate::pursuit::tests::rules(),
        timings: nfs_content::pursuit::EscapeTimings {
            time_hidden_until_cooldown: 4.0,
            time_before_cooldown_allowed: 5.0,
            min_spotted_time: 0.5,
            max_spotted_time: 3.0,
            surrender_request_min_time: 5.0,
            surrender_request_max_time: 7.0,
            min_surrender_prompt_time: 4.0,
            bust_time: 4.0,
            bust_escape_time: 2.0,
            loudhailer_busting_threshold: 0.6,
            busting_enabled: false,
            target_spot: nfs_content::pursuit::TargetSpot::INSTALLED,
            lost_sight: nfs_content::pursuit::LostSight::INSTALLED,
        },
        wire: wire::Content::new(crate::pursuit::wire::tests::ghosts()).unwrap(),
        prompt: crate::pursuit::tests::prompt_rules(),
        road: crate::pursuit::tracker::tests::road(),
        hooning: Some(crate::pursuit::tracker::tests::plb_hooning()),
        racing: std::collections::BTreeSet::from([RACING_CATEGORY]),
        categories: [31, 32].into(),
        // The constructed save's main objective stands for `OutlawFMV01`.
        outlaw_threads: vec![30],
        cop_slots: Default::default(),
        roadblocks,
    };
    listener.progression = Some(std::sync::Arc::new(
        crate::progression::Content::from_json(&crate::progression::tests::combined())
            .unwrap()
            .with_pursuit(hosting),
    ));
    // These chases begin in an established world. Its shared police clock
    // has already passed every initial offence timeout before the first sighting.
    let mut clock = FineClock::default();
    for _ in 0..900 {
        clock.advance(pursuit::tracker::WALK_SECONDS);
    }
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    listener.pursuit.fine_clock = Some((scene, clock));
}

/// What the players' other tests may read of the pursuit lane.
#[derive(Debug, Default, PartialEq)]
pub(in crate::net::players) struct LaneView {
    /// The live pursuit: its racer and its ghosts' ids.
    pub live: Option<(u16, Vec<u16>)>,
    /// The cops the live pursuit's ghosts reference.
    pub referenced: Vec<u16>,
    /// The cops with police goals from the pursuit.
    pub chasers: Vec<u16>,
    /// The cops in the live pursuit's escape mode.
    pub moded: Vec<u16>,
    /// Each tracked racer and its pre-mode plb's ghost ids.
    pub racers: Vec<(u16, Vec<u16>)>,
    /// Queued client inputs.
    pub inputs: usize,
    /// Escape REP awards still waiting.
    pub escape_reps: usize,
    /// A busted racer still halted.
    pub halted: bool,
    /// The lane was disabled after a fault.
    pub failed: bool,
}

pub(in crate::net::players) fn lane_view(listener: &PlayerListener) -> LaneView {
    let lane = &listener.pursuit;
    LaneView {
        live: lane
            .session
            .as_ref()
            .map(|(_, live, pursued)| (*pursued, live.ids.values().copied().collect())),
        referenced: lane.referenced.iter().copied().collect(),
        chasers: lane.chasers.keys().copied().collect(),
        moded: lane.moded.iter().copied().collect(),
        racers: lane
            .racers
            .iter()
            .map(|(racer, r)| (*racer, r.plb.ids.values().copied().collect()))
            .collect(),
        inputs: lane.inputs.len(),
        escape_reps: lane.escape_reps.len(),
        halted: lane.halted.is_some(),
        failed: lane.failed,
    }
}

pub(in crate::net::players) fn sighting(
    listener: &mut PlayerListener,
    at: u64,
    cop: u16,
    pursued: u16,
) {
    listener
        .pursuit
        .inputs
        .push((at, Claim::Sighting { cop, pursued }));
}

/// A sighting and, at the same time, a CopSmash on the racer's plb (a
/// pursuit trigger, TRACED tryStart): the plb and the mode in one tick.
fn trigger(listener: &mut PlayerListener, at: u64, cop: u16, pursued: u16) {
    sighting(listener, at, cop, pursued);
    listener.pursuit.inputs.push((
        at,
        Claim::Plb {
            pursued,
            selector: 4,
        },
    ));
}

/// A trigger after `smashes` ObjectSmash reports on the racer's plb (100
/// each, remembered): a total above the surrender threshold creates the
/// mode active (BustingEnabled), at heat 2 from 500 and heat 3 from 1500.
pub(in crate::net::players) fn trigger_after_smashes(
    listener: &mut PlayerListener,
    at: u64,
    cop: u16,
    pursued: u16,
    smashes: usize,
) {
    sighting(listener, at, cop, pursued);
    for _ in 0..smashes {
        listener.pursuit.inputs.push((
            at,
            Claim::Plb {
                pursued,
                selector: 1,
            },
        ));
    }
    listener.pursuit.inputs.push((
        at,
        Claim::Plb {
            pursued,
            selector: 4,
        },
    ));
}

pub(in crate::net::players) fn hold_for_admission(listener: &mut PlayerListener, racer: u16) {
    listener.pursuit.session = Some((Session::held_for_test(racer), Default::default(), racer));
}

/// The ids of the racer's pre-mode plb.
fn plb(listener: &PlayerListener, pursued: u16) -> Option<u16> {
    let racer = listener.pursuit.racers.get(&pursued)?;
    racer.plb.ids.get(&Ghost::IllegalActivity).copied()
}

/// Only a sighting of a cop the session still has, naming one of its
/// players, counts: a report queued before the traffic retired its cop
/// (distance, or every cop at a garage entry, both in the same tick before
/// the pursuit step), or naming no player, creates no plb and no pursuit.
// Spec: PUR-TRG-SEE-004 (partly: the sightings name an id the host never had and an id that is no player, not an empty reference; asserts no watching object for the one racer)
// Spec: PUR-TRG-SEE-005 (partly: the sighting is queued before the removal and handled after it; the seen list is not read)
#[test]
fn a_sighting_of_a_cop_the_traffic_retired_starts_no_pursuit() {
    let (mut listener, _, pursued, cops) = hosted(1);
    sighting(&mut listener, 900, 999, pursued);
    sighting(&mut listener, 950, cops[0], 998);
    listener.advance_pursuit(1_000).unwrap();
    assert_eq!(plb(&listener, pursued), None);
    trigger(&mut listener, 1_000, cops[0], pursued);
    let mut traffic = listener.traffic_population.take().unwrap();
    traffic
        .retire_all(&mut listener.players, HOST_SELECTOR as u8, 100)
        .unwrap();
    listener.traffic_population = Some(traffic);
    listener.advance_pursuit(1_050).unwrap();
    assert!(listener.pursuit.session.is_none());
    assert_eq!(plb(&listener, pursued), None);
    assert!(listener.pursuit_held_cops().is_empty());
}

/// A Cops sub-level report still in flight when the traffic retired its
/// cop (police-r9 run: `[Cops, 2328, 181]` selector 4 method 0, 12 ms after
/// the cop's Leave) is the lane's and dropped: the sighting callback
/// returns on a null cop (TRACED 0x14462c2e0). The old lane left it
/// unclaimed, an unsupported operation that failed the run's health. A
/// report naming an id the host never had stays unclaimed.
// Spec: PUR-TRG-SEE-005 (partly: asserts the sighting is dropped and creates no watching object; the seen list is not read)
#[test]
fn a_cops_report_on_a_retired_cop_is_dropped() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let scene = listener.players.objects().scene(COPS_SCENE).unwrap();
    let mut traffic = listener.traffic_population.take().unwrap();
    traffic
        .retire_all(&mut listener.players, HOST_SELECTOR as u8, 100)
        .unwrap();
    listener.traffic_population = Some(traffic);
    assert!(listener.players.objects().retired(cops[0]));
    let players = listener.players.clone();
    for (selector, method, refs) in [
        (4, 0, vec![scene, cops[0], pursued]),
        (0, 6, vec![scene, cops[0]]),
        (11, 0, vec![scene, cops[0], 999]),
    ] {
        let report = client(&refs, selector, method, 7);
        assert!(listener.pursuit_claims_rpc(&players, span(&report)));
        assert_eq!(
            listener.pursuit.inputs.last().map(|(_, c)| c),
            Some(&Claim::Dropped)
        );
    }
    let never = client(&[scene, 8000, pursued], 4, 0, 7);
    assert!(!listener.pursuit_claims_rpc(&players, span(&never)));
    let unknown = client(&[scene, cops[0]], 9, 0, 7);
    assert!(!listener.pursuit_claims_rpc(&players, span(&unknown)));
    listener.advance_pursuit(1_000).unwrap();
    assert!(listener.pursuit.session.is_none());
    assert_eq!(plb(&listener, pursued), None);
}

/// The plb-first stage (TRACED sighting callback and tryStart, police-r7):
/// a sighting creates the racer's illegalactivityplb alone and holds the
/// cops it names; with no trigger the plb is deleted once its cop's
/// sighting decays (1.0 s), and a later sighting starts a new plb. The old
/// lane started a whole pursuit on the first sighting.
// Spec: PUR-TRG-DEC-001 (partly: asserted through the watching object's deletion on a 50 ms grid; the seen list is not read)
// Spec: PUR-TRG-DEC-002
// Spec: PUR-TRG-DEC-003
// Spec: PUR-TRG-DEC-008 (partly: the seen list is not read)
// Spec: PUR-TRG-SEE-001 (partly: asserts only this cop is held, the watching object exists and there is no pursuit after the update; the exact host frame of creation is not checked)
// Spec: PUR-TRG-TRG-002 (partly: only the ObjectSmash row; 'is remembered' is not asserted)
#[test]
fn a_sighting_alone_creates_only_the_plb_until_its_cop_decays() {
    let (mut listener, _, pursued, cops) = hosted(1);
    sighting(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    assert!(listener.pursuit.session.is_none());
    let first = plb(&listener, pursued).expect("the plb");
    assert!(listener.players.objects().get(first).is_some());
    assert_eq!(listener.pursuit_held_cops(), BTreeSet::from([cops[0]]));
    // A non-trigger offence is remembered, nothing more (ObjectSmash).
    listener.pursuit.inputs.push((
        1_100,
        Claim::Plb {
            pursued,
            selector: 1,
        },
    ));
    for t in (1_100..=2_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
    }
    assert_eq!(plb(&listener, pursued), Some(first));
    listener.advance_pursuit(2_050).unwrap();
    assert_eq!(plb(&listener, pursued), None);
    assert!(listener.players.objects().get(first).is_none());
    assert!(listener.pursuit_held_cops().is_empty());
    assert!(listener.pursuit.session.is_none());
    sighting(&mut listener, 3_000, cops[0], pursued);
    listener.advance_pursuit(3_000).unwrap();
    assert!(plb(&listener, pursued).is_some_and(|id| id != first));
}

/// A client call still in flight when the host deleted the plb names a
/// ghost the host no longer has (police-r7 fix0 run: the drag ep2
/// fixture's ObjectSmash call reached the server just after the end row):
/// it is the lane's and dropped, not an unsupported operation. A call on
/// a ghost the lane never had stays unclaimed.
// Spec: PUR-INT-LATE-001 (partly: only the watching object's row; asserts the call is taken and recorded as dropped, not that no fine is charged and no object is created afterwards.)
#[test]
fn a_late_call_on_a_deleted_plb_is_dropped() {
    let (mut listener, _, pursued, cops) = hosted(1);
    sighting(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    let first = plb(&listener, pursued).unwrap();
    for t in (1_100..=2_050).step_by(50) {
        listener.advance_pursuit(t).unwrap();
    }
    assert_eq!(plb(&listener, pursued), None);
    assert!(listener.players.objects().retired(first));
    let players = listener.players.clone();
    let smash = client(&[first], 1, 0, 39);
    assert!(listener.pursuit_claims_rpc(&players, span(&smash)));
    assert_eq!(
        listener.pursuit.inputs.last().map(|(_, c)| c),
        Some(&Claim::Dropped)
    );
    let other = client(&[first + 500], 1, 0, 39);
    assert!(!listener.pursuit_claims_rpc(&players, span(&other)));
}

/// A trigger on the plb creates the mode, which takes the plb's ghost (no
/// second plb), names `seen[0]` and starts from the remembered fines; a
/// sighting during the pursuit is the join path and creates nothing.
// Spec: PUR-TRG-SEE-008 (partly: asserts no new watching object; the seen list is not read)
// Spec: PUR-TRG-TRG-001 (partly: only the CopSmash row)
// Spec: PUR-TRG-TRG-008
#[test]
fn a_trigger_promotes_the_plb_to_a_pursuit() {
    let (mut listener, _, pursued, cops) = hosted(1);
    sighting(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    let first = plb(&listener, pursued).unwrap();
    listener.pursuit.inputs.push((
        1_100,
        Claim::Plb {
            pursued,
            selector: 4,
        },
    ));
    listener.advance_pursuit(1_100).unwrap();
    let (session, live, _) = listener.pursuit.session.as_ref().expect("the pursuit");
    assert_eq!(live.ids.get(&Ghost::IllegalActivity), Some(&first));
    assert_eq!(live.ids.len(), 5);
    assert_eq!(plb(&listener, pursued), None);
    // CopSmash 150 (no uplift without the cops' distances), still spotted.
    assert_eq!(session.pursuit().total_fine(), 150);
    assert_eq!(session.state(), crate::pursuit::State::Spotted);
    sighting(&mut listener, 1_200, cops[0], pursued);
    listener.advance_pursuit(1_200).unwrap();
    assert_eq!(plb(&listener, pursued), None);
}

/// The surrender prompt runs on the racer's speed (TRACED updatePrompt):
/// with no motion known the mode stays spotted past the old inferred 7 s
/// and activates at the 25 s cap (`SurrenderAllowedTimeWithoutStopping`).
// Spec: PUR-ACT-CAP-005 (partly: the racer's missing car is represented by an unknown speed)
// Spec: PUR-ACT-PRM-004 (partly: activation at the waiting cap implies no prompt; the prompt message itself is not inspected)
#[test]
fn the_prompt_activates_at_its_traced_cap_without_motion() {
    let (mut listener, _, pursued, cops) = hosted(1);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    let state = |l: &PlayerListener| l.pursuit.session.as_ref().unwrap().0.state();
    for t in (1_050..=25_950).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        assert_eq!(state(&listener), crate::pursuit::State::Spotted, "at {t}");
    }
    // The received smash starts the mode before the 1.000 PreSim update.
    // Through 25.9667 the first 750 updates add 24.999962 s in f32.
    // The 26.000 update is the first that reaches the 25-second cap.
    listener.advance_pursuit(25_999).unwrap();
    assert_eq!(state(&listener), crate::pursuit::State::Spotted);
    listener.advance_pursuit(26_000).unwrap();
    assert_eq!(state(&listener), crate::pursuit::State::Active);
}

/// The creation's cop takes the chase pair and is the only cop held: a
/// cop spawned after the creation is named by no ghost and stays free
/// for the distance retirement.
#[test]
fn a_pursuit_chases_with_its_cop_and_holds_only_the_cops_its_ghosts_name() {
    use crate::traffic_content::population::tests::fill;
    let (mut listener, content, pursued, cops) = hosted(1);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    assert!(listener.pursuit.session.is_some());
    assert_eq!(
        listener.pursuit.chasers,
        BTreeMap::from([(cops[0], PoliceGoals::Chase(pursued))])
    );
    let mut traffic = listener.traffic_population.take().unwrap();
    let later = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        100,
        1,
    );
    listener.traffic_population = Some(traffic);
    assert_eq!(listener.pursuit_cops().len(), 2);
    assert_eq!(listener.pursuit_held_cops(), BTreeSet::from([cops[0]]));
    assert!(!listener.pursuit_held_cops().contains(&later[0].participant));
}

/// One traffic step as `advance_traffic` runs it, holding `held` and
/// marking `despawn` despawnable, with the player's focus far from every
/// car. A test shortcut: the callers' cops are on patrol, which the S6 rule
/// itself never despawns, so `despawn` stands for a despawn by any path,
/// whatever the dispatch state.
fn far_traffic_step(
    listener: &mut PlayerListener,
    content: &nfs_content::traffic::Content,
    held: BTreeSet<u16>,
    despawn: BTreeSet<u16>,
    now: u64,
) -> Vec<u16> {
    use crate::traffic_content::population::{Focus, Input};
    let mut traffic = listener.traffic_population.take().unwrap();
    traffic.set_despawnable(despawn);
    traffic.hold_cops(held);
    let far = Focus {
        id: 1,
        position: [1.0e5, 0., 1.0e5],
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    };
    let mut players = listener.players.clone();
    let changes = traffic
        .advance(
            &mut players,
            HOST_SELECTOR as u8,
            100,
            content,
            Input {
                now,
                focus: &[far],
                random: [0; 2],
            },
        )
        .unwrap();
    listener.players = players;
    listener.traffic_population = Some(traffic);
    changes.deleted
}

/// The cop reports losing sight of the racer (TargetVisibility method 3).
pub(in crate::net::players) fn unseen(listener: &mut PlayerListener, at: u64, cop: u16) {
    listener.pursuit.inputs.push((
        at,
        Claim::Input(ClientInput::Visibility {
            method: 3,
            participant: cop,
        }),
    ));
}

/// A pursuit with its creation's cop and a cop spawned after the creation
/// that reports seeing the racer (TargetVisibility method 2), which no
/// ghost names.
fn pursuit_with_a_later_seeing_cop(
    cops: usize,
) -> (PlayerListener, nfs_content::traffic::Content, u16, u16) {
    use crate::traffic_content::population::tests::fill;
    let (mut listener, content, pursued, placed) = hosted(cops);
    trigger(&mut listener, 1_000, placed[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    let mut traffic = listener.traffic_population.take().unwrap();
    let later = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        100,
        1,
    )[0]
    .participant;
    listener.traffic_population = Some(traffic);
    // CONSTRUCTED: the later cop is in the TargetVisibility map, as a join
    // would put it (only a listed cop's report counts, `pursuit::host`).
    listener
        .pursuit
        .session
        .as_mut()
        .unwrap()
        .0
        .list_cop(later)
        .unwrap();
    // The creation cop reports losing the racer: only the later cop sees
    // (a near cop that never reported would keep the hidden time full).
    listener.pursuit.inputs.push((
        1_100,
        Claim::Input(ClientInput::Visibility {
            method: 3,
            participant: placed[0],
        }),
    ));
    listener.pursuit.inputs.push((
        1_100,
        Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: later,
        }),
    ));
    listener.advance_pursuit(1_100).unwrap();
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert_eq!(*session.host().seeing(), BTreeSet::from([later]));
    (listener, content, pursued, later)
}

/// A cop the host counts as seeing the racer is held until it stops
/// seeing (review police-r4-1: held were only the ghosts' cops, so the
/// traffic retired a later seeing cop whole). A far step with no despawn
/// keeps its car.
#[test]
fn a_cop_seeing_the_racer_is_held_until_it_stops_seeing() {
    let (mut listener, content, _, later) = pursuit_with_a_later_seeing_cop(1);
    let held = listener.pursuit_held_cops();
    assert!(held.contains(&later));
    let deleted = far_traffic_step(&mut listener, &content, held, BTreeSet::new(), 200_000);
    assert!(listener.pursuit_cops().contains(&later), "{deleted:?}");
    listener.pursuit.inputs.push((
        1_200,
        Claim::Input(ClientInput::Visibility {
            method: 3,
            participant: later,
        }),
    ));
    listener.advance_pursuit(1_200).unwrap();
    assert!(!listener.pursuit_held_cops().contains(&later));
}

/// A seeing cop the session loses anyway (a retirement the hold does not
/// cover) is removed from the host's seeing set, so the pursuit cools
/// down instead of staying active for good.
#[test]
fn a_seeing_cop_the_traffic_retires_anyway_lets_the_pursuit_cool_down() {
    let (mut listener, content, _, later) = pursuit_with_a_later_seeing_cop(1);
    let referenced = listener.pursuit.referenced.clone();
    assert!(!referenced.contains(&later));
    far_traffic_step(&mut listener, &content, referenced, [later].into(), 200_000);
    assert!(!listener.pursuit_cops().contains(&later));
    let mut cooled = false;
    for t in (1_150..=60_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        let Some((session, ..)) = &listener.pursuit.session else {
            break;
        };
        assert!(!session.host().seeing().contains(&later), "at {t} ms");
        if session.state() == crate::pursuit::State::Cooldown {
            cooled = true;
        }
    }
    assert!(cooled);
}

/// police-r14 review 1: a cop the cooldown hid that the traffic retires
/// during the cooldown, while not seeing the racer, leaves the hidden
/// CopMap, so the re-spot's field 50 does not name it. The world loop
/// reports every gone cop of the seeing set and of the hidden map
/// (`Session::remove_cop`); before it took the seeing set only, so this
/// cop stayed hidden and came back on the re-spot's map.
// Spec: PUR-SPOT-014 (partly: checks session membership after the re-spot without inspecting the outgoing map)
#[test]
fn a_hidden_cop_the_traffic_retires_in_the_cooldown_is_not_on_the_respots_map() {
    let (mut listener, content, pursued, cops) = hosted(2);
    let (stays, retired) = (cops[0], cops[1]);
    trigger_after_smashes(&mut listener, 1_000, stays, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    sighting(&mut listener, 2_000, retired, pursued);
    listener.advance_pursuit(2_000).unwrap();
    assert_eq!(
        session(&listener).chasing(),
        &BTreeSet::from([stays, retired])
    );
    for cop in [stays, retired] {
        listener.pursuit.inputs.push((
            2_100,
            Claim::Input(ClientInput::Visibility {
                method: 3,
                participant: cop,
            }),
        ));
    }
    let mut cooled = None;
    for t in (2_100..=40_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Cooldown {
            cooled = Some(t);
            break;
        }
    }
    let cooled = cooled.expect("a cooldown");
    assert_eq!(
        session(&listener).hidden_map(),
        &BTreeSet::from([stays, retired])
    );
    assert!(session(&listener).host().seeing().is_empty());
    // The traffic retires the hidden, non-seeing cop: it is held (the
    // CopMap named it), so it departs and the session's cops lose it.
    let held = listener.pursuit_held_cops();
    far_traffic_step(&mut listener, &content, held, [retired].into(), 200_000);
    assert!(!listener.pursuit_cops().contains(&retired));
    listener.advance_pursuit(cooled + 50).unwrap();
    assert_eq!(session(&listener).hidden_map(), &BTreeSet::from([stays]));
    // The remaining cop sees the racer again: the re-spot names it alone.
    listener.pursuit.inputs.push((
        cooled + 500,
        Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: stays,
        }),
    ));
    let mut respot = false;
    for t in (cooled + 500..=cooled + 6_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Active {
            respot = true;
            break;
        }
    }
    assert!(respot, "no re-spot");
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([stays]));
}

/// police-r14 fix1: a sighting during a cooldown is a join (the client's
/// join path has no state gate, TRACED 0x1446357d0; OBSERVED Manu row
/// 40983, cop 671): the cop enters the cooldown's list, the mode holds it,
/// it searches with the others, its reports count, and the re-spot it
/// causes shows it (Manu row 41024 `[355, 671]`). Before, the cooldown
/// refused the join and the cop's reports were ignored.
// Spec: PUR-VIS-008 (partly: checks held and chasing membership without asserting the complete set of messages sent at the join)
#[test]
fn a_sighting_in_the_cooldown_joins_the_cooldowns_list_and_the_respot() {
    let (mut listener, _, pursued, cops) = hosted(2);
    let (first, late) = (cops[0], cops[1]);
    trigger_after_smashes(&mut listener, 1_000, first, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    unseen(&mut listener, 2_000, first);
    let mut cooled = None;
    for t in (2_000..=40_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Cooldown {
            cooled = Some(t);
            break;
        }
    }
    let cooled = cooled.expect("a cooldown");
    sighting(&mut listener, cooled + 400, late, pursued);
    listener.advance_pursuit(cooled + 400).unwrap();
    assert_eq!(
        session(&listener).hidden_map(),
        &BTreeSet::from([first, late])
    );
    assert!(session(&listener).chasing().is_empty());
    assert_eq!(
        listener.pursuit.chasers.get(&late),
        Some(&PoliceGoals::Search(pursued))
    );
    assert!(listener.pursuit_held_cops().contains(&late));
    listener.pursuit.inputs.push((
        cooled + 450,
        Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: late,
        }),
    ));
    let mut respot = false;
    for t in (cooled + 450..=cooled + 6_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Active {
            respot = true;
            break;
        }
    }
    assert!(respot, "no re-spot");
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([first, late]));
    assert_eq!(
        listener.pursuit.chasers.get(&late),
        Some(&PoliceGoals::Chase(pursued))
    );
}

/// A held seeing cop that is despawned departs (review police-r11-1; drag
/// ep4's 4046, rows 77792-77796): its car and actor go and its
/// participant stays; the session no longer has the cop, so it leaves the
/// seeing set and is no longer held, and the next traffic step deletes its
/// participant.
#[test]
fn a_despawned_held_cop_departs_and_its_participant_goes_once_released() {
    let (mut listener, content, _, later) = pursuit_with_a_later_seeing_cop(1);
    let held = listener.pursuit_held_cops();
    assert!(held.contains(&later));
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(later)
        .unwrap();
    let ids = listener
        .players
        .ai_ids(HOST_SELECTOR as u8, 100, key)
        .unwrap();
    let deleted = far_traffic_step(&mut listener, &content, held, [later].into(), 200_000);
    assert!(deleted.contains(&ids.vehicle) && deleted.contains(&ids.actor));
    assert!(!deleted.contains(&later));
    assert!(!listener.pursuit_cops().contains(&later));
    assert!(listener.players.objects().get(later).is_some());
    listener.advance_pursuit(1_200).unwrap();
    let session = &listener.pursuit.session.as_ref().unwrap().0;
    assert!(!session.host().seeing().contains(&later));
    let held = listener.pursuit_held_cops();
    assert!(!held.contains(&later));
    let deleted = far_traffic_step(&mut listener, &content, held, BTreeSet::new(), 200_050);
    assert_eq!(deleted, [later]);
    assert!(listener.players.objects().get(later).is_none());
}

/// police-r10: a re-spot from cooldown charges the Spotted fine (100)
/// through the racer's limiter, as every official re-spot does (drag ep2
/// re-spot 52.202, Spotted 52.403; police-r10 run1 had none, 100 short).
// Spec: PUR-SPOT-011 (partly: checks the increase of 100 without isolating the host frame when it is charged)
#[test]
fn a_respot_charges_the_spotted_fine() {
    let (mut listener, _, _, later) = pursuit_with_a_later_seeing_cop(1);
    let session = |l: &PlayerListener| l.pursuit.session.as_ref().unwrap().0.clone();
    let mut cooled = None;
    for t in (1_200..=40_000).step_by(50) {
        if t == 27_000 {
            assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
            unseen(&mut listener, t, later);
        }
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Cooldown {
            cooled = Some(t);
            break;
        }
    }
    let at = cooled.expect("a cooldown") + 500;
    let before = session(&listener).pursuit().total_fine();
    listener.pursuit.inputs.push((
        at,
        Claim::Input(ClientInput::Visibility {
            method: 2,
            participant: later,
        }),
    ));
    let mut respot = None;
    for t in (at..=at + 5_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        if session(&listener).state() == crate::pursuit::State::Active {
            respot = Some(t);
            break;
        }
    }
    assert!(respot.is_some(), "no re-spot");
    assert_eq!(session(&listener).pursuit().total_fine() - before, 100);
}

/// The goals of a session cop: the initial values its actor names.
fn cop_goals(listener: &PlayerListener, cop: u16) -> Vec<nfs_world::replication::Initial> {
    use nfs_world::replication::Update;
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(cop)
        .unwrap();
    let actor = listener
        .players
        .ai_ids(HOST_SELECTOR as u8, 100, key)
        .unwrap()
        .actor;
    let Update::Actor(actor) = &listener.players.objects().get(actor).unwrap().current else {
        panic!("not an actor");
    };
    actor
        .references_a
        .iter()
        .flatten()
        .map(|&goal| {
            listener
                .players
                .objects()
                .get(goal)
                .unwrap()
                .initial
                .clone()
        })
        .collect()
}

/// Disabling the lane after a fault deletes the live pursuit's ghosts on
/// the client, releases its cops and gives its chasers the wander pair.
// Spec: PUR-COP-HOLD-003 (partly: the mode ends because the lane is disabled, not by a pursuit's own end; asserts that no cop is held afterwards.)
#[test]
fn a_disabled_lane_deletes_its_live_pursuit() {
    use nfs_world::replication::Initial;
    let (mut listener, _, pursued, cops) = hosted(1);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    assert!(matches!(
        cop_goals(&listener, cops[0])[..],
        [
            Initial::ChaseTargetGoal(_),
            Initial::LookForLawbreakersGoal(_)
        ]
    ));
    let (_, live, _) = listener.pursuit.session.clone().unwrap();
    assert_eq!(live.ids.len(), 5);
    listener.disable_pursuit();
    assert!(listener.pursuit.session.is_none());
    assert!(listener.pursuit_held_cops().is_empty());
    assert!(listener.pursuit.chasers.is_empty());
    assert!(matches!(
        cop_goals(&listener, cops[0])[..],
        [
            Initial::WanderGoal(_),
            Initial::LookForLawbreakersGoal(
                nfs_world::replication::target_goal::LookForLawbreakers {
                    target: 0,
                    flag: true,
                    ..
                }
            )
        ]
    ));
    assert!(
        live.ids
            .values()
            .all(|&id| listener.players.objects().get(id).is_none())
    );
    trigger(&mut listener, 2_000, cops[0], pursued);
    listener.advance_pursuit(2_050).unwrap();
    assert!(listener.pursuit.session.is_none());
}

/// The goal lists follow the carriers: the creation's cop joins and
/// chases, every chaser searches at the cooldown and chases at the
/// re-spot, the outcome resumes the wander pair (halted at a bust), and
/// the end row resumes a halted cop.
// Spec: PUR-BST-OUT-005 (partly: asserts the planned step (every chaser halted at outcome code 1), not the cop's orders in the world.)
#[test]
fn the_goal_steps_follow_the_official_carriers() {
    use crate::pursuit::session::ModeCreation;
    let snapshot = crate::pursuit::Snapshot {
        values: [0, 0, 4],
        entries: vec![],
    };
    let logic = |ghost, entity, events: &[u32]| Carrier::Logic {
        ghost,
        entity,
        events: events.to_vec(),
    };
    let carriers: Vec<(f64, Carrier)> = [
        Carrier::Create(Ghost::IllegalActivity),
        Carrier::CreateMode(ModeCreation {
            far_cops: 0,
            pursued: 7,
            cop: 9,
            chase_flag: false,
            prompt_shown: false,
            surrender_available: true,
            chase_active: false,
            snapshot,
        }),
        logic(Ghost::Stats, 1, &[8]),
        logic(Ghost::Stats, 1, &[10]),
        logic(Ghost::Mode, 5, &[3]),
        logic(Ghost::Mode, 5, &[1]),
        Carrier::ResultTag {
            words: [0; 2],
            tag: 4,
        },
        Carrier::StopSequence,
        Carrier::Delete(Ghost::IllegalActivity),
        logic(Ghost::Mode, 1, &[47, 48, 50]),
    ]
    .into_iter()
    .map(|c| (1.0, c))
    .collect();
    assert_eq!(
        goal_steps(7, &carriers),
        [
            (1, Chasers::Join(9), PoliceGoals::Chase(7)),
            (2, Chasers::All, PoliceGoals::Search(7)),
            (3, Chasers::All, PoliceGoals::Chase(7)),
            (4, Chasers::All, PoliceGoals::Restore),
            (5, Chasers::All, PoliceGoals::Halted),
            (6, Chasers::Halted, PoliceGoals::Resume),
            (8, Chasers::Restored, PoliceGoals::Resume),
        ]
    );
}

/// The client's plb calls during a pursuit (selectors 1, 4, 8) pass the
/// racer's one limiter (TRACED 0x14462ca20, onActionDetected's pursuit
/// path), the same one as before the pursuit: a VehicleCollision reported
/// on the plb at 1.1 s and remembered passes again at 6.5 s (5.4 s after
/// its last pass, though only 3.4 s after the creation's replay), and a
/// CopSmash charged in the pursuit at 8.2 s leaves its slot in the
/// tracker, which refuses another at 9.0 s (no new pursuit after the end).
/// Inputs are queued just before the tick that takes them.
// Spec: PUR-FIN-LIM-001 (partly: only the CopSmash row, 0.9 s after the pass)
// Spec: PUR-FIN-LIM-005 (partly: asserts the pass 5.4 s after the remembering; no refusal just inside 5 s)
// Spec: PUR-OFF-RPT-001 (partly: calls 8 and 4 only, read through the rise of the fine total (75 and 150).)
#[test]
fn a_plb_call_in_a_pursuit_passes_the_racers_one_limiter() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let mut inputs: Vec<(u64, Claim)> = (1_000..=3_000)
        .step_by(500)
        .map(|t| {
            (
                t,
                Claim::Sighting {
                    cop: cops[0],
                    pursued,
                },
            )
        })
        .collect();
    inputs.push((
        1_100,
        Claim::Plb {
            pursued,
            selector: 8,
        },
    ));
    inputs.push((
        3_100,
        Claim::Plb {
            pursued,
            selector: 4,
        },
    ));
    // 0.9 s after the trigger's CopSmash: the limiter refuses it.
    inputs.push((
        4_000,
        Claim::Input(ClientInput::IllegalActivity { selector: 4 }),
    ));
    inputs.push((
        6_500,
        Claim::Input(ClientInput::IllegalActivity { selector: 8 }),
    ));
    inputs.push((
        8_200,
        Claim::Input(ClientInput::IllegalActivity { selector: 4 }),
    ));
    let mut totals = Vec::new();
    for t in (1_000..=8_200).step_by(50) {
        for (at, c) in inputs.iter().filter(|(at, _)| *at == t) {
            listener.pursuit.inputs.push((*at, *c));
        }
        listener.advance_pursuit(t).unwrap();
        if let Some((s, ..)) = listener.pursuit.session.as_ref() {
            let total = s.pursuit().total_fine();
            if totals.last().map(|(_, x)| *x) != Some(total) {
                totals.push((t, total));
            }
        }
    }
    // The creation (75 + 150), the VehicleCollision and the CopSmash.
    assert_eq!(totals, [(3_100, 225), (6_500, 300), (8_200, 450)]);
    let racer = listener.pursuit.racers.get_mut(&pursued).unwrap();
    assert!(racer.tracker.offence(9.0, Action::CopSmash, 0).is_empty());
}

/// A client call in flight on a ghost deleted by the garage entry's
/// abandon or by a disable is the lane's and is dropped, as one on a ghost
/// the world loop deleted (otherwise it is an unsupported operation).
#[test]
fn a_late_call_after_an_abandon_or_a_disable_is_dropped() {
    for disable in [false, true] {
        let (mut listener, _, pursued, cops) = hosted(1);
        trigger(&mut listener, 1_000, cops[0], pursued);
        listener.advance_pursuit(1_050).unwrap();
        let (_, live, _) = listener.pursuit.session.clone().unwrap();
        if disable {
            listener.disable_pursuit();
        } else {
            listener.abandon_pursuit().unwrap();
        }
        assert!(listener.pursuit.session.is_none());
        let players = listener.players.clone();
        for ghost in [Ghost::IllegalActivity, Ghost::Mode] {
            let id = live.ids[&ghost];
            assert!(players.objects().retired(id), "{ghost:?}");
            let call = client(&[id], 1, 0, 39);
            assert!(
                listener.pursuit_claims_rpc(&players, span(&call)),
                "disable {disable}, {ghost:?}"
            );
        }
        let other = client(&[live.ids[&Ghost::Mode] + 500], 1, 0, 39);
        assert!(!listener.pursuit_claims_rpc(&players, span(&other)));
    }
}

/// A second cop's sighting report during the pursuit goes to the join
/// path: the cop is added to the CopMap (drag ep4: 4355 reported at
/// +18.776, on the map at +18.892), takes the chase pair and is held; a
/// repeated report changes nothing. At heat 1 the join path refuses it
/// (TRACED 0x144635e6a): the CopSmash pursuit, still spotted, takes no
/// join.
// Spec: PUR-COP-JOIN-001 (partly: asserts the chasing cops; the CopMap sent to the client is not asserted.)
// Spec: PUR-COP-JOIN-002 (partly: asserts that the cop is not chasing at heat 1; that no CopMap is sent is not asserted.)
// Spec: PUR-COP-JOIN-004 (partly: asserts only that the number of chasing cops is still 2; nothing about what is sent.)
#[test]
fn a_sighting_in_the_pursuit_joins_the_cop_to_the_chase() {
    let (mut listener, _, pursued, cops) = hosted(2);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    sighting(&mut listener, 1_500, cops[1], pursued);
    listener.advance_pursuit(1_550).unwrap();
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.pursuit().heat(), 1);
    assert_eq!(session.chasing(), &BTreeSet::from([cops[0]]));

    let (mut listener, _, pursued, cops) = hosted(2);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.pursuit().heat(), 2);
    assert_eq!(session.state(), crate::pursuit::State::Active);
    sighting(&mut listener, 2_000, cops[1], pursued);
    listener.advance_pursuit(2_050).unwrap();
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.chasing(), &BTreeSet::from([cops[0], cops[1]]));
    assert_eq!(
        listener.pursuit.chasers,
        BTreeMap::from([
            (cops[0], PoliceGoals::Chase(pursued)),
            (cops[1], PoliceGoals::Chase(pursued)),
        ])
    );
    assert!(listener.pursuit_held_cops().contains(&cops[1]));
    sighting(&mut listener, 2_100, cops[1], pursued);
    listener.advance_pursuit(2_150).unwrap();
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.chasing().len(), 2);
}

/// A cop soft-chasing an AI racer (`pursuit::dispatch` S2) that reports
/// the pursued racer joins the pursuit only when it faces that racer: the
/// join is a branch of startPursuit behind its facing check (TRACED
/// 0x1446358c1-0x1446359c3 before 0x144635dcd). With the racer 10 m behind
/// it the report changes nothing and the cop keeps its soft chase; with
/// the racer 10 m ahead the same cop joins (drag ep4: cop 5147 never
/// joined with racer 401 behind it, cops 1947 and 2859 joined facing it).
/// Before lane-cast the world loop joined every reported cop.
// Spec: PUR-TRG-REF-002 (partly: the same facing check on the join branch, which no scenario states yet, proposal `tailing-cop-join.md`; the behind and ahead rows, not the sideways one)
#[test]
fn a_soft_chasing_cop_joins_the_pursuit_only_when_it_faces_the_racer() {
    use crate::traffic_content::population::tests::racer_car;
    let (mut listener, content, pursued, cops) = hosted(2);
    let connection = HOST_SELECTOR as u8;
    let (_, rival) = racer_car(
        listener.traffic_population.as_ref().unwrap(),
        &mut listener.players,
        &content,
        connection,
        100,
    );
    let (_, at, forward) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_poses()
        .into_iter()
        .find(|(cop, ..)| *cop == cops[1])
        .unwrap();
    let focus = |ahead: f32| {
        Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [
                at[0] + ahead * forward[0],
                at[1] + ahead * forward[1],
                at[2] + ahead * forward[2],
            ],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }])
    };
    listener.pursuit.focus = focus(-10.);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    assert_eq!(session(&listener).pursuit().heat(), 2);
    let players = listener.players.clone();
    let scene = players.objects().scene(COPS_SCENE).unwrap();
    let request = client(&[scene, cops[1], rival.vehicle], 11, 0, 7);
    assert!(listener.pursuit_claims_rpc(&players, span(&request)));
    listener.advance_pursuit(1_100).unwrap();
    let soft = |l: &PlayerListener| {
        l.pursuit_cop_entry(cops[1]).unwrap().state == crate::pursuit::dispatch::State::Soft
    };
    assert!(soft(&listener));
    // The racer behind the soft-chasing cop: no join.
    sighting(&mut listener, 1_500, cops[1], pursued);
    listener.advance_pursuit(1_550).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([cops[0]]));
    assert!(soft(&listener));
    assert!(!listener.pursuit.chasers.contains_key(&cops[1]));
    // The racer ahead of it: the same report joins.
    listener.pursuit.focus = focus(10.);
    sighting(&mut listener, 2_000, cops[1], pursued);
    listener.advance_pursuit(2_050).unwrap();
    assert_eq!(
        session(&listener).chasing(),
        &BTreeSet::from([cops[0], cops[1]])
    );
    assert!(!soft(&listener));
}

/// A join below the heat's CopLimit owes CopJoin (TRACED 0x144635e5b,
/// drag ep4 rows 83387, 96975, 133161: `CopJoin+50` in the join's row):
/// at heat 3 (CopLimit 2) the second cop's join is fined 50 through the
/// racer's limiter, the third cop's (two chasing) is not.
// Spec: PUR-COP-FINE-001 (partly: run at heat 3 (limit 2), which is not a listed row: 50 is charged with one cop chasing and nothing more with two.)
#[test]
fn a_join_below_the_cop_limit_is_fined_cop_join() {
    let (mut listener, _, pursued, cops) = hosted(3);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 14);
    listener.advance_pursuit(1_050).unwrap();
    let total = |l: &PlayerListener| l.pursuit.session.as_ref().unwrap().0.pursuit().total_fine();
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.pursuit().heat(), 3);
    let before = total(&listener);
    sighting(&mut listener, 2_000, cops[1], pursued);
    listener.advance_pursuit(2_000).unwrap();
    assert_eq!(total(&listener), before + 50);
    sighting(&mut listener, 2_100, cops[2], pursued);
    listener.advance_pursuit(2_100).unwrap();
    assert_eq!(total(&listener), before + 50);
    let (session, ..) = listener.pursuit.session.as_ref().unwrap();
    assert_eq!(session.chasing().len(), 3);
}

/// A cop that joined after the plb (named only by a CopMap) and that the
/// ChaseInterface dropped stays held, so a despawn takes only its car and
/// actor and its participant stays until the mode ends, as officially
/// for every dropped cop (drag ep4: 4355 dropped at +71.495, actor and
/// vehicle deleted at +75.796, participant with the mode at row 146013;
/// 5391 and 5386 the same). Before police-r12 it was released at the drop
/// and the traffic deleted its participant with its car (the police-r11
/// fix1 DIVERGENCE of [`Lane::held`]). Here the mode ends by the lane's
/// disable, which deletes its ghosts like an end row.
// Spec: PUR-COP-OUT-005
#[test]
fn a_dropped_cop_that_only_a_cop_map_named_keeps_its_participant_until_the_mode_ends() {
    use crate::traffic_content::population::tests::fill;
    let (mut listener, content, pursued, cops) = hosted(1);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    let mut traffic = listener.traffic_population.take().unwrap();
    let later = fill(
        &mut traffic,
        &mut listener.players,
        &content,
        HOST_SELECTOR as u8,
        100,
        1,
    )[0]
    .participant;
    listener.traffic_population = Some(traffic);
    sighting(&mut listener, 2_000, later, pursued);
    listener.advance_pursuit(2_000).unwrap();
    assert!(listener.pursuit_held_cops().contains(&later));
    // Heat 2 (CopLimit 1): the excess list 2.0 s after the add names the
    // farther cop, beyond Excess(2) = 300 m.
    let session = &mut listener.pursuit.session.as_mut().unwrap().0;
    let distances = BTreeMap::from([(cops[0], 10.0), (later, 400.0)]);
    for walk in 61..=121 {
        assert!(
            session
                .chase_frame(f64::from(walk) / 30., &distances)
                .unwrap()
                .left
                .is_empty()
        );
    }
    let frame = session.chase_frame(122. / 30., &distances).unwrap();
    assert_eq!(frame.left, vec![later]);
    let held = listener.pursuit_held_cops();
    assert!(held.contains(&later), "dropped cop not held: {held:?}");
    assert!(held.contains(&cops[0]));
    // A despawn departs it: car and actor go, the participant stays.
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(later)
        .unwrap();
    let ids = listener
        .players
        .ai_ids(HOST_SELECTOR as u8, 100, key)
        .unwrap();
    let deleted = far_traffic_step(&mut listener, &content, held, [later].into(), 200_000);
    assert!(deleted.contains(&ids.vehicle) && deleted.contains(&ids.actor));
    assert!(
        !deleted.contains(&later),
        "participant deleted with its car"
    );
    assert!(listener.players.objects().get(later).is_some());
    // Still held while the mode lives; the participant goes once it ends.
    let held = listener.pursuit_held_cops();
    assert!(held.contains(&later));
    let deleted = far_traffic_step(&mut listener, &content, held, BTreeSet::new(), 200_050);
    assert!(!deleted.contains(&later));
    listener.disable_pursuit();
    let held = listener.pursuit_held_cops();
    assert!(!held.contains(&later), "{held:?}");
    let deleted = far_traffic_step(&mut listener, &content, held, BTreeSet::new(), 200_100);
    assert!(deleted.contains(&later), "{deleted:?}");
    assert!(listener.players.objects().get(later).is_none());
}

/// A cop the world loop's ChaseInterface drops leaves the escape mode's
/// set, so its S5 hold goes and S6 may despawn it 400 m away (OBSERVED
/// rows, not a client trace: each of drag ep4's 10 drops is followed by
/// the host's selector 46 method 1 naming the cop within 0.2 s, module
/// docs). Before (police-r11
/// fix0 run 1) the hold stayed until the mode's end, so no dropped cop was
/// ever despawnable and drag ep4's pool stayed on its first three cops.
// Spec: PUR-COP-HOLD-002
#[test]
fn a_cop_the_chase_drops_loses_the_escape_modes_hold() {
    use crate::traffic_content::population::tests::place_cop;
    let (mut listener, _, pursued, cops) = hosted(3);
    let (near, far, idle) = (cops[0], cops[1], cops[2]);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (_, at, _) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .find(|(cop, ..)| *cop == near)
        .unwrap();
    let racer = [at[0] + 5., at[1], at[2]];
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: racer,
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    trigger_after_smashes(&mut listener, 1_000, near, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    sighting(&mut listener, 2_000, far, pursued);
    listener.advance_pursuit(2_000).unwrap();
    assert!(session(&listener).chasing().contains(&far), "joined");
    let joined = listener.pursuit_cop_entry(far).unwrap();
    assert_eq!(joined.holds, 1, "{joined:?}");
    // The idle cop is present in the world and closer than either chaser.
    // The excess car is within the normal keep radius (800 m).
    let away = [racer[0] + 401., racer[1], racer[2]];
    let traffic = listener.traffic_population.as_mut().unwrap();
    place_cop(traffic, far, away);
    place_cop(traffic, idle, racer);
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([near, far]));
    assert_eq!(listener.pursuit_cop_entry(idle).unwrap().holds, 0);
    for t in (2_050..=4_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        listener.outbound.entries.clear();
    }
    // Walk 121 marks the extra car. Calls between walks keep both chasers.
    for t in [4_034, 4_050, 4_066] {
        listener.advance_pursuit(t).unwrap();
        assert_eq!(session(&listener).chasing(), &BTreeSet::from([near, far]));
        assert_eq!(listener.pursuit_cop_entry(far).unwrap().holds, 1);
    }
    listener.advance_pursuit(4_067).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([near]));
    assert!(session(&listener).left().contains(&far));
    assert!(listener.pursuit_held_cops().contains(&far));
    assert!(!session(&listener).left().contains(&idle));
    let dropped = listener.pursuit_cop_entry(far).unwrap();
    assert_eq!(dropped.holds, 0, "{dropped:?}");
    assert_eq!(
        listener.pursuit_despawnable_cops(&[(far, away)], &[racer]),
        BTreeSet::from([far])
    );
    // The chasing creation cop keeps its hold.
    assert_eq!(listener.pursuit_cop_entry(near).unwrap().holds, 1);
}

/// lane-cops (drag ep4 from +581.5 s): a chasing cop the escape mode holds
/// keeps its car 400 m and more from every human (TRACED: the despawn
/// 0x144618920 skips a cop with holds; official 8146 stayed in the mode
/// 426-441 m from the racer at +582-+586 s and 416-419 m at +612-+616 s,
/// `grounding/police/poses/drag-ep4.tsv`, and left only at its
/// ChaseInterface drop at +775.4). Its hold goes at the drop, and then S6
/// takes it. Before (police-r12) a CONSTRUCTED vehicle-loss removal took
/// it once its car crossed out from within 400 m: run-fix1's 745 departed
/// at +581.5 and the third cooldown came 112.8 s early.
// Spec: PUR-COP-HOLD-001 (partly: asserts that the held cop at 441 m is not in the set of removable cops and is still chasing; the removal step itself is not run.)
#[test]
fn a_held_chasing_cop_past_400_m_keeps_its_car_until_the_drop() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let cop = cops[0];
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (_, at, _) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .find(|(c, ..)| *c == cop)
        .unwrap();
    let racer = [at[0] + 5., at[1], at[2]];
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: racer,
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    trigger_after_smashes(&mut listener, 1_000, cop, pursued, 4);
    listener.advance_pursuit(1_050).unwrap();
    assert!(session(&listener).chasing().contains(&cop));
    assert_eq!(listener.pursuit_cop_entry(cop).unwrap().holds, 1);
    let close = [racer[0] + 100., racer[1], racer[2]];
    let away = [racer[0] + 441., racer[1], racer[2]];
    for at in [close, away, away, close, away] {
        assert!(
            listener
                .pursuit_despawnable_cops(&[(cop, at)], &[racer])
                .is_empty(),
            "a held cop is never despawned"
        );
    }
    assert_eq!(listener.pursuit_cop_entry(cop).unwrap().holds, 1);
}

/// A surrendered pursuit's fine leaves the bank (TRACED: E1026 ep4's
/// surrender of a Speeding 50 pursuit took 50, 33104 -> 33054): the code 2
/// queues one durable withdrawal of the full fine, with no REP and no
/// grant; an escape queues none (no official escape changes the bank).
/// Before police-r9 the withdrawal was only logged.
// Spec: PUR-RES-REP-010 (partly: only the surrender is asserted (the queued request has no REP credit and no grant); no test asserts that a bust pays no REP.)
// Spec: PUR-SUR-BANK-001 (partly: asserts one queued withdrawal of the whole fine (150), not the bank balance after it; none of the three official rows is used.)
// Spec: PUR-SUR-BANK-003 (partly: asserts that exactly one withdrawal is queued up to 3.0 s after the surrender; the balance after the deletion is not read.)
#[test]
fn a_surrender_takes_its_fine_from_the_bank() {
    use crate::pursuit::session::{SURRENDER_ENTITY, SURRENDER_EVENT};
    let (mut listener, _, pursued, cops) = hosted(1);
    listener.logic = Some(std::sync::Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap()),
        )
        .unwrap(),
    ));
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    let total = listener
        .pursuit
        .session
        .as_ref()
        .unwrap()
        .0
        .pursuit()
        .total_fine();
    assert_eq!(total, 150);
    listener.pursuit.inputs.push((
        3_000,
        Claim::Input(ClientInput::Logic {
            entity: SURRENDER_ENTITY,
            event: SURRENDER_EVENT,
        }),
    ));
    for t in (1_050..=6_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
    }
    let awards: Vec<_> = listener.scoring_state.pending_awards.iter().collect();
    assert_eq!(awards.len(), 1, "{awards:?}");
    assert_eq!(awards[0].participant, pursued);
    assert_eq!(awards[0].withdrawal, Some(150));
    assert_eq!(awards[0].credit.total, 0);
    assert!(awards[0].grants.is_empty());
    assert!(awards[0].event.is_none() && awards[0].story.is_none());
}

/// An escape's REP grant waits 3.5 s after the code 3 (TRACED timing, 18
/// of 18 official escapes at +3.498 to +3.799 s; E1026 ep3 rows 24604 ->
/// 24793 +3.498): nothing is queued in the outcome's frame or on any tick
/// before code 3 + 3.5 s, one grant on the first tick at or after it, even
/// though the end row (+3.6 s) has not deleted the mode yet. Before
/// police-r9 the grant was queued in the outcome's frame.
// Spec: PUR-RES-REP-009 (partly: asserts exactly one queued award with total 100; the row sent to the client, its new total and the categories are not asserted.)
// Spec: PUR-END-003
#[test]
fn an_escape_rep_is_granted_three_and_a_half_seconds_after_the_code_3() {
    let (mut listener, _, pursued, cops) = hosted(1);
    listener.logic = Some(std::sync::Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap()),
        )
        .unwrap(),
    ));
    trigger(&mut listener, 1_000, cops[0], pursued);
    let mut outcome = None;
    for t in (1_050..=120_000).step_by(50) {
        if t == 27_000 {
            assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
            unseen(&mut listener, t, cops[0]);
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        let ended = listener
            .pursuit
            .session
            .as_ref()
            .and_then(|(s, ..)| s.pursuit().result());
        if outcome.is_none()
            && let Some(result) = ended
        {
            assert_eq!(result.outcome, crate::pursuit::Outcome::Evaded);
            // Decided on a host walk of this tick (police-r15: the mode's
            // updates run on the walks, `Host::walk`).
            assert!(
                (t - 50) as f64 / 1000. < result.ended && result.ended <= t as f64 / 1000.,
                "{} in the tick to {t} ms",
                result.ended
            );
            assert!((result.ended * 30.0 - (result.ended * 30.0).round()).abs() < 1e-6);
            outcome = Some(t);
        }
        let Some(code3) = outcome else {
            assert!(listener.scoring_state.pending_awards.is_empty(), "at {t}");
            continue;
        };
        let queued = listener.scoring_state.pending_awards.len();
        if t < code3 + 3_500 {
            assert_eq!(queued, 0, "at {t} ms, code 3 at {code3} ms");
        } else {
            assert_eq!(queued, 1, "at {t} ms, code 3 at {code3} ms");
            assert_eq!(listener.scoring_state.pending_awards[0].credit.total, 100);
            if t >= code3 + 4_000 {
                break;
            }
        }
    }
    assert!(outcome.is_some());
}

/// An escape pays the CopFineTracker's Rep (TRACED `escape_rep`) as one
/// REP grant on the Total keeper (E1026 ep1: `s58` 100 alone after code
/// 3): CopSmash 150 topped up to 500 at the activation, heat 2, Rep 100.
// Spec: PUR-RES-REP-002 (partly: only the heat 2, total 500, REP 100 row is asserted (through the queued award).)
// Spec: PUR-RES-REP-009 (partly: checks the queued award, without asserting the network row or absence of category rows)
#[test]
fn an_escape_credits_its_rep_to_the_total_keeper() {
    let (mut listener, _, pursued, cops) = hosted(1);
    listener.logic = Some(std::sync::Arc::new(
        crate::garage_logic::GarageLogic::from_json_with_reputation(
            &crate::garage_logic::tests::presentation_json(),
            Some(nfs_services::reputation::Thresholds::new(vec![0, 5000]).unwrap()),
        )
        .unwrap(),
    ));
    trigger(&mut listener, 1_000, cops[0], pursued);
    for t in (1_050..=120_000).step_by(50) {
        if t == 27_000 {
            assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
            unseen(&mut listener, t, cops[0]);
        }
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        if listener.pursuit.session.is_none() {
            break;
        }
    }
    let awards: Vec<_> = listener.scoring_state.pending_awards.iter().collect();
    assert_eq!(awards.len(), 1, "{awards:?}");
    assert_eq!(awards[0].participant, pursued);
    assert_eq!(awards[0].credit.total, 100);
    assert_eq!(
        awards[0].grants,
        vec![super::super::scoring::Grant::rep(100)]
    );
    awards[0].check_grants().unwrap();
}

/// The free-roam heat cap is indexed by the outlaw threads the committed
/// story has completed (copslogic PursuitHeatManager
/// MaxHeatPerOutlawThreadUnlocked [4, 8, 8, 15, 15, 15]; Manu Easy: maximum
/// 4 until 316.4 s, 8 from 772.4 s, after `OutlawFMV01` completed outlaw01).
/// A 5,150 total (heat 5 uncapped) creates the mode at heat 4 before the
/// thread completes and at heat 5 after. The old lane always capped at 4.
// Spec: PUR-HEAT-CAP-001 (partly: asserts the heat a 5150 total reaches (4 with no chapter complete, 5 with one), not the range's highest heat (4, 8).)
// Spec: PUR-HEAT-CAP-003 (partly: the completed objectives are stand-in ids, not Outlaw 01's own objectives; asserts the heat a 5150 total reaches (4), not the range.)
// Spec: PUR-HEAT-MAX-001 (partly: the 5150 total is all charged at the creation; no fine is charged while the heat is at its highest, and the total is not asserted.)
#[test]
fn the_heat_cap_follows_the_completed_outlaw_threads() {
    for (completed, heat) in [(&[10u64, 20][..], 4), (&[10, 20, 30][..], 5)] {
        let (mut listener, _, pursued, cops) = hosted(1);
        listener.persistent = Some(std::sync::Arc::new(
            crate::progression::tests::completed_view(completed),
        ));
        trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 50);
        listener.advance_pursuit(1_050).unwrap();
        let (session, ..) = listener.pursuit.session.as_ref().expect("a pursuit");
        assert_eq!(session.pursuit().heat(), heat, "{completed:?}");
    }
}

/// The dispatch manager's soft chase (`pursuit::dispatch` S2/S4; E1026
/// cop 1115: Cops selector 11 `[Cops, 1115, 2134]` at 432.579 s, then
/// `Chase(t2100)` + `LFL(t0, t)` at 432.693 s): a cop's request naming an
/// AI racer's vehicle gives the cop the chase on that racer and the
/// targetless LookForLawbreakers; once the racer is more than 800 m away the cop is
/// released to the wander pair. The old lane dropped the request.
// Spec: PUR-DSP-TAIL-001 (partly: asserts the chase and look-for-lawbreakers orders after the request; the tailing state and the hold are not asserted)
// Spec: PUR-DSP-TAIL-002 (partly: one racer of the traffic population's test helper; the event-opponent row is not run)
// Spec: PUR-DSP-TAIL-005 (partly: one distance, 950 m, shown by the orders changing; no boundary row)
// Spec: PUR-DSP-TAIL-008 (partly: asserts the wander and look-for-lawbreakers orders; the state, the hold count and leaving the tailing set are not asserted)
#[test]
fn a_soft_chase_request_chases_the_racer_until_the_racer_is_beyond_800_m() {
    use crate::traffic_content::population::tests::racer_car;
    use nfs_world::replication::{
        Initial,
        target_goal::{Chase, LookForLawbreakers},
    };
    let (mut listener, content, _, cops) = hosted(1);
    let connection = HOST_SELECTOR as u8;
    let (key, racer) = racer_car(
        listener.traffic_population.as_ref().unwrap(),
        &mut listener.players,
        &content,
        connection,
        100,
    );
    let players = listener.players.clone();
    let scene = players.objects().scene(COPS_SCENE).unwrap();
    let request = client(&[scene, cops[0], racer.vehicle], 11, 0, 7);
    assert!(listener.pursuit_claims_rpc(&players, span(&request)));
    listener.advance_pursuit(1_000).unwrap();
    assert!(
        matches!(
            cop_goals(&listener, cops[0])[..],
            [
                Initial::ChaseTargetGoal(Chase { target, .. }),
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    target: 0,
                    flag: true,
                    ..
                }),
            ] if target == racer.participant
        ),
        "{:?}",
        cop_goals(&listener, cops[0])
    );
    // The racer 900 m away (the cop is within 50 m of the origin).
    let motion = nfs_world::replication::vehicle::chassis::Motion {
        identity: 100f64.to_bits(),
        revision: 2,
        position: [0., 0., 950.],
        quaternion: [0., 0., 0., 1.],
        velocity: [0.; 3],
        angular_velocity: [0.; 3],
    };
    let physics = motion
        .encode(
            [0.; 3],
            &nfs_world::replication::vehicle::chassis::Controls::new(4).unwrap(),
        )
        .unwrap();
    listener
        .players
        .set_ai_vehicle_physics(connection, 100, key, physics)
        .unwrap();
    listener.advance_pursuit(1_050).unwrap();
    assert!(
        matches!(
            cop_goals(&listener, cops[0])[..],
            [
                Initial::WanderGoal(_),
                Initial::LookForLawbreakersGoal(LookForLawbreakers {
                    target: 0,
                    flag: true,
                    ..
                }),
            ]
        ),
        "{:?}",
        cop_goals(&listener, cops[0])
    );
}

/// The game-mode fine calls queued so far.
fn fine_calls(listener: &PlayerListener) -> usize {
    listener
        .outbound
        .entries
        .iter()
        .flat_map(|(_, calls)| calls)
        .filter(|call| {
            matches!(call, nfs_world::participants::HostRpc::GameMode(c)
                if matches!(c.arguments, nfs_world::game_mode::Arguments::Fine { .. }))
        })
        .count()
}

// Spec: PUR-FIN-LIM-010
#[test]
fn the_first_police_collision_observes_the_scenes_five_second_wait() {
    let (mut listener, _, pursued, cops) = hosted(1);
    // Construct a fresh police scene clock; the host and racer already exist.
    listener.pursuit.fine_clock = None;
    for walk in 0..90 {
        publish_walk(&mut listener, walk);
    }
    trigger(&mut listener, 3_000, cops[0], pursued);
    listener.advance_pursuit(3_000).unwrap();
    assert!(listener.pursuit.session.is_none());
    for walk in 91..150 {
        publish_walk(&mut listener, walk);
    }
    // Before PostFrame on the 5.000 s update the clock is still just
    // short of five. Afterwards it passes five for the first time.
    trigger(&mut listener, 5_000, cops[0], pursued);
    listener.advance_pursuit(5_000).unwrap();
    assert!(listener.pursuit.session.is_none());
    trigger(&mut listener, 5_001, cops[0], pursued);
    listener.advance_pursuit(5_001).unwrap();
    let chase = session(&listener);
    assert_eq!(
        chase.pursuit().total_fine(),
        i64::from(crate::pursuit::tests::rules().fine(Action::CopSmash).amount)
    );
}

// Executes: PUR-FIN-LIM-010
// Spec: PUR-FIN-LIM-010
#[test]
fn executes_pur_fin_lim_010() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/police/fine-limits.feature"
        )),
        "PUR-FIN-LIM-010",
        &[
            "Given police have just come on duty",
            "When an officer sees a driver hit a police car three seconds later",
            "Then the collision starts no pursuit",
            "When the officer sees the driver hit a police car after five seconds on the police clock",
            "Then the collision starts a pursuit and the driver owes the collision fine",
        ],
        the_first_police_collision_observes_the_scenes_five_second_wait,
    );
}

/// The pursuit measures a police car where its client's latest report put
/// it, also on a tick with no traffic advance (the advance waits while the
/// outbound queue is busy). Before, the car stood where the last advance
/// left it: Outlaw Drag ep4's fine at +515.5 met a police pose 0.3 s old.
// Spec: PUR-HUD-DST-001 (partly: the nearest car's distance after a report, read from the session; the published property is not decoded)
#[test]
fn the_pursuit_reads_a_police_cars_latest_report_without_a_traffic_advance() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let connection = HOST_SELECTOR as u8;
    let (_, cop, _) = listener.traffic_population.as_ref().unwrap().cop_motions()[0];
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: [cop[0] + 60.0, cop[1], cop[2]],
        velocity: [0.0; 3],
        forward: [1.0, 0.0, 0.0],
    }]);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    listener.advance_pursuit(1_050).unwrap();
    assert!((session(&listener).closest_cop_distance() - 60.0).abs() < 0.01);
    let key = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_key(cops[0])
        .unwrap();
    let mut motion = listener
        .players
        .ai_vehicle_physics(connection, 100, key)
        .unwrap()
        .decode([0.; 3])
        .unwrap();
    motion.position[0] += 40.0;
    motion.revision += 1;
    let physics = motion
        .encode(
            [0.; 3],
            &nfs_world::replication::vehicle::chassis::Controls::new(4).unwrap(),
        )
        .unwrap();
    listener
        .players
        .set_ai_vehicle_physics(connection, 100, key, physics)
        .unwrap();
    // No traffic advance: the outbound queue still holds the pursuit's rows.
    assert!(listener.ai_busy());
    listener.advance_pursuit(1_100).unwrap();
    let distance = session(&listener).closest_cop_distance();
    assert!((distance - 20.0).abs() < 0.01, "{distance}");
}

// Spec: PUR-FIN-LIM-007
#[test]
fn ignoring_the_prompt_charges_and_spends_the_once_per_chase_slot() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let (_, cop, _) = listener.traffic_population.as_ref().unwrap().cop_motions()[0];
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: [cop[0] + 60.0, cop[1], cop[2]],
        velocity: [0.0; 3],
        forward: [1.0, 0.0, 0.0],
    }]);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    let before = session(&listener).pursuit().total_fine();
    assert_eq!(before, 150);
    // The slow driver sees the prompt. Showing it pauses traffic fines.
    assert!(!session(&listener).pursuit().fines_enabled());
    listener.pursuit.focus.as_mut().unwrap()[0].velocity = [20.0, 0.0, 0.0];
    for at in (1_050..=6_000).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(at).unwrap();
        if session(&listener).state() == pursuit::State::Active {
            break;
        }
    }
    let chase = session(&listener);
    assert_eq!(chase.state(), pursuit::State::Active);
    assert_eq!(chase.pursuit().total_fine(), 500);
    let fines: Vec<_> = listener
        .outbound
        .entries
        .iter()
        .flat_map(|(_, calls)| calls)
        .filter_map(|rpc| match rpc {
            nfs_world::participants::HostRpc::GameMode(call) => match call.arguments {
                nfs_world::game_mode::Arguments::Fine {
                    action: 0, amount, ..
                } => Some(i64::from(amount)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(fines, [500 - before]);
    let racer = listener.pursuit.racers.get_mut(&pursued).unwrap();
    assert!(!racer.accepts_fine(6.001, Action::IgnoredSurrender));
    assert_eq!(session(&listener).pursuit().total_fine(), 500);
}

// Executes: PUR-FIN-LIM-007
// Spec: PUR-FIN-LIM-007
#[test]
fn executes_pur_fin_lim_007() {
    crate::feature_steps::example(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/police/fine-limits.feature"
        )),
        "PUR-FIN-LIM-007",
        &[
            "Given police have asked a driver with a $150 collision fine to pull over",
            "When the driver speeds away instead of pulling over",
            "Then police add a $350 fine for ignoring the request and the driver owes $500",
            "Then a second report of ignoring the request adds nothing to that chase",
        ],
        ignoring_the_prompt_charges_and_spends_the_once_per_chase_slot,
    );
}

#[test]
fn starting_a_chase_does_not_repeat_an_already_recorded_ignored_surrender() {
    let (mut listener, _, pursued, cops) = hosted(1);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    let racer = listener.pursuit.racers.get_mut(&pursued).unwrap();
    assert!(racer.accepts_fine(1.001, Action::IgnoredSurrender));

    for at in (1_050..=26_000).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(at).unwrap();
    }
    let chase = session(&listener);
    assert_eq!(chase.state(), pursuit::State::Active);
    assert_eq!(chase.pursuit().total_fine(), 150);
    assert_eq!(fine_calls(&listener), 0);
}

/// The mode charges a collision remembered before the pursuit by calling
/// fineAdd directly. The five-second wait still runs from the collision.
// Spec: PUR-FIN-LIM-005 (partly: checks the total and the two reports at 4.9 and 5.1 seconds; the exact equality is covered in the tracker.)
#[test]
fn charging_a_remembered_collision_does_not_restart_the_wait() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let collision = Claim::Plb {
        pursued,
        selector: 8,
    };
    sighting(&mut listener, 1_000, cops[0], pursued);
    listener.pursuit.inputs.push((1_000, collision));
    listener.advance_pursuit(1_000).unwrap();
    assert!(listener.pursuit.session.is_none());

    for at in (1_050..=6_100).step_by(50) {
        listener.outbound.entries.clear();
        if at == 3_000 {
            trigger(&mut listener, at, cops[0], pursued);
        } else if at % 500 == 0 && at < 3_000 {
            sighting(&mut listener, at, cops[0], pursued);
        }
        if matches!(at, 5_900 | 6_100) {
            listener.pursuit.inputs.push((at, collision));
        }
        listener.advance_pursuit(at).unwrap();
        if matches!(at, 3_000 | 5_900) {
            assert_eq!(session(&listener).pursuit().total_fine(), 225);
            assert_eq!(fine_calls(&listener), 0);
        }
    }
    assert_eq!(session(&listener).pursuit().total_fine(), 300);
    assert_eq!(fine_calls(&listener), 1);
}

/// police-r10 decision 3: drag ep4's CopSmash and VehicleCollision arrive
/// in one client packet (row 74594), the CopSmash creates the mode, and the
/// official creation snapshot holds both (`[(4, 1, 150), (7, 1, 75), (11,
/// 1, 50)]`, row 74601) with no fine call: every fine charged before the
/// new mode's first send travels in its snapshot (no official creation row
/// carries a fine call; the earliest is 0.197 s later).
// Spec: PUR-FIN-TOT-002 (partly: asserts the total of 225 and that no separate fine is sent; ObeyingSpeedLimit is not remembered here and the creation's entries are not read)
// Spec: PUR-TRG-TRG-007 (partly: asserts the total and that no fine message is sent; the creation's fine entries are not read, and the second offence arrives with the trigger, not before it)
#[test]
fn a_fine_in_the_trigger_packet_travels_in_the_creation_snapshot() {
    let (mut listener, _, pursued, cops) = hosted(1);
    sighting(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    for selector in [4, 8] {
        listener
            .pursuit
            .inputs
            .push((1_100, Claim::Plb { pursued, selector }));
    }
    listener.advance_pursuit(1_100).unwrap();
    let (session, ..) = listener.pursuit.session.as_ref().expect("the pursuit");
    assert_eq!(session.pursuit().total_fine(), 225);
    assert_eq!(fine_calls(&listener), 0);
    // A fine after the creation's send is a fine call.
    listener.pursuit.inputs.push((
        1_200,
        Claim::Input(ClientInput::IllegalActivity { selector: 1 }),
    ));
    listener.advance_pursuit(1_200).unwrap();
    assert_eq!(fine_calls(&listener), 1);
}

/// police-r10 decision 7: the plb's selector 2 call is the near-miss
/// (VehicleNearMiss, action 8, 25 with no uplift), claimed on the plb and
/// fined in the pursuit through the racer's limiter (FL_Timer 5 s): manu
/// 1453 row 14254 and the near-miss fines 0.1-0.3 s after each selector 2
/// call.
// Spec: PUR-FIN-AMT-001 (partly: only the VehicleNearMiss row)
// Spec: PUR-FIN-LIM-001 (partly: only the VehicleNearMiss row, 1.5 s after the pass)
// Spec: PUR-OFF-RPT-001 (partly: the near-miss row only, read through the fine total (25) in the tick of the call.)
#[test]
fn the_plb_selector_2_call_is_a_near_miss() {
    let (players, _, _) = world();
    let live = wire::Live {
        ids: [(Ghost::Mode, 2381), (Ghost::IllegalActivity, 2373)].into(),
    };
    // A constructed call with 135 zero argument bits (the official length;
    // the claim reads none of them). The official bytes are claimed in
    // `the_official_near_miss_calls_are_claimed_from_their_chunks`.
    let near = client(&[2373], 2, 0, 135);
    assert_eq!(
        claim(&players, &[], &[], Some(&live), span(&near)),
        Some(Claim::Input(ClientInput::IllegalActivity { selector: 2 }))
    );
    let (mut listener, _, pursued, cops) = hosted(1);
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_000).unwrap();
    let total = |l: &PlayerListener| l.pursuit.session.as_ref().unwrap().0.pursuit().total_fine();
    let created = total(&listener);
    let mut previous = 1_000;
    for (at, expected) in [(1_500, 25), (3_000, 25), (6_600, 50)] {
        for tick in (previous + 50..at).step_by(50) {
            listener.advance_pursuit(tick).unwrap();
        }
        previous = at;
        listener.pursuit.inputs.push((
            at,
            Claim::Input(ClientInput::IllegalActivity { selector: 2 }),
        ));
        listener.advance_pursuit(at).unwrap();
        assert_eq!(total(&listener) - created, expected, "at {at}");
    }
}

/// police-r10 fix0 (review): the official client's near-miss calls, byte
/// for byte as the decoder reassembled them from their Chunk messages
/// (content target 47, 34 bytes; police-r10 `fix0/plbroute-*.tsv`), reach
/// the claim the way `PlayerListener` receives them (`frame::receive`
/// decodes a reassembled message with `assembled_message`, message 47 is
/// kept opaque) and are claimed as plb selector 2 method 0: drag ep2 row
/// 50370 (plb 2373), drag ep4 row 103948 (plb 6315) and manu row 14254
/// (plb 1453). Each carries a 135-bit argument the claim does not read.
#[test]
fn the_official_near_miss_calls_are_claimed_from_their_chunks() {
    let (players, _, _) = world();
    for (plb, hex) in [
        (
            2373,
            "0000000000000000014a2858040000000084e8f0568553d34c7e1f349c7d6aa7c001",
        ),
        (
            6315,
            "000000000000000001c558580400000000852812ce84b76ea47e56ab847e862641fd",
        ),
        (
            1453,
            "0000000000000000012d68580400000000856a04e0853f1cae7dbefae27eb9554802",
        ),
    ] {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let nfs_world::frame::Message::Opaque { index: 47, body } =
            nfs_world::frame::assembled_message(47, &bytes).unwrap()
        else {
            panic!("{plb}: not an opaque message 47");
        };
        assert_eq!(route(body), Some((vec![plb], 2, 0)), "{plb}");
        let live = wire::Live {
            ids: [(Ghost::Mode, 1), (Ghost::IllegalActivity, plb)].into(),
        };
        assert_eq!(
            claim(&players, &[], &[], Some(&live), body),
            Some(Claim::Input(ClientInput::IllegalActivity { selector: 2 })),
            "{plb}"
        );
    }
}

/// A pursuit busted in the world loop: the hosted fixture with the racer
/// standing 5 m from its one cop (both still), created active (four
/// ObjectSmash reports and a CopSmash), so the busting meter fills in 4 s.
/// Returns the listener, the pursued, the cop and the bust's time (ms).
fn busted_in_the_world_loop() -> (PlayerListener, u16, u16, u64) {
    let (mut listener, _, pursued, cops) = hosted(1);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    bust_at_rest(listener, pursued, cops[0], 1_000)
}

fn bust_at_rest(
    mut listener: PlayerListener,
    pursued: u16,
    cop: u16,
    start: u64,
) -> (PlayerListener, u16, u16, u64) {
    let (_, at, _) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .find(|(found, ..)| *found == cop)
        .unwrap();
    listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
        id: pursued,
        position: [at[0] + 5., at[1], at[2]],
        velocity: [0.; 3],
        forward: [1., 0., 0.],
    }]);
    trigger_after_smashes(&mut listener, start, cop, pursued, 4);
    listener.advance_pursuit(start).unwrap();
    assert_eq!(
        session(&listener).state(),
        crate::pursuit::State::Active,
        "created active"
    );
    let mut busted = None;
    for t in (start + 50..=start + 7_000).step_by(50) {
        // The live sender consumes each update; retain the final bust row.
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
        if session(&listener).pursuit().result().is_some() {
            busted = Some(t);
            break;
        }
    }
    let busted = busted.expect("no bust");
    assert_eq!(
        session(&listener).pursuit().result().unwrap().outcome,
        crate::pursuit::Outcome::Busted
    );
    (listener, pursued, cop, busted)
}

/// The outbound entries' positions of the outcome Fire (mode entity 5
/// `[1]`) and of the busted sequence's creation.
fn bust_row_order(listener: &PlayerListener, mode: u16, sequence: u16) -> (usize, usize) {
    use nfs_world::participants::HostRpc;
    let entries = &listener.outbound.entries;
    let outcome = entries
        .iter()
        .position(|(_, calls)| {
            calls.iter().any(|c| {
                matches!(c, HostRpc::Event(f) if f.target.ghost == mode
                    && f.target.entity == 5 && f.events.as_slice() == [1])
            })
        })
        .expect("the outcome fire");
    let created = entries
        .iter()
        .position(|(section, _)| section.records.iter().any(|r| r.id == sequence))
        .expect("the sequence creation");
    (outcome, created)
}

/// police-r11 (police-r8 trace [2], MRO row 30927): the bust row sends
/// the outcome Fire (entity 5 `[1]`) before the busted state's creations
/// (the input lock and the result sequence). Before, one batch of entries
/// put every creation before every call, so the sequence's creation went
/// first and the decode's milestones read `result, outcome` (police-r10
/// run-fix1, won-outlaw-02-busted).
// Spec: PUR-BST-OUT-001 (partly: the fixture's bust is found by polling 50 ms ticks; that it falls in the frame that fills the meter is not asserted.)
// Spec: PUR-BST-SEQ-001 (partly: asserts only that the outcome is sent before the result's creation; the balance, the fine and the phase are not read.)
#[test]
fn the_bust_row_sends_the_outcome_before_the_result_sequence() {
    let (listener, ..) = busted_in_the_world_loop();
    let live = &listener.pursuit.session.as_ref().unwrap().1;
    let mode = live.ids[&Ghost::Mode];
    let sequence = live.ids[&Ghost::BustedSequence];
    let (outcome, created) = bust_row_order(&listener, mode, sequence);
    assert!(
        outcome < created,
        "outcome entry {outcome}, sequence entry {created}"
    );
}

/// police-r11 (police-r8 trace [2]; EBX bustedgamemodestateprefab #7, #2,
/// #3, #10): the bust creates the busted state's input lock on the mode
/// (sub-ID 3, asset (1, 3404, 65), MRO ghost 3091) and halts the racer with
/// a handbrake ScriptedInputGoal its Actor names with `flag_a` set (MRO
/// goal 3090, actor 402); the end row after the client's completion of the
/// stopped sequence deletes the lock and the goal and clears the Actor
/// (`flag_a false, refs_a []`, drag ep3 row 66269).
// Spec: PUR-BST-END-001 (partly: asserts that the handbrake order and the lock go and the racer's actor is cleared on the completion; the result's and the offence tracker's deletion and the list moves are not asserted.)
// Spec: PUR-BST-OUT-004 (partly: the racer has no earlier driving order in the fixture, so its removal is not exercised.)
#[test]
fn a_bust_locks_and_halts_the_racer_until_the_end_row() {
    use nfs_world::replication::{Initial, Update};
    let (mut listener, pursued, _, busted) = busted_in_the_world_loop();
    let actor = |l: &PlayerListener| {
        let id = l
            .players
            .owned_actor(HOST_SELECTOR as u8, 100, pursued)
            .unwrap();
        let Update::Actor(a) = &l.players.objects().get(id).unwrap().current else {
            panic!("not an actor");
        };
        a.clone()
    };
    let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    // The mode's children of sub-ID 3: the lock alone.
    let children: Vec<(u16, (u16, u16, u16))> = listener
        .players
        .objects()
        .iter()
        .filter_map(|(id, object)| match &object.initial {
            Initial::Entity { prefix, .. } if prefix.blueprint == mode && prefix.sub_id == 3 => {
                Some((
                    id,
                    (
                        prefix.asset.bundle,
                        prefix.asset.type_id,
                        prefix.asset.local_index,
                    ),
                ))
            }
            _ => None,
        })
        .collect();
    assert_eq!(children.len(), 1, "the input lock: {children:?}");
    let (lock, asset) = children[0];
    assert_eq!(asset, (1, 3404, 65));
    let halted = actor(&listener);
    assert_eq!(halted.flag_a, Some(true));
    let goals = halted.references_a.clone().unwrap();
    assert_eq!(goals.len(), 1);
    let Initial::ScriptedInputGoal(goal) =
        &listener.players.objects().get(goals[0]).unwrap().initial
    else {
        panic!("not a ScriptedInputGoal");
    };
    assert_eq!(
        (goal.throttle, goal.steering, goal.brake, goal.handbrake),
        (0, 0, 0, 1f32.to_bits())
    );
    // The Stop at tag 4 (+12 s), then the client's completion.
    let mut t = busted;
    while listener.pursuit.session.as_ref().is_some_and(|(s, ..)| {
        !s.finished() && s.pursuit().result().is_some() && t < busted + 12_500
    }) {
        t += 50;
        listener.advance_pursuit(t).unwrap();
    }
    assert!(
        listener.players.objects().get(lock).is_some(),
        "lock kept until the end row"
    );
    listener
        .pursuit
        .inputs
        .push((t + 42, Claim::Input(ClientInput::SequenceCompleted)));
    listener.advance_pursuit(t + 50).unwrap();
    assert!(
        listener.players.objects().get(lock).is_none(),
        "lock deleted"
    );
    assert!(
        listener.players.objects().get(goals[0]).is_none(),
        "goal deleted"
    );
    let released = actor(&listener);
    assert_eq!(released.flag_a, Some(false));
    assert_eq!(released.references_a, Some(vec![]));
}

/// police-r13 fix (TRACED 0x14466bd5a-0x14466bda0; MRO ep3 row 138555,
/// +210.599): a racer who lets the busting meter pass 0.5 and then gets
/// away, so the meter empties, is fined ResistedArrest (1) through the
/// limiter, and the mode's entity 2 `[36]` follows the fine. Before, the
/// meter's `resisted` was dropped and no fine came (police-r13 integ, MRO
/// ep3 26 / 670 short of 550).
// Spec: PUR-BST-MBR-004 (partly: only the distance row, at 35 m, not at the limit 20.0 m.)
// Spec: PUR-BST-MTR-006 (partly: asserts that event 17 is sent, not in which frame.)
// Spec: PUR-BST-RES-001 (partly: asserts the order busting ended, fine, event 36; that all three go out in the frame the meter reaches 0, and the fine's amount, are not asserted.)
#[test]
fn an_emptied_meter_past_half_fines_resisted_arrest_then_fires_36() {
    use nfs_world::participants::HostRpc;
    let (mut listener, _, pursued, cops) = hosted(1);
    listener
        .players
        .create_actor(HOST_SELECTOR as u8, 100, pursued)
        .unwrap();
    let (_, at, _) = listener
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .find(|(cop, ..)| *cop == cops[0])
        .unwrap();
    let focus = |x: f32| {
        Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [at[0] + x, at[1], at[2]],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }])
    };
    listener.pursuit.focus = focus(5.);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
    listener.advance_pursuit(1_000).unwrap();
    assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
    // 0.25/s from the first frame: past 0.5 after 2 s, below the bust.
    for t in (1_050..=3_400).step_by(50) {
        listener.outbound.entries.clear();
        listener.advance_pursuit(t).unwrap();
    }
    assert!(session(&listener).pursuit().result().is_none());
    // The racer gets 30 m away (the cop leaves at 20 m): 0.5/s down.
    listener.pursuit.focus = focus(35.);
    let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    listener.outbound.entries.clear();
    let mut after = Vec::new();
    for t in (3_450..=6_000).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        after.extend(
            listener
                .outbound
                .entries
                .drain(..)
                .flat_map(|(_, calls)| calls),
        );
    }
    let resisted = after
        .iter()
        .position(|c| {
            matches!(c, HostRpc::GameMode(g)
                if matches!(g.arguments, nfs_world::game_mode::Arguments::Fine { action: 1, .. }))
        })
        .expect("the ResistedArrest fine call");
    let ended = after
        .iter()
        .position(|c| {
            matches!(c, HostRpc::Event(f) if f.target.ghost == mode
                && f.target.entity == 1 && f.events.as_slice() == [17])
        })
        .expect("busting ended [17]");
    let fired = after
        .iter()
        .position(|c| {
            matches!(c, HostRpc::Event(f) if f.target.ghost == mode
                && f.target.entity == 2 && f.events.as_slice() == [36])
        })
        .expect("entity 2 [36] after the fine");
    assert!(
        ended < resisted && resisted < fired,
        "{ended} {resisted} {fired}"
    );
}

/// The live pursuit's session.
pub(in crate::net::players) fn session(listener: &PlayerListener) -> &Session {
    &listener.pursuit.session.as_ref().unwrap().0
}

/// police-r13 roadblocks (#409): the world loop runs the RoadblockManager
/// on the pursued racer's record at the pursuit's heat. A Smashable 300 m
/// ahead deploys at the first scan (state 2 on its `D?_Cops` sub-level at
/// its serializer, the wire selector serializer - 1) and charges
/// RoadblockDeploy through the racer's limiter; driving through it charges
/// RoadblockSmash once. Before, the world loop ran no manager: no state
/// call and no roadblock fine (MRO ep3 had 11 deploy and 2 smash fines).
// Spec: PUR-RBL-DPL-001 (partly: asserts one state-2 call to the clients after 0.6 s of frames; the frame of the deploy is not asserted.)
// Spec: PUR-RBL-DPL-002 (partly: asserts the call goes to the Cops sub-level at the selector the server's own lookup gives for serializer 5; that this is the serializer less 1 is not asserted.)
// Spec: PUR-RBL-FINE-001 (partly: asserts the pursuit's fine total grows by at least 50 and a fine call is sent; the frame and the record's count are not asserted.)
// Spec: PUR-RBL-SMASH-001 (partly: asserts the fine total grows by at least 300 and less than 600 after driving through; the frame is not asserted.)
#[test]
fn the_world_loop_deploys_and_fines_the_roadblocks() {
    use nfs_content::pursuit::roadblocks::{District, Kind, Roadblock, Roadblocks, Settings};
    use nfs_world::game_mode::Arguments;
    let (probe, ..) = hosted(1);
    let cops_ghost = probe.players.objects().scene(COPS_SCENE).unwrap();
    let (_, selector) = probe
        .players
        .objects()
        .scene_endpoint(COPS_SCENE, 5)
        .unwrap();
    // Every heat deploys a Smashable (p = 1).
    let settings = Settings {
        update_period: 5.,
        min_distance: 100.,
        max_distance: 600.,
        despawn_timeout: 15.,
        probability: [[1.; 11]; 5],
    };
    let (_, at, _) = probe
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .next()
        .unwrap();
    let start = [at[0] + 5., at[1], at[2]];
    let roadblocks = std::sync::Arc::new(Roadblocks {
        settings,
        districts: vec![District {
            name: "D1_Cops".into(),
            scene: COPS_SCENE,
            roadblocks: vec![Roadblock {
                serializer: 5,
                kind: Kind::Smashable,
                use_facing: false,
                centre: [start[0] + 300., start[1], start[2]],
                forward: [1., 0., 0.],
                radius_squared: 100.,
            }],
        }],
    });
    let (mut listener, _, pursued, cops) = hosted_with(1, Some(roadblocks));
    let focus = |x: f32| {
        Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [x, start[1], start[2]],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }])
    };
    listener.pursuit.focus = focus(start[0]);
    // Active at once (fines are charged only while active), heat 4.
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 30);
    listener.advance_pursuit(1_000).unwrap();
    assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
    assert_eq!(session(&listener).pursuit().heat(), 4);
    let states = |l: &PlayerListener| -> Vec<u32> {
        l.outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .filter_map(|call| match call {
                nfs_world::participants::HostRpc::GameMode(c)
                    if c.target == cops_ghost && c.selector == selector =>
                {
                    match c.arguments {
                        Arguments::Word(state) => Some(state),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect()
    };
    let before = session(&listener).pursuit().total_fine();
    let calls = fine_calls(&listener);
    for t in (1_050..=1_600).step_by(50) {
        listener.advance_pursuit(t).unwrap();
    }
    assert_eq!(states(&listener), [2], "deployed");
    let deployed = session(&listener).pursuit().total_fine();
    assert!(
        deployed >= before + 50,
        "RoadblockDeploy: {before} -> {deployed}"
    );
    assert!(fine_calls(&listener) > calls);
    // Through the roadblock at 50 m a frame, and on.
    let mut x = start[0];
    let mut t = 1_600;
    while x < start[0] + 450. {
        x += 50.;
        t += 50;
        listener.pursuit.focus = focus(x);
        listener.advance_pursuit(t).unwrap();
    }
    let smashed = session(&listener).pursuit().total_fine();
    assert!(
        (smashed - deployed) >= 300 && (smashed - deployed) < 600,
        "one RoadblockSmash: {deployed} -> {smashed}"
    );
}

/// lane-rblk (#409, research note "Pursuit specification" §11.63): the world
/// loop gives the RoadblockManager every AI participant's car, and the
/// scan skips a roadblock with one within MinDistanceToPlayer (TRACED:
/// 0x14474d5f0 walks the manager's participants with 0x144746480, which
/// reads only each one's vehicle). The same Smashable at every heat's p = 1,
/// 265 m ahead of the pursued racer: 60 m from the police car it is never
/// deployed and nothing is fined for it; 160 m from the police car it
/// deploys at the first scan. Proposal:
/// `specs/proposals/roadblocks-ai-vehicles-near-a-site.md`.
#[test]
fn the_world_loop_skips_a_roadblock_beside_an_ai_car() {
    use nfs_content::pursuit::roadblocks::{District, Kind, Roadblock, Roadblocks, Settings};
    use nfs_world::game_mode::Arguments;
    let (probe, ..) = hosted(1);
    let cops_ghost = probe.players.objects().scene(COPS_SCENE).unwrap();
    let (_, selector) = probe
        .players
        .objects()
        .scene_endpoint(COPS_SCENE, 5)
        .unwrap();
    let (_, cop, _) = probe
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .next()
        .unwrap();
    let deployed = |from_cop: f32| -> (Vec<u32>, i64, i64) {
        let centre = [cop[0] + from_cop, cop[1], cop[2]];
        let roadblocks = std::sync::Arc::new(Roadblocks {
            settings: Settings {
                update_period: 5.,
                min_distance: 100.,
                max_distance: 600.,
                despawn_timeout: 15.,
                probability: [[1.; 11]; 5],
            },
            districts: vec![District {
                name: "D1_Cops".into(),
                scene: COPS_SCENE,
                roadblocks: vec![Roadblock {
                    serializer: 5,
                    kind: Kind::Smashable,
                    use_facing: false,
                    centre,
                    forward: [1., 0., 0.],
                    radius_squared: 100.,
                }],
            }],
        });
        let (mut listener, _, pursued, cops) = hosted_with(1, Some(roadblocks));
        listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [centre[0] - 265., centre[1], centre[2]],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }]);
        trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 30);
        listener.advance_pursuit(1_000).unwrap();
        assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
        let before = session(&listener).pursuit().total_fine();
        for t in (1_050..=1_600).step_by(50) {
            listener.advance_pursuit(t).unwrap();
        }
        let states = listener
            .outbound
            .entries
            .iter()
            .flat_map(|(_, calls)| calls)
            .filter_map(|call| match call {
                nfs_world::participants::HostRpc::GameMode(c)
                    if c.target == cops_ghost && c.selector == selector =>
                {
                    match c.arguments {
                        Arguments::Word(state) => Some(state),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        (states, before, session(&listener).pursuit().total_fine())
    };
    let (states, before, after) = deployed(60.);
    assert!(states.is_empty(), "beside the police car: {states:?}");
    assert_eq!(after, before, "no roadblock fine");
    let (states, before, after) = deployed(160.);
    assert_eq!(states, [2], "160 m from the police car");
    assert!(after >= before + 50, "RoadblockDeploy: {before} -> {after}");
}

/// The plb's road query runs once per host update walk (lane-frame, research
/// note "Pursuit specification" §11.48; TRACED: the query manager
/// 0x14469fb90 calls the road query's update 0x1446a0b10 with
/// `dt = interval * f32(1/30)`), and a sighting a tick carries is taken
/// before the walk it arrives by. A racer at 100 mph (above the 70 mph
/// override) from the sighting at 20,000 ms (walk 600) passes
/// SpeedingMinTime (0.25 s, strict) on the plb's eighth walk (8 x f32(1/30)
/// = 0.267; 7 walks are 0.233), walk 607 at 20,233.3 ms: Speeding, a
/// pursuit trigger, creates the mode in the 20,250 ms tick. On 50 ms world
/// ticks (the drive before lane-frame) it came in the 20,300 ms tick.
/// The five earlier ObjectSmash reports put the pursuit above the pull-over
/// heat threshold. The road check starts it after PreSim; the following
/// walk must run HeatEscalation before the driver is charged for ignoring
/// the pull-over request.
// Spec: PUR-ACT-NEW-005 (partly: tests the order of the road trigger and heat activation in the world loop; the recorded $95/$405 example is exercised by the session binding.)
// Spec: PUR-OFF-GEN-002 (partly: shows updates 1/30 s apart inside 50 ms ticks through the tick the pursuit is created in; the counted time is not read and no frame of another length is run.)
// Spec: PUR-OFF-SPD-002 (partly: asserts that a pursuit exists in the tick after the eighth update and not before; that the offence is Speeding is not read.)
#[test]
fn the_plbs_road_query_runs_on_the_update_walks() {
    let (mut listener, _, pursued, cops) = hosted(1);
    let (_car, _network) = road_sighting::driver_on_lane(&mut listener, pursued, 100.0);
    sighting(&mut listener, 20_000, cops[0], pursued);
    for _ in 0..5 {
        listener.pursuit.inputs.push((
            20_000,
            Claim::Plb {
                pursued,
                selector: 1,
            },
        ));
    }
    for t in (20_000..=20_200).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        assert!(listener.pursuit.session.is_none(), "{t}");
    }
    assert!(plb(&listener, pursued).is_some());
    listener.advance_pursuit(20_250).unwrap();
    let chase = session(&listener);
    assert_eq!(chase.state(), crate::pursuit::State::Spotted);
    assert_eq!(chase.pursuit().heat(), 2);
    assert_eq!(chase.pursuit().activated(), None);
    assert_eq!(chase.pursuit().total_fine(), 550);
    listener.advance_pursuit(20_300).unwrap();
    let chase = session(&listener);
    assert_eq!(chase.state(), crate::pursuit::State::Active);
    assert_eq!(
        chase.pursuit().activated(),
        Some(super::super::scoring::walk_ms(608) / 1000.0)
    );
}

/// police-r15 fix0: a tick's field changes and its first calls go in one
/// frame (TT020 ep4's end row: ai_entries put field 14 `{0, 0}` and the
/// list calls a send apart), unless the section creates an object a call
/// names, or the call entry deletes an object the section changes.
#[test]
fn a_ticks_calls_go_in_the_frame_of_its_field_changes() {
    use nfs_world::logic::{EntityRef, Events, Fire};
    let fire = |ghost: u16| {
        nfs_world::participants::HostRpc::Event(Fire {
            target: EntityRef { ghost, entity: 1 },
            events: Events::new(&[3]).unwrap(),
            player: None,
        })
    };
    let record = |id: u16, create: bool| replication::Record {
        id,
        initial: create.then_some(replication::Initial::Actor(replication::ActorInit {
            participant: 7,
            flag_a: true,
            flag_b: true,
            word_a: 4,
            word_b: 65535,
        })),
        update: replication::Update::Actor(replication::ActorUpdate::default()),
    };
    let entries =
        |records, calls, deleted| traffic::ai_entries(records, &[], calls, deleted).unwrap();
    // Updates of the mode, two calls on it and a deletion of another ghost:
    // one entry.
    let merged = calls_beside_records(entries(
        vec![record(50, false)],
        vec![fire(50), fire(50)],
        vec![60],
    ));
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].0.records.len(), 1);
    assert_eq!(merged[0].1, vec![fire(50), fire(50)]);
    assert_eq!(merged[0].0.deleted, vec![60]);
    // A creation a call names stays a frame ahead of the call.
    let created = calls_beside_records(entries(vec![record(50, true)], vec![fire(50)], vec![]));
    assert_eq!(created.len(), 2);
    assert!(created[0].1.is_empty());
    // A deletion of a changed ghost does not join its section.
    let deleting = calls_beside_records(entries(vec![record(50, false)], vec![fire(51)], vec![50]));
    assert_eq!(deleting.len(), 2);
    // Past one frame's calls, only the first group joins.
    let many: Vec<_> = (0..17).map(|_| fire(50)).collect();
    let spilled = calls_beside_records(entries(vec![record(50, false)], many.clone(), vec![]));
    assert_eq!(spilled.len(), 2);
    assert_eq!(spilled[0].1, many[..15]);
    assert_eq!(spilled[1].1, many[15..]);
    // Calls alone are left as they are.
    assert_eq!(
        calls_beside_records(entries(vec![], vec![fire(50)], vec![])),
        entries(vec![], vec![fire(50)], vec![])
    );
}

/// police-r15 fix1 (review police-r15-1 defect 1): `ai_entries` sizes its
/// record sections without calls, so a full last section and a frame of
/// calls together can pass `MAX_REPLICATION_FRAME_BITS`, which closes the
/// world (E1191). Every entry `calls_beside_records` returns is admitted as
/// the session measures it, and an oversized merge leaves the calls whole
/// in their own entry.
#[test]
fn a_ticks_calls_join_its_records_only_when_the_entry_still_fits() {
    use nfs_world::logic::{EntityRef, Events, Fire};
    let fire = |ghost: u16| {
        nfs_world::participants::HostRpc::Event(Fire {
            target: EntityRef { ghost, entity: 1 },
            events: Events::new(&[3, 47, 48, 50]).unwrap(),
            player: None,
        })
    };
    // Created actors no call names (a creation a call names stays a frame
    // ahead anyway).
    let record = |id: u16| replication::Record {
        id,
        initial: Some(replication::Initial::Actor(replication::ActorInit {
            participant: 7,
            flag_a: true,
            flag_b: true,
            word_a: 4,
            word_b: 65535,
        })),
        update: replication::Update::Actor(replication::ActorUpdate::default()),
    };
    let calls: Vec<_> = (0..15).map(|n| fire(1000 + n)).collect();
    let records = |count: u16| (0..count).map(|n| record(100 + n)).collect::<Vec<_>>();
    let sections = |count: u16| {
        traffic::ai_entries(records(count), &[], vec![], vec![])
            .unwrap()
            .len()
    };
    // The most records one section holds: the last section of that count
    // is full to `OUTBOUND_FRAME_BITS - 104` less one record.
    let mut full = 1;
    while sections(full * 2) == 1 {
        full *= 2;
    }
    let (mut low, mut high) = (full, full * 2);
    while high - low > 1 {
        let mid = (low + high) / 2;
        if sections(mid) == 1 {
            low = mid
        } else {
            high = mid
        }
    }
    let mut refused = 0;
    for count in [1, low / 2, low - 1, low, high, low + high - 1] {
        let entries = traffic::ai_entries(records(count), &[], calls.clone(), vec![]).unwrap();
        let last_records = entries
            .iter()
            .rposition(|(s, _)| !s.records.is_empty())
            .unwrap();
        let merged = calls_beside_records(entries.clone());
        for (section, calls) in &merged {
            assert!(
                entry_admitted(section, calls),
                "{count} records: an entry of {} records and {} calls does not fit",
                section.records.len(),
                calls.len()
            );
        }
        if merged.len() == entries.len() {
            refused += 1;
            // The calls stay whole, after the records.
            assert_eq!(merged[last_records + 1].1, calls);
        } else {
            assert_eq!(merged[last_records].1, calls);
        }
    }
    // The bound was reached: the full sections keep their calls apart,
    // the small ones take them.
    assert!(refused > 0 && refused < 6, "{refused}");
}

/// police-r15 fix1 (review police-r15-1 defect 8): the mode is created on
/// the walk that read its trigger, so its root start word (and every timer
/// start counted from it) is that walk's host clock, and the walks after it
/// in the same tick run on it. Before, the session started at the tick's
/// time, up to a walk after the walk that raised the trigger.
// Spec: PUR-TRG-TRG-005
#[test]
fn the_pursuit_is_created_on_the_walk_that_read_its_trigger() {
    let (mut listener, _, pursued, cops) = hosted(1);
    listener.advance_pursuit(950).unwrap();
    // Read on walk 31 (1033.3 ms), the tick at 1050 ms.
    trigger(&mut listener, 1_010, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    let walk = super::super::scoring::walk_ms(31) / 1000.0;
    assert_eq!(session(&listener).pursuit().created(), walk);
    // The opening snapshot is taken at the outgoing pass, after this walk.
    // The client adds age to start to recover the time of the snapshot.
    let root = listener
        .outbound
        .entries
        .iter()
        .flat_map(|(section, _)| &section.records)
        .find_map(|record| match &record.initial {
            Some(replication::Initial::Entity { fields, .. }) => match fields.first()? {
                replication::entity::Initial::GameModeRoot(root) => Some(root),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    assert_eq!(f64::from_bits(root.start), walk);
    assert_eq!(f32::from_bits(root.age), (1.050 - walk) as f32);
    // On walk 30 (1000 ms): created there; walk 31 of the same tick runs
    // on it (the host frame's clock is past the creation).
    let (mut listener, _, pursued, cops) = hosted(1);
    listener.advance_pursuit(950).unwrap();
    trigger(&mut listener, 1_000, cops[0], pursued);
    listener.advance_pursuit(1_050).unwrap();
    assert_eq!(
        session(&listener).pursuit().created(),
        super::super::scoring::walk_ms(30) / 1000.0
    );
}

// Spec: PUR-ESC-002 (partly: the hidden time uses the visibility available at that frame)
#[test]
fn a_visibility_report_only_affects_walks_after_its_datagram_arrives() {
    let hidden = |received_ms| {
        let (mut listener, _, pursued, cops) = hosted(1);
        trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
        for at in (1_000..=12_000).step_by(50) {
            listener.advance_pursuit(at).unwrap();
        }
        let mode = listener.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
        let players = listener.players.clone();
        let lost = client(&[mode, cops[0]], 46, 3, 7);
        listener.world_ms = 12_000;
        listener.received_ms = Some(received_ms);
        assert!(listener.pursuit_claims_rpc(&players, span(&lost)));
        listener.received_ms = None;
        listener.advance_pursuit(12_050).unwrap();
        session(&listener).host().hidden()
    };
    // Both datagrams arrive between world ticks. The simulation walk at
    // 12,033.333 ms must observe only the one received at 12,033 ms.
    assert!(hidden(12_033) < hidden(12_034));
}

// Spec: PUR-SUR-REQ-005 (partly: the request keeps its receipt time for the next frame)
#[test]
fn logic_events_keep_their_datagrams_arrival_time() {
    let (mut listener, _, _, _) = hosted(1);
    listener.world_ms = 1_000;
    listener.received_ms = Some(1_041);
    let event = Claim::Input(ClientInput::Logic {
        entity: 2,
        event: 3_762_967,
    });
    listener.pursuit_logic(vec![event]);
    assert_eq!(listener.pursuit.inputs, [(1_041, event)]);
}

/// police-r15 fix1 (review police-r15-1 defect 9): the world loop steps the
/// live session inside its walk loop, so a fine the pursued's plb raises on
/// a walk before the walk its cooldown starts on, in the same tick, is
/// decided on its walk and charged. Decided at the tick's end, after the
/// cooldown, it would charge nothing (fines are off in the cooldown).
// Spec: PUR-FIN-GATE-005 (partly: only the fine raised before the cooldown's frame is asserted (charged); none after it)
#[test]
fn the_world_loop_charges_a_plb_fine_raised_before_the_cooldowns_walk_in_its_tick() {
    let run = |fine: Option<u64>, until: Option<u64>| {
        let (mut listener, _, pursued, cops) = hosted(1);
        trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 4);
        listener.advance_pursuit(1_050).unwrap();
        listener.pursuit.inputs.push((
            2_100,
            Claim::Input(ClientInput::Visibility {
                method: 3,
                participant: cops[0],
            }),
        ));
        for t in (2_100..=40_000).step_by(50) {
            if fine == Some(t) {
                // A VehicleCollision on the plb, read on the tick's first
                // walk (1 ms after the previous tick).
                listener.pursuit.inputs.push((
                    t - 49,
                    Claim::Plb {
                        pursued,
                        selector: 8,
                    },
                ));
            }
            listener.advance_pursuit(t).unwrap();
            if until == Some(t)
                || (until.is_none()
                    && session(&listener).state() == crate::pursuit::State::Cooldown)
            {
                return (
                    t,
                    session(&listener).pursuit().total_fine(),
                    session(&listener).state(),
                );
            }
        }
        panic!("no cooldown");
    };
    let (cooled, before, _) = run(None, None);
    // The cooldown starts on a walk after the tick's first moment.
    let (_, charged, state) = run(Some(cooled), Some(cooled));
    assert_eq!(state, crate::pursuit::State::Cooldown);
    assert!(
        charged > before,
        "{charged} after the fine, {before} without it"
    );
}

fn publish_walk(listener: &mut PlayerListener, walk: u64) {
    listener.outbound.entries.clear();
    listener
        .advance_pursuit((walk * 1000).div_ceil(30))
        .unwrap();
}

fn gauge_readings(section: &Section, mode: u16, field: usize) -> impl Iterator<Item = f32> + '_ {
    use nfs_world::replication::{Update, entity};
    section.records.iter().filter_map(move |record| {
        if record.id != mode {
            return None;
        }
        let Update::Entity { fields, .. } = &record.update else {
            return None;
        };
        match fields.get(field)? {
            Some(entity::Update::FloatProperty(Some(bits))) => Some(f32::from_bits(*bits)),
            _ => None,
        }
    })
}

mod arrest_announcements;
mod arrest_meter;
mod cooldown_progress;
pub(in crate::net::players) mod course_focus;
mod distance;
mod escape_distance;
mod event_bust;
mod event_release;
mod instance_patrol_resume;
mod outlaw_heat;
mod patrol_after_arrest;
mod police_map;
mod race_arrest;
mod road_sighting;
mod searchlight;
mod siren;
mod spotter_gone;

mod late_start;
mod opening_publication;
mod queue_order;

/// lane-sched (#409, research note "Pursuit specification" §11.64): a
/// replay's RECORDED INPUT (`pursuit::roadblocks::recorded`) decides the
/// world loop's roadblock deployments in place of its own roll and of its
/// own AI cars. Two Smashables ahead of the pursued racer at every heat's
/// p = 1, the first 60 m from the police car: the server's own roll never
/// deploys the first (the AI car) and deploys the second at the first scan.
/// With recorded decisions for the pursuit naming only the first, 2 s after
/// the pursuit's creation and removed 4 s after it, the second is never
/// deployed and the first deploys in the scan nearest 2 s, is fined once,
/// and is removed at its recorded removal. Pursuit time runs from the first
/// frame the manager sees the live pursuit, the frame after the trigger's
/// (1,050 ms here). Proposal:
/// `specs/proposals/roadblocks-recorded-decisions-in-a-replay.md`.
#[test]
fn the_world_loop_takes_roadblock_deployments_from_recorded_decisions() {
    use crate::pursuit::roadblocks::recorded::{Decision, Decisions, Pursuit};
    use nfs_content::pursuit::roadblocks::{District, Kind, Roadblock, Roadblocks, Settings};
    use nfs_world::game_mode::Arguments;
    let (probe, ..) = hosted(1);
    let cops_ghost = probe.players.objects().scene(COPS_SCENE).unwrap();
    let selector = |serializer| {
        probe
            .players
            .objects()
            .scene_endpoint(COPS_SCENE, serializer)
            .unwrap()
            .1
    };
    let (beside, apart) = (selector(5), selector(6));
    let (_, cop, _) = probe
        .traffic_population
        .as_ref()
        .unwrap()
        .cop_motions()
        .into_iter()
        .next()
        .unwrap();
    let block = |serializer, from_cop: f32| Roadblock {
        serializer,
        kind: Kind::Smashable,
        use_facing: false,
        centre: [cop[0] + from_cop, cop[1], cop[2]],
        forward: [1., 0., 0.],
        radius_squared: 100.,
    };
    // `(milliseconds, wire selector, state)` of every roadblock state call.
    let run = |recorded: Option<Decisions>| -> (Vec<(u64, u16, u32)>, i64) {
        let roadblocks = std::sync::Arc::new(Roadblocks {
            settings: Settings {
                update_period: 5.,
                min_distance: 100.,
                max_distance: 600.,
                despawn_timeout: 15.,
                probability: [[1.; 11]; 5],
            },
            districts: vec![District {
                name: "D1_Cops".into(),
                scene: COPS_SCENE,
                roadblocks: vec![block(5, 60.), block(6, 160.)],
            }],
        });
        let (listener, _, pursued, cops) = hosted_with(1, Some(roadblocks));
        let mut listener = listener.with_recorded_roadblocks(recorded.map(std::sync::Arc::new));
        listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: [cop[0] - 205., cop[1], cop[2]],
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }]);
        trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 30);
        listener.advance_pursuit(1_000).unwrap();
        assert_eq!(session(&listener).state(), crate::pursuit::State::Active);
        let before = session(&listener).pursuit().total_fine();
        let mut states = Vec::new();
        let mut seen = 0;
        for t in (1_050..=6_000).step_by(50) {
            listener.advance_pursuit(t).unwrap();
            let calls: Vec<_> = listener
                .outbound
                .entries
                .iter()
                .flat_map(|(_, calls)| calls)
                .filter_map(|call| match call {
                    nfs_world::participants::HostRpc::GameMode(c) if c.target == cops_ghost => {
                        match c.arguments {
                            Arguments::Word(state) => Some((c.selector, state)),
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .collect();
            states.extend(
                calls[seen..]
                    .iter()
                    .map(|&(selector, state)| (t, selector, state)),
            );
            seen = calls.len();
        }
        (states, session(&listener).pursuit().total_fine() - before)
    };
    let (own, own_fines) = run(None);
    assert_eq!(own, [(1_500, apart, 2)], "the server's own roll");
    assert!(own_fines >= 50);

    let decisions = Decisions::new(vec![Some(Pursuit {
        decisions: vec![Decision {
            at: 2.,
            until: 4.,
            district: 0,
            serializer: 5,
        }],
        standing: Vec::new(),
    })])
    .unwrap();
    let (states, fines) = run(Some(decisions));
    assert_eq!(
        states,
        [(3_000, beside, 2), (5_050, beside, 1)],
        "the recorded decision and its recorded removal, nothing else"
    );
    assert!(fines >= 50, "RoadblockDeploy: {fines}");
}

/// RECORDED INPUT of a replay (`pursuit::others`), through the world loop.
/// A cop another racer's pursuit holds is not joined by a sighting (TRACED
/// 0x144635bb2; OBSERVED drag ep4 row 117445), is held by that pursuit's
/// mode (S5: holds 1) and joins on the same report once that pursuit has
/// ended. A cop of this pursuit that another racer's pursuit then takes
/// leaves the mode (TRACED 0x144635bbb-0x144635c4a; OBSERVED drag ep4 row
/// 96415) and stays held by the other mode, so S6 cannot despawn it. The
/// loop's own tally counts each step.
// No approved or draft scenario yet: proposal `specs/proposals/other-racers-pursuits.md`, scenarios PUR-COP-JOIN-OTH-001 and PUR-COP-OUT-OTH-001.
#[test]
fn a_cop_another_racers_pursuit_holds_is_not_joined_and_a_taken_one_leaves_the_mode() {
    let (mut listener, _, pursued, cops) = hosted(3);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 14);
    listener.advance_pursuit(1_050).unwrap();
    let held = |cop| crate::pursuit::others::Input {
        held: vec![crate::pursuit::others::Held { cop, racer: 108 }],
        kept: vec![],
    };
    let kept = |cops: &[u16]| crate::pursuit::others::Input {
        held: vec![],
        kept: cops.to_vec(),
    };
    let holds = |l: &PlayerListener, cop| l.pursuit_cop_entry(cop).unwrap().holds;
    assert_eq!(holds(&listener, cops[1]), 0);
    listener.set_recorded_other_pursuits(held(cops[1]));
    sighting(&mut listener, 2_000, cops[1], pursued);
    listener.advance_pursuit(2_050).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([cops[0]]));
    assert_eq!(holds(&listener, cops[1]), 1);
    // The other pursuit ends: its hold goes and the same report joins.
    // Between two pursuits the recording's host keeps the released cop:
    // S6 does not despawn it, however far it is from this world's human,
    // and does once the input no longer names it.
    listener.set_recorded_other_pursuits(kept(&[cops[1]]));
    listener.advance_pursuit(2_400).unwrap();
    assert_eq!(holds(&listener, cops[1]), 0);
    let far = [(cops[1], [9_000., 0., 9_000.])];
    assert!(
        listener
            .pursuit_despawnable_cops(&far, &[[0.; 3]])
            .is_empty()
    );
    listener.set_recorded_other_pursuits(kept(&[]));
    listener.advance_pursuit(2_450).unwrap();
    assert_eq!(
        listener.pursuit_despawnable_cops(&far, &[[0.; 3]]),
        BTreeSet::from([cops[1]])
    );
    sighting(&mut listener, 2_500, cops[1], pursued);
    listener.advance_pursuit(2_550).unwrap();
    assert_eq!(
        session(&listener).chasing(),
        &BTreeSet::from([cops[0], cops[1]])
    );
    assert_eq!(holds(&listener, cops[1]), 1);
    // Another racer's new pursuit takes it from this one.
    listener.set_recorded_other_pursuits(held(cops[1]));
    listener.advance_pursuit(3_000).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([cops[0]]));
    assert!(session(&listener).left().contains(&cops[1]));
    assert!(!listener.pursuit.chasers.contains_key(&cops[1]));
    assert_eq!(holds(&listener, cops[1]), 1);
    assert!(
        listener
            .pursuit_despawnable_cops(&[(cops[1], [9_000., 0., 9_000.])], &[[0.; 3]])
            .is_empty()
    );
    // Its later sighting does not bring it back while it is held.
    sighting(&mut listener, 3_100, cops[1], pursued);
    listener.advance_pursuit(3_150).unwrap();
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([cops[0]]));
    assert_eq!(
        listener.other_pursuits_tally().unwrap(),
        crate::pursuit::others::Tally {
            taken: 2,
            left_own_pursuit: 1,
            sightings_not_joined: 2,
            released: 1,
            gone_while_held: 0,
            held: 1,
            kept: 1,
            kept_ended: 1,
            keeping: 0,
        }
    );
}

/// Without the recorded input (every start of the server itself) no other
/// pursuit is consulted: no tally exists and a sighting joins as before.
// Spec: PUR-COP-FINE-001 (partly: only that the second cop's sighting joins)
#[test]
fn without_the_recorded_input_no_other_pursuit_is_consulted() {
    let (mut listener, _, pursued, cops) = hosted(3);
    trigger_after_smashes(&mut listener, 1_000, cops[0], pursued, 14);
    listener.advance_pursuit(1_050).unwrap();
    assert!(listener.other_pursuits_tally().is_none());
    sighting(&mut listener, 2_000, cops[1], pursued);
    listener.advance_pursuit(2_050).unwrap();
    assert_eq!(
        session(&listener).chasing(),
        &BTreeSet::from([cops[0], cops[1]])
    );
    assert_eq!(listener.pursuit_cop_entry(cops[1]).unwrap().holds, 1);
    assert!(listener.other_pursuits_tally().is_none());
}

/// RECORDED INPUT of a replay (`pursuit::host_motion`), through the world
/// loop's own entry. Two cops chase at heat 2 (cop limit 1, excess
/// distance 300 m) and the client's last report has the far one 401 m
/// from the racer. Without the input the ChaseInterface drops it on the
/// walk after the excess list names it, as today. With the recording's
/// host having the same car 100 m from the racer (it simulated the car
/// itself and the recording's client sent no report), the pursuit reads
/// that position and keeps the cop; once the recorded motion takes the car
/// beyond the excess distance the same rule drops it; the dispatch
/// manager's despawn (S6) leaves the dropped cop alone while the
/// recording's host still simulates its car and takes it once the input
/// no longer names it. The server's own count names each sample taken. OBSERVED in drag ep4: officer 5698's car
/// 7185, host rows 92298 to 92582, dropped in the host's send at +349.095 s
/// (row 92515) after officer 8146 joined at +346.999 s.
// No approved or draft scenario yet: proposal `specs/proposals/host-motion-of-police-cars-in-a-replay.md`, scenario PUR-COP-DROP-HOST-001.
#[test]
fn the_pursuit_keeps_a_cop_whose_car_has_recorded_host_motion() {
    use crate::pursuit::host_motion::{Sample, Tally};
    let connection = HOST_SELECTOR as u8;
    // The chase up to the walk that drops the far cop today: whether it
    // still chases then, and the listener.
    let run = |recorded: Option<f32>| {
        let (mut listener, _, pursued, cops) = hosted(2);
        let (near, far) = (cops[0], cops[1]);
        listener
            .players
            .create_actor(connection, 100, pursued)
            .unwrap();
        let (_, at, _) = listener
            .traffic_population
            .as_ref()
            .unwrap()
            .cop_motions()
            .into_iter()
            .find(|(cop, ..)| *cop == near)
            .unwrap();
        let racer = [at[0] + 5., at[1], at[2]];
        listener.pursuit.focus = Some(vec![crate::traffic_content::population::Focus {
            id: pursued,
            position: racer,
            velocity: [0.; 3],
            forward: [1., 0., 0.],
        }]);
        trigger_after_smashes(&mut listener, 1_000, near, pursued, 4);
        listener.advance_pursuit(1_050).unwrap();
        sighting(&mut listener, 2_000, far, pursued);
        listener.advance_pursuit(2_000).unwrap();
        assert_eq!(session(&listener).chasing(), &BTreeSet::from([near, far]));
        // The client's last report of the far cop's car: 401 m away.
        let key = listener
            .traffic_population
            .as_ref()
            .unwrap()
            .cop_key(far)
            .unwrap();
        let motion = nfs_world::replication::vehicle::chassis::Motion {
            identity: 100f64.to_bits(),
            revision: 2,
            position: [racer[0] + 401., racer[1], racer[2]],
            quaternion: [0., 0., 0., 1.],
            velocity: [0.; 3],
            angular_velocity: [0.; 3],
        };
        let physics = motion
            .encode(
                [0.; 3],
                &nfs_world::replication::vehicle::chassis::Controls::new(4).unwrap(),
            )
            .unwrap();
        listener
            .players
            .set_ai_vehicle_physics(connection, 100, key, physics)
            .unwrap();
        let sample = move |row, away: f32| Sample {
            cop: far,
            row,
            position: [racer[0] + away, racer[1], racer[2]],
            quaternion: [0., 0., 0., 1.],
            velocity: [0.; 3],
        };
        if let Some(away) = recorded {
            let tally = listener.set_recorded_host_motion(&[sample(92_298, away)]);
            assert_eq!(
                tally,
                Tally {
                    taken: 1,
                    standing: 1,
                    ..Tally::default()
                }
            );
        }
        for t in (2_050..=4_050).step_by(50).chain([4_066, 4_067]) {
            listener.advance_pursuit(t).unwrap();
            listener.outbound.entries.clear();
        }
        let chases = session(&listener).chasing().contains(&far);
        (listener, chases, near, far, sample)
    };

    // Without the input: dropped as today, and nothing was counted.
    let (listener, chases, near, far, _) = run(None);
    assert!(!chases, "the client's report has it 401 m away");
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([near]));
    assert!(session(&listener).left().contains(&far));
    assert_eq!(listener.pursuit.host_motion, Tally::default());

    // With the recorded host motion 100 m away: kept.
    let (mut listener, chases, near, far, sample) = run(Some(100.));
    assert!(chases, "the recording's host has it 100 m away");
    assert_eq!(session(&listener).chasing(), &BTreeSet::from([near, far]));
    // The host's own motion takes it 401 m away: the same rule drops it.
    let tally = listener.set_recorded_host_motion(&[sample(92_515, 401.)]);
    assert_eq!(tally.taken, 2);
    assert!(!session(&listener).left().contains(&far));
    for t in (4_100..=6_200).step_by(50) {
        listener.advance_pursuit(t).unwrap();
        listener.outbound.entries.clear();
    }
    assert!(!session(&listener).chasing().contains(&far));
    assert!(session(&listener).left().contains(&far));
    assert!(!session(&listener).left().contains(&near));
    // Dropped, no hold left, 401 m from this world's only human: S6 would
    // despawn it, but the recording's host still simulates the car (its
    // own S6, measured against its own humans, had not despawned it).
    let at = sample(0, 401.).position;
    let racer = sample(0, 0.).position;
    assert_eq!(listener.pursuit_cop_entry(far).unwrap().holds, 0);
    assert!(
        listener
            .pursuit_despawnable_cops(&[(far, at)], &[racer])
            .is_empty()
    );
    // The input stops naming the car: S6 runs on it as on any other.
    let tally = listener.set_recorded_host_motion(&[]);
    assert_eq!(
        listener.pursuit_despawnable_cops(&[(far, at)], &[racer]),
        BTreeSet::from([far])
    );
    assert_eq!(
        tally,
        Tally {
            taken: 2,
            ended: 1,
            ..Tally::default()
        }
    );
}

// Spec: LCH-DIA-006 (partly: checks the traced diagnostic fields and their timing)
#[test]
fn live_escape_samples_explain_a_held_timer_and_a_loss_of_sight_without_flooding_the_log() {
    let (mut driver, _, racer, cops) = hosted(1);
    let officer = cops[0];
    let output = crate::diagnostics::testing::capture(|| {
        trigger_after_smashes(&mut driver, 1000, officer, racer, 4);
        driver.advance_pursuit(1000).unwrap();
        unseen(&mut driver, 1100, officer);
        for walk in 33..360 {
            publish_walk(&mut driver, walk);
        }
        // Sample again without stepping the simulation. Its clock must keep the last walk.
        driver.pursuit.log_escape(15_000, Vec::new());
    });
    let records = crate::diagnostics::testing::records(&output, "pursuit.escape_sample");
    assert!((3..=10).contains(&records.len()), "{}", records.len());
    let first = &records[0]["fields"];
    assert_eq!(first["participant"], racer);
    assert_eq!(first["holds"]["initial_delay"], true);
    assert!(records.iter().any(|r| {
        r["fields"]["officers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|cop| cop["id"] == officer && cop["sight"] == "lost")
    }));
    let cooldown = records
        .iter()
        .find(|r| r["fields"]["phase"] == "cooldown")
        .unwrap();
    assert_eq!(cooldown["fields"]["hidden_seconds_left"], 0.0);
    assert_eq!(cooldown["fields"]["mode"], first["mode"]);
    let last = &records.last().unwrap()["fields"];
    assert_eq!(last["world_ms"], 15_000);
    assert_eq!(
        last["host_frame_ms"],
        (359_f64 * 1000.0 / 30.0).round() as u64
    );
    assert!(
        cooldown["fields"]["host_frame_ms"].as_u64().unwrap()
            < last["host_frame_ms"].as_u64().unwrap()
    );
}

/// A full set and clear can arrive between two periodic escape samples.
// Spec: LCH-DIA-008
#[test]
fn executes_lch_dia_008() {
    let (mut driver, _, racer, cops) = hosted(1);
    let officer = cops[0];
    trigger_after_smashes(&mut driver, 1000, officer, racer, 4);
    driver.advance_pursuit(1000).unwrap();
    let mode = driver.pursuit.session.as_ref().unwrap().1.ids[&Ghost::Mode];
    let reports = [
        (1100, 2, officer, "sees", "applied"),
        (1105, 4, officer, "spotter_set", "applied"),
        (1171, 4, 0, "spotter_clear", "applied"),
        (1200, 3, u16::MAX, "lost", "not_listed"),
        (1210, 7, officer, "unknown", "refused"),
    ];
    let output = crate::diagnostics::testing::capture(|| {
        for (at, method, participant, _, _) in reports {
            driver.pursuit.inputs.push((
                at,
                Claim::Input(ClientInput::Visibility {
                    method,
                    participant,
                }),
            ));
        }
        driver.advance_pursuit(1250).unwrap();
        driver.advance_pursuit(1300).unwrap();
    });
    let rows = crate::diagnostics::testing::records(&output, "pursuit.visibility_report");
    assert_eq!(rows.len(), reports.len());
    for (row, (at, method, target, report, outcome)) in rows.iter().zip(reports) {
        let fields = &row["fields"];
        assert_eq!(fields["participant"], racer);
        assert_eq!(fields["mode"], mode);
        assert_eq!(fields["method"], method);
        assert_eq!(fields["world_ms"], at);
        assert_eq!(
            fields["officer"].as_u64(),
            (target != 0).then_some(u64::from(target))
        );
        assert_eq!(fields["report"], report);
        assert_eq!(fields["outcome"], outcome);
    }
    assert_eq!(rows.last().unwrap()["fields"]["reason"], "range");
}

/// A deferred publication must produce its visibility decisions exactly once on retry.
// Spec: LCH-DIA-008
#[test]
fn also_lch_dia_008() {
    let (mut driver, _, racer, cops) = hosted(2);
    trigger_after_smashes(&mut driver, 1000, cops[0], racer, 4);
    driver.advance_pursuit(1000).unwrap();
    // A due publication cannot fit, so this pass will be retried.
    let queued = driver.outbound.entries.front().unwrap().clone();
    while driver.outbound.entries.len() < MAX_PENDING {
        driver.outbound.push_entry(queued.clone());
    }
    // Joining the second officer needs outbound space for the new chase roster.
    sighting(&mut driver, 1900, cops[1], racer);
    unseen(&mut driver, 1950, cops[0]);
    let deferred = crate::diagnostics::testing::capture(|| driver.advance_pursuit(2000).unwrap());
    assert_eq!(driver.pursuit.inputs.len(), 2);
    assert!(
        crate::diagnostics::testing::records(&deferred, "pursuit.visibility_report").is_empty()
    );

    driver.outbound.entries.clear();
    let committed = crate::diagnostics::testing::capture(|| driver.advance_pursuit(2000).unwrap());
    assert!(driver.pursuit.inputs.is_empty());
    let rows = crate::diagnostics::testing::records(&committed, "pursuit.visibility_report");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["fields"]["report"], "lost");
    assert_eq!(rows[0]["fields"]["world_ms"], 1950);
}
