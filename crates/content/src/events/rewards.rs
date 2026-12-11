// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::{
    Binding, Rewards,
    values::{Evaluator, Number},
};
use crate::{Error, graph::*};
use std::collections::{BTreeMap, BTreeSet};

const CASH: &str = "gameplay/racerewards";
const REP: &str = "gameplay/scoring/eventreprewards";
// The result hubs select first/second/third/other with the one-based position
// clamped to four, with last place redirected to "other". The channel ports
// are distinct for cash and event REP.
const CASH_PORTS: [u32; 4] = [
    (-162_923_685i32) as u32,
    (-1_586_307_467i32) as u32,
    1_642_915_848,
    (-557_191_063i32) as u32,
];
const REP_PORTS: [u32; 4] = [
    (-1_485_681_749i32) as u32,
    (-182_181_947i32) as u32,
    240_864_984,
    261_720_921,
];

fn channel<S: Source>(
    graph: &mut Graph<S>,
    bindings: &BTreeMap<Site, (Site, Binding)>,
    asset: &str,
) -> Result<Site, Error> {
    let mut found = BTreeSet::new();
    for (site, _) in bindings.values() {
        if graph.object(site)?.class == "LinkedSchematicChannelEntityData"
            && graph.target_field(site, "ChannelAsset")?.0 == asset
        {
            found.insert(site.clone());
        }
    }
    let [site] = <[Site; 1]>::try_from(found.into_iter().collect::<Vec<_>>()).map_err(|_| {
        bad(&format!(
            "missing or ambiguous bound reward channel {asset}"
        ))
    })?;
    Ok(site)
}

fn amount<S: Source>(graph: &mut Graph<S>, channel: &Site, port: u32) -> Result<i32, Error> {
    let sources = graph.property_sources(channel, port)?;
    let mut calculated = Vec::new();
    let mut defaults = Vec::new();
    for source in sources {
        let object = graph.object(&source.site)?;
        match object.class.as_str() {
            "MathEntityData"
                if object
                    .fields
                    .get("EvaluateOnEvent")
                    .and_then(nfs_frostbite::ebx::Value::as_bool)
                    == Some(false) =>
            {
                calculated.push(source)
            }
            "IntHubEntityData" => calculated.push(source),
            "InterfaceDescriptorData" => defaults.push(source),
            _ => return Err(bad("unsupported reward channel source")),
        }
    }
    // The authored initial fallback and the start-evaluated calculator both
    // feed the channel. Math startup evaluation / hub selection propagates the
    // calculated reward after property initialization. Do not impose this rule
    // on arbitrary multi-source property inputs.
    let [source] = <[Endpoint; 1]>::try_from(calculated)
        .map_err(|_| bad("reward needs one startup calculator"))?;
    if defaults.len() > 1 {
        return Err(bad("ambiguous initial reward fallback"));
    }
    let mut values = Evaluator::new(graph);
    for fallback in defaults {
        if !matches!(values.output(&fallback.site, fallback.port)?, Number::Integer(v) if v >= 0) {
            return Err(bad("invalid initial reward fallback"));
        }
    }
    match values.output(&source.site, source.port)? {
        Number::Integer(v) if v >= 0 => Ok(v),
        _ => Err(bad("reward is not a nonnegative integer")),
    }
}

/// The cash channel a placed mode binds: races `gameplay/racerewards`, drift
/// contests `gameplay/driftcontestrewards`, touges `gameplay/tougerewards`
/// and time attacks `gameplay/timeattackrewards` (the same four position ports; touge first and "other" tiers checked
/// against the official touge_014_nar 1st and 5th-of-5 results, 4,000 / 13,500
/// and 500 / 1,500).
pub(super) fn cash_channel(game_mode: &str) -> &'static str {
    match game_mode {
        "gameplay/gamemodes/driftcontestgamemode" => "gameplay/driftcontestrewards",
        "gameplay/gamemodes/tougegamemode" => "gameplay/tougerewards",
        // READ: the time attack mode binds `gameplay/timeattackrewards`
        // beside the shared REP channel (installed timeattack_014 and
        // timeattack_014_nar bindings); no official non-first payout yet.
        "gameplay/gamemodes/timeattackgamemode" => "gameplay/timeattackrewards",
        _ => CASH,
    }
}

pub(super) fn extract<S: Source>(
    graph: &mut Graph<S>,
    bindings: &BTreeMap<Site, (Site, Binding)>,
    first: Rewards,
    cash: &str,
) -> Result<[Rewards; 4], Error> {
    let cash = channel(graph, bindings, cash)?;
    let rep = channel(graph, bindings, REP)?;
    tiers(graph, &cash, &rep, first)
}

