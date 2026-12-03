// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Blocking installation preparation shared by startup and offline audits.
use super::{Catalog, Content, Entry};
use crate::{event_logic::request, scoring, vehicle_content};
use nfs_content::{
    Error, assets::AssetIndex, events::recommendations::NarrativeEventMap,
    scoring::content::EventScoring,
};
use nfs_services::item_content::ItemContent;
use nfs_world::{replication::entity::creation::Asset, scoring::interpreter::Category};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Instant,
};

/// One prepared event: its runtime content, driving-style program and asset,
/// and a drift family's score logic with its asset.
type Attached = (
    Content,
    EventScoring,
    Asset,
    Option<(scoring::DriftLogic, Asset)>,
);

pub struct Prepared {
    entries: Vec<Attached>,
    roster: Vec<Entry>,
    availability: Option<Arc<crate::event_logic::availability::Content>>,
    refused: Vec<Refusal>,
}

/// An authored event this server could not prepare. It stays visible on the
/// map through discovery; it is not offered and never fails the others.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub id: String,
    pub reason: String,
}

fn refuse(id: &str, reason: String, refused: &mut Vec<Refusal>) {
    tracing::error!(
        event = id,
        reason,
        "event preparation refused; the event stays visible but is not offered"
    );
    refused.push(Refusal {
        id: id.to_owned(),
        reason,
    });
}

impl Prepared {
    pub fn contents(&self) -> impl Iterator<Item = &Content> {
        self.entries.iter().map(|(c, _, _, _)| c)
    }
    pub fn refused(&self) -> &[Refusal] {
        &self.refused
    }
    /// The batch's scoring parts on `scoring`, keeping the batch (checks).
    pub fn scoring(
        &self,
        mut scoring: scoring::Content,
    ) -> Result<scoring::Content, nfs_world::replication::Error> {
        for (content, program, asset, drift) in &self.entries {
            scoring = scoring.with_authored_event(
                content.record_id(),
                program.clone(),
                content.creation_content(),
                *asset,
            )?;
            if let Some((logic, logic_asset)) = drift {
                scoring = scoring.with_event_logic(
                    content.record_id(),
                    logic.clone(),
                    content.event().game_mode.score_links.clone(),
                    content.creation_content(),
                    *logic_asset,
                )?;
            }
        }
        Ok(scoring)
    }
    /// Attach the entire batch atomically. A missing program or binding cannot
    /// leave a visible playable entry whose scoring silently uses another race.
    pub fn attach(
        self,
        mut scoring: scoring::Content,
    ) -> Result<(Catalog, scoring::Content), nfs_world::replication::Error> {
        let mut contents = Vec::new();
        for (content, program, asset, drift) in self.entries {
            scoring = scoring.with_authored_event(
                content.record_id(),
                program,
                content.creation_content(),
                asset,
            )?;
            if let Some((logic, logic_asset)) = drift {
                scoring = scoring.with_event_logic(
                    content.record_id(),
                    logic,
                    content.event().game_mode.score_links.clone(),
                    content.creation_content(),
                    logic_asset,
                )?;
            }
            contents.push(content);
        }
        let catalog = match self.availability {
            Some(availability) => Catalog::new_gated(contents, availability)?,
            None => Catalog::new(contents, &self.roster)?,
        };
        Ok((catalog, scoring))
    }
}

pub fn sprints(
    index: &mut AssetIndex,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
) -> Result<Prepared, Error> {
    sprints_cached(index, categories, vehicles, items, None)
}

/// A cache hit loads compiled static inputs; ordinary constructors still check
/// them against the current vehicle/item definitions before publication.
pub fn sprints_cached(
    index: &mut AssetIndex,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
    cache: Option<&crate::prepared_content::Cache>,
) -> Result<Prepared, Error> {
    sprints_with_workers(
        index,
        categories,
        vehicles,
        items,
        cache,
        crate::prepared_content::parallel::workers()?,
    )
}

