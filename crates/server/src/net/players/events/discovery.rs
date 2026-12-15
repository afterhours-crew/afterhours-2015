// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Bounded, per-connection map membership. No start-volume subscriptions or
//! prompts are created for game modes whose playable lifecycle is not owned yet.
use super::*;
use crate::event_logic::availability;
use nfs_content::events::discovery::Endpoint as Site;
use nfs_content::events::discovery::membership::Fact;
use std::sync::Arc;

const BATCH: usize = 16;

#[derive(Clone, Debug, Default)]
pub(in crate::net::players) struct State {
    enabled: BTreeSet<Site>,
    // These changes already belong to a committed credit's held RPC group.
    // A later tick may reverse them only after that group reaches the FIFO.
    held: BTreeSet<Site>,
    wanted: BTreeSet<Site>,
    /// Pending changes this pass's start-area reconcile sends itself, each
    /// just before its event's start-volume call (`event_reconcile_areas`);
    /// the map's own publication leaves them out.
    pub(in crate::net::players) reserved: BTreeMap<Site, bool>,
    eligible: BTreeMap<u64, availability::Participant>,
    model: Option<Model>,
    pub(in crate::net::players) failures: usize,
}
#[derive(Clone, Debug)]
struct Model {
    content: Arc<availability::Content>,
    runtime: availability::State,
    saved: Option<Saved>,
    memo: Option<Memo>,
}
/// The last full projection while the runtime was settled
/// ([`availability::State::settled`]). Every external answer of that
/// evaluation is fixed by the model's content and saved facts (both replaced
/// together with the memo), the roster and the presented level, except the
/// scene-state questions, which are kept with their answers. The same roster,
/// level and scene answers give the same evaluation, so the result is reused
/// instead of evaluating every authored program again each tick.
#[derive(Clone, Debug)]
struct Memo {
    roster: BTreeSet<u64>,
    presented_level: Option<i32>,
    /// The open-events setting of the evaluation
    /// ([`availability::Content::rep_level_gate`]).
    open_events: bool,
    states: Vec<(u64, Vec<Site>, bool)>,
    result: BTreeMap<u64, availability::Participant>,
    /// Every participant's notifications of `result` (what `wanted` is set to).
    wanted: BTreeSet<Site>,
}
/// A `Fact::States` answer: whether the participant is in any of the scene
/// states; none when a site does not resolve (every site is checked).
fn states_value(
    scene: Option<&crate::prologue::membership::Session>,
    participant: u64,
    sites: &[Site],
) -> Option<bool> {
    let participant = u16::try_from(participant).ok()?;
    let scene = scene?;
    // Validate every endpoint, even when an earlier state is true.
    sites.iter().try_fold(false, |any, site| {
        Some(scene.contains_at(*site, participant).ok()? || any)
    })
}
#[derive(Clone, Debug)]
struct Saved {
    loaded: Arc<crate::persistent::Loaded>,
    progression: Arc<crate::progression::Content>,
    facts: BTreeMap<Fact, bool>,
}
impl State {
    fn clear(&mut self) {
        self.wanted.clear();
        self.eligible.clear();
        self.reserved.clear();
    }
    /// The change the map still owes one notification; none while a level's
    /// held group carries it.
    fn pending(&self, site: Site) -> Option<bool> {
        if self.held.contains(&site) {
            return None;
        }
        match (self.enabled.contains(&site), self.wanted.contains(&site)) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        }
    }
    fn project(
        &mut self,
        content: &Arc<availability::Content>,
        progression: &Arc<crate::progression::Content>,
        loaded: &Arc<crate::persistent::Loaded>,
        roster: &BTreeSet<u64>,
        scene: Option<&crate::prologue::membership::Session>,
        presented_level: Option<i32>,
        open_events: bool,
    ) -> Result<(), String> {
        if self
            .model
            .as_ref()
            .is_none_or(|m| !Arc::ptr_eq(&m.content, content))
        {
            self.model = Some(Model {
                content: content.clone(),
                runtime: availability::State::new(content.clone())
                    .map_err(|error| format!("map owner construction: {error:?}"))?,
                saved: None,
                memo: None,
            });
        }
        let model = self.model.as_mut().ok_or("map owner missing")?;
        if model.saved.as_ref().is_none_or(|s| {
            !Arc::ptr_eq(&s.loaded, loaded) || !Arc::ptr_eq(&s.progression, progression)
        }) {
            model.memo = None;
            model.saved = Some(Saved {
                facts: content
                    .saved_facts(progression, loaded)
                    .map_err(|error| error.to_string())?,
                loaded: loaded.clone(),
                progression: progression.clone(),
            });
        }
        if model.runtime.settled()
            && let Some(memo) = &model.memo
            && memo.roster == *roster
            && memo.presented_level == presented_level
            && memo.open_events == open_events
            && memo.states.iter().all(|(participant, sites, value)| {
                states_value(scene, *participant, sites) == Some(*value)
            })
        {
            // Set both as the full evaluation would (a caller may have taken
            // `wanted` since); unchanged values are not copied again.
            if self.wanted != memo.wanted {
                self.wanted = memo.wanted.clone();
            }
            if self.eligible != memo.result {
                self.eligible = memo.result.clone();
            }
            return Ok(());
        }
        model.memo = None;
        let saved = model.saved.as_ref().ok_or("saved projection missing")?;
        let mut missing = None;
        let mut states = Vec::new();
        let result = model
            .runtime
            .update(roster, &[], |participant, fact| {
                let value = (|| match fact {
                    Fact::Player(owner) if owner == content.player_manager() => {
                        Some(roster.contains(&participant))
                    }
                    Fact::States(sites) => {
                        let value = states_value(scene, participant, sites);
                        if let Some(value) = value
                            && !states.iter().any(|(p, s, _): &(u64, Vec<Site>, bool)| {
                                *p == participant && s == sites
                            })
                        {
                            states.push((participant, sites.clone(), value));
                        }
                        value
                    }
                    // Open events (`ai_settings::AiSettings::open_events`,
                    // DRAFT `specs/events/open-events.feature`): every
                    // authored REP-level range is answered as met, so an
                    // ordinary event's unlock notification holds whatever
                    // the saved level or story progress. No other fact is
                    // answered differently: the variant switch, the
                    // free-roam states and Prestige mode keep their
                    // authored outcome.
                    Fact::IntegerRange(id) if open_events && content.rep_level_gate(id) => {
                        Some(true)
                    }
                    Fact::IntegerRange(id) if presented_level.is_some() => {
                        let (range, store) = content.integer(id)?;
                        if store.table == "RepValuesTable" && store.column == "RepLevel" {
                            Some(range.contains(presented_level?))
                        } else {
                            saved.facts.get(fact).copied()
                        }
                    }
                    _ => saved.facts.get(fact).copied(),
                })();
                if value.is_none() && missing.is_none() {
                    missing = Some(fact.clone());
                }
                value
            })
            .map_err(|error| format!("map membership: {error:?}; missing={missing:?}"))?;
        self.wanted = result
            .values()
            .flat_map(|p| p.notifications.iter().copied())
            .collect();
        if model.runtime.settled() {
            model.memo = Some(Memo {
                roster: roster.clone(),
                presented_level,
                open_events,
                states,
                result: result.clone(),
                wanted: self.wanted.clone(),
            });
        }
        self.eligible = result;
        Ok(())
    }
    fn plan(&self, wanted: &BTreeSet<Site>, budget: usize) -> Vec<(Site, bool)> {
        self.enabled
            .difference(wanted)
            .map(|s| (*s, false))
            .chain(wanted.difference(&self.enabled).map(|s| (*s, true)))
            .filter(|(site, _)| !self.held.contains(site) && !self.reserved.contains_key(site))
            .take(budget.min(BATCH))
            .collect()
    }
    fn commit(&mut self, changes: &[(Site, bool)]) {
        for &(site, enabled) in changes {
            if enabled {
                self.enabled.insert(site);
            } else {
                self.enabled.remove(&site);
            }
        }
    }
    pub(in crate::net::players) fn commit_level(&mut self, changes: &[(Site, bool)], held: bool) {
        self.commit(changes);
        if held {
            self.held.extend(changes.iter().map(|(site, _)| *site));
        }
    }
    pub(in crate::net::players) fn release_levels(&mut self) {
        self.held.clear();
    }
}

