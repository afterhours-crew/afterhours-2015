// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed-content checks of event preparation, per family. Gated on
//! `AFTERHOURS_GAME_DIR`; without it every test prints "skipped" and passes
//! without asserting anything about the installation. Prepared content is
//! built from the installation into `AFTERHOURS_CONTENT_CACHE` (default: a
//! directory under the system temporary directory) and reused by later runs.
use super::catalog::prepare;
use nfs_content::{Options, assets::AssetIndex, events::discovery::Entry};
use nfs_world::scoring::interpreter::Category;
use std::{
    collections::BTreeMap,
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
};

pub(crate) struct Installed {
    pub index: AssetIndex,
    pub generated: crate::install_content::Generated,
    pub categories: BTreeMap<u32, Category>,
    /// The free-roam scoring participants (the base of event scoring content).
    pub scoring: std::sync::Arc<nfs_content::scoring::content::ScoringContent>,
    pub items: nfs_services::item_content::ItemContent,
    pub vehicles: crate::vehicle_content::Content,
    /// Every authored launcher (normal, narrative and prestige variants).
    pub roster: Vec<Entry>,
}

/// How many installations the test process keeps at most. Each test holds
/// one for its whole body, as it held the single one before; with several,
/// that many installed tests run side by side instead of queueing behind one
/// lock. The first is loaded by [`load`]; every later one is a fork of it
/// ([`Installed::fork`]), not a second load.
const INSTANCES: usize = 4;

struct Pool {
    free: Vec<Installed>,
    loaded: usize,
    /// A fork of the first loaded installation, taken right after its load
    /// and never leased: the source of every later instance.
    template: Option<Installed>,
}

static POOL: Mutex<Pool> = Mutex::new(Pool {
    free: Vec::new(),
    loaded: 0,
    template: None,
});

/// How many times this test process ran [`load`].
static LOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static RETURNED: Condvar = Condvar::new();

fn pool() -> MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// One id list's preparation, made once per test process.
#[derive(Default)]
struct Memo {
    value: OnceLock<Arc<prepare::Prepared>>,
    /// How many times this list was prepared (at most once with the memo).
    runs: std::sync::atomic::AtomicUsize,
}

/// Prepared batches by their exact id list (test speed only; see
/// [`Installed::prepare`]).
static PREPARED: Mutex<BTreeMap<Vec<String>, Arc<Memo>>> = Mutex::new(BTreeMap::new());

fn prepared() -> MutexGuard<'static, BTreeMap<Vec<String>, Arc<Memo>>> {
    PREPARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// One loaded installation, held by one test; returned to the pool when the
/// test ends, also when it fails.
pub(crate) struct Lease(Option<Installed>);

impl Deref for Lease {
    type Target = Installed;
    fn deref(&self) -> &Installed {
        self.0.as_ref().expect("held until drop")
    }
}

impl DerefMut for Lease {
    fn deref_mut(&mut self) -> &mut Installed {
        self.0.as_mut().expect("held until drop")
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(installed) = self.0.take() {
            pool().free.push(installed);
            RETURNED.notify_one();
        }
    }
}

fn load(game: PathBuf) -> Installed {
    LOADS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let cache = std::env::var_os("AFTERHOURS_CONTENT_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("afterhours-installed-content"));
    let generated = crate::install_content::resolve(
        std::path::Path::new(""),
        &game,
        Some(&cache),
        &Options::default(),
    )
    .unwrap();
    let mut index = AssetIndex::open(&game, &Options::default()).unwrap();
    let scoring = std::sync::Arc::new(
        crate::prepared_content::scoring::prepare(&mut index, "levels/genesis01/gameplay", None)
            .unwrap(),
    );
    let categories = scoring.categories.clone();
    let items = nfs_services::item_content::ItemContent::load(&generated.item_content).unwrap();
    let vehicles = crate::vehicle_content::Content::load_with_parts(
        &generated.vehicle_profiles,
        items.inventory().unwrap().bindings(),
        Some(&generated.vehicle_parts),
    )
    .unwrap();
    let roster = index.event_availability().unwrap().entries;
    Installed {
        index,
        generated,
        categories,
        scoring,
        items,
        vehicles,
        roster,
    }
}

/// The shared installation, or None (test skipped) without a game directory
/// (`nfs_content::installed_fixture::game_dir` prints the skip text).
pub(crate) fn installed() -> Option<Lease> {
    let game = nfs_content::installed_fixture::game_dir()?;
    let mut pool = pool();
    loop {
        if let Some(installed) = pool.free.pop() {
            return Some(Lease(Some(installed)));
        }
        if pool.loaded == 0 {
            // The one load runs alone, as the single fixture's did: it may
            // build the prepared-content cache.
            let installed = load(game);
            pool.template = Some(installed.fork());
            pool.loaded = 1;
            return Some(Lease(Some(installed)));
        }
        if pool.loaded < INSTANCES {
            // A fork of the loaded installation: the same validated
            // installation and the same loaded content, with its own reader
            // (`AssetIndex::fork`, as the preparation workers use it).
            let installed = pool
                .template
                .as_ref()
                .expect("kept by the first load")
                .fork();
            pool.loaded += 1;
            return Some(Lease(Some(installed)));
        }
        pool = RETURNED.wait(pool).unwrap_or_else(|e| e.into_inner());
    }
}

impl Installed {
    /// Another installation of the same game directory without a second
    /// load: the index is an independently positioned reader sharing the
    /// decoded objects read so far (`AssetIndex::fork`); the loaded content
    /// is cloned.
    fn fork(&self) -> Installed {
        Installed {
            index: self.index.fork(),
            generated: self.generated.clone(),
            categories: self.categories.clone(),
            scoring: self.scoring.clone(),
            items: self.items.clone(),
            vehicles: self.vehicles.clone(),
            roster: self.roster.clone(),
        }
    }

    /// Prepare every listed variant; refusals are returned, never fatal.
    ///
    /// The same id list is prepared once per test process: every pooled
    /// installation is the first one or a fork of it (the same installation,
    /// categories, vehicles and items), so a list's preparation is the same
    /// in every test, and many tests prepare the same lists (for example
    /// `sprint_race_007` beside the event under test). A later call with the
    /// same list shares the first call's result ([`PREPARED`]); a call made
    /// while that list is being prepared waits for it.
    pub fn prepare(&mut self, ids: &[&str]) -> Arc<prepare::Prepared> {
        let roster = self.authored(ids);
        let key = ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let memo = prepared().entry(key).or_default().clone();
        memo.value
            .get_or_init(|| {
                memo.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Arc::new(self.roster_with_workers(roster))
            })
            .clone()
    }
    /// [`Installed::prepare`] without the per-process memo: a preparation
    /// on this installation's own reader.
    pub fn prepare_unshared(&mut self, ids: &[&str]) -> prepare::Prepared {
        let roster = self.authored(ids);
        self.roster_with_workers(roster)
    }
    /// The authored entries of `ids`, in roster order.
    fn authored(&self, ids: &[&str]) -> Vec<Entry> {
        let roster: Vec<_> = self
            .roster
            .iter()
            .filter(|e| ids.contains(&e.id.as_str()))
            .cloned()
            .collect();
        assert_eq!(roster.len(), ids.len(), "every requested id is authored");
        roster
    }
    fn roster_with_workers(&mut self, roster: Vec<Entry>) -> prepare::Prepared {
        prepare::roster_with_workers(
            &mut self.index,
            roster,
            &self.categories,
            Some(&self.vehicles),
            Some(&self.items),
            2,
        )
        .unwrap()
    }
    /// Every authored variant of one installed game mode.
    pub fn family(&self, mode: &str) -> Vec<String> {
        self.roster
            .iter()
            .filter(|e| e.game_mode == mode)
            .map(|e| e.id.clone())
            .collect()
    }
}

/// The server test process writes the installed-content marker exactly once
/// for the supported build, however many installed tests opened the
/// directory (the readiness gate counts it in the installed test log).
#[test]
fn installed_marker_is_written_exactly_once_in_the_server_test_process() {
    use nfs_content::installed_fixture::{game_dir, marker, markers_written, parse_marker};
    let Some(dir) = game_dir() else {
        return;
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| assert_eq!(game_dir().as_deref(), Some(dir.as_path())));
        }
    });
    assert_eq!(markers_written(), 1);
    let line = parse_marker(marker().expect("the supported build writes the marker")).unwrap();
    assert_eq!(line.dir, dir.display().to_string());
    assert_eq!(line.nfs16_sha256, nfs_services::SUPPORTED_BUILD_SHA256);
    assert_eq!(line.builder_revision, nfs_content::BUILDER_REVISION);
}

