// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A narrative event's start area swapped for the ordinary one and back, on
//! the installed catalog (#409, rounds 32 and 33): each event's map
//! notification goes out just before its start-volume call, the ordinary
//! variant's two calls before the narrative variant's, whichever of the two
//! is released.
//!
//! OBSERVED, official host rows (world seconds; `N` a map notification on
//! the event scene, `V` the scene's `VolumeParticipantSetFilterEntityData
//! eventlogic(set)` call naming the driver): the row is `N(K) V N(K+1) V` in
//! 38 of 38 rows that swap one start area for another on one scene (mro-easy
//! 16, manu-easy 6, spike-circuit 8, E1026 6, E1285 2), 21 of them offering
//! the narrative variant and 17 the ordinary one. The pairs tested here:
//! DriftTrial_023, manu-easy 1033.090 `s11 m1, s59 m1, s12 m0, s32 m0 a37`
//! and mro-easy 477.848 `s11 m0, s59 m0 a37, s12 m1, s32 m1`;
//! Time_Trial_020, mro-easy 2853.678 `s14 m1, s79 m1, s15 m0, s47 m0 a37`
//! and 3041.280 `s14 m0, s79 m0 a37, s15 m1, s47 m1`; DriftContest_027,
//! manu-easy 488.883 `s119 m1, s169 m1, s120 m0, s138 m0 a37` and 666.287
//! `s119 m0, s169 m0 a37, s120 m1, s138 m1`; CircuitRace_005, spike-circuit
//! 541.929 `s102 m0, s48 m0 a37, s103 m1, s6 m1` (its other direction is in
//! no capture read). Proposal
//! `specs/proposals/start-areas-swap-in-notification-order.md`; no approved
//! scenario states the order.
//!
//! The test catalog has the two variants' roster entries and no map
//! availability content, so each event still sends its own eligibility
//! notifications itself (`event_join`, `event_unsubscribe`; in a session the
//! map owns them and they are not in these rows). They are asserted where
//! this server puts them, around the event's volume call.
use super::*;
use nfs_content::events::discovery::Endpoint as Site;

/// (narrative, ordinary, the official selectors: ordinary notification,
/// ordinary volume, narrative notification, narrative volume).
const PAIRS: [(&str, &str, [u16; 4]); 4] = [
    // The catalog (record ID order) has the narrative variant first.
    (
        "gameplay/gamemodes/drifttrial_023_nar",
        "gameplay/gamemodes/drifttrial_023",
        [11, 59, 12, 32],
    ),
    // The catalog has the ordinary variant first.
    (
        "gameplay/gamemodes/time_trial_020_nar",
        "gameplay/gamemodes/time_trial_020",
        [14, 79, 15, 47],
    ),
    (
        "gameplay/gamemodes/driftcontest_027_nar",
        "gameplay/gamemodes/driftcontest_027",
        [119, 169, 120, 138],
    ),
    // The catalog has the narrative variant first, and the narrative
    // variant's own (eligibility) notification has the lower selector: only
    // the map notifications give the official order.
    (
        "gameplay/gamemodes/circuitrace_005_nar",
        "gameplay/gamemodes/circuitrace_005",
        [102, 48, 103, 6],
    ),
];

struct Pair {
    harness: Harness,
    catalog: Catalog,
    /// The scene both variants stand on.
    scene: u16,
    /// Each variant's map notification and its own eligibility
    /// notifications' selectors.
    narrative: (Site, Vec<u16>),
    ordinary: (Site, Vec<u16>),
    narrative_first_in_catalog: bool,
}

fn pair(installed: &mut Installed, narrative: &str, ordinary: &str, official: [u16; 4]) -> Pair {
    let prepared = installed.prepare(&[narrative, ordinary]);
    let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
    let world = world(installed, &sprint);
    let contents: Vec<event_logic::Content> = prepared.contents().cloned().collect();
    assert_eq!(contents.len(), 2, "{narrative}: both variants prepared");
    // The authored roster entries, with the notifications of each.
    let roster: Vec<_> = installed
        .roster
        .iter()
        .filter(|e| e.id == narrative || e.id == ordinary)
        .cloned()
        .collect();
    assert_eq!(roster.len(), 2, "{narrative}: both variants authored");
    let catalog = Catalog::new(contents.clone(), &roster).unwrap();
    let h = harness(&world, Arc::new(contents[0].clone()));
    let content = |id: &str| {
        contents
            .iter()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
    };
    let objects = h.listener.players.objects();
    let selector = |site: Site| {
        objects
            .scene_endpoint(site.scene_key, site.serializer)
            .unwrap()
    };
    let volume = |id: &str| {
        let event = content(id).event();
        selector(Site {
            scene_key: event.scene_content_key,
            serializer: event.start_volume,
        })
    };
    // READ, the installed content: the roster entry lists the event's own
    // first eligibility notification and the map's; the map's is the one
    // that is not the event's own.
    let notifications = |id: &str| -> (Site, Vec<u16>) {
        let event = content(id).event();
        assert!(event.scene_notifications.is_empty(), "{id}");
        let entry = catalog.notifications(content(id).record_id());
        let map: Vec<Site> = entry
            .iter()
            .copied()
            .filter(|s| !event.area_notifications.contains(&s.serializer))
            .collect();
        assert_eq!(
            (entry.len(), map.len()),
            (2, 1),
            "{id}: its own and the map's"
        );
        let own = event
            .area_notifications
            .iter()
            .map(|&serializer| {
                selector(Site {
                    scene_key: event.scene_content_key,
                    serializer,
                })
                .1
            })
            .collect();
        (map[0], own)
    };
    let (old, new) = (volume(narrative), volume(ordinary));
    assert_eq!(old.0, new.0, "{narrative}: one event scene");
    let (nar, ord) = (notifications(narrative), notifications(ordinary));
    // The ordinary variant's map notification is the lower selector by one,
    // as in the rows.
    assert_eq!(
        [selector(ord.0).1, new.1, selector(nar.0).1, old.1],
        official,
        "{narrative}: the official selectors"
    );
    Pair {
        scene: old.0,
        narrative: nar,
        ordinary: ord,
        narrative_first_in_catalog: content(narrative).record_id() < content(ordinary).record_id(),
        catalog,
        harness: h,
    }
}

