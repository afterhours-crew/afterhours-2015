// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A story objective completed by two separately saved race results (#409,
//! Build 03's combined Sprint 037 / Touge 010 objective; DRAFT
//! `specs/story/build-03-dual-race.feature`).
//!
//! READ, installed `gameplay/progression/missionprefabs/persisterdualevent`
//! (research `r37/build03-lane/persisterdualevent.json`) and its instance
//! #4 in `missionchapters/build03` (`r37/build03-lane/build03.json`):
//!
//! - two ParticipantResultReporters (#17, #18) inside the prefab, both
//!   `Enabled` by the instance's `Enabled` input, with no ID filter and no
//!   category of their own; each reads the categories of the
//!   `DetailsReferer` the instance links (leg 1 link -1270948598 -> chapter
//!   #34 `/Build_03_obj03_1`, leg 2 link -1270948599 -> #32
//!   `/Build_03_obj03_2`);
//! - each reporter's `Reported` leaves the instance as its own event
//!   (-928273345, -928273348), which the chapter wires straight back into
//!   that leg's `Set` input (-860380490, 134452853): a nested
//!   `missionprefabs/persister` whose IntValueData (stable id from the
//!   instance link -1089253807 -> #21, -1089253806 -> #20) saves 1;
//! - an And of the two persisters' `value > 0` Bools feeds a CompareBool
//!   whose true edge leaves the instance as event 1858468960, which starts
//!   the chapter's 1 s world-time Delay #27, whose output completes the
//!   objective (#48).
//!
//! - the instance's property output -766449792 (prefab And #7: `Enabled`
//!   AND either persister's `value > 0`) is the only input of one
//!   unrestricted unique sender's `SendMessage` (chapter #66,
//!   `build_03_obj03_pho_feedback01_01`, flat 116), sent once when the first
//!   leg is saved while the gate is open.
//!
//! So each leg's reported result, while the objective's gate is open, saves
//! that leg's integer; the objective completes 1 s after both are saved, in
//! either order. The reader pins the prefab by name and checks the chapter
//! wiring around the instance; any other node, port or policy refuses.
use super::*;
use std::time::Duration;

pub(crate) const PREFAB: &str = "gameplay/progression/missionprefabs/persisterdualevent";
/// The instance's `Enabled` input property.
const INSTANCE_ENABLED: u32 = 1_010_522_579;
/// The instance's output event: both legs saved (CompareBool #12 true).
pub(crate) const BOTH: u32 = 1_858_468_960;
/// Delay `In` and `Out`.
const DELAY_IN: u32 = 5_862_146;
const DELAY_OUT: u32 = 193_453_899;
/// Per leg: (reported output event, persist input event, details link,
/// stable-id link).
const LEGS: [(u32, u32, u32, u32); 2] = [
    (
        (-928_273_345i32) as u32,
        (-860_380_490i32) as u32,
        (-1_270_948_598i32) as u32,
        (-1_089_253_807i32) as u32,
    ),
    (
        (-928_273_348i32) as u32,
        134_452_853,
        (-1_270_948_599i32) as u32,
        (-1_089_253_806i32) as u32,
    ),
];
/// The instance's property output: `Enabled` AND either leg saved.
pub(crate) const ANY_SAVED: u32 = (-766_449_792i32) as u32;
/// A unique sender's `SendMessage` input.
const SEND: u32 = 1_037_321_618;
/// The completion delay's bound: the installed one is 1 s.
const MAX_DELAY_SECONDS: f32 = 10.;

/// One race leg: a reported result of an event holding every category, while
/// `enabled` holds, saves `integer` (value 1).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DualLeg {
    pub categories: BTreeSet<u32>,
    pub details: Identity,
    pub integer: u64,
}

/// An objective completed `delay` after both legs' integers are saved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DualCompletion {
    pub objective: u64,
    /// The instance's `Enabled` input, shared by both legs.
    pub enabled: Condition,
    pub legs: [DualLeg; 2],
    pub delay: Duration,
    /// The message sent once either leg is saved while `enabled` holds, as
    /// (hash, manager serializer): the unique sender whose `SendMessage` is
    /// the instance's [`ANY_SAVED`] output.
    pub saved_message: (u32, usize),
}

impl AssetIndex {
    /// The selected objectives' two-result completions. Every selected
    /// objective must be one.
    pub fn dual_results(
        &mut self,
        objectives: &BTreeSet<u64>,
    ) -> Result<Vec<DualCompletion>, Error> {
        if objectives.is_empty() || objectives.len() > 16 || objectives.contains(&0) {
            return Err(bad("dual result selection bound"));
        }
        self.with_result_graph(|graph, context| {
            let mut out = Vec::new();
            for node in context
                .nodes
                .iter()
                .filter(|n| n.object.class == "RaceObjectiveEntityData")
            {
                let objective =
                    crate::chapter_notifications::stable(graph, context.stable, &node.site)?;
                if !objectives.contains(&objective) {
                    continue;
                }
                if out
                    .iter()
                    .any(|d: &DualCompletion| d.objective == objective)
                {
                    return Err(bad("duplicate dual result objective"));
                }
                out.push(read(graph, context, &node.site, objective)?);
            }
            if out.len() != objectives.len() {
                return Err(bad("selected dual result objective missing"));
            }
            out.sort_by_key(|d| d.objective);
            Ok(out)
        })
    }
}