/// Prepare ordinary sprint support and an explicitly approved narrative set.
/// Visibility still covers every authored variant independently of playability.
pub fn sprints_gated_cached(
    index: &mut AssetIndex,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
    availability: Arc<crate::event_logic::availability::Content>,
    narrative: &BTreeSet<String>,
    cache: Option<&crate::prepared_content::Cache>,
) -> Result<Prepared, Error> {
    if narrative.len() > 64
        || narrative.iter().any(|id| {
            !availability
                .entries()
                .iter()
                .any(|e| &e.id == id && request::event(e).is_some())
        })
    {
        return Err(Error::Cache("selected narrative sprint missing"));
    }
    let roster: Vec<_> = availability
        .entries()
        .iter()
        .filter(|e| {
            (!e.id.ends_with("_nar") && !e.id.ends_with("_pres")) || narrative.contains(&e.id)
        })
        .filter(|e| request::event(e).is_some())
        .cloned()
        .collect();
    let navigation = Arc::new(index.road_distance()?);
    let narrative_map = index.narrative_event_map()?;
    let workers = crate::prepared_content::parallel::workers()?;
    let finish = |snapshot: Snapshot| {
        if snapshot.roster.len() != roster.len()
            || snapshot.roster.iter().zip(&roster).any(|(a, b)| {
                a.id != b.id
                    || a.volume != b.volume
                    || a.scene != b.scene
                    || a.game_mode != b.game_mode
                    || a.notifications != b.notifications
            })
        {
            return Err(Error::Cache("selected sprint roster mismatch"));
        }
        let mut result = snapshot.finish(
            categories,
            vehicles,
            items,
            navigation.clone(),
            &narrative_map,
        )?;
        result.availability = Some(availability.clone());
        Ok(result)
    };
    match cache {
        Some(cache) => cache.prepare(
            "available-sprints",
            &serde_json::to_vec(&(categories, &roster))
                .map_err(|_| Error::Cache("selected sprint identity"))?,
            |bytes| finish(Snapshot::decode(bytes)?),
            || build_roster(index, workers, roster.clone())?.encode(),
        ),
        None => finish(build_roster(index, workers, roster.clone())?),
    }
}

/// Explicit worker count for bounded offline comparisons and diagnostics.
pub fn sprints_with_workers(
    index: &mut AssetIndex,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
    cache: Option<&crate::prepared_content::Cache>,
    workers: usize,
) -> Result<Prepared, Error> {
    if !(1..=crate::prepared_content::parallel::MAX_WORKERS).contains(&workers) {
        return Err(Error::Cache("preparation workers must be 1..4"));
    }
    let navigation = Arc::new(index.road_distance()?);
    let narrative_map = index.narrative_event_map()?;
    let finish = |snapshot: Snapshot| {
        snapshot.finish(
            categories,
            vehicles,
            items,
            navigation.clone(),
            &narrative_map,
        )
    };
    match cache {
        Some(cache) => cache.prepare(
            "normal-sprints",
            &serde_json::to_vec(categories)
                .map_err(|_| Error::Cache("sprint category identity"))?,
            |bytes| finish(Snapshot::decode(bytes)?),
            || build(index, workers)?.encode(),
        ),
        None => finish(build(index, workers)?),
    }
}

/// Prepare an explicit roster without a cache, for offline audits and the
/// installed-content checks: every playable-family entry is compiled, and a
/// refusal is recorded instead of failing the others.
pub fn roster_with_workers(
    index: &mut AssetIndex,
    roster: Vec<Entry>,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
    workers: usize,
) -> Result<Prepared, Error> {
    if !(1..=crate::prepared_content::parallel::MAX_WORKERS).contains(&workers) {
        return Err(Error::Cache("preparation workers must be 1..4"));
    }
    let navigation = Arc::new(index.road_distance()?);
    let narrative_map = index.narrative_event_map()?;
    build_roster(index, workers, roster)?.finish(
        categories,
        vehicles,
        items,
        navigation,
        &narrative_map,
    )
}

struct Input {
    event: nfs_content::events::Event,
    awards: nfs_content::events::awards::Content,
    program: EventScoring,
    category: String,
    /// The row layout of the category's authored stat set.
    layout: nfs_services::speedwall::Layout,
    /// A drift family's score logic.
    drift: Option<crate::scoring::DriftLogic>,
}

struct Snapshot {
    entries: Vec<Input>,
    roster: Vec<Entry>,
    refused: Vec<Refusal>,
}