/// The drag mode references no reward channel: each drag's own schematic
/// places `gameplay/scoring/cashrewarddragrace` and
/// `gameplay/scoring/reprewarddragrace` for its start area
/// (`dragracestartarea(set)`), whose scope link ([`AREA_SCOPE`]) binds the
/// two prefab instances ([`PREFAB_SCOPE`]); their channel instances,
/// `gameplay/racerewards` and `gameplay/scoring/eventreprewards`, take the
/// same four position ports as the races' (installed district02
/// `dragrace_001_content` #7 links `dragrace_001_schematic` #12 and #7). A
/// district scene holds two drags, so the prefabs are the start area's own,
/// not every one beside it.
pub(super) fn drag_extract<S: Source>(
    graph: &mut Graph<S>,
    nodes: &[Node],
    area: &Site,
    first: Rewards,
) -> Result<[Rewards; 4], Error> {
    let scoped: BTreeSet<Key> = graph
        .link_targets(area, AREA_SCOPE)?
        .into_iter()
        .filter(|e| e.port == PREFAB_SCOPE)
        .map(|e| e.site.key)
        .collect();
    let mut own = |asset: &str| -> Result<Site, Error> {
        let mut found = Vec::new();
        for node in nodes.iter().filter(|n| {
            n.object.class == "LinkedSchematicChannelEntityData"
                && n.site.parents.len() == area.parents.len() + 1
                && n.site.parents.starts_with(&area.parents)
                && n.site
                    .parents
                    .last()
                    .is_some_and(|f| scoped.contains(&f.reference))
        }) {
            if graph.target_field(&node.site, "ChannelAsset")?.0 == asset {
                found.push(node.site.clone());
            }
        }
        let [site] = <[Site; 1]>::try_from(found)
            .map_err(|_| bad(&format!("missing or ambiguous drag reward channel {asset}")))?;
        Ok(site)
    };
    let cash = own(CASH)?;
    let rep = own(REP)?;
    tiers(graph, &cash, &rep, first)
}
/// The drag start area's scope link and the reward prefabs' scope input.
const AREA_SCOPE: u32 = 0x9658_9f98;
const PREFAB_SCOPE: u32 = 0xb141_5049;

fn tiers<S: Source>(
    graph: &mut Graph<S>,
    cash: &Site,
    rep: &Site,
    first: Rewards,
) -> Result<[Rewards; 4], Error> {
    let (cash, rep) = (cash.clone(), rep.clone());
    let mut tiers = [first; 4];
    for (index, reward) in tiers.iter_mut().enumerate() {
        *reward = Rewards {
            cash: amount(graph, &cash, CASH_PORTS[index])?,
            rep: amount(graph, &rep, REP_PORTS[index])?,
        };
    }
    // The start area's CashReward/RepReward only reach the map POI
    // (`eventlogic(set)` -> `eventstartpoiprefab` -> MapGenericPoiEntityData),
    // while the result analysis deposits from these channels (IntHub by
    // position -> MathIntOp -> BankTransaction). The cross-check guards the
    // channel reading; an exact cash/REP swap is an authored POI display swap
    // (driftcontest_028_pres) and the payout stays the channels'.
    let swapped = Rewards {
        cash: first.rep,
        rep: first.cash,
    };
    if tiers[0] != first && tiers[0] != swapped {
        return Err(bad(&format!(
            "first-place channel rewards {:?} disagree with the start area {first:?}",
            tiers[0]
        )));
    }
    Ok(tiers)
}

#[cfg(test)]
mod tests;

/// A trial's cash channel and its passed field. Both result analyses pay
/// the passed amount when the attempt beats its target and the failed amount
/// otherwise (ConditionalInt on the pass Bool), plus server bonus terms that
/// are not modelled:
/// - `drifttrialeventresultanalysislogic`: CompareInt score GreaterOrEqual
///   `TargetDriftScore`;
/// - `timetrialeventresultanalysislogic`: CompareInt race time LessOrEqual
///   the target time x 1000.
const FAILED_CASH: u32 = 459_957_192;
/// A trial's failed event REP: the REP reward prefab's "other" output, the
/// `eventreprewards` property that `eventresultscorelogic` hub #28 takes on
/// inputs 0 and 4 and selects with `Position` 0 when the attempt misses its
/// target (content, E1288 O5 answered). `reprewardtimetrial` and
/// `reprewarddrifttrial` publish it from an IntHub that the event's
/// `RepLevel` selects (0-10, 11-25, 26-50: 1,500 / 2,500 / 3,500), with no
/// `IsNarrative` factor; the official failed `time_trial_032` (RepLevel 9)
/// sent REP 1,500.
const FAILED_REP: u32 = REP_PORTS[3];
pub(super) fn trial_cash_channel(game_mode: &str) -> Option<(&'static str, u32)> {
    match game_mode {
        "gameplay/gamemodes/drifttrialgamemode" => {
            Some(("gameplay/scoring/drifttrialcashreward", 1_349_903_147))
        }
        "gameplay/gamemodes/timetrialgamemode" => {
            Some(("gameplay/timetrialcashreward", 1_560_971_933))
        }
        _ => None,
    }
}

/// The failed attempt's cash and event REP, and the passed payout when it
/// differs from the start area. The passed cash must agree with the start
/// area, as the first placement tier does for races, or the start area must
/// show the trial's cash and REP channels swapped. The REP channel is
/// `eventreprewards`, which `reprewarddrifttrial` and `reprewardtimetrial`
/// feed: the passed REP at the first-tier port, the failed REP at
/// [`FAILED_REP`]. The start area only reaches the map POI, so the payout is
/// the channels' (drifttrial_025_pres, as driftcontest_028_pres).
pub(super) fn trial_rewards<S: Source>(
    graph: &mut Graph<S>,
    bindings: &BTreeMap<Site, (Site, Binding)>,
    (asset, passed_port): (&str, u32),
    start_area: Rewards,
) -> Result<(Rewards, Option<Rewards>), Error> {
    let cash = channel(graph, bindings, asset)?;
    let paid = amount(graph, &cash, passed_port)?;
    let rep = channel(graph, bindings, REP)?;
    let failed = Rewards {
        cash: amount(graph, &cash, FAILED_CASH)?,
        rep: amount(graph, &rep, FAILED_REP)?,
    };
    if paid == start_area.cash {
        return Ok((failed, None));
    }
    let paid_rep = amount(graph, &rep, REP_PORTS[0])?;
    if (paid, paid_rep) != (start_area.rep, start_area.cash) {
        return Err(bad(&format!(
            "passed trial cash {paid} and REP {paid_rep} disagree with the start area {start_area:?}"
        )));
    }
    Ok((
        failed,
        Some(Rewards {
            cash: paid,
            rep: paid_rep,
        }),
    ))
}