/// The pass's calls on the event scene, in the order sent: (selector,
/// method, the participant a start-volume call names).
fn sent(out: &Out, scene: u16) -> Vec<(u16, u32, Option<u16>)> {
    out.rpcs
        .iter()
        .filter_map(|rpc| match rpc {
            HostRpc::GameMode(call) if call.target == scene => {
                assert_eq!(call.reference, None, "a notification names no participant");
                Some((call.selector, call.method, None))
            }
            HostRpc::WorldActivation(n) if n.endpoint.scene == scene => Some((
                n.endpoint.selector,
                match n.call {
                    nfs_world::world_activation::Call::Subscribe { token, inside } => {
                        assert_eq!((token, inside), (START_VOLUME_TOKEN, false));
                        0
                    }
                    nfs_world::world_activation::Call::Unsubscribe => 1,
                    other => panic!("start volume call {other:?}"),
                },
                n.participant,
            )),
            _ => None,
        })
        .collect()
}

/// One event's calls when it is joined (`on`) or released: its map
/// notification if the pass sends it, then its volume, with the event's own
/// eligibility notifications where this server sends them without a map
/// (before a subscription, after a release).
fn event_calls(
    map: Option<u16>,
    volume: u16,
    own: &[u16],
    on: bool,
    p: u16,
) -> Vec<(u16, u32, Option<u16>)> {
    let method = u32::from(!on);
    let own = own.iter().map(|&s| (s, method, None));
    let mut calls: Vec<_> = map.map(|s| (s, method, None)).into_iter().collect();
    if on {
        calls.extend(own);
        calls.push((volume, method, Some(p)));
    } else {
        calls.push((volume, method, Some(p)));
        calls.extend(own);
    }
    calls
}

#[test]
fn a_swap_sends_each_events_notification_then_its_volume_the_ordinary_event_first_both_ways() {
    let Some(mut installed) = installed() else {
        return;
    };
    let mut narrative_first = 0;
    for (narrative, ordinary, [n_ord, v_ord, n_nar, v_nar]) in PAIRS {
        let pair = pair(
            &mut installed,
            narrative,
            ordinary,
            [n_ord, v_ord, n_nar, v_nar],
        );
        narrative_first += usize::from(pair.narrative_first_in_catalog);
        let h = &pair.harness;
        let p = h.participant;
        let (ord_site, ord_own) = &pair.ordinary;
        let (nar_site, nar_own) = &pair.narrative;
        let mut players = h.listener.players.clone();
        // No start area yet (the harness may have joined its own event).
        let mut state = State::default();
        let mut reconcile = |offered: &str, changes: &[(Site, bool)]| {
            let mut out = Out::default();
            h.listener
                .event_reconcile_areas(
                    &pair.catalog,
                    &mut players,
                    &mut state,
                    p,
                    |c| c.event().game_mode_id == offered,
                    &changes.iter().copied().collect(),
                    &mut out,
                )
                .unwrap();
            out
        };
        // The ordinary variant alone, as before the story objective.
        let out = reconcile(ordinary, &[(*ord_site, true)]);
        assert_eq!(
            sent(&out, pair.scene),
            event_calls(Some(n_ord), v_ord, ord_own, true, p),
            "{ordinary}: offered"
        );
        // The objective becomes active: the narrative variant replaces it.
        // The official four in order: N(K) m1, V m1, N(K+1) m0, V m0.
        let out = reconcile(narrative, &[(*ord_site, false), (*nar_site, true)]);
        assert_eq!(
            sent(&out, pair.scene),
            [
                event_calls(Some(n_ord), v_ord, ord_own, false, p),
                event_calls(Some(n_nar), v_nar, nar_own, true, p)
            ]
            .concat(),
            "{narrative}: offered in place of the ordinary variant"
        );
        assert_eq!(
            out.discovery,
            [(*ord_site, false), (*nar_site, true)],
            "{narrative}: the map takes both changes as published"
        );
        // Its completion: the ordinary variant replaces it in one pass.
        // The official four in order: N(K) m0, V m0, N(K+1) m1, V m1.
        let out = reconcile(ordinary, &[(*ord_site, true), (*nar_site, false)]);
        assert_eq!(
            sent(&out, pair.scene),
            [
                event_calls(Some(n_ord), v_ord, ord_own, true, p),
                event_calls(Some(n_nar), v_nar, nar_own, false, p)
            ]
            .concat(),
            "{narrative}: completed"
        );
        assert_eq!(
            out.discovery,
            [(*ord_site, true), (*nar_site, false)],
            "{narrative}"
        );
        // A change the map did not leave to this pass is not sent here; the
        // two events keep their order.
        let out = reconcile(narrative, &[]);
        assert_eq!(
            sent(&out, pair.scene),
            [
                event_calls(None, v_ord, ord_own, false, p),
                event_calls(None, v_nar, nar_own, true, p)
            ]
            .concat(),
            "{narrative}: without pending notifications"
        );
        assert!(out.discovery.is_empty(), "{narrative}");
    }
    assert_eq!(
        narrative_first, 2,
        "both catalog orders are covered: drifttrial_023_nar and circuitrace_005_nar precede \
         their ordinary variants"
    );
}