impl PlayerListener {
    pub(super) fn holds_start_volume(
        &self,
        content: &event_logic::Content,
        participant: u16,
    ) -> bool {
        let event = content.event();
        self.event_discovery
            .eligible
            .get(&u64::from(participant))
            .is_some_and(|p| {
                p.start_volumes.contains(&Site {
                    scene_key: event.scene_content_key,
                    serializer: event.start_volume,
                })
            })
    }
    pub(super) fn event_available(&self, content: &event_logic::Content, participant: u16) -> bool {
        self.events
            .as_ref()
            .and_then(|c| c.availability())
            .is_none()
            || self
                .event_discovery
                .eligible
                .get(&u64::from(participant))
                .is_some_and(|p| p.eligible.contains(&content.event().game_mode_id))
    }
    /// Whether the participant holds this event's start area (its start-volume
    /// subscription): the event's installed start-volume program, not its map
    /// visibility. OBSERVED (#409 round 36, official mro-easy, P 377): the
    /// host subscribed P to 93 of the 99 ordinary start volumes at
    /// 2866.777-2867.180 s, among them sprint_race_042, circuitrace_019 and
    /// drag_race_005, whose visibility notifications (146, 13, 43) it never
    /// enabled in the whole session (READ: REP level 999 / 32 or a patch-3
    /// mission's completion, at level 23); it answered P's reports of those
    /// volumes in the race (circuitrace_019 filters 2982.606, sprint_race_042
    /// 467.344). Starting a race still needs the event's visibility
    /// ([`Self::event_available`]).
    pub(super) fn event_area_open(&self, content: &event_logic::Content, participant: u16) -> bool {
        self.events
            .as_ref()
            .and_then(|c| c.availability())
            .is_none()
            || self.holds_start_volume(content, participant)
    }
    pub(super) fn map_owns_notification(
        &self,
        content: &event_logic::Content,
        serializer: usize,
    ) -> bool {
        self.events
            .as_ref()
            .filter(|c| c.availability().is_some())
            .is_some_and(|c| {
                c.discovery_notifications().contains(&Site {
                    scene_key: content.event().scene_content_key,
                    serializer,
                })
            })
    }
    fn availability_failure(&mut self, producer: &'static str, error: impl std::fmt::Debug) {
        self.event_discovery.clear();
        self.event_discovery.failures = self.event_discovery.failures.saturating_add(1);
        if super::super::refusal::logged(self.event_discovery.failures) {
            tracing::warn!(
                connection = self.unsupported.connection(),
                producer,
                ?error,
                failures = self.event_discovery.failures,
                "event eligibility unavailable; starts disabled, movement remains eligible"
            );
        }
    }
    fn event_map_present(&self) -> bool {
        !self.event_state.failed
            && (self
                .participants
                .in_free_roam()
                .iter()
                .any(|p| self.free_roam_presented.contains(p))
                || self.crashing_event_participants().next().is_some()
                || self.event_state.restart_active().next().is_some())
    }
    fn event_map_roster(&self) -> BTreeSet<u64> {
        self.players
            .player_participants()
            .filter(|&p| {
                self.players
                    .owns_participant(HOST_SELECTOR as u8, self.persona, p)
            })
            .map(u64::from)
            .collect()
    }
    pub(super) fn advance_event_discovery(&mut self) -> Result<(), replication::Error> {
        if let Some(catalog) = self.events.clone().filter(|_| self.event_map_present()) {
            if let Some(content) = catalog.availability() {
                let result = match (&self.progression, &self.persistent) {
                    (Some(progression), Some(loaded)) => {
                        let roster = self.event_map_roster();
                        self.event_discovery.project(
                            content,
                            progression,
                            loaded,
                            &roster,
                            self.published_membership.as_ref(),
                            None,
                            self.ai.open_events(),
                        )
                    }
                    _ => Err("committed save or progression content missing".into()),
                };
                if let Err(error) = result {
                    self.availability_failure("saved and scene membership", error);
                }
            } else {
                self.event_discovery.wanted = catalog.discovery_notifications().clone();
            }
        } else {
            self.event_discovery.clear();
        }
        // Refresh eligibility even under backpressure, but defer publication.
        self.event_discovery.reserved.clear();
        if !self.outbound.entries.is_empty() {
            return Ok(());
        }
        self.event_discovery.reserved = self.event_area_notifications();
        let budget = nfs_world::session::MAX_RPC_QUEUE
            .saturating_sub(self.outbound.rpcs.len())
            .saturating_sub(self.scoring_state.held_rpcs.len())
            .saturating_sub(BATCH);
        if let Err(error) = self.publish_event_discovery(budget) {
            self.availability_failure("map notification publication", error);
        }
        Ok(())
    }
    fn publish_event_discovery(&mut self, budget: usize) -> Result<(), replication::Error> {
        let changes = self
            .event_discovery
            .plan(&self.event_discovery.wanted, budget);
        let calls = self.discovery_calls(&changes)?;
        self.outbound.extend_rpcs(calls);
        self.event_discovery.commit(&changes);
        Ok(())
    }
    /// The pending map notification changes of every event whose start
    /// volume this pass's reconcile subscribes or releases, for a participant
    /// whose pass swaps start areas (joins and releases events): the
    /// reconcile sends each just before that call (`event_reconcile_areas`).
    /// None when the pass does not reach the reconcile or only joins or only
    /// releases; the map then publishes them itself as before. OBSERVED, the
    /// 38 official swap rows (proposal
    /// `specs/proposals/start-areas-swap-in-notification-order.md`); the
    /// official session-entry burst also interleaves them, which is not built
    /// (it moved a story case's pursuit timing, lane drift2 OPEN.md section 7).
    fn event_area_notifications(&self) -> BTreeMap<Site, bool> {
        let mut reserved = BTreeMap::new();
        let Some(catalog) = self.events.as_ref() else {
            return reserved;
        };
        if self.event_discovery.enabled == self.event_discovery.wanted
            || self.event_state.failed
            || self.replication_origin_ms.is_none()
            || self.event_step_waits()
        {
            return reserved;
        }
        let (_, active) = self.event_active(&self.event_state);
        for participant in active {
            let areas = self
                .event_state
                .entries
                .get(&participant)
                .map(|entry| &entry.areas);
            let changed: Vec<(u32, bool)> = catalog
                .iter()
                .map(|content| {
                    let id = content.record_id();
                    let joined = areas.is_some_and(|a| a.contains_key(&id));
                    (id, self.event_area_open(content, participant), joined)
                })
                .filter(|&(_, available, joined)| available != joined)
                .map(|(id, available, _)| (id, available))
                .collect();
            // Only a pass that swaps one start area for another (it joins
            // and releases events of this participant) sends the
            // notifications beside the volumes: the shape of the 38 official
            // rows. Any other pass leaves them to the map, as before.
            if !(changed.iter().any(|&(_, on)| on) && changed.iter().any(|&(_, on)| !on)) {
                continue;
            }
            for (id, _) in changed {
                for &site in catalog.notifications(id) {
                    if let Some(enabled) = self.event_discovery.pending(site) {
                        reserved.insert(site, enabled);
                    }
                }
            }
        }
        reserved
    }
    /// One map notification change as its call; none for a removal on a
    /// scene that is gone (it needs no explicit call).
    pub(super) fn discovery_call(
        world: &replication::state::World,
        site: Site,
        enabled: bool,
    ) -> Result<Option<HostRpc>, replication::Error> {
        let Some((scene, selector)) = world.scene_endpoint(site.scene_key, site.serializer) else {
            if !enabled {
                return Ok(None);
            }
            return Err(replication::Error::UnknownObject);
        };
        Ok(Some(HostRpc::GameMode(event_logic::call(
            world,
            scene,
            selector,
            u32::from(!enabled),
            None,
            Arguments::None,
        )?)))
    }
    fn discovery_calls(
        &self,
        changes: &[(Site, bool)],
    ) -> Result<Vec<HostRpc>, replication::Error> {
        let world = self.players.objects();
        let mut calls = Vec::new();
        for &(site, enabled) in changes {
            calls.extend(Self::discovery_call(world, site, enabled)?);
        }
        Ok(calls)
    }