/// The cached form of a snapshot. Every event carries the same compiled
/// driving-style program and one of a few award and drift programs, so the
/// stored form keeps each distinct program once and the events refer to it
/// by index (installed 2026-11-03: 173 playable events, 189,101,220 bytes as
/// plain entries, of which 103,625,270 are 173 copies of one 598,990-byte
/// program; deduplicated well under `MAX_PAYLOAD`).
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    entries: Vec<StoredInput>,
    programs: Vec<EventScoring>,
    awards: Vec<nfs_content::events::awards::Content>,
    drifts: Vec<crate::scoring::DriftLogic>,
    roster: Vec<Entry>,
    refused: Vec<Refusal>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredInput {
    event: nfs_content::events::Event,
    awards: usize,
    program: usize,
    category: String,
    layout: nfs_services::speedwall::Layout,
    drift: Option<usize>,
}

/// Index of `value` in `table`, adding it once by its serialized form.
fn intern<T: serde::Serialize>(
    table: &mut Vec<T>,
    seen: &mut BTreeMap<Vec<u8>, usize>,
    value: T,
) -> Result<usize, Error> {
    let key = serde_json::to_vec(&value).map_err(|_| Error::Cache("sprint serialization"))?;
    if let Some(&index) = seen.get(&key) {
        return Ok(index);
    }
    table.push(value);
    seen.insert(key, table.len() - 1);
    Ok(table.len() - 1)
}

impl Snapshot {
    fn encode(self) -> Result<Vec<u8>, Error> {
        let mut stored = Stored {
            entries: Vec::with_capacity(self.entries.len()),
            programs: Vec::new(),
            awards: Vec::new(),
            drifts: Vec::new(),
            roster: self.roster,
            refused: self.refused,
        };
        let (mut programs, mut awards, mut drifts) =
            (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        for input in self.entries {
            let drift = match input.drift {
                Some(logic) => Some(intern(&mut stored.drifts, &mut drifts, logic)?),
                None => None,
            };
            stored.entries.push(StoredInput {
                awards: intern(&mut stored.awards, &mut awards, input.awards)?,
                program: intern(&mut stored.programs, &mut programs, input.program)?,
                event: input.event,
                category: input.category,
                layout: input.layout,
                drift,
            });
        }
        serde_json::to_vec(&stored).map_err(|_| Error::Cache("sprint serialization"))
    }

    fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let invalid = || Error::Cache("invalid prepared sprint snapshot");
        let stored: Stored = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        let shared = stored.entries.len();
        if stored.programs.len() > shared
            || stored.awards.len() > shared
            || stored.drifts.len() > shared
        {
            return Err(invalid());
        }
        let mut entries = Vec::with_capacity(shared);
        for input in stored.entries {
            entries.push(Input {
                event: input.event,
                awards: stored.awards.get(input.awards).ok_or_else(invalid)?.clone(),
                program: stored
                    .programs
                    .get(input.program)
                    .ok_or_else(invalid)?
                    .clone(),
                category: input.category,
                layout: input.layout,
                drift: match input.drift {
                    Some(i) => Some(stored.drifts.get(i).ok_or_else(invalid)?.clone()),
                    None => None,
                },
            });
        }
        Ok(Self {
            entries,
            roster: stored.roster,
            refused: stored.refused,
        })
    }
}

fn build(index: &mut AssetIndex, workers: usize) -> Result<Snapshot, Error> {
    let roster = index.event_roster()?;
    build_roster(index, workers, roster)
}
fn build_roster(
    index: &mut AssetIndex,
    workers: usize,
    roster: Vec<Entry>,
) -> Result<Snapshot, Error> {
    let selected: Vec<_> = roster
        .iter()
        .filter(|entry| request::event(entry).is_some())
        .collect();
    if selected.len() > nfs_content::events::discovery::MAX_EVENTS {
        return Err(Error::Cache("sprint preparation batch bound"));
    }
    let Some((first, rest)) = selected.split_first() else {
        return Err(Error::Cache("empty sprint catalog"));
    };
    let narrative_map = index.narrative_event_map()?;
    // One event's failure never fails the batch: it is logged and recorded.
    let attempt = |index: &mut AssetIndex, entry: &Entry| {
        compile(index, entry, &narrative_map).map_err(|e| (entry.id.clone(), e.to_string()))
    };
    // Seed shared scene and AI-manager tables once before forking readers.
    // Worker caches contain no mutable session data or shared file positions.
    let mut results = vec![attempt(index, first)];
    let total = selected.len();
    tracing::info!(
        phase = "sprints",
        completed = 1,
        total,
        workers,
        "runtime preparation progress"
    );
    let completed = std::sync::Mutex::new(1);
    results.extend(crate::prepared_content::parallel::ordered(
        rest,
        workers,
        || index.fork(),
        |index, entry| {
            let result = attempt(index, entry);
            // Only the progress counter/log is serialized, never compilation.
            let mut count = completed
                .lock()
                .map_err(|_| Error::Cache("preparation progress lock"))?;
            *count += 1;
            tracing::info!(
                phase = "sprints",
                completed = *count,
                total,
                workers,
                "runtime preparation progress"
            );
            Ok(result)
        },
    )?);
    let mut entries = Vec::new();
    let mut refused = Vec::new();
    for result in results {
        match result {
            Ok(input) => entries.push(input),
            Err((id, reason)) => refuse(&id, reason, &mut refused),
        }
    }
    Ok(Snapshot {
        entries,
        roster,
        refused,
    })
}