#[test]
fn every_sprint_variant_prepares_and_030_nar_records_under_its_standard_wall() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(super::request::SPRINT_MODE);
    assert_eq!(ids.len(), 65, "26 normal, 26 narrative, 13 prestige");
    let started = std::time::Instant::now();
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    eprintln!(
        "prepared {} sprint variants in {:?}; refused {:?}",
        prepared.contents().count(),
        started.elapsed(),
        prepared.refused()
    );
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    assert_eq!(prepared.contents().count(), 65);
    let category = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .map(|c| (c.category().to_owned(), c.speedwall_event()))
            .unwrap()
    };
    let (narrative, key) = category("gameplay/gamemodes/sprint_race_030_nar");
    let (standard, standard_key) = category("gameplay/gamemodes/sprint_race_030");
    assert_eq!(narrative, standard);
    assert_eq!(key, standard_key);
}

/// The structural state resolution reproduces the race family's former fixed
/// table on every installed sprint and circuit (the circuit's secondary root
/// state is its own mode's), and leaves the optional states out where the
/// other families author none (E1284 selector tables).
#[test]
fn lifecycle_states_resolve_from_the_authored_graph_in_every_family() {
    use super::{RACE_STATES, State};
    let Some(mut installed) = installed() else {
        return;
    };
    let mut ids = installed.family(super::request::SPRINT_MODE);
    ids.extend(installed.family(super::request::CIRCUIT_MODE));
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    for content in prepared.contents() {
        let layout = content.game_mode_layout();
        for (state, asset, class) in RACE_STATES {
            let asset = if state == State::Main {
                layout.blueprint.as_str()
            } else {
                asset
            };
            let field = &layout.fields[content.state(state)];
            assert_eq!(
                (field.asset.as_str(), field.class.as_str()),
                (asset, class),
                "{}: {state:?}",
                content.event().game_mode_id
            );
        }
    }
}

#[test]
fn every_circuit_variant_prepares_with_placement_tiers_and_laps() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(super::request::CIRCUIT_MODE);
    assert_eq!(ids.len(), 24, "10 normal, 10 narrative, 4 prestige");
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    for content in prepared.contents() {
        let event = content.event();
        let tiers = event.placement_rewards.unwrap();
        assert_eq!(tiers[0], event.rewards, "{}", event.game_mode_id);
        assert!(event.game_mode.laps >= 2, "{}", event.game_mode_id);
        assert_eq!(content.family(), super::Family::Circuit);
        assert_eq!(
            content.record_completion(),
            super::RecordCompletion::Constant(1)
        );
    }
    let circuit = prepared
        .contents()
        .find(|c| c.event().game_mode_id == "gameplay/gamemodes/circuitrace_005")
        .unwrap();
    // E1284 manu-easy circuit_005: 20 points, 2 laps, word 2 on the goals.
    assert_eq!(circuit.event().game_mode.checkpoints.len(), 20);
    assert_eq!(circuit.event().game_mode.laps, 2);
    let (nfs_world::replication::Initial::GotoWaypointGoal(goal), _) = circuit.race_goal().unwrap()
    else {
        panic!("route goal")
    };
    assert_eq!((goal.word, goal.flags), (2, [false, false]));
}

/// The installed time-trial mode family (it also launches `drifttrial_029`
/// and `drag_time_trial_001`): every normal and narrative variant prepares
/// with an authored target, and the prestige variants take theirs from the
/// prestige config (`prestigebronzetargets` -> `PrestigeTimeTrials`).
/// time_trial_035_pres and 038_pres leave their WYW-threshold tier unbound,
/// so its range comparisons read their authored `Value` (0).
#[test]
fn every_time_trial_variant_prepares_with_its_target() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(super::request::TIME_TRIAL_MODE);
    assert_eq!(ids.len(), 42);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    assert_eq!(prepared.contents().count(), 42);
    for content in prepared.contents() {
        let target = content.event().game_mode.target_time.unwrap();
        assert!(target > 0., "{}", content.event().game_mode_id);
        assert_eq!(content.family(), super::Family::TimeTrial);
        assert_eq!(
            content.record_completion(),
            super::RecordCompletion::Constant(0)
        );
        // A missed target pays the time-trial cash channel's failed amount.
        let failed = content.event().failed_cash.unwrap();
        eprintln!("{} failed cash {failed}", content.event().game_mode_id);
        assert!(
            (0..content.event().rewards.cash).contains(&failed),
            "{}",
            content.event().game_mode_id
        );
        // ... and its failed event REP, the REP reward prefab's "other"
        // output (E1288 O5): one of the three RepLevel tiers.
        let failed_rep = content.event().failed_rep.unwrap();
        eprintln!("{} failed REP {failed_rep}", content.event().game_mode_id);
        assert!(
            [1_500, 2_500, 3_500].contains(&failed_rep),
            "{}",
            content.event().game_mode_id
        );
        let late = super::Finish {
            race_ms: (target * 1000.) as i32 + 1,
            position: 1,
            participants: 1,
            score: None,
        };
        assert_eq!(
            content.rewards_for_finish(late).unwrap(),
            super::Rewards {
                cash: failed,
                rep: failed_rep
            }
        );
    }
    // E1288 O5: the failed REP by the event's RepLevel (0-10, 11-25, 26-50),
    // the same for the narrative variant, while the passed REP takes the
    // narrative factor 1.5. The official failed time_trial_032 (RepLevel 9)
    // sent 1,500 and its passes 9,000 and 13,500 (narrative). Every prestige
    // placement has RepLevel 50 or 35.
    let rewards = |id: &str| {
        let content = prepared
            .contents()
            .find(|c| c.event().game_mode_id == format!("gameplay/gamemodes/{id}"))
            .unwrap_or_else(|| panic!("{id} prepared"));
        let target = content.event().game_mode.target_time.unwrap();
        let at = |race_ms| super::Finish {
            race_ms,
            position: 1,
            participants: 1,
            score: None,
        };
        (
            content
                .rewards_for_finish(at((target * 1000.) as i32 + 1))
                .unwrap()
                .rep,
            content.rewards_for_finish(at(1_000)).unwrap().rep,
        )
    };
    assert_eq!(rewards("time_trial_032"), (1_500, 9_000));
    assert_eq!(rewards("time_trial_032_nar"), (1_500, 13_500));
    assert_eq!(rewards("time_trial_001").0, 2_500);
    assert_eq!(rewards("time_trial_030").0, 3_500);
    assert_eq!(rewards("drifttrial_029").0, 2_500);
    assert_eq!(rewards("drag_time_trial_001").0, 3_500);
    let mut prestige = 0;
    for content in prepared.contents() {
        let id = &content.event().game_mode_id;
        if id.ends_with("_pres") {
            assert_eq!(content.event().failed_rep, Some(3_500), "{id}");
            prestige += 1;
        }
    }
    assert!(prestige > 0);
    let target = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap()
            .event()
            .game_mode
            .target_time
            .unwrap()
    };
    // E1284: the official 027_nar success took 70.926 s and beat its target.
    eprintln!(
        "time_trial_027 target {} s, _nar {} s",
        target("gameplay/gamemodes/time_trial_027"),
        target("gameplay/gamemodes/time_trial_027_nar")
    );
    assert!(target("gameplay/gamemodes/time_trial_027_nar") > 70.926);
    for id in ["035", "038"] {
        let id = format!("gameplay/gamemodes/time_trial_{id}_pres");
        eprintln!("{id} target {} s", target(&id));
    }
}

/// The drift contest's timer (E1284: exactly 120 s in all five official
/// attempts) is the event scene's authored `EventTime`, published to the
/// timed-event state through the mode's channel. Untimed modes have none.
#[test]
fn drift_contest_event_time_is_the_scene_authored_duration() {
    let Some(mut installed) = installed() else {
        return;
    };
    for (id, expected) in [
        ("gameplay/gamemodes/driftcontest_027", Some(120.)),
        ("gameplay/gamemodes/driftcontest_027_nar", Some(120.)),
        ("gameplay/gamemodes/driftcontest_029", Some(120.)),
        ("gameplay/gamemodes/driftcontest_029_nar", Some(120.)),
        ("gameplay/gamemodes/sprint_race_007", None),
        ("gameplay/gamemodes/circuitrace_005", None),
    ] {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .clone();
        let mut context = super::request::sprint_race_007();
        context.scene.clone_from(&entry.scene);
        context.game_mode_id.clone_from(&entry.id);
        context.game_mode.clone_from(&entry.game_mode);
        context.scene_notifications.clear();
        let resolved = installed.index.event_request(&context).unwrap();
        let event = installed.index.event(&resolved).unwrap();
        assert_eq!(event.game_mode.event_time, expected, "{id}");
        assert_eq!(event.game_mode.target_time, None, "{id}");
    }
}