    /// The official host publishes newly eligible scene notifications before
    /// the player's level stat and its score keepers. Evaluate both levels with
    /// the same committed save and scene so unrelated map changes stay on their tick.
    pub(in crate::net::players) fn prepare_level_discovery(
        &mut self,
        old_level: i32,
        loaded: &Arc<crate::persistent::Loaded>,
        calls: &mut Vec<HostRpc>,
    ) -> Vec<(Site, bool)> {
        let Some(content) = self.events.as_ref().and_then(|c| c.availability()) else {
            return Vec::new();
        };
        let Some(progression) = self
            .progression
            .as_ref()
            .filter(|_| self.event_map_present())
        else {
            return Vec::new();
        };
        let roster = self.event_map_roster();
        let scene = self.published_membership.as_ref();
        let open_events = self.ai.open_events();
        let mut projection = self.event_discovery.clone();
        let result = (|| {
            projection.project(
                content,
                progression,
                loaded,
                &roster,
                scene,
                Some(old_level),
                open_events,
            )?;
            let old = std::mem::take(&mut projection.wanted);
            projection.project(
                content,
                progression,
                loaded,
                &roster,
                scene,
                None,
                open_events,
            )?;
            let changes: Vec<_> = old
                .difference(&projection.wanted)
                .filter(|site| projection.enabled.contains(site))
                .map(|site| (*site, false))
                .chain(
                    projection
                        .wanted
                        .difference(&old)
                        .filter(|site| !projection.enabled.contains(site))
                        .map(|site| (*site, true)),
                )
                .collect();
            let mut map_calls = self
                .discovery_calls(&changes)
                .map_err(|e| format!("{e:?}"))?;
            map_calls.append(calls);
            *calls = map_calls;
            Ok::<_, String>(changes)
        })();
        result.unwrap_or_else(|error| {
            self.availability_failure("level membership publication", error);
            Vec::new()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sites(n: usize) -> BTreeSet<Site> {
        (0..n)
            .map(|serializer| Site {
                scene_key: 10,
                serializer,
            })
            .collect()
    }
    #[test]
    fn bounded_membership_reconciles_restarts_and_repeated_ticks() {
        let mut state = State::default();
        let desired = sites(100);
        assert!(state.plan(&desired, 0).is_empty());
        while state.enabled != desired {
            let changes = state.plan(&desired, BATCH);
            assert!(!changes.is_empty() && changes.len() <= BATCH);
            state.commit(&changes);
        }
        assert!(state.plan(&desired, BATCH).is_empty());
        let empty = BTreeSet::new();
        let removed = state.plan(&empty, BATCH);
        assert!(removed.iter().all(|(_, on)| !on));
        state.commit(&removed);
        // A restart reversed while removal is still in progress: restore only
        // the memberships actually removed, without duplicating the remainder.
        assert_eq!(
            state.plan(&desired, BATCH),
            removed.iter().map(|(s, _)| (*s, true)).collect::<Vec<_>>()
        );
        while !state.enabled.is_empty() {
            state.commit(&state.plan(&empty, BATCH));
        }
        assert!(state.plan(&empty, BATCH).is_empty());
    }
    #[test]
    fn uncommitted_batches_and_other_connections_do_not_change_membership() {
        let state = State::default();
        let target = sites(20);
        let changes = state.plan(&target, BATCH);
        assert_eq!(state.plan(&target, BATCH), changes);
        let mut other = State::default();
        other.commit(&changes);
        assert_ne!(other.plan(&target, BATCH), changes);
        assert_eq!(state.plan(&target, BATCH), changes);
    }
    #[test]
    fn disabling_discovery_defers_for_queued_output_then_removes_membership() {
        use crate::event_logic::tests as fixture;
        let (players, _, _) = fixture::world();
        let mut listener = PlayerListener::new(fixture::PERSONA);
        listener.players = players;
        listener.event_discovery.enabled.insert(Site {
            scene_key: fixture::RACE,
            serializer: 6,
        });
        listener
            .outbound
            .push_entry((returning::empty_section(), Vec::new()));
        listener.advance_event_discovery().unwrap();
        assert_eq!(listener.event_discovery.enabled.len(), 1);
        assert!(listener.outbound.rpcs.is_empty());
        listener.outbound.entries.clear();
        listener.advance_event_discovery().unwrap();
        assert!(listener.event_discovery.enabled.is_empty());
        let HostRpc::GameMode(call) = listener.outbound.rpcs.pop_front().unwrap() else {
            panic!("notification")
        };
        assert_eq!(
            (call.target, call.selector),
            listener
                .players
                .objects()
                .scene_endpoint(fixture::RACE, 6)
                .unwrap()
        );
        assert_eq!(call.method, 1);
        assert_eq!(call.reference, None);
        listener.advance_event_discovery().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        // Unrelated recurring output must not starve map updates. Conversely,
        // reserve queue space for race/presentation calls near the queue bound.
        listener.event_discovery.enabled.insert(Site {
            scene_key: fixture::RACE,
            serializer: 6,
        });
        listener.outbound.push_rpc(HostRpc::GameMode(call));
        listener.advance_event_discovery().unwrap();
        assert!(listener.event_discovery.enabled.is_empty());
        assert_eq!(listener.outbound.rpcs.len(), 2);
        listener.outbound.rpcs.clear();
        listener
            .outbound
            .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE, HostRpc::GameMode(call));
        listener.event_discovery.enabled.insert(Site {
            scene_key: fixture::RACE,
            serializer: 6,
        });
        listener.advance_event_discovery().unwrap();
        assert_eq!(listener.event_discovery.enabled.len(), 1);
        assert_eq!(
            listener.outbound.rpcs.len(),
            nfs_world::session::MAX_RPC_QUEUE
        );
    }
}