fn read<S: Source>(
    graph: &mut Graph<S>,
    context: &ResultGraph,
    objective_site: &Site,
    objective: u64,
) -> Result<DualCompletion, Error> {
    // Complete <- Delay.Out (1 s world time) <- instance BOTH.
    let (delay, port) = super::super::delays::server_source(graph, objective_site, COMPLETE)?;
    if port != DELAY_OUT {
        return Err(bad("dual result completion is not a delay"));
    }
    let object = graph.object(&delay)?;
    let fields = &object.fields;
    if object.class != "DelayEntityData"
        || fields.get("Realm").and_then(Value::as_enum_name) != Some("Realm_Server")
        || fields.get("TimeDeltaType").and_then(Value::as_enum_name) != Some("TimeDeltaType_World")
        || fields.get("AutoStart").and_then(Value::as_bool) != Some(false)
        || fields.get("RemoveDuplicateEvents").and_then(Value::as_bool) != Some(true)
        || !graph.input_ports(&delay)?.is_empty()
    {
        return Err(bad("unsupported dual result delay policy"));
    }
    let Some(Value::Float32(seconds)) = fields.get("Delay") else {
        return Err(bad("dual result delay duration"));
    };
    if !seconds.is_finite() || !(0. ..=MAX_DELAY_SECONDS).contains(seconds) {
        return Err(bad("dual result delay duration bound"));
    }
    let (instance, event) = super::super::delays::server_source(graph, &delay, DELAY_IN)?;
    if event != BOTH
        || !graph
            .object(&instance)?
            .class
            .ends_with("ReferenceObjectData")
        || graph.target_field(&instance, "Blueprint")?.0 != PREFAB
    {
        return Err(bad("unsupported dual result source"));
    }
    let mut legs = Vec::new();
    for (reported, persist, details_link, stable_link) in LEGS {
        // The chapter wires the leg's reported result straight into its own
        // persister, and nothing else sets it.
        if graph.event_sources(&instance, persist)? != [(instance.clone(), reported)] {
            return Err(bad("dual result leg wiring"));
        }
        let details = direct(
            graph,
            &instance,
            details_link,
            "DetailsRefererEntityData",
            &context.aliases,
        )?;
        if graph
            .object(&details)?
            .fields
            .get("Id")
            .and_then(Value::as_pointer)
            != Some(Pointer::Null)
        {
            return Err(bad("dual result details include an ID filter"));
        }
        let categories = crate::events::intro::results::categories(graph, &details)?;
        if categories.is_empty() {
            return Err(bad("dual result leg has no category filter"));
        }
        let integer = crate::chapter_notifications::stable(graph, stable_link, &instance)?;
        legs.push(DualLeg {
            categories,
            details: details.key.clone(),
            integer,
        });
    }
    let [first, second]: [DualLeg; 2] =
        legs.try_into().map_err(|_| bad("dual result leg count"))?;
    if first.integer == second.integer
        || first.categories.is_subset(&second.categories)
        || second.categories.is_subset(&first.categories)
    {
        return Err(bad("dual result legs are not distinct"));
    }
    let input = graph.input(&instance, INSTANCE_ENABLED)?;
    let enabled = conditions::from_endpoint(
        graph,
        input,
        context.stable,
        &context.world,
        &context.managers,
    )?;
    if !enabled.facts().any(|f| f == Fact::Active(objective)) {
        return Err(bad("dual result does not depend on its activation"));
    }
    // The one sender whose only input is the instance's "either leg saved".
    let mut saved_message = None;
    for node in context
        .nodes
        .iter()
        .filter(|n| n.object.class == "UniqueMessageSenderEntityData")
    {
        let sources = graph.property_sources(&node.site, SEND)?;
        if !sources
            .iter()
            .any(|s| s.site == instance && s.port == ANY_SAVED)
        {
            continue;
        }
        if sources.len() != 1
            || graph.input_ports(&node.site)? != [SEND]
            || super::event_inputs(graph, &node.site)? != 0
            || saved_message.is_some()
        {
            return Err(bad("unsupported dual result saved-leg sender"));
        }
        saved_message = Some(super::feedback_sender(
            graph,
            node,
            &context.world,
            &context.managers,
        )?);
    }
    Ok(DualCompletion {
        objective,
        enabled,
        legs: [first, second],
        delay: Duration::from_secs_f32(*seconds),
        saved_message: saved_message.ok_or_else(|| bad("dual result saved-leg sender missing"))?,
    })
}
