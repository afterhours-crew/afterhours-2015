// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! One activity instance's replicated composition, resolved the way an
//! authored event's is (`AssetIndex::event`, E994–E997): the launcher's game
//! mode with its serializer layout, its channels bound through the launcher,
//! its authored lifecycle and route; and every participant logic a
//! set-controlled spawner creates, in the activity instance (scene-owned) or
//! in a state prefab of the mode (owned by the mode, for the participants of
//! the state whose `ParticipantSetStateAdapter` controls the spawner). The
//! activity sub-level (`D?_SpeedRuns`, `D?_DriftCorners`) registers the mode
//! and all its logics.
use super::*;
mod sequence;

/// `ParticipantSetStateAdapter` link to the state whose members it lists
/// (`speedruncountdownstateprefab`: adapter 8 → state 3).
const ADAPTER_STATE: u32 = -1_641_905_730i32 as u32;
const STATE_ADAPTER: &str = "ParticipantSetStateAdapterEntityData";
const LOGIC_BLUEPRINT: &str = "ParticipantLogicBlueprint";
const PREDICATE_SPAWNER: &str = "ParticipantLogicSpawnerEntityData";
const GAME_MODE_ROOT: &str = "GameModeEntityData";
const MANAGER_SCENE: &str = "levels/genesis01/gameplay";

/// `GameModeEntity` output event `OnStarted` (name recovered from its
/// djb2-xor hash; `racegamemode` feeds the same event to a server telemetry
/// listener). The activity modes connect it, `NetworkedClient`, to their
/// client-only `SpeedWallOutput`'s `Update`.
pub const GAME_MODE_STARTED: u32 = -1_193_365_339i32 as u32;
/// `ScreenshotTrigger` input event `TakeScreenshot` (hash-recovered name).
pub const TAKE_SCREENSHOT: u32 = 786_796_978;

/// A `NetworkedClient` event row the host sends as an entity event message
/// (registry 86): the row's authored index in its bus as the event and the
/// bus's networked ordinal as the entity, the form the official host uses
/// for scoring rows (E914; `scoring::events::Composition::bus_entities`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RemoteEvent {
    pub entity: u16,
    pub index: u16,
}

/// The mode's lifecycle states by role, each the state serializer its
/// declaring prefab authors (the event path's `State` table does the same).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Roles {
    /// Speed runs only: the countdown state (`speedruncountdownstateprefab`).
    pub countdown: Option<usize>,
    /// The `*mainstateprefab` state; for speed runs the waypoints state of
    /// the `waypointgamemodestateprefab` it nests.
    pub main: usize,
    pub outro: usize,
    pub disqualified: usize,
    pub reporting: usize,
    pub final_state: usize,
    /// The root's secondary state.
    pub root: usize,
    /// The waypoints state's DNF transition (speed runs).
    pub dnf: Option<usize>,
    /// The leaving prefab's DNF-triggered transition, which the leave and
    /// restart choices take (`controlgamemodeleavingallowedstates`).
    pub dnf_triggered: Option<usize>,
}

