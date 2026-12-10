// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A narrative event's start area swapped for the ordinary one, on the
//! installed catalog (#409, round 32): the ordinary start volume is
//! subscribed before the narrative one is released.
//!
//! OBSERVED, the result row of a won narrative event (world seconds, the
//! event scene's `VolumeParticipantSetFilterEntityData eventlogic(set)`
//! component, both calls naming the driver): mro-easy 477.848
//! DriftTrial_023_NAR `s59 m0 a37` then `s32 m1`; 3041.280
//! Time_Trial_020_NAR `s79 m0 a37` then `s47 m1`; 2126.467
//! DriftTrial_025_NAR `s141 m0 a37` then `s101 m1`; manu-easy 860.487
//! DriftTrial_024_NAR `s50 m0 a37` then `s4 m1`. 4 of 4 rows read. Proposal
//! `specs/proposals/start-areas-swap-join-before-release.md`; no approved
//! scenario states the order.
use super::*;
use nfs_world::world_activation::Call;

#[test]
fn a_swap_of_start_areas_subscribes_the_new_volume_before_it_releases_the_old_one() {
    let Some(mut installed) = installed() else {
        return;
    };
    // (narrative, ordinary, the official narrative and ordinary selectors).
    for (narrative, ordinary, official) in [
        (
            "gameplay/gamemodes/drifttrial_023_nar",
            "gameplay/gamemodes/drifttrial_023",
            (32, 59),
        ),
        (
            "gameplay/gamemodes/time_trial_020_nar",
            "gameplay/gamemodes/time_trial_020",
            (47, 79),
        ),
    ] {
        let prepared = installed.prepare(&[narrative, ordinary]);
        let sprint = installed.prepare(&["gameplay/gamemodes/sprint_race_007"]);
        let world = world(&mut installed, &sprint);
        let contents: Vec<event_logic::Content> = prepared.contents().cloned().collect();
        assert_eq!(contents.len(), 2, "{narrative}: both variants prepared");
        let roster: Vec<_> = contents
            .iter()
            .map(|c| nfs_content::events::discovery::Entry {
                id: c.event().game_mode_id.clone(),
                scene: c.event().scene.clone(),
                game_mode: c.event().game_mode.layout.blueprint.clone(),
                volume: nfs_content::events::discovery::Endpoint {
                    scene_key: c.event().scene_content_key,
                    serializer: c.event().start_volume,
                },
                notifications: vec![],
            })
            .collect();
        let catalog = Catalog::new(contents.clone(), &roster).unwrap();
        let h = harness(&world, Arc::new(contents[0].clone()));
        let p = h.participant;
        let volume = |id: &str| {
            let event = contents
                .iter()
                .find(|c| c.event().game_mode_id == id)
                .unwrap()
                .event();
            h.listener
                .players
                .objects()
                .scene_endpoint(event.scene_content_key, event.start_volume)
                .unwrap()
        };
        let (old, new) = (volume(narrative), volume(ordinary));
        assert_eq!(old.0, new.0, "{narrative}: one event scene");
        assert_eq!(
            (old.1, new.1),
            official,
            "{narrative}: the official selectors"
        );
        let mut players = h.listener.players.clone();
        // No start area yet (the harness may have joined its own event).
        let mut state = State::default();
        let mut out = Out::default();
        // The story objective is active: only the narrative variant is offered.
        h.listener
            .event_reconcile_areas(
                &catalog,
                &mut players,
                &mut state,
                p,
                |c| c.event().game_mode_id == narrative,
                &mut out,
            )
            .unwrap();
        let starts = |out: &Out| -> Vec<(u16, Call)> {
            out.rpcs
                .iter()
                .filter_map(|rpc| match rpc {
                    HostRpc::WorldActivation(n) if n.participant == Some(p) => {
                        Some((n.endpoint.selector, n.call))
                    }
                    _ => None,
                })
                .collect()
        };
        let subscribe = Call::Subscribe {
            token: START_VOLUME_TOKEN,
            inside: false,
        };
        assert_eq!(starts(&out), [(old.1, subscribe)], "{narrative}");
        // Its completion: the ordinary variant replaces it in one pass.
        let mut out = Out::default();
        h.listener
            .event_reconcile_areas(
                &catalog,
                &mut players,
                &mut state,
                p,
                |c| c.event().game_mode_id == ordinary,
                &mut out,
            )
            .unwrap();
        assert_eq!(
            starts(&out),
            [(new.1, subscribe), (old.1, Call::Unsubscribe)],
            "{narrative}"
        );
    }
}