fn compile(
    index: &mut AssetIndex,
    entry: &Entry,
    narrative_map: &NarrativeEventMap,
) -> Result<Input, Error> {
    let context = request::event(entry).ok_or(Error::Cache("unsupported compilation input"))?;
    let started = Instant::now();
    let resolved = index.event_request(&context)?;
    let request_ms = started.elapsed().as_millis();
    let event = index.event_with_progress(&resolved, |phase, elapsed| {
        tracing::info!(
            event = entry.id,
            phase,
            elapsed_ms = elapsed.as_millis(),
            "event preparation stage complete"
        );
    })?;
    let event_ms = started.elapsed().as_millis();
    let stage = Instant::now();
    let awards_layout = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == request::AWARDS)
        .ok_or_else(|| Error::Content("event awards layout".into()))?;
    let awards = index.event_awards(&event, awards_layout)?;
    let awards_ms = stage.elapsed().as_millis();
    let driving = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == request::DRIVING_STYLE)
        .ok_or_else(|| Error::Content("event driving-style layout".into()))?;
    let stage = Instant::now();
    let program = index.event_scoring(driving)?;
    let drift = drift_logic(index, &event)?;
    // A narrative variant without its own wall records under its standard
    // event's category, the key its speed walls already use (E1280).
    let category = index.speed_wall_category_or_standard(&entry.id, narrative_map)?;
    // The wall's row layout follows the category's authored stat set (E1288:
    // the official 2050/20 rows of every wall carry exactly that set). A set
    // that is none of the four layouts refuses this event.
    let layout = index
        .speed_wall_stats()?
        .get(&category)
        .and_then(|stats| nfs_services::speedwall::Layout::from_stats(stats))
        .ok_or_else(|| {
            Error::Content(format!(
                "speed wall {category}: authored stats are not a known row layout"
            ))
        })?;
    let scoring_ms = stage.elapsed().as_millis();
    tracing::info!(
        event = entry.id,
        checkpoints = event.game_mode.checkpoints.len(),
        opponents = event.ai.spawns.len(),
        event_ms,
        request_ms,
        awards_ms,
        scoring_ms,
        total_ms = started.elapsed().as_millis(),
        "sprint content prepared"
    );
    Ok(Input {
        event,
        awards,
        program,
        category,
        layout,
        drift,
    })
}

impl Snapshot {
    fn finish(
        self,
        categories: &BTreeMap<u32, Category>,
        vehicles: Option<&vehicle_content::Content>,
        items: Option<&ItemContent>,
        navigation: Arc<nfs_world::road_distance::Network>,
        narrative_map: &NarrativeEventMap,
    ) -> Result<Prepared, Error> {
        let expected: BTreeMap<_, _> = self
            .roster
            .iter()
            .filter_map(|entry| Some((entry.id.clone(), request::event(entry)?)))
            .collect();
        if self.roster.len() > nfs_content::events::discovery::MAX_EVENTS
            || self.entries.len() + self.refused.len() != expected.len()
        {
            return Err(Error::Cache("invalid compiled sprint input"));
        }
        let mut entries = Vec::new();
        let mut refused = Vec::new();
        for refusal in self.refused {
            refuse(&refusal.id, refusal.reason, &mut refused);
        }
        for input in self.entries {
            let id = input.event.game_mode_id.clone();
            let context = expected
                .get(&id)
                .ok_or(Error::Cache("invalid compiled sprint input"))?;
            match attach(
                input,
                context,
                categories,
                vehicles,
                items,
                navigation.clone(),
                narrative_map,
            ) {
                Ok(entry) => entries.push(entry),
                Err(reason) => refuse(&id, reason, &mut refused),
            }
        }
        if entries.is_empty() {
            return Err(Error::Cache("empty sprint catalog"));
        }
        Catalog::new(
            entries.iter().map(|(c, _, _, _)| c.clone()).collect(),
            &self.roster,
        )
        .map_err(|_| Error::Cache("invalid compiled sprint input"))?;
        Ok(Prepared {
            entries,
            roster: self.roster,
            availability: None,
            refused,
        })
    }
}

