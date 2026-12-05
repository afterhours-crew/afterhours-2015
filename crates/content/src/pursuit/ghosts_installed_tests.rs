// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The installed pursuit ghosts against the official creations of
//! outlaw-drag ep2 (row 41422) and ref-mro ep2 (row 30927). Gated on
//! `AFTERHOURS_GAME_DIR`; without it the test returns without asserting.
use super::ghosts::{Ghost, Target};
use crate::{Options, assets::AssetIndex};
use nfs_world::replication::entity::{Kind, creation::Asset};
use std::path::Path;

const COPS: u32 = 1_909_634_446;
const GAMEPLAY: u32 = 1_286_940_107;

fn scene(content_key: u32, serializer: usize) -> Target {
    Target::Scene {
        content_key,
        serializer,
    }
}
fn mode(field: usize) -> Target {
    Target::Mode { field }
}
/// Official selector of a mode field: RPC fields number from 0, property
/// fields take none.
fn selector(mode: &Ghost, field: usize) -> usize {
    mode.kinds[..field]
        .iter()
        .filter(|k| {
            !matches!(
                k,
                Kind::BoolProperty | Kind::FloatProperty | Kind::I32Property
            )
        })
        .count()
}

#[test]
fn installed_pursuit_ghosts_bind_as_the_official_creations() {
    let Some(dir) = crate::installed_fixture::game_dir() else {
        return;
    };
    let mut index = AssetIndex::open(Path::new(&dir), &Options::default()).unwrap();
    let g = index.pursuit_ghosts().unwrap();
    assert_eq!(g.scene_key, COPS);
    assert_eq!(g.catalog, [(3392, 5), (3399, 1), (3404, 4), (3424, 1)]);
    // The busted sequence's manager: the Gameplay sub-level's sequence
    // manager (official `(186, 2)` / `(205, 2)`): serializer 3, which the
    // world resolves to selector 2 (like the manager endpoints below).
    assert_eq!(g.sequence_manager, (GAMEPLAY, 3));
    let asset = |type_id, local_index| Asset {
        bundle: 48,
        type_id,
        local_index,
    };
    // The scene serializers: the decoder's selectors are one less on the
    // Cops sub-level (9, 1, 2, 3, 5, 7, 8; illegal activity 6) and the
    // world resolves the Gameplay endpoints (60; manager 5, 4, 0).
    assert_eq!(g.mode.asset, asset(3399, 0));
    assert_eq!((g.mode.bus_count, g.mode.kinds.len()), (5, 57));
    assert_eq!(
        g.mode.channels.into_iter().collect::<Vec<_>>(),
        [
            (15, scene(COPS, 10)),
            (17, scene(COPS, 2)),
            (28, scene(GAMEPLAY, 62)),
            (39, scene(COPS, 3)),
            (41, scene(COPS, 4)),
            (43, scene(COPS, 6)),
            (48, scene(COPS, 8)),
            (55, scene(COPS, 9)),
        ]
    );
    assert_eq!(g.manager, [(GAMEPLAY, 6), (GAMEPLAY, 5), (GAMEPLAY, 1)]);
    assert_eq!(g.illegal_activity.asset, asset(3404, 2));
    assert_eq!(
        (g.illegal_activity.bus_count, g.illegal_activity.kinds.len()),
        (2, 19)
    );
    assert_eq!(
        g.illegal_activity.channels.into_iter().collect::<Vec<_>>(),
        [(7, scene(COPS, 7))]
    );
    assert_eq!(g.roadblock_collision.asset, asset(3404, 3));
    assert_eq!(g.roadblock_collision.kinds, [Kind::Root]);
    assert!(g.roadblock_collision.channels.is_empty());
    // The mode's children on mode selectors: stats 36, 41, 38, 39; vfx 36,
    // 40; the busted sequence 16, 17.
    let reload = index.pursuit_ghosts().unwrap();
    let selectors = |ghost: &Ghost| -> Vec<usize> {
        ghost
            .channels
            .values()
            .map(|t| match *t {
                Target::Mode { field } => selector(&reload.mode, field),
                Target::Scene { .. } => usize::MAX,
            })
            .collect()
    };
    assert_eq!(g.stats.asset, asset(3404, 0));
    assert_eq!(selectors(&g.stats), [36, 41, 38, 39]);
    assert_eq!(g.stats.channels[&1], mode(42));
    assert_eq!(g.vfx.asset, asset(3404, 1));
    assert_eq!(selectors(&g.vfx), [36, 40]);
    assert_eq!(g.busted.asset, asset(3424, 0));
    assert_eq!(g.busted.kinds[0], Kind::SequenceRoot);
    assert_eq!(g.busted.kinds.len(), 5);
    assert_eq!(selectors(&g.busted), [16, 17]);
    assert_eq!(g.busted.bus_count, 1);
    // The busted state's input lock (MRO row 30927 ghost 3091: asset (1,
    // 3404, 65), profile [Root], catalog (3392, 29), (3399, 1), (3404,
    // 76), (3424, 2), count 108).
    assert_eq!(
        g.lock.asset,
        Asset {
            bundle: 1,
            type_id: 3404,
            local_index: 65,
        }
    );
    assert_eq!(g.lock.kinds, [Kind::Root]);
    assert!(g.lock.channels.is_empty());
    assert_eq!(
        g.lock_catalog,
        [(3392, 29), (3399, 1), (3404, 76), (3424, 2)]
    );
}