/// A spawned participant logic of an activity.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ModeLogic {
    pub layout: Layout,
    pub owner: LogicOwner,
    /// The sets a scene-owned logic's spawner follows: each one's class and,
    /// when it is a scene serializer, its endpoint.
    pub sets: Vec<(String, Option<(u32, usize)>)>,
    /// `NetworkedClient` rows into a `ScreenshotTrigger`'s `TakeScreenshot`.
    pub screenshot: Vec<RemoteEvent>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LogicOwner {
    /// Spawned by the activity instance in its scene (launch, arming and
    /// done-set logics).
    Scene,
    /// Spawned in the game mode for the members of this state serializer.
    State(usize),
    /// Spawned in the game mode by a predicate-controlled spawner (leave and
    /// restart logics), for the mode's participants.
    GameMode,
    /// Spawned in the game mode for another participant set.
    OtherSet,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ActivityMode {
    pub key: u32,
    pub scene: String,
    pub scene_content_key: u32,
    /// The instance's `SimpleGameModeLauncher` scene serializer.
    pub launcher: usize,
    pub game_mode: GameMode,
    pub roles: Roles,
    /// `NetworkedClient` rows from the root's `OnStarted`.
    pub started: Vec<RemoteEvent>,
    /// The DNF transition's time-out in seconds, when the mode has one.
    pub dnf_timeout: Option<f32>,
    pub logics: Vec<ModeLogic>,
}
impl ActivityMode {
    pub fn logic(&self, blueprint: &str) -> Option<&ModeLogic> {
        self.logics.iter().find(|l| l.layout.blueprint == blueprint)
    }
    /// The logics a state's members get, in spawner order.
    pub fn state_logics(&self, state: usize) -> impl Iterator<Item = &ModeLogic> {
        self.logics
            .iter()
            .filter(move |l| l.owner == LogicOwner::State(state))
    }
}

/// The replicated composition a `SimpleGameModeLauncher` launches: its game
/// mode (layout, lifecycle, bindings through the launcher) and every
/// participant logic a set-controlled spawner creates, in the launcher's
/// prefab instance (scene-owned) or in the mode. Activities and collectible
/// spots both launch through it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LaunchedMode {
    pub scene: String,
    pub scene_content_key: u32,
    /// The launcher's scene serializer.
    pub launcher: usize,
    pub game_mode: GameMode,
    pub logics: Vec<ModeLogic>,
    /// Participant sequences bound through this launcher's state channel.
    #[serde(default)]
    pub sequences: Vec<Sequence>,
    /// Categories of this exact launcher's event details. None only in
    /// older prepared documents, which cannot answer held-mode predicates.
    #[serde(default)]
    pub categories: Option<BTreeSet<u32>>,
}

impl AssetIndex {
    /// Resolve the composition the launcher at `launcher` launches. Every
    /// channel binds through its own spawner (the launcher for the mode,
    /// the logic's spawner for a logic), never by channel asset alone.
    pub fn launched_mode(&mut self, launcher: discovery::Endpoint) -> Result<LaunchedMode, Error> {
        Ok(self.compose(launcher, &[])?.0)
    }

    /// Resolve `activity`'s replicated composition ([`Self::launched_mode`]
    /// with the activity lifecycle roles and rows).
    pub fn activity_mode(&mut self, activity: &Activity) -> Result<ActivityMode, Error> {
        let areas: Vec<discovery::Endpoint> = activity.notification_volumes().collect();
        let (launched, gm_sites) = self.compose(activity.launcher, &areas)?;
        let LaunchedMode {
            scene,
            scene_content_key,
            launcher,
            game_mode,
            mut logics,
            ..
        } = launched;
        let roles = roles(&game_mode)?;
        // The DNF transition's authored time-out, read as the event
        // resolver reads it.
        let dnf_timeout = match roles.dnf {
            Some(index) => {
                let site = gm_sites[index].clone();
                let mut graph = Graph::new(&mut self.assets);
                match Evaluator::new(&mut graph).field_or_input(
                    &site,
                    name("TimeOutDuration"),
                    "TimeOutDuration",
                )? {
                    Number::Float(v) if v.is_finite() && v > 0. && v <= 3600. => Some(v),
                    _ => return Err(bad("activity DNF time-out")),
                }
            }
            None => None,
        };
        let started = remote_events(
            &mut self.assets,
            &game_mode.layout.blueprint,
            Some((GAME_MODE_ROOT, GAME_MODE_STARTED)),
            None,
        )?;
        for logic in &mut logics {
            logic.screenshot = remote_events(
                &mut self.assets,
                &logic.layout.blueprint,
                None,
                Some(("ScreenshotTriggerEntityData", TAKE_SCREENSHOT)),
            )?;
        }
        Ok(ActivityMode {
            key: activity.key,
            scene,
            scene_content_key,
            launcher,
            game_mode,
            roles,
            started,
            dnf_timeout,
            logics,
        })
    }