/// Validate one compiled event and build its runtime content. A refusal names
/// the failing stage and affects only this event.
fn attach(
    input: Input,
    context: &nfs_content::events::Request,
    categories: &BTreeMap<u32, Category>,
    vehicles: Option<&vehicle_content::Content>,
    items: Option<&ItemContent>,
    navigation: Arc<nfs_world::road_distance::Network>,
    narrative_map: &NarrativeEventMap,
) -> Result<Attached, String> {
    let Input {
        event,
        awards,
        program,
        category,
        layout,
        drift,
    } = input;
    // A drift family needs its score logic, compiled on its own layout.
    let drift = match super::super::Family::of(&event.game_mode.layout.blueprint)
        .and_then(super::super::Family::score_logic)
    {
        Some(name) => {
            let logic = drift.ok_or("drift score logic")?;
            let layout = event
                .game_mode_logics
                .iter()
                .find(|l| l.blueprint == name)
                .ok_or("drift score logic layout")?;
            nfs_content::scoring::content::EventParticipant {
                blueprint: logic.scoring.blueprint.clone(),
                program: logic.scoring.program.clone(),
                fields: logic.scoring.fields.clone(),
                bus_entities: logic.scoring.bus_entities.clone(),
                event_sync: vec![],
            }
            .validate_layout(layout)
            .map_err(|e| format!("drift score layout: {e}"))?;
            logic
                .scoring
                .program
                .validate()
                .map_err(|e| format!("drift score program: {e:?}"))?;
            Some((logic, layout.asset))
        }
        None if drift.is_some() => return Err("score logic outside a drift family".into()),
        None => None,
    };
    if event.game_mode_id != context.game_mode_id
        || event.scene != context.scene
        || program.categories != *categories
        || categories.get(&awards.keeper) != Some(&Category::Total)
    {
        return Err("compiled identity or scoring categories".into());
    }
    crate::event_logic::lifecycle::Plan::installed(&event.game_mode.lifecycle)
        .map_err(|e| format!("lifecycle plan: {e:?}"))?;
    if let Some(recovery) = event.game_mode.recovery {
        recovery
            .validate()
            .map_err(|e| format!("recovery: {e:?}"))?;
    }
    program
        .program
        .validate()
        .map_err(|e| format!("scoring program: {e:?}"))?;
    let driving = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == request::DRIVING_STYLE)
        .ok_or("driving-style layout")?;
    nfs_content::scoring::content::EventParticipant {
        blueprint: program.blueprint.clone(),
        program: program.program.clone(),
        fields: program.fields.clone(),
        bus_entities: program.bus_entities.clone(),
        event_sync: vec![],
    }
    .validate_layout(driving)
    .map_err(|e| format!("scoring layout: {e}"))?;
    let asset = driving.asset;
    for (node, property) in &program.properties {
        if usize::from(*node) >= program.program.nodes.len() {
            return Err("scoring property node".into());
        }
        property
            .validate()
            .map_err(|e| format!("scoring property: {e:?}"))?;
    }
    // The client keys its speed walls by the standard event (E1280).
    let content = Content::new(event, category, layout)
        .map_err(|e| format!("content model: {e:?}"))?
        .with_speedwall_event(narrative_map)
        .with_awards(awards)
        .map_err(|e| format!("awards: {e:?}"))?
        .with_navigation(navigation)
        .map_err(|e| format!("navigation: {e:?}"))?;
    content
        .creation_content()
        .binding(asset)
        .map_err(|e| format!("creation binding: {e:?}"))?;
    // Compiled, bound and resolved, but not offered (see the constant).
    if content.drag_states().is_some() {
        return Err(request::DRAG_PRE_RACE_UNMODELLED.into());
    }
    let written: BTreeSet<_> = program.properties.iter().map(|(_, p)| p).collect();
    if !content
        .presented_properties()
        .iter()
        .all(|p| written.contains(p))
    {
        return Err("presented properties".into());
    }
    let content = if content.event().ai.spawns.is_empty() {
        content
    } else {
        content
            .with_ai(
                vehicles.ok_or("opponent vehicles")?.clone(),
                items.ok_or("opponent items")?,
            )
            .map_err(|e| format!("opponent model: {e:?}"))?
    };
    Ok((content, program, asset, drift))
}

