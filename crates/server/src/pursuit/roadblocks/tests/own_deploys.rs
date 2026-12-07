// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The pursued racer's own official roadblock deploys (#409 lane-rblock):
//! every `D?_Cops` state-2 RPC that shares its capture row with a
//! RoadblockDeploy (13) fine on the racer's tracker, as
//! `(episode, decode row, seconds, district, wire selector)`. Drag ep4
//! (outlaw-drag, mode 6328, racer 401): the 38 of the window's 102 state-2
//! rows (the other 64 are other racers' deploys, no fine on ours); MRO ep3
//! (ref-mro, mode 5418, racer 377): all 11. Extracted by
//! `lane-rblock/s` (`events.py` over `pursuit-tl-outlaw-drag.tsv` and
//! `pursuit-tl-ref-mro.tsv`, the fine-13 rows joined to the state-2 rows
//! by row).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Episode {
    DragEp4,
    MroEp3,
}

pub const DEPLOYS: [(Episode, u32, f64, usize, usize); 49] = [
    (Episode::DragEp4, 83150, 1631.487, 3, 47),
    (Episode::DragEp4, 83278, 1633.986, 3, 61),
    (Episode::DragEp4, 83423, 1636.986, 3, 63),
    (Episode::DragEp4, 83477, 1638.088, 3, 49),
    (Episode::DragEp4, 83499, 1638.488, 3, 55),
    (Episode::DragEp4, 83726, 1642.987, 3, 65),
    (Episode::DragEp4, 83848, 1645.487, 3, 53),
    (Episode::DragEp4, 86431, 1695.591, 3, 59),
    (Episode::DragEp4, 89813, 1760.691, 0, 69),
    (Episode::DragEp4, 89877, 1761.989, 0, 67),
    (Episode::DragEp4, 94225, 1847.491, 0, 49),
    (Episode::DragEp4, 98116, 1923.490, 0, 71),
    (Episode::DragEp4, 98708, 1934.990, 0, 65),
    (Episode::DragEp4, 101352, 1987.493, 0, 59),
    (Episode::DragEp4, 102187, 2003.795, 0, 51),
    (Episode::DragEp4, 102302, 2005.995, 0, 45),
    (Episode::DragEp4, 102476, 2009.493, 0, 55),
    (Episode::DragEp4, 102579, 2011.595, 0, 47),
    (Episode::DragEp4, 106870, 2095.493, 1, 68),
    (Episode::DragEp4, 107270, 2103.493, 1, 66),
    (Episode::DragEp4, 107544, 2108.992, 1, 80),
    (Episode::DragEp4, 107855, 2114.993, 1, 88),
    (Episode::DragEp4, 110688, 2170.495, 1, 82),
    (Episode::DragEp4, 111057, 2177.694, 1, 84),
    (Episode::DragEp4, 113329, 2220.994, 1, 78),
    (Episode::DragEp4, 113380, 2221.993, 1, 64),
    (Episode::DragEp4, 113533, 2224.993, 1, 76),
    (Episode::DragEp4, 132503, 2583.998, 2, 51),
    (Episode::DragEp4, 132909, 2591.598, 2, 61),
    (Episode::DragEp4, 133284, 2598.503, 2, 55),
    (Episode::DragEp4, 133869, 2609.499, 2, 57),
    (Episode::DragEp4, 134006, 2612.001, 2, 53),
    (Episode::DragEp4, 134113, 2613.997, 2, 59),
    (Episode::DragEp4, 136509, 2658.499, 2, 73),
    (Episode::DragEp4, 137922, 2683.998, 2, 63),
    (Episode::DragEp4, 139545, 2713.499, 2, 71),
    (Episode::DragEp4, 139893, 2720.001, 2, 65),
    (Episode::DragEp4, 141006, 2741.000, 2, 69),
    (Episode::MroEp3, 134499, 2596.568, 1, 88),
    (Episode::MroEp3, 135043, 2606.570, 1, 80),
    (Episode::MroEp3, 135987, 2624.168, 1, 84),
    (Episode::MroEp3, 138041, 2663.068, 1, 132),
    (Episode::MroEp3, 138175, 2665.566, 1, 118),
    (Episode::MroEp3, 138205, 2666.067, 1, 126),
    (Episode::MroEp3, 138234, 2666.567, 1, 122),
    (Episode::MroEp3, 139308, 2687.068, 1, 86),
    (Episode::MroEp3, 140482, 2709.068, 1, 136),
    (Episode::MroEp3, 140538, 2710.169, 1, 82),
    (Episode::MroEp3, 141446, 2727.070, 1, 134),
];