    /// `gates`: the activity's notification area volumes (a drift corner's
    /// gates, a speed run's notification area), whose areas' notification
    /// logics (`activitynotificationplb`, spawned for the area volume's
    /// members) join the scene-owned logics.
    fn compose(
        &mut self,
        launcher_at: discovery::Endpoint,
        gates: &[discovery::Endpoint],
    ) -> Result<(LaunchedMode, Vec<Site>), Error> {
        let rules = Rules::from_json(&self.identity.participant_logic.to_json())?;
        let sequence_rules =
            crate::sequences::Rules::from_json(&self.identity.sequences.to_json())?;
        let scene_rules = self.identity.scenes.clone();
        let startup = self.startup_entries(&scene_rules.level)?;
        let mut graph = Graph::new(&mut self.assets);
        let mut scenes = SceneLookup {
            roots: scene_roots(&mut graph, &scene_rules.level, &startup)?,
            rules: &scene_rules,
            endpoints: BTreeMap::new(),
            loaded: BTreeSet::new(),
        };
        let (scene, root) = scenes
            .roots
            .iter()
            .find(|(name, _)| crate::assets::scene_key(name) == launcher_at.scene_key)
            .map(|(n, r)| (n.clone(), r.clone()))
            .ok_or_else(|| bad("activity scene"))?;
        let scene_nodes = graph.read(root)?;
        let mut launchers = vec![];
        for node in scene_nodes.iter().filter(|n| n.object.class == LAUNCHER) {
            let endpoint = scenes.endpoint(&mut graph, &node.site)?;
            if endpoint == (launcher_at.scene_key, launcher_at.serializer) {
                launchers.push(node.site.clone());
            }
        }
        let [launcher] = <[Site; 1]>::try_from(launchers)
            .map_err(|_| bad("activity launcher missing or ambiguous"))?;
        let gm_name = graph.target_field(&launcher, "GameMode")?.0;
        let gm_nodes = graph.read(Site::root(&gm_name))?;
        let (gm_buses, gm_fields) = fields(&gm_nodes, &rules, GAME_MODE_ROOT)?;
        let gm_root = gm_fields[0].0.clone();
        let channels: Vec<(Site, String)> = gm_fields
            .iter()
            .filter(|(_, class, kind)| {
                *kind == Kind::RpcReference && channel_class(class).is_some()
            })
            .map(|(site, class, _)| (site.clone(), class.clone()))
            .collect();
        let bound = bind(&mut graph, &channels, &gm_root, &launcher, &rules)?;
        let mut gm_binding = BTreeMap::new();
        for ((reference, _), target) in channels.iter().zip(bound) {
            let (content_key, serializer) = scenes.endpoint(&mut graph, &target)?;
            gm_binding.insert(
                reference.clone(),
                (
                    target,
                    Binding::Scene {
                        content_key,
                        serializer,
                    },
                ),
            );
        }
        let details_channels: Vec<_> = gm_fields
            .iter()
            .filter(|(_, class, _)| class == "EventDetailsChannelReferenceEntityData")
            .filter_map(|(site, _, _)| gm_binding.get(site).map(|(target, _)| target.clone()))
            .collect();
        let [details_channel] = details_channels.as_slice() else {
            return Err(bad("launched mode event details channel"));
        };
        let port = one_port(&mut graph, details_channel)?;
        let details = graph
            .links(details_channel, port)?
            .into_iter()
            .filter_map(|target| match graph.object(&target.site) {
                Ok(object) if object.class == DETAILS => Some(Ok(target.site)),
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let [details] = details.as_slice() else {
            return Err(bad("launched mode event details"));
        };
        let categories = intro::results::categories(&mut graph, details)?;
        let manager_root = scenes
            .roots
            .get(MANAGER_SCENE)
            .ok_or_else(|| bad("activity manager scene"))?
            .clone();
        let manager_nodes = graph.read(manager_root)?;
        let mut root_bindings = [(0, 0); 3];
        let mut game_mode_bus = None;
        for (slot, class) in MANAGER_CLASSES.iter().enumerate() {
            let mut found = manager_nodes.iter().filter(|n| n.object.class == *class);
            let node = found
                .next()
                .ok_or_else(|| bad(&format!("manager scene has no {class}")))?;
            if found.next().is_some() {
                return Err(bad(&format!("manager scene has several {class}")));
            }
            root_bindings[slot] = scenes.endpoint(&mut graph, &node.site)?;
            if slot == 1 {
                game_mode_bus = Some(embedded_bus(&manager_nodes, &node.site)?);
            }
        }
        let gm_fields_out = gm_fields
            .iter()
            .map(|(site, class, kind)| {
                Ok(Field {
                    kind: *kind,
                    class: class.clone(),
                    asset: site.key.0.clone(),
                    object: site.key.1,
                    binding: gm_binding.get(site).map(|(_, b)| *b),
                    mirrors: mirrored(&mut graph, site)?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let gm_index: BTreeMap<Site, usize> = gm_fields
            .iter()
            .enumerate()
            .map(|(i, (site, _, _))| (site.clone(), i))
            .collect();
        let mut lifecycle = lifecycle::extract(&mut graph, &gm_fields)?;
        lifecycle.bindings.channels = lifecycle::channels::read(&mut graph, &gm_binding)?;
        lifecycle::resolve_configurations(&mut lifecycle, &mut graph, &gm_fields, &gm_binding)?;
        lifecycle::resolve_imports(
            &mut lifecycle,
            &mut graph,
            &gm_fields,
            &gm_binding,
            |graph, site| scenes.endpoint(graph, site),
        )?;
        // The route: speed runs bind the instance's waypoint-list channel.
        let (mut checkpoints, mut points, mut checkpoint_points, mut laps) =
            (vec![], vec![], vec![], 1);
        let waypoints = scene_nodes
            .iter()
            .find(|n| {
                n.object.class == WAYPOINTS_CHANNEL
                    && n.site.bus == launcher.bus
                    && n.site.parents == launcher.parents
            })
            .map(|n| n.site.clone());
        if let Some(waypoints) = waypoints {
            laps = route::laps(&mut graph, &waypoints)?;
            let port = one_port(&mut graph, &waypoints)?;
            for target in graph.links(&waypoints, port)? {
                if target.port != 0 || graph.object(&target.site)?.class != CHECKPOINT {
                    return Err(bad("activity checkpoint endpoint"));
                }
                checkpoints.push(scenes.endpoint(&mut graph, &target.site)?);
                points.push(route::point(&mut graph, &target.site)?);
                checkpoint_points.push(route::checkpoint(&mut graph, &target.site)?);
            }
            if checkpoints.len() > MAX_CHECKPOINTS {
                return Err(bad("activity checkpoint bound"));
            }
        }
        let game_mode = GameMode {
            lifecycle,
            recovery: recovery::extract(&gm_nodes)?,
            layout: Layout {
                blueprint: gm_name.clone(),
                asset: Asset {
                    bundle: 0,
                    type_id: 0,
                    local_index: 0,
                },
                catalog: vec![],
                bus_count: gm_buses,
                sub_id: game_mode_bus.ok_or_else(|| bad("game mode manager bus"))?,
                occurrence: 0,
                fields: gm_fields_out,
            },
            root_bindings,
            checkpoints,
            points,
            checkpoint_points,
            drift: route::drift(&gm_nodes)?,
            pacing: None,
            standings_interval: None,
            laps,
            event_time: None,
            target_time: None,
            // The drift trial's scene target; activities read no such channel.
            target_score: None,
            score_links: score_links(&mut graph, &gm_nodes, &gm_root, &launcher, &rules)?,
        };
        // Spawned participant logics.
        let spawn = |graph: &mut Graph<Assets>,
                     scenes: &mut SceneLookup<'_>,
                     spawner: &Site,
                     owner: LogicOwner,
                     owner_nodes: &[Node]|
         -> Result<ModeLogic, Error> {
            let name = graph.target_field(spawner, LOGIC_BLUEPRINT)?.0;
            let nodes = graph.read(Site::root(&name))?;
            let (buses, field_sites) = shape(&nodes, &rules)?;
            let refs: Vec<(Site, String)> = field_sites
                .iter()
                .filter(|(_, k)| *k == Kind::RpcReference)
                .map(|(s, _)| Ok((s.clone(), graph.object(s)?.class)))
                .collect::<Result<_, Error>>()?;
            let targets = bind(graph, &refs, &field_sites[0].0, spawner, &rules)?;
            let mut bindings = BTreeMap::new();
            for ((reference, _), target) in refs.iter().zip(targets) {
                let binding = match gm_index.get(&target) {
                    Some(index) => Binding::GameMode { serializer: *index },
                    None => {
                        let (content_key, serializer) = scenes.endpoint(graph, &target)?;
                        Binding::Scene {
                            content_key,
                            serializer,
                        }
                    }
                };
                bindings.insert(reference.clone(), binding);
            }
            let sub_id = match owner {
                LogicOwner::Scene => scenes.embedded_bus(graph, spawner)?,
                _ => embedded_bus(owner_nodes, spawner)?,
            };
            let layout = Layout {
                blueprint: name.to_lowercase(),
                asset: Asset {
                    bundle: 0,
                    type_id: 0,
                    local_index: 0,
                },
                catalog: vec![],
                bus_count: buses,
                sub_id,
                occurrence: 0,
                fields: field_sites
                    .iter()
                    .map(|(site, kind)| {
                        Ok(Field {
                            kind: *kind,
                            class: graph.object(site)?.class,
                            asset: site.key.0.clone(),
                            object: site.key.1,
                            binding: bindings.get(site).copied(),
                            mirrors: mirrored(graph, site)?,
                        })
                    })
                    .collect::<Result<_, Error>>()?,
            };
            layout.profile()?;
            let mut sets = vec![];
            if owner == LogicOwner::Scene {
                for set in graph.links(spawner, SPAWNER_SET)? {
                    let class = graph.object(&set.site)?.class;
                    sets.push((class, scenes.endpoint(graph, &set.site).ok()));
                }
            }
            Ok(ModeLogic {
                layout,
                owner,
                sets,
                screenshot: vec![],
            })
        };
        let mut logics = vec![];
        for node in scene_nodes
            .iter()
            .filter(|n| rules.spawners.contains(&n.object.class))
        {
            // The instance's own spawners, and each of its notification
            // areas' spawners (the areas are separate instances in the
            // scene).
            let gate = !gates.is_empty()
                && node.object.class == super::SPAWNER
                && graph.target_field(&node.site, LOGIC_BLUEPRINT)?.0 == super::NOTIFICATION_LOGIC
                && {
                    let mut found = false;
                    for set in graph.links(&node.site, super::SPAWNER_SET)? {
                        if let Ok((scene_key, serializer)) = scenes.endpoint(&mut graph, &set.site)
                            && gates.contains(&discovery::Endpoint {
                                scene_key,
                                serializer,
                            })
                        {
                            found = true;
                        }
                    }
                    found
                };
            if !gate && !node.site.parents.starts_with(&launcher.parents) {
                continue;
            }
            logics.push(spawn(
                &mut graph,
                &mut scenes,
                &node.site,
                LogicOwner::Scene,
                &scene_nodes,
            )?);
        }
        for node in gm_nodes
            .iter()
            .filter(|n| rules.spawners.contains(&n.object.class))
        {
            // A predicate-controlled spawner (the leave and restart logics
            // of `controlgamemodeleaving*allowedstates`) spawns for the
            // participants its predicate admits; the events path creates
            // those logics when the mode starts (E994 Started step).
            if node.object.class == PREDICATE_SPAWNER {
                logics.push(spawn(
                    &mut graph,
                    &mut scenes,
                    &node.site,
                    LogicOwner::GameMode,
                    &gm_nodes,
                )?);
                continue;
            }
            let mut states = BTreeSet::new();
            let mut sets = vec![];
            for set in graph.links(&node.site, SPAWNER_SET)? {
                let class = graph.object(&set.site)?.class;
                if class != STATE_ADAPTER {
                    sets.push(class);
                    continue;
                }
                for state in graph.links(&set.site, ADAPTER_STATE)? {
                    let class = graph.object(&state.site)?.class;
                    match gm_index.get(&state.site) {
                        Some(&index) => {
                            states.insert(index);
                        }
                        None => sets.push(format!("state {class}")),
                    }
                }
            }
            let owner = match (states.len(), sets.len()) {
                (1, 0) => LogicOwner::State(states.into_iter().next().unwrap_or_default()),
                // Another participant set (the AI DNF logic's set): spawned for
                // members the host does not have in a solo activity.
                (0, 1..) => LogicOwner::OtherSet,
                _ => {
                    let blueprint = graph.target_field(&node.site, LOGIC_BLUEPRINT)?.0;
                    return Err(bad(&format!(
                        "activity mode spawner of {blueprint}: states {states:?}, sets {sets:?}"
                    )));
                }
            };
            logics.push(spawn(
                &mut graph,
                &mut scenes,
                &node.site,
                owner,
                &gm_nodes,
            )?);
        }
        // Occurrence numbers per blueprint, in composition order.
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for logic in &mut logics {
            let n = seen.entry(logic.layout.blueprint.clone()).or_default();
            logic.layout.occurrence = *n;
            *n += 1;
        }
        let sequences = sequence::extract(
            &mut graph,
            &mut scenes,
            &rules,
            &sequence_rules,
            &gm_fields,
            &gm_binding,
            &manager_nodes,
        )?;
        let bundle = startup
            .iter()
            .position(|e| e.kind == StartupKind::SubLevel && e.name.eq_ignore_ascii_case(&scene))
            .and_then(|i| u16::try_from(i + 1).ok())
            .ok_or_else(|| bad("activity bundle is not loaded"))?;
        let catalog = self.catalog(&scene)?;
        let mut mode = LaunchedMode {
            scene_content_key: crate::assets::scene_key(&scene),
            scene,
            launcher: launcher_at.serializer,
            game_mode,
            logics,
            sequences,
            categories: Some(categories),
        };
        let layouts = std::iter::once(&mut mode.game_mode.layout)
            .chain(mode.logics.iter_mut().map(|l| &mut l.layout))
            .chain(mode.sequences.iter_mut().map(|s| &mut s.layout));
        for layout in layouts {
            let r = self.reference(&mode.scene, &layout.blueprint)?;
            layout.asset = Asset {
                bundle,
                type_id: u16::try_from(r.class_id).map_err(|_| bad("activity class ID"))?,
                local_index: u16::try_from(r.local_index).map_err(|_| bad("activity ordinal"))?,
            };
            layout.catalog = catalog.clone();
        }
        mode.game_mode.layout.profile()?;
        let sites = gm_fields.into_iter().map(|(site, _, _)| site).collect();
        Ok((mode, sites))
    }
}

/// Each role's state serializer: the one state its declaring prefab
/// authors, with the class the role needs.
fn roles(game_mode: &GameMode) -> Result<Roles, Error> {
    let fields = &game_mode.layout.fields;
    let find = |asset: &dyn Fn(&str) -> bool, classes: &[&str]| -> Result<Option<usize>, Error> {
        let found: Vec<usize> = fields
            .iter()
            .enumerate()
            .filter(|(_, f)| asset(&f.asset) && classes.contains(&f.class.as_str()))
            .map(|(i, _)| i)
            .collect();
        match found.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(*one)),
            _ => Err(bad("activity state role is ambiguous")),
        }
    };
    let state = ["GameModeStateEntityData"];
    let states: Vec<String> = fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.class.contains("State"))
        .map(|(i, f)| format!("{i} {} {}", f.class, f.asset))
        .collect();
    let need = |role: Option<usize>, what: &str| {
        role.ok_or_else(|| bad(&format!("activity mode has no {what} state: {states:?}")))
    };
    let roles = Roles {
        countdown: find(
            &|a| a == "gameplay/activities/speedruncountdownstateprefab",
            &state,
        )?,
        // Drift corners author a plain state in their main prefab; the
        // speed-run main prefab nests the race's waypoints state prefab.
        main: need(
            find(
                &|a| a.starts_with("gameplay/activities/") && a.ends_with("mainstateprefab"),
                &state,
            )?
            .or(find(
                &|a| a == "gameplay/gamemodes/waypointgamemodestateprefab",
                &["WaypointsGameModeStateEntityData"],
            )?),
            "main",
        )?,
        outro: need(
            find(
                &|a| a.starts_with("gameplay/activities/") && a.ends_with("outrostateprefab"),
                &state,
            )?,
            "outro",
        )?,
        disqualified: need(
            find(
                &|a| a == "gameplay/activities/disqualifiedstateprefab",
                &state,
            )?,
            "disqualified",
        )?,
        reporting: need(
            find(
                &|a| a == "gameplay/gamemodes/states/resultreportingstate",
                &state,
            )?,
            "result reporting",
        )?,
        final_state: need(
            find(
                &|a| a == "gameplay/gamemodes/gamemodefinalstateprefab",
                &["SimpleGameModeStateEntityData"],
            )?,
            "final",
        )?,
        root: game_mode
            .lifecycle
            .root_state
            .ok_or_else(|| bad("activity mode has no root state"))?,
        dnf: find(&|_| true, &["DNFGameModeStateTransitionEntityData"])?,
        dnf_triggered: find(
            &|_| true,
            &["DNFTriggeredGameModeStateTransitionEntityData"],
        )?,
    };
    let lifecycle = &game_mode.lifecycle;
    if lifecycle.final_state != roles.final_state
        || lifecycle.initial != roles.countdown.unwrap_or(roles.main)
    {
        return Err(bad(
            "activity mode lifecycle disagrees with its state prefabs",
        ));
    }
    Ok(roles)
}

/// The `NetworkedClient` rows of `blueprint` from a source (class, event)
/// or into a target (class, event), as entity event messages.
fn remote_events(
    assets: &mut Assets,
    blueprint: &str,
    source: Option<(&str, u32)>,
    target: Option<(&str, u32)>,
) -> Result<Vec<RemoteEvent>, Error> {
    use nfs_world::scoring::events::Delivery;
    let composition = crate::scoring::events::read(assets, blueprint)?;
    let matches = |end: &nfs_world::scoring::events::Endpoint, want: Option<(&str, u32)>| {
        want.is_none_or(|(class, event)| {
            end.event == event
                && composition
                    .nodes
                    .get(usize::from(end.node))
                    .is_some_and(|n| n.class == class)
        })
    };
    let mut rows = vec![];
    for connection in &composition.connections {
        let Delivery::NetworkedClient(remote) = connection.delivery else {
            continue;
        };
        if !matches(&connection.source, source) || !matches(&connection.target, target) {
            continue;
        }
        let entity = composition
            .bus_entities
            .get(usize::from(remote.bus))
            .copied()
            .flatten()
            .ok_or_else(|| bad("activity networked event on a bus without a client entity"))?;
        rows.push(RemoteEvent {
            entity,
            index: remote.index,
        });
    }
    Ok(rows)
}