#[test]
fn opening_story_events_prepare_with_their_own_result_reporters() {
    let Some(mut installed) = installed() else {
        return;
    };
    let selected = super::request::OPENING_STORY_EVENTS;
    let prepared = installed.prepare(&selected.map(|(event, _)| event));
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let objectives = selected
        .into_iter()
        .map(|(_, objective)| objective)
        .collect();
    let rules = installed.index.objective_results(&objectives).unwrap();
    for (id, objective) in selected {
        let event = prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap();
        let matching: Vec<_> = rules
            .iter()
            .filter(|r| r.categories.is_subset(&event.event().categories))
            .map(|r| r.objective)
            .collect();
        assert_eq!(matching, [objective], "{id}");
    }
    // The two opening sprints lead to Amy's contest, her next sprint and
    // Spike's circuit. His circuit completes on any reported result, and so
    // does crew01's Obj01 drift trial (reporter #59; its ScoreResultFilter
    // #70 only counts wins into the chapter's Int #47), and so does
    // outlaw02's Obj02 time trial (TT020_nar, reporter #61), and style01's
    // drift contest and drift trial (reporters #87 and #88). outlaw02's
    // Obj05 drift trial (drifttrial_007_nar) completes behind filter #75.
    // crew01's time trial (time_trial_027_nar, reporter #60, any result) and
    // touge (touge_014_nar, behind filter #69) make 12 (#409, gap 6);
    // speed01's sprint_race_001_nar (Obj2, reporter #173, any result) makes 13
    // (#409, gap 3); build02's `Obj01b Circuit Race` (timeattack_014_nar,
    // DRAFT EVT-TAK-001; official flow 9 root 6413) makes 14; build02's
    // `Obj02 Time Trial + target speed` (time_trial_041_nar, speed-gated
    // EventAndGate #103, any result) and `Obj03 Time Trial`
    // (time_trial_042_nar) make 16 (#409 round 37 trials); build03's
    // `Obj01_Gymkhana` (gymkhana_022_nar, DRAFT STY-B03-002; official flow 21
    // root 8013) makes 17. The exact
    // (event, objective) pairs, so that a missing or an unintended reporter
    // fails by name; a new chapter event adds its own pair here.
    let mut pairs = selected.to_vec();
    pairs.sort_unstable();
    let mut expected = [
        (
            "gameplay/gamemodes/circuitrace_005_nar",
            2_740_464_867_844_456_122,
        ),
        (
            "gameplay/gamemodes/driftcontest_027_nar",
            2_518_890_563_418_756_813,
        ),
        (
            "gameplay/gamemodes/driftcontest_029_nar",
            2_838_912_880_632_049_317,
        ),
        (
            "gameplay/gamemodes/drifttrial_007_nar",
            2_866_680_567_972_885_865,
        ),
        (
            "gameplay/gamemodes/drifttrial_023_nar",
            2_690_550_489_176_281_482,
        ),
        (
            "gameplay/gamemodes/drifttrial_024_nar",
            2_493_080_601_309_776_656,
        ),
        (
            "gameplay/gamemodes/sprint_race_001_nar",
            2_710_825_135_862_089_248,
        ),
        (
            "gameplay/gamemodes/sprint_race_007_nar",
            2_320_741_721_389_474_841,
        ),
        (
            "gameplay/gamemodes/sprint_race_034_nar",
            2_879_990_053_341_782_397,
        ),
        (
            "gameplay/gamemodes/sprint_race_035_nar",
            2_727_428_630_761_356_406,
        ),
        (
            "gameplay/gamemodes/gymkhana_022_nar",
            crate::messages::chapters::build03::OBJ01_GYMKHANA,
        ),
        (
            "gameplay/gamemodes/time_trial_020_nar",
            2_357_013_514_779_745_870,
        ),
        (
            "gameplay/gamemodes/time_trial_027_nar",
            2_654_792_359_488_378_079,
        ),
        (
            "gameplay/gamemodes/time_trial_041_nar",
            2_790_938_272_479_611_464,
        ),
        (
            "gameplay/gamemodes/time_trial_042_nar",
            2_872_098_137_033_055_154,
        ),
        (
            "gameplay/gamemodes/timeattack_014_nar",
            2_646_352_708_348_953_195,
        ),
        (
            "gameplay/gamemodes/touge_014_nar",
            2_675_938_798_991_808_773,
        ),
    ];
    expected.sort_unstable();
    assert_eq!(pairs, expected);
    let mut reporters: Vec<_> = rules.iter().map(|r| r.objective).collect();
    reporters.sort_unstable();
    let mut objectives: Vec<_> = expected.iter().map(|&(_, o)| o).collect();
    objectives.sort_unstable();
    assert_eq!(reporters, objectives, "one result rule per story event");
    // The two trials' reporters: TT041 completes on any result once the
    // car reached 67.056 m/s inside its event; TT042 only on a won result
    // (position score 1), with no speed gate.
    let rule = |objective| rules.iter().find(|r| r.objective == objective).unwrap();
    let tt041 = rule(crate::messages::chapters::build02::OBJ02_TIME_TRIAL);
    eprintln!("build02 Obj02 result rule: {tt041:?}");
    assert_eq!(
        tt041.speed.as_ref().map(|g| g.threshold()),
        Some(67.056_f32)
    );
    assert!(tt041.requirement.is_none());
    let tt042 = rule(crate::messages::chapters::build02::OBJ03_TIME_TRIAL);
    eprintln!("build02 Obj03 result rule: {tt042:?}");
    assert!(tt042.speed.is_none());
    let won = tt042.requirement.as_ref().unwrap();
    assert_eq!(won.tag, "gameplay/scoring/scoretags/positionscoretag");
    assert_eq!(
        won.any,
        [(nfs_content::progression::results::Compare::Equal, 1)]
    );
    let gymkhana = rules
        .iter()
        .find(|r| r.objective == crate::messages::chapters::build03::OBJ01_GYMKHANA)
        .unwrap();
    // Only first place completes it (official: the narrative first place at
    // 4058 s with the objective at 4057 s).
    assert_eq!(
        gymkhana.requirement.as_ref().unwrap().any,
        [(nfs_content::progression::results::Compare::Equal, 1)]
    );
    let obj01b = rules
        .iter()
        .find(|r| r.objective == crate::messages::chapters::build02::OBJ01B_RACE)
        .unwrap();
    eprintln!("build02 Obj01b result rule: {obj01b:?}");
    // Its result completes it only placed first or second (installed
    // `messagefork_top2ornot`; official flow 9: Amy's feedback flat 624 at
    // row 85856 after the timed finish).
    let requirement = obj01b.requirement.as_ref().unwrap();
    assert_eq!(
        requirement.tag,
        "gameplay/scoring/scoretags/positionscoretag"
    );
    assert_eq!(
        requirement.any,
        [
            (nfs_content::progression::results::Compare::Equal, 1),
            (nfs_content::progression::results::Compare::Equal, 2)
        ]
    );
    for objective in [
        2_740_464_867_844_456_122,
        2_690_550_489_176_281_482,
        2_357_013_514_779_745_870,
    ] {
        let rule = rules.iter().find(|r| r.objective == objective).unwrap();
        assert!(rule.requirement.is_none(), "{objective}");
    }
}