/// The channel a drift score logic banks the participant's score into.
const DRIFT_RESULT: &str = "gameplay/gamemodes/driftscoreresult";

/// Compile a drift family event's score logic against the owned participant
/// store, holding the timed-event channel when the mode is timed. Other
/// families have none.
fn drift_logic(
    index: &mut AssetIndex,
    event: &nfs_content::events::Event,
) -> Result<Option<scoring::DriftLogic>, Error> {
    use nfs_world::scoring::program::Behavior;
    let Some(name) = super::super::Family::of(&event.game_mode.layout.blueprint)
        .and_then(super::super::Family::score_logic)
    else {
        return Ok(None);
    };
    let layout = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == name)
        .ok_or_else(|| Error::Content("drift score logic layout".into()))?;
    let (compiled, timed) = match event.game_mode.event_time {
        Some(time) => index.event_participant_timed(layout, time)?,
        None => (index.event_participant(layout)?, None),
    };
    let mut properties = Vec::new();
    let mut results = Vec::new();
    for (node, n) in compiled.program.nodes.iter().enumerate() {
        if let Behavior::ParticipantProperty {
            property,
            write: true,
            ..
        } = &n.behavior
        {
            let node = u16::try_from(node).map_err(|_| Error::Content("drift node".into()))?;
            properties.push((node, property.clone()));
            if property.channel == DRIFT_RESULT && !results.contains(property) {
                results.push(property.clone());
            }
        }
    }
    let [result] = results.as_slice() else {
        return Err(Error::Content("drift score result property".into()));
    };
    Ok(Some(scoring::DriftLogic {
        result: result.clone(),
        timed: timed.map(|t| (t.node, t.total, t.left)),
        scoring: EventScoring {
            blueprint: compiled.blueprint,
            program: compiled.program,
            fields: compiled.fields,
            bus_entities: compiled.bus_entities,
            categories: BTreeMap::new(),
            properties,
        },
    }))
}

#[cfg(test)]
mod tests {
    /// Every playable event's prepared snapshot fits the prepared-content
    /// bound in its stored form and decodes back to the same inputs; a stored
    /// index outside its table is refused.
    #[test]
    fn the_full_prepared_catalog_fits_its_bound_and_round_trips() {
        let Some(mut installed) = crate::event_logic::installed_tests::installed() else {
            return;
        };
        let roster = installed.roster.clone();
        let snapshot = super::build_roster(&mut installed.index, 4, roster).unwrap();
        let entries = snapshot.entries.len();
        let plain: usize = snapshot
            .entries
            .iter()
            .map(|e| {
                serde_json::to_vec(&e.event).unwrap().len()
                    + serde_json::to_vec(&e.program).unwrap().len()
                    + serde_json::to_vec(&e.awards).unwrap().len()
                    + serde_json::to_vec(&e.drift).unwrap().len()
            })
            .sum();
        let programs: Vec<Vec<u8>> = snapshot
            .entries
            .iter()
            .map(|e| serde_json::to_vec(&e.program).unwrap())
            .collect();
        let bytes = snapshot.encode().unwrap();
        eprintln!(
            "{entries} events: {plain} bytes as plain entries, {} stored",
            bytes.len()
        );
        assert!(entries > 150, "{entries}");
        assert!(bytes.len() <= nfs_content::prepared_cache::MAX_PAYLOAD);
        let decoded = super::Snapshot::decode(&bytes).unwrap();
        assert_eq!(decoded.entries.len(), entries);
        for (input, program) in decoded.entries.iter().zip(&programs) {
            assert_eq!(&serde_json::to_vec(&input.program).unwrap(), program);
        }
        let mut stored: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        stored["entries"][0]["program"] = serde_json::json!(999_999);
        assert!(super::Snapshot::decode(&serde_json::to_vec(&stored).unwrap()).is_err());
    }
}