/// Every authored event of the playable families prepares: the last
/// refusal (drifttrial_025_pres) pays its channels now, and the five drags
/// run their pre-race (181 = 176 + drag_race_001..005). Refusal isolation
/// (an `Err` per event becomes a `Refusal`, the batch continues) has no
/// installed case left to exercise.
#[test]
fn every_authored_playable_event_prepares() {
    let Some(mut installed) = installed() else {
        return;
    };
    let all: Vec<String> = installed.roster.iter().map(|e| e.id.clone()).collect();
    let prepared = installed.prepare(&all.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    // 205 = 195 + the ten time attacks (timeattack_014..018 and their
    // narrative variants, DRAFT EVT-TAK-001); 215 = 205 + the ten
    // gymkhanas (gymkhana_018..022 and their narrative variants, DRAFT
    // EVT-GYM-001; the two presentation gymkhanas are not selected,
    // `request::unprepared_gymkhana`).
    assert_eq!(
        prepared.contents().count(),
        215,
        "of {} authored",
        all.len()
    );
    assert_eq!(
        prepared
            .contents()
            .filter(|c| c.family() == super::Family::TimeAttack)
            .count(),
        10
    );
    assert_eq!(
        prepared
            .contents()
            .filter(|c| c.family() == super::Family::Gymkhana)
            .count(),
        10
    );
    // E1288 durable rows: every prepared event carries its category's
    // authored row layout. Score walls belong to the drift families (whose
    // finish reports a score); a wall with a Position belongs to a family
    // that reports a placing (never the 0/1 of a judged trial).
    use nfs_services::speedwall::Layout;
    let mut census = BTreeMap::new();
    for content in prepared.contents() {
        let layout = content.wall_layout();
        let family = content.family();
        let drift = matches!(
            family,
            super::Family::DriftTrial
                | super::Family::DriftContest
                | super::Family::Touge
                | super::Family::Gymkhana
        );
        assert_eq!(
            drift,
            !layout.timed(),
            "{}: {family:?} on {layout:?}",
            content.event().game_mode_id
        );
        if layout.positioned() {
            assert!(
                matches!(
                    family,
                    super::Family::Circuit
                        | super::Family::DriftContest
                        | super::Family::TimeAttack
                        | super::Family::Gymkhana
                ),
                "{}: {family:?} on {layout:?}",
                content.event().game_mode_id
            );
        }
        *census
            .entry((content.category().to_owned(), format!("{family:?}"), layout))
            .or_insert(0) += 1;
    }
    eprintln!("speed-wall layouts by category and family: {census:#?}");
    let layout = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .map(|c| c.wall_layout())
            .unwrap()
    };
    assert_eq!(
        layout("gameplay/gamemodes/circuitrace_005"),
        Layout::TimeRepPosition
    );
    assert_eq!(
        layout("gameplay/gamemodes/circuitrace_005_nar"),
        Layout::TimeRepPosition
    );
    assert_eq!(
        layout("gameplay/gamemodes/drifttrial_023"),
        Layout::ScoreRep
    );
    assert_eq!(
        layout("gameplay/gamemodes/driftcontest_029"),
        Layout::ScoreRepPosition
    );
    assert_eq!(
        layout("gameplay/gamemodes/sprint_race_007"),
        Layout::TimeRep
    );
    // drifttrial_029 launches the time-trial mode in the TimeTrial category.
    assert_eq!(layout("gameplay/gamemodes/drifttrial_029"), Layout::TimeRep);
}

/// The installed build01 result contracts: Obj01 and Obj02 (the 007_nar and
/// 034_nar sprints) complete on any reported finish, Obj04 (the
/// driftcontest_029_nar drift contest) only through `messagefork_top2ornot`
/// on position 1 or 2, Obj05 through `messagefork_wonornot` on a win.
#[test]
fn installed_story_results_complete_by_their_authored_result_paths() {
    use nfs_content::progression::results::Compare;
    let Some(mut installed) = installed() else {
        return;
    };
    let rules = installed
        .index
        .objective_results(&std::collections::BTreeSet::from([
            2_320_741_721_389_474_841,
            2_879_990_053_341_782_397,
            2_838_912_880_632_049_317,
            2_727_428_630_761_356_406,
        ]))
        .unwrap();
    let rule = |id| rules.iter().find(|r| r.objective == id).unwrap();
    assert!(rule(2_320_741_721_389_474_841).requirement.is_none());
    assert!(rule(2_879_990_053_341_782_397).requirement.is_none());
    let top2 = rule(2_838_912_880_632_049_317)
        .requirement
        .as_ref()
        .unwrap();
    assert_eq!(top2.tag, crate::progression::results::POSITION_TAG);
    assert_eq!(top2.any, [(Compare::Equal, 1), (Compare::Equal, 2)]);
    // Obj04 sends its good result message for 1st or 2nd and its bad one
    // for 3rd or worse; the other objectives send none here.
    let feedback = &rule(2_838_912_880_632_049_317).feedback;
    assert_eq!(
        feedback
            .iter()
            .map(|f| f.requirement.any.clone())
            .collect::<Vec<_>>(),
        [
            vec![(Compare::Equal, 1), (Compare::Equal, 2)],
            vec![(Compare::GreaterOrEqual, 3)],
        ]
    );
    assert!(
        feedback
            .iter()
            .all(|f| f.requirement.tag == crate::progression::results::POSITION_TAG)
    );
    assert_ne!(feedback[0].hash, feedback[1].hash);
    assert_eq!(feedback[0].manager, feedback[1].manager);
    for id in [2_320_741_721_389_474_841, 2_879_990_053_341_782_397] {
        assert!(rule(id).feedback.is_empty());
    }
    let won = rule(2_727_428_630_761_356_406)
        .requirement
        .as_ref()
        .unwrap();
    assert_eq!(won.tag, crate::progression::results::POSITION_TAG);
    assert_eq!(won.any, [(Compare::Equal, 1)]);
    // Obj05's fork sends `build_01_obj05_pho_feedback01_goodresult_over200_01`
    // on a win and `..._badresult_under180_01` otherwise.
    let mut hashes: Vec<_> = rule(2_727_428_630_761_356_406)
        .feedback
        .iter()
        .map(|f| f.hash)
        .collect();
    hashes.sort_unstable();
    assert_eq!(hashes, [225_512_963, 788_635_815]);
}

/// The drift families' score and result-analysis logics compile from the
/// installation when their participant property accessors are bound to the
/// participant-owned store (`AssetIndex::event_participant`); the refusal
/// "integer participant property reads are not modeled" applies only to the
/// store-less driving-style path. The drift score logics measure the car with
/// the authored drift query (velocity and drift angle) and bank through a
/// participant property, so their scores are host-computed from content.
#[test]
fn drift_score_logics_compile_against_the_owned_participant_store() {
    use nfs_world::scoring::program::Behavior;
    let Some(mut installed) = installed() else {
        return;
    };
    for (id, logics) in [
        (
            "gameplay/gamemodes/driftcontest_029_nar",
            [
                "gameplay/scoring/driftcontestscorelogic",
                "gameplay/scoring/driftcontesteventresultanalysislogic",
            ],
        ),
        (
            "gameplay/gamemodes/drifttrial_023",
            [
                "gameplay/scoring/drifttrialscorelogic",
                "gameplay/scoring/drifttrialeventresultanalysislogic",
            ],
        ),
    ] {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .clone();
        let mut context = super::request::sprint_race_007();
        context.scene.clone_from(&entry.scene);
        context.game_mode_id.clone_from(&entry.id);
        context.game_mode.clone_from(&entry.game_mode);
        context.scene_notifications.clear();
        let resolved = installed.index.event_request(&context).unwrap();
        let event = installed.index.event(&resolved).unwrap();
        for name in logics {
            let layout = event
                .game_mode_logics
                .iter()
                .find(|l| l.blueprint == name)
                .unwrap();
            // The store-less compiler still refuses the participant reads.
            assert!(installed.index.event_scoring(layout).is_err(), "{name}");
            let compiled = installed.index.event_participant(layout).unwrap();
            if name.ends_with("scorelogic") {
                assert!(
                    compiled.program.nodes.iter().any(|n| n.created
                        && n.class == "RaceVehicleDriftQueryEntityData"
                        && matches!(n.behavior, Behavior::VehicleQuery(_))),
                    "{name} measures the drift"
                );
            }
        }
    }
}

/// The drift contest's score channel takes its two time-scaling curves from
/// the event schematic and its participant set from the gameplay player-set
/// adapter, through the start area; the score logic's timed channel is the
/// one reference reading TotalTime and TimeLeft. Other families link none.
#[test]
fn drift_contest_score_links_resolve_the_scene_curves_and_player_set() {
    use nfs_world::scoring::program::Behavior;
    let Some(mut installed) = installed() else {
        return;
    };
    const CHANNEL: &str = "gameplay/scoring/driftcontestscorechannel";
    for id in [
        "gameplay/gamemodes/driftcontest_027",
        "gameplay/gamemodes/driftcontest_029",
        "gameplay/gamemodes/driftcontest_029_nar",
        "gameplay/gamemodes/sprint_race_007",
        "gameplay/gamemodes/drifttrial_023",
    ] {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .clone();
        let mut context = super::request::sprint_race_007();
        context.scene.clone_from(&entry.scene);
        context.game_mode_id.clone_from(&entry.id);
        context.game_mode.clone_from(&entry.game_mode);
        context.scene_notifications.clear();
        let resolved = installed.index.event_request(&context).unwrap();
        let event = installed.index.event(&resolved).unwrap();
        let links = &event.game_mode.score_links;
        if !id.contains("driftcontest") {
            assert_eq!(links, &Default::default(), "{id}");
            continue;
        }
        let ports: Vec<_> = links
            .curves
            .iter()
            .map(|c| (c.property.channel.as_str(), c.property.port))
            .collect();
        assert_eq!(
            ports,
            [(CHANNEL, 668_429_175), (CHANNEL, 3_300_020_495)],
            "{id}"
        );
        assert!(links.curves.iter().all(|c| c.apply), "{id}");
        // Target: 9.2% of the event's full-time score at the start (12000 for
        // 027, 13000 for 029). Scalar: 1.5 when far behind, 0.05 far ahead.
        let (target, scalar) = (&links.curves[0].curve, &links.curves[1].curve);
        let full = target.evaluate(1e9).unwrap();
        assert!(full == 12_000. || full == 13_000., "{id} {full}");
        assert!((target.evaluate(-1e9).unwrap() / full - 0.091_666_67).abs() < 1e-6);
        assert_eq!(scalar.evaluate(-1e9).unwrap(), 1.5, "{id}");
        assert!((scalar.evaluate(1e9).unwrap() - 0.05).abs() < 1e-6, "{id}");
        assert_eq!(
            links
                .player_sets
                .iter()
                .map(|p| (p.channel.as_str(), p.port))
                .collect::<Vec<_>>(),
            [(CHANNEL, 1_425_239_207)],
            "{id}"
        );
        let layout = event
            .game_mode_logics
            .iter()
            .find(|l| l.blueprint == "gameplay/scoring/driftcontestscorelogic")
            .unwrap();
        let (compiled, timed) = installed
            .index
            .event_participant_timed(layout, event.game_mode.event_time.unwrap())
            .unwrap();
        let timed = timed.expect("timed channel");
        let node = &compiled.program.nodes[usize::from(timed.node)];
        assert_eq!(node.class, "LinkedSchematicChannelReferenceEntityData");
        assert!(matches!(node.behavior, Behavior::Snapshot(_)));
        let wrapped: Vec<_> = compiled
            .program
            .nodes
            .iter()
            .filter_map(|n| match &n.behavior {
                Behavior::LinkedCurve { source } => Some(source.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(wrapped.len(), 2, "{id}");
        assert!(
            wrapped
                .iter()
                .all(|s| links.curves.iter().any(|c| &c.property == s)),
            "{id}"
        );
        assert!(
            compiled.program.nodes.iter().any(|n| matches!(
                &n.behavior,
                Behavior::ParticipantSetAccessor { set: Some(set), .. } if links.player_sets.contains(set)
            )),
            "{id}"
        );
    }
}

/// The drift intro holds the car with handbrake, throttle and brake, then
/// releases the handbrake when its timeline reaches 6.0 s (official drift
/// trial 023 and contest 029: the switch 5.99-6.0 s after the intro's
/// creation). The drag intro holds the car on its handbrake alone and never
/// switches (installed `dragraceintrosequence` object 90; official drags
/// keep one ScriptedInputGoal per participant from the intro's creation to
/// its deletion, outlaw-drag 1046.503-1057.282 s). The race intro drives to
/// its waypoint instead.
#[test]
fn the_cinematic_intros_hold_their_scripted_inputs_on_their_timelines() {
    let Some(mut installed) = installed() else {
        return;
    };
    for (id, intro) in [
        (
            "gameplay/gamemodes/drifttrial_023",
            "gameplay/sequences/driftintrosequence",
        ),
        (
            "gameplay/gamemodes/driftcontest_029_nar",
            "gameplay/sequences/driftintrosequence",
        ),
        (
            "gameplay/gamemodes/drag_race_001",
            "gameplay/sequences/dragraceintrosequence",
        ),
        (
            "gameplay/gamemodes/sprint_race_007",
            super::request::INTRO_SEQUENCE,
        ),
    ] {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .clone();
        let mut context = super::request::sprint_race_007();
        context.scene.clone_from(&entry.scene);
        context.game_mode_id.clone_from(&entry.id);
        context.game_mode.clone_from(&entry.game_mode);
        context.scene_notifications.clear();
        let resolved = installed.index.event_request(&context).unwrap();
        let event = installed.index.event(&resolved).unwrap();
        let sequence = event
            .sequences
            .iter()
            .find(|s| s.layout.blueprint == intro)
            .unwrap();
        let Some(scripted) = &sequence.scripted else {
            assert!(!intro.contains("drift") && !intro.contains("drag"), "{id}");
            assert!(sequence.goto.is_some(), "{id}");
            continue;
        };
        let mut states = vec![&scripted.first_state];
        if intro.contains("drag") {
            assert_eq!(
                scripted.first,
                nfs_content::events::Controls {
                    throttle: 0.,
                    steering: 0.,
                    brake: 0.,
                    handbrake: 1.,
                    use_nos: false,
                },
                "{id}"
            );
            assert_eq!(scripted.first_state, (intro.to_owned(), 90), "{id}");
            assert_eq!(scripted.switch, None, "{id}");
        } else {
            let held = nfs_content::events::Controls {
                throttle: 1.,
                steering: 0.,
                brake: 1.,
                handbrake: 1.,
                use_nos: false,
            };
            assert_eq!(scripted.first, held, "{id}");
            let switch = scripted.switch.as_ref().unwrap();
            assert_eq!(
                switch.controls,
                nfs_content::events::Controls {
                    handbrake: 0.,
                    ..held
                },
                "{id}"
            );
            assert_eq!(switch.at_ms, 6_000, "{id}");
            assert_eq!(scripted.first_state, (intro.to_owned(), 95), "{id}");
            assert_eq!(switch.state, (intro.to_owned(), 96), "{id}");
            states.push(&switch.state);
        }
        // Every state is a serializer of the sequence the host calls.
        for (asset, object) in states {
            assert!(
                sequence
                    .layout
                    .fields
                    .iter()
                    .any(|f| f.asset.eq_ignore_ascii_case(asset) && f.object == *object),
                "{id}"
            );
        }
    }
}

/// The installed time-attack family prepares as its own timed family: both
/// `timeattack_014` variants (the narrative one is Amy's Build 02
/// `Obj01b Circuit Race`) with the authored 180 s EventTime, seven laps over
/// eight checkpoints, no finish state (the mode has no FinishLine
/// transition) and their own records (official flow 9: record 2089716292
/// for the narrative root 6413, 3837778086 for the ordinary root 8111). The
/// time trial stays the time-trial family (the control).
// Spec: EVT-TAK-001
#[test]
pub(crate) fn the_build02_time_attack_014_variants_prepare_as_the_timed_family_with_their_own_records()
 {
    let Some(mut installed) = installed() else {
        return;
    };
    // The story variant is offered as build02's `Obj01b Circuit Race` event.
    assert!(super::request::OPENING_STORY_EVENTS.contains(&(
        "gameplay/gamemodes/timeattack_014_nar",
        crate::messages::chapters::build02::OBJ01B_RACE
    )));
    let ids = installed.family(super::request::TIME_ATTACK_MODE);
    eprintln!("time attack variants {ids:?}");
    for wanted in [
        "gameplay/gamemodes/timeattack_014_nar",
        "gameplay/gamemodes/timeattack_014",
    ] {
        assert!(ids.iter().any(|id| id == wanted), "{wanted}");
        let entry = installed.roster.iter().find(|e| e.id == wanted).unwrap();
        assert!(super::request::event(entry).is_some(), "{wanted} selected");
    }
    let prepared = installed.prepare(&[
        "gameplay/gamemodes/timeattack_014_nar",
        "gameplay/gamemodes/timeattack_014",
        "gameplay/gamemodes/time_trial_020_nar",
    ]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let mut records = BTreeMap::new();
    for content in prepared.contents() {
        let id = content.event().game_mode_id.clone();
        if id.ends_with("time_trial_020_nar") {
            assert_eq!(content.family(), super::Family::TimeTrial);
            continue;
        }
        let mode = &content.event().game_mode;
        assert_eq!(content.family(), super::Family::TimeAttack, "{id}");
        assert_eq!(mode.event_time, Some(180.), "{id}");
        assert_eq!((mode.laps, mode.checkpoints.len()), (7, 8), "{id}");
        assert!(!content.has_state(super::State::Finish), "{id}");
        assert!(!content.has_state(super::State::Holding), "{id}");
        assert_eq!(
            content.wall_layout(),
            nfs_services::speedwall::Layout::TimeRepPosition,
            "{id}"
        );
        assert_eq!(content.category(), "SpeedWall_TimeAttack", "{id}");
        // Placement tiers from `gameplay/timeattackrewards` and the REP
        // channel; the first is the start area's offer.
        let tiers = content.event().placement_rewards.unwrap();
        eprintln!("{id} tiers {tiers:?}");
        assert_eq!(tiers[0], content.event().rewards, "{id}");
        records.insert(id, content.record_id());
    }
    assert_eq!(
        records,
        BTreeMap::from([
            (
                "gameplay/gamemodes/timeattack_014".to_owned(),
                3_837_778_086
            ),
            (
                "gameplay/gamemodes/timeattack_014_nar".to_owned(),
                2_089_716_292
            ),
        ])
    );
}

/// Both Gymkhana 022 variants prepare as the gymkhana family, each under its
/// own record, and a first place reports position 1 to the story's result
/// filter (Build 03 `Obj01_Gymkhana`, `positionscoretag == 1`).
/// OBSERVED official Amy Medium flow 21 (`r37/build03-lane/gymkhana-crossings.json`):
/// 43 checkpoint crossings of owner 253, one lap, the finish at checkpoint 42;
/// the wall rows carry position 1 and event 0xca928f60 for both.
// Spec: EVT-GYM-001
// Spec: EVT-GYM-002
#[test]
pub(crate) fn the_build03_gymkhana_022_variants_prepare_as_the_gymkhana_family_with_their_own_records()
 {
    use nfs_world::scoring::program::Behavior;
    let Some(mut installed) = installed() else {
        return;
    };
    assert!(super::request::OPENING_STORY_EVENTS.contains(&(
        "gameplay/gamemodes/gymkhana_022_nar",
        crate::messages::chapters::build03::OBJ01_GYMKHANA
    )));
    let ids = installed.family(super::request::GYMKHANA_MODE);
    eprintln!("gymkhana variants {ids:?}");
    for wanted in [
        "gameplay/gamemodes/gymkhana_022_nar",
        "gameplay/gamemodes/gymkhana_022",
    ] {
        assert!(ids.iter().any(|id| id == wanted), "{wanted}");
        let entry = installed.roster.iter().find(|e| e.id == wanted).unwrap();
        // The request selection declined both before (a family gap).
        assert!(super::request::event(entry).is_some(), "{wanted} selected");
    }
    // The presentation gymkhanas stay on the map unselected (their
    // ConfigEntityData property source is not evaluated).
    for unselected in [
        "gameplay/gamemodes/gymkhana_018_pres",
        "gameplay/gamemodes/gymkhana_022_pres",
    ] {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == unselected)
            .unwrap();
        assert!(super::request::event(entry).is_none(), "{unselected}");
    }
    let prepared = installed.prepare(&[
        "gameplay/gamemodes/gymkhana_022_nar",
        "gameplay/gamemodes/gymkhana_022",
    ]);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let mut records = BTreeMap::new();
    let mut walls = BTreeMap::new();
    for content in prepared.contents() {
        let id = content.event().game_mode_id.clone();
        let mode = &content.event().game_mode;
        assert_eq!(content.family(), super::Family::Gymkhana, "{id}");
        assert_eq!((mode.laps, mode.checkpoints.len()), (1, 43), "{id}");
        assert_eq!(mode.target_time, None, "{id}");
        // READ: an authored 150 s EventTime; both official finishes came
        // before it (142.070 s and 120.858 s), so what it ends is not
        // observed and the gymkhana is not a timed family.
        assert_eq!(mode.event_time, Some(150.), "{id}");
        assert!(!content.family().ends_on_timer(), "{id}");
        assert!(!content.has_state(super::State::Holding), "{id}");
        assert_eq!(
            content.wall_layout(),
            nfs_services::speedwall::Layout::ScoreRepPosition,
            "{id}"
        );
        assert_eq!(content.category(), "SpeedWall_Gymkhana", "{id}");
        // Only the narrative variant carries Obj01_Gymkhana's category.
        assert_eq!(
            content.event().categories.contains(&4_048_558_491),
            id.ends_with("_nar"),
            "{id}"
        );
        // A first place reports position 1 (the requirement's only value);
        // the gymkhana is not judged against a target.
        let finish = super::Finish {
            race_ms: 120_858,
            position: 1,
            participants: 1,
            score: Some(38_802),
        };
        assert_eq!(content.target_beaten(finish), None, "{id}");
        assert_eq!(content.result_position(finish).unwrap(), 1, "{id}");
        assert_eq!(content.speedwall_position(finish).unwrap(), 1, "{id}");
        records.insert(id.clone(), content.record_id());
        walls.insert(id, content.speedwall_event());
    }
    // Each its own record (narrative and ordinary kept distinct), both on
    // the ordinary event's wall (official rows: event 0xca928f60 for both).
    assert_eq!(
        records,
        BTreeMap::from([
            ("gameplay/gamemodes/gymkhana_022".to_owned(), 0xca92_8f60),
            (
                "gameplay/gamemodes/gymkhana_022_nar".to_owned(),
                0xe5fa_8f82
            ),
        ])
    );
    assert_eq!(
        walls,
        BTreeMap::from([
            ("gameplay/gamemodes/gymkhana_022".to_owned(), 0xca92_8f60),
            (
                "gameplay/gamemodes/gymkhana_022_nar".to_owned(),
                0xca92_8f60
            ),
        ])
    );
    // The score logic compiles against the owned participant store and its
    // running chain is a synchronized node of it.
    let entry = installed
        .roster
        .iter()
        .find(|e| e.id == "gameplay/gamemodes/gymkhana_022_nar")
        .unwrap()
        .clone();
    let context = super::request::event(&entry).unwrap();
    let resolved = installed.index.event_request(&context).unwrap();
    let event = installed.index.event(&resolved).unwrap();
    let layout = event
        .game_mode_logics
        .iter()
        .find(|l| l.blueprint == super::GYMKHANA_SCORE)
        .unwrap();
    // The chain is the score logic's ghost field 6 and the bank field 5, as
    // in the touge's (fields 5 and 6: objects 1 and 8, `Family::score_chain`).
    // OBSERVED official gymkhanas: field 5 holds the wall score and field 6
    // is 0 at the last update (ordinary 30,947 row 78726, narrative 38,802
    // row 87669).
    let field = |layout: &nfs_content::events::Layout, i: usize| {
        let f = &layout.fields[i];
        (f.class.clone(), f.asset.clone(), f.object)
    };
    assert_eq!(
        field(layout, 6),
        (
            "SyncedIntEntityData".to_owned(),
            super::GYMKHANA_SCORE.to_owned(),
            super::GYMKHANA_SCORE_CHAIN
        )
    );
    assert_eq!(field(layout, 5).0, "SyncedIntEntityData");
    {
        let entry = installed
            .roster
            .iter()
            .find(|e| e.id == "gameplay/gamemodes/touge_002")
            .unwrap()
            .clone();
        let context = super::request::event(&entry).unwrap();
        let resolved = installed.index.event_request(&context).unwrap();
        let touge = installed.index.event(&resolved).unwrap();
        let logic = super::Family::Touge.score_logic().unwrap();
        let layout = touge
            .game_mode_logics
            .iter()
            .find(|l| l.blueprint == logic)
            .unwrap();
        assert_eq!(
            field(layout, 6),
            (
                "SyncedIntEntityData".to_owned(),
                logic.to_owned(),
                super::Family::Touge.score_chain().unwrap()
            )
        );
    }
    let compiled = installed.index.event_participant(layout).unwrap();
    let synced: Vec<_> = compiled
        .program
        .nodes
        .iter()
        .filter(|n| matches!(n.behavior, Behavior::Synced(_)))
        .map(|n| (n.identity.asset.clone(), n.identity.index, n.class.clone()))
        .collect();
    eprintln!("gymkhana score synced nodes {synced:?}");
    assert!(
        synced
            .iter()
            .any(|(asset, index, _)| asset == super::GYMKHANA_SCORE
                && *index as usize == super::GYMKHANA_SCORE_CHAIN),
        "{synced:?}"
    );
}

/// Every touge variant prepares as the touge family: the holding state sits
/// between the line and the outro, the DNF deadline is the authored 80 s
/// (official MRO runs 4 and 5: 79.998 s after the last progress), the result
/// records COMP 0, and the placement tiers come from `tougerewards` and
/// `eventreprewards`. Official payouts: touge_014_nar 1st 4,000 / 13,500 and
/// 5th of 5 ("other") 500 / 1,500 (MRO runs 1 and 3), touge_002 1st 8,000 /
/// 19,500 (outlaw-medium), touge_010_nar 1st 7,000 / 18,000 (Amy) and
/// touge_002_nar 1st 12,000 / 29,250 (the Outlaw story).
#[test]
fn every_touge_variant_prepares_with_holding_and_placement_tiers() {
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(super::request::TOUGE_MODE);
    assert_eq!(ids.len(), 14);
    let prepared = installed.prepare(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    for content in prepared.contents() {
        let id = &content.event().game_mode_id;
        assert_eq!(content.family(), super::Family::Touge, "{id}");
        assert!(content.has_state(super::State::Holding), "{id}");
        assert!(!content.has_state(super::State::Finish), "{id}");
        assert_eq!(content.event().dnf_timeout, 80., "{id}");
        assert_eq!(
            content.family().record_completion(),
            super::RecordCompletion::Constant(0)
        );
        assert_eq!(
            content.wall_layout(),
            nfs_services::speedwall::Layout::ScoreRep,
            "{id}"
        );
        assert!(content.event().placement_rewards.is_some(), "{id}");
    }
    let tiers = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == format!("gameplay/gamemodes/{id}"))
            .unwrap()
            .event()
            .placement_rewards
            .unwrap()
            .map(|r| (r.cash, r.rep))
    };
    assert_eq!(tiers("touge_014_nar")[0], (4_000, 13_500));
    assert_eq!(tiers("touge_014_nar")[3], (500, 1_500));
    assert_eq!(tiers("touge_002")[0], (8_000, 19_500));
    assert_eq!(tiers("touge_010_nar")[0], (7_000, 18_000));
    assert_eq!(tiers("touge_002_nar")[0], (12_000, 29_250));
}

/// Every installed drag (drag_race_001..005) compiles through the shared
/// preparation, binds, resolves its lifecycle, pre-race anchors and lanes,
/// and is offered. The anchors' and lanes' selectors are the official
/// ones (E1285 #1792 publication; the same in outlaw-drag 001 #3864):
/// intro done s165, FirstHumanPreGame s153, AISelectStartArea s99,
/// HumanSelectStartArea s100, StartCountDown s112, AIStartCountDown s131,
/// countdown s3, waypoints s7, DNF s8, finish s62, outro s57, result
/// reporting s54, final s5, the root's secondary state s139, wait-for-AI
/// s49 and spawn-AI s50.
#[test]
fn every_drag_compiles_resolves_its_pre_race_and_lanes_and_is_offered() {
    use super::{Content, Family, State, selector};
    let Some(mut installed) = installed() else {
        return;
    };
    let ids = installed.family(super::request::DRAG_MODE);
    assert_eq!(
        ids,
        (1..=5)
            .map(|n| format!("gameplay/gamemodes/drag_race_00{n}"))
            .collect::<Vec<_>>()
    );
    // A catalog needs one offered event; the sprint is prepared beside them.
    let sprint = "gameplay/gamemodes/sprint_race_007";
    let mut batch: Vec<_> = ids.iter().map(String::as_str).collect();
    batch.push(sprint);
    let prepared = installed.prepare(&batch);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let mut offered: Vec<_> = prepared
        .contents()
        .map(|c| c.event().game_mode_id.clone())
        .collect();
    offered.sort();
    let mut expected = ids.clone();
    expected.push(sprint.to_owned());
    assert_eq!(offered, expected);
    for id in &ids {
        let entry = installed
            .roster
            .iter()
            .find(|e| &e.id == id)
            .unwrap()
            .clone();
        let context = super::request::event(&entry).unwrap();
        let resolved = installed.index.event_request(&context).unwrap();
        let event = installed.index.event(&resolved).unwrap();
        let content = Content::new(
            event,
            super::DRAG_WALL.into(),
            nfs_services::speedwall::Layout::TimeRep,
        )
        .unwrap();
        assert_eq!(content.family(), Family::Drag, "{id}");
        assert_eq!(content.score_order(), super::ScoreOrder::RepFirst, "{id}");
        assert_eq!(
            content.record_completion(),
            super::RecordCompletion::Constant(0),
            "{id}"
        );
        let layout = content.game_mode_layout();
        let s = |field: usize| selector(layout, field).unwrap();
        let drag = content.drag_states().unwrap();
        assert_eq!(
            [
                s(drag.intro_done),
                s(drag.human_pregame),
                s(drag.ai_select),
                s(drag.human_select),
                s(drag.start[0]),
                s(drag.start[1]),
            ],
            [165, 153, 99, 100, 112, 131],
            "{id}"
        );
        for (state, official) in [
            (State::Countdown, 3),
            (State::Waypoints, 7),
            (State::Dnf, 8),
            (State::Finish, 62),
            (State::ResultReporting, 54),
            (State::Final, 5),
            (State::Main, 139),
            (State::WaitForAi, 49),
            (State::AiSpawned, 50),
            (State::Positions, 69),
            (State::LocalPosition, 70),
        ] {
            assert_eq!(s(content.state(state)), official, "{id} {state:?}");
        }
        assert_eq!(
            s(content.spawner("gameplay/sequences/wanderoutro").unwrap()),
            57,
            "{id}"
        );
        assert_eq!(
            s(content
                .spawner("gameplay/sequences/dragraceintrosequence")
                .unwrap()),
            159,
            "{id}"
        );
        // The false-start rule: dragracefailedstartstate's updateable state,
        // entered from the start-area and lane-approach states, completing
        // into the DNF state (80 s DNF transition on the waypoints state).
        let layout_field = &layout.fields[drag.false_start];
        assert_eq!(
            (layout_field.asset.as_str(), layout_field.class.as_str()),
            (
                "gameplay/gamemodes/dragracefailedstartstate",
                "UpdateableParticipantStateEntityData"
            ),
            "{id}"
        );
        let mut sources: Vec<_> = drag.false_start_sources.iter().map(|&f| s(f)).collect();
        sources.sort_unstable();
        // HumanGoToZone1/2 s102/s103, AIGoToZone1/2 s96/s101, the two
        // select states s99/s100, FirstHumanPreGame s153, and #76/#78
        // (s150/s149, not seen in any decode).
        assert_eq!(sources, [96, 99, 100, 101, 102, 103, 149, 150, 153], "{id}");
        assert_eq!(content.event().dnf_timeout, 80., "{id}");
        // Lanes (E1285 and outlaw-drag 001 publications): filters s126/s127,
        // HumanGoToZone1/2 s102/s103, HumanWaitForBurnoutState1/2 s95/s143,
        // AIGoToZone1/2 s96/s101, AIWaitForBurnoutEnd s94, AIArrived s106.
        let lanes = &drag.lanes;
        assert_eq!(
            [
                s(lanes.filters[0]),
                s(lanes.filters[1]),
                s(lanes.human_goto[0]),
                s(lanes.human_goto[1]),
                s(lanes.human_burnout[0]),
                s(lanes.human_burnout[1]),
                s(lanes.ai_goto[0]),
                s(lanes.ai_goto[1]),
                s(lanes.ai_burnout),
                s(lanes.ai_arrived),
                s(lanes.human_start),
                s(lanes.ai_start),
            ],
            [126, 127, 102, 103, 95, 143, 96, 101, 94, 106, 112, 131],
            "{id}"
        );
        // HumansReady1/2 s114/s134 (robyn 003 2550.528, E1285 4117.137).
        // The check logics' adapter holds zone 1's burnout state, not zone
        // 2's (robyn keeps them through its burnout; E1285 deletes them),
        // both ready states and the human start-countdown state (adapter
        // #201's StartCountDownState #63).
        assert_eq!(
            [s(lanes.human_ready[0]), s(lanes.human_ready[1])],
            [114, 134],
            "{id}"
        );
        let held = |state: usize| lanes.check_states.contains(&state);
        assert_eq!(
            [
                held(lanes.human_burnout[0]),
                held(lanes.human_burnout[1]),
                held(lanes.human_ready[0]),
                held(lanes.human_ready[1]),
                held(lanes.human_start),
            ],
            [true, false, true, true, true],
            "{id}"
        );
        // The zones are the start boxes the scene binds: district02
        // drag_race_001's two `dragrace_startbox` references (layer0 #8 and
        // #10), 12.7 m apart; every drag's two zones lie side by side.
        let gap = (0..3)
            .map(|k| (lanes.points[0][k] - lanes.points[1][k]).powi(2))
            .sum::<f32>()
            .sqrt();
        assert!((4. ..20.).contains(&gap), "{id} zones {gap} m apart");
        if id == "gameplay/gamemodes/drag_race_001" {
            assert_eq!(
                lanes.points,
                [
                    [548.0897, 112.01462, -643.4777],
                    [547.834, 112.01312, -630.7783]
                ]
            );
        }
        // Placement tiers from the reward prefabs beside the start area. A
        // one-opponent drag lost is last place, the "other" tier.
        let tiers = content
            .event()
            .placement_rewards
            .unwrap_or_else(|| panic!("{id} has no placement tiers"));
        assert_eq!(tiers[0], content.event().rewards, "{id}");
        let lost = content
            .rewards_for_finish(super::Finish {
                position: 2,
                participants: 2,
                race_ms: 30_000,
                score: None,
            })
            .unwrap();
        assert_eq!(lost, tiers[3], "{id}");
        if id == "gameplay/gamemodes/drag_race_001" {
            // RepLevel 5 (IntEntityData #26) selects each IntHub's input 0
            // (CompareIntRange 0..10), the non-narrative factor 1.0:
            // cashrewarddragrace 2000/1000/750/500, reprewarddragrace
            // 9000/7000/5000/1500 (installed interface defaults).
            let rewards = |cash, rep| nfs_content::events::Rewards { cash, rep };
            assert_eq!(
                tiers,
                [
                    rewards(2_000, 9_000),
                    rewards(1_000, 7_000),
                    rewards(750, 5_000),
                    rewards(500, 1_500)
                ]
            );
        }
    }
}

/// The drag mode's tutorial Boolean (`DragRace_Parameters` 0x68528f59,
/// forwarded from `levels/genesis01/dragraces` through
/// `levels/genesis01/events` into the gameplay scene) is the seen value of
/// `tutoriallogic_dragracevoice` (layer34 #220), the one tutorial whose result
/// reporter takes the drag category and sets it on a reported result
/// (installed: Reported 89858563 -> Bool SetTrue -> seen accessor).
#[test]
fn the_drag_tutorial_boolean_is_the_drag_voice_tutorial_set_by_a_drag_result() {
    let Some(mut installed) = installed() else {
        return;
    };
    let seen = installed.index.drag_tutorial_seen().unwrap();
    let tutorials = installed.index.tutorials().unwrap();
    let drag: Vec<_> = tutorials.iter().filter(|t| t.seen == seen).collect();
    assert_eq!(drag.len(), 1, "{seen}");
    assert_eq!(
        drag[0].blueprint,
        "gameplay/tutorial/tutoriallogic_dragracevoice"
    );
    assert_eq!(seen, 220);
    let entry = installed
        .roster
        .iter()
        .find(|e| e.id == "gameplay/gamemodes/drag_race_001")
        .unwrap()
        .clone();
    let context = super::request::event(&entry).unwrap();
    let resolved = installed.index.event_request(&context).unwrap();
    let category = installed.index.event(&resolved).unwrap().categories;
    assert!(!drag[0].reported.is_disjoint(&category), "{category:?}");
    // No other tutorial is set by a reported result.
    let reported: Vec<_> = tutorials
        .iter()
        .filter(|t| !t.reported.is_empty())
        .map(|t| t.blueprint.as_str())
        .collect();
    assert_eq!(reported, ["gameplay/tutorial/tutoriallogic_dragracevoice"]);
    let content = crate::tutorials::Content::prepare(&mut installed.index).unwrap();
    assert_eq!(content.drag_done(&Default::default()), Some(false));
    assert_eq!(
        content.drag_done(
            &[crate::persistent::key(
                "gameplay/tutorial/tutoriallogic_dragracevoice"
            )]
            .into()
        ),
        Some(true)
    );
}

/// The post-309 legs are in the startup story roster (`cli` prepares
/// exactly [`super::request::prepared_story_events`]) without a direct
/// result rule of their own: each narrative race holds exactly its own
/// leg's categories of the combined objective's two-result rule, no direct
/// rule matches it, and its authored start is the official one (narrative
/// Sprint 037: scene key 983249241, serializer 215; narrative Touge 010:
/// 393745777, 7; r37 followups check_after309_starts). The ordinary and
/// Prestige variants of both races hold neither leg.
// Spec: STY-B3D-001 (partly: both narrative races are prepared at startup)
// Spec: STY-B3D-003 (partly: the ordinary and Prestige variants' categories)
#[test]
fn the_post_309_story_races_are_in_the_startup_roster_as_dual_legs() {
    use super::request::{DUAL_STORY_EVENTS, OPENING_STORY_EVENTS, prepared_story_events};
    use crate::messages::chapters::build03;
    let Some(mut installed) = installed() else {
        return;
    };
    let roster: Vec<_> = prepared_story_events().collect();
    for id in DUAL_STORY_EVENTS {
        assert_eq!(roster.iter().filter(|e| **e == id).count(), 1, "{id}");
        assert!(!OPENING_STORY_EVENTS.iter().any(|(e, _)| *e == id), "{id}");
    }
    let variants: Vec<String> = installed
        .roster
        .iter()
        .map(|e| e.id.clone())
        .filter(|id| {
            [
                "gameplay/gamemodes/sprint_race_037",
                "gameplay/gamemodes/touge_010",
            ]
            .iter()
            .any(|base| id == base || id.strip_prefix(base).is_some_and(|r| r.starts_with('_')))
        })
        .collect();
    let mut ids: Vec<&str> = variants.iter().map(String::as_str).collect();
    ids.sort_unstable();
    eprintln!("post-309 variants: {ids:?}");
    // Both races' authored variants: ordinary, narrative, and touge 010's
    // Prestige (`_pres`); Sprint 037 has no Prestige variant.
    assert_eq!(
        ids,
        [
            "gameplay/gamemodes/sprint_race_037",
            build03::OBJ03_SPRINT_EVENT,
            "gameplay/gamemodes/touge_010",
            build03::OBJ03_TOUGE_EVENT,
            "gameplay/gamemodes/touge_010_pres",
        ]
    );
    let prepared = installed.prepare(&ids);
    assert!(prepared.refused().is_empty(), "{:?}", prepared.refused());
    let rule = installed
        .index
        .dual_results(&std::collections::BTreeSet::from([build03::OBJ03]))
        .unwrap()
        .remove(0);
    let direct = installed
        .index
        .objective_results(&OPENING_STORY_EVENTS.map(|(_, o)| o).into_iter().collect())
        .unwrap();
    let categories = |id: &str| {
        prepared
            .contents()
            .find(|c| c.event().game_mode_id == id)
            .unwrap_or_else(|| panic!("{id} prepared"))
            .event()
            .categories
            .clone()
    };
    for (leg, (id, volume)) in rule.legs.iter().zip([
        (build03::OBJ03_SPRINT_EVENT, (983_249_241, 215)),
        (build03::OBJ03_TOUGE_EVENT, (393_745_777, 7)),
    ]) {
        let held = categories(id);
        assert!(leg.categories.is_subset(&held), "{id}");
        assert!(
            rule.legs
                .iter()
                .filter(|l| l.categories.is_subset(&held))
                .count()
                == 1,
            "{id}"
        );
        assert!(
            direct.iter().all(|r| !r.categories.is_subset(&held)),
            "{id}"
        );
        let entry = installed.roster.iter().find(|e| e.id == id).unwrap();
        assert_eq!(
            (entry.volume.scene_key, entry.volume.serializer),
            volume,
            "{id}"
        );
    }
    for id in ids.iter().filter(|id| !DUAL_STORY_EVENTS.contains(id)) {
        let held = categories(id);
        assert!(
            rule.legs.iter().all(|l| !l.categories.is_subset(&held)),
            "{id}"
        );
    }
}

mod memo;
mod open_events;
mod pool;
