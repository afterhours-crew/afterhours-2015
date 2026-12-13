// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installed pursuit rules (#409): the escape game mode's fine tracker and
//! heat escalation, the illegal-activity fine table, the heat manager's
//! outlaw-thread caps, the cooldown's evade time and the busted result
//! controller's phase timings. Read from the owner's installation only.
//!
//! Wire grounding (official decodes, research note "Pursuit specification —
//! 2026-12-03"): the escapegamemode creation FineSnapshot carries `values
//! [heat, minimum, maximum]` and `entries [(action, count, amount)]`; the
//! selector-12 fine RPC carries (action, amount). The heat a total fine maps
//! to is [`Rules::heat`]; the cap before and after outlaw01's completion is
//! [`Rules::thread_cap`] (Manu Easy: maximum 4 until 316.4 s, 8 from 772.4 s,
//! OutlawFMV01 completing at 458.8 s).
use crate::{Error, assets::AssetIndex, graph::bad};
use nfs_frostbite::ebx::{Object, Value};

pub const ESCAPE_GAME_MODE: &str = "gameplay/cops/gamemodes/escapegamemode";
pub const COPS_LOGIC: &str = "gameplay/cops/copslogic";
pub const COOLDOWN_STATE: &str = "gameplay/cops/gamemodes/cooldowngamemodestateprefab";
pub const BUSTED_SEQUENCE: &str = "gameplay/tests/bustedtestsequence";
pub const ESCAPE_STATE: &str = "gameplay/cops/gamemodes/escapegamemodestateprefab";
const MAX_LEVELS: usize = 32;
const MAX_INSTANCES: usize = 8;

/// `FineableAction`, in enum order; the wire's fine type is this value.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum Action {
    IgnoredSurrender = 0,
    ResistedArrest = 1,
    Spotted = 2,
    CopJoin = 3,
    CopSmash = 4,
    CopGrind = 5,
    CopTakedown = 6,
    VehicleCollision = 7,
    VehicleNearMiss = 8,
    Speeding = 9,
    ExcessiveSpeeding = 10,
    ObeyingSpeedLimit = 11,
    WrongWayDriving = 12,
    RoadblockDeploy = 13,
    RoadblockSmash = 14,
    ObjectSmash = 15,
    Racing = 16,
    Hooning = 17,
    Periodic = 18,
    Debug100 = 19,
}
impl Action {
    pub const ALL: [Self; 20] = [
        Self::IgnoredSurrender,
        Self::ResistedArrest,
        Self::Spotted,
        Self::CopJoin,
        Self::CopSmash,
        Self::CopGrind,
        Self::CopTakedown,
        Self::VehicleCollision,
        Self::VehicleNearMiss,
        Self::Speeding,
        Self::ExcessiveSpeeding,
        Self::ObeyingSpeedLimit,
        Self::WrongWayDriving,
        Self::RoadblockDeploy,
        Self::RoadblockSmash,
        Self::ObjectSmash,
        Self::Racing,
        Self::Hooning,
        Self::Periodic,
        Self::Debug100,
    ];
    /// The content enum name (`FA_*`).
    pub fn name(self) -> &'static str {
        [
            "FA_IgnoredSurrender",
            "FA_ResistedArrest",
            "FA_Spotted",
            "FA_CopJoin",
            "FA_CopSmash",
            "FA_CopGrind",
            "FA_CopTakedown",
            "FA_VehicleCollision",
            "FA_VehicleNearMiss",
            "FA_Speeding",
            "FA_ExcessiveSpeeding",
            "FA_ObeyingSpeedLimit",
            "FA_WrongWayDriving",
            "FA_RoadblockDeploy",
            "FA_RoadblockSmash",
            "FA_ObjectSmash",
            "FA_Racing",
            "FA_Hooning",
            "FA_Periodic",
            "FA_Debug_100",
        ][self as usize]
    }
    pub fn from_wire(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }
}

/// `FineLimit`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Limit {
    None,
    Timer,
    OncePerChase,
}

/// One `FineDescriptor` of the illegal-activity tracker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fine {
    pub action: Action,
    pub amount: i32,
    pub limit: Limit,
    pub limit_time: f32,
    pub pursuit_trigger: bool,
    pub no_surrender: bool,
    pub no_siren_blip: bool,
}

/// `IllegalActivityTrackerEntityData` (copslogic #11).
#[derive(Clone, Debug, PartialEq)]
pub struct Tracker {
    /// Indexed by [`Action`] value.
    pub fines: Vec<Fine>,
    pub excessive_speeding_extra_fine: i32,
    pub client_vis_update_time: f32,
    pub server_vis_decay_time: f32,
    pub fine_remember_time: f32,
    pub cop_hit_remember_time: f32,
}

/// One `HeatLevelDef` of the escape mode's `HeatEscalation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeatLevelDef {
    pub cop_limit: i32,
    pub allow_ram: bool,
}

/// A `(x, y)` curve with straight segments between its points.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub points: Vec<(f32, f32)>,
}
impl Curve {
    /// Clamped at both ends; None for a curve without points.
    pub fn evaluate(&self, x: f32) -> Option<f32> {
        let p = &self.points;
        let first = p.first()?;
        if x <= first.0 {
            return Some(first.1);
        }
        for w in p.windows(2) {
            let ((x0, y0), (x1, y1)) = (w[0], w[1]);
            if x <= x1 {
                return Some(y0 + (y1 - y0) * (x - x0) / (x1 - x0));
            }
        }
        p.last().map(|l| l.1)
    }
}

/// `PursuitResultControllerEntityData` of the busted sequence (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResultTimings {
    pub in_summary: f32,
    pub in_fine: f32,
    pub before_ticking_fine: f32,
    pub ticking_fine: f32,
    pub in_debt: f32,
    pub before_ticking_debt: f32,
    pub ticking_debt: f32,
}

/// A `PursuitHeatInstanceEntityData` (an event instance's forced range).
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HeatRange {
    pub minimum: i32,
    pub maximum: i32,
}
impl HeatRange {
    /// A usable range: `0 <= minimum <= maximum`.
    pub fn new(minimum: i32, maximum: i32) -> Option<Self> {
        (0 <= minimum && minimum <= maximum).then_some(Self { minimum, maximum })
    }
    pub fn valid(&self) -> bool {
        Self::new(self.minimum, self.maximum).is_some()
    }
}

/// Why a pursuit activates (escapegamemode entity 2 `[36]`). Each cause
/// issues its activation fines in a fixed order, each topping the running
/// total up to [`Rules::activation_total`] (inferred from every official
/// activation; the client decision is not traced):
///
/// - [`Self::IgnoredSurrender`] (the player did not pull over, 7.2-8.9 s
///   after creation): one IgnoredSurrender fine (drag ep2 195 + 225 + 0 +80
///   = 500, row 41891; drag ep3 +285, drag ep4 +125, MRO ep3 +450);
/// - [`Self::NoSurrender`] (a no-surrender trigger such as Racing, in free
///   roam, 0.2-0.5 s after creation): Racing with the top-up, then
///   IgnoredSurrender with 0 (MRO ep1 RPCs 16 +345 then 0 +0, row 26970;
///   Manu ep4 16 +450 then 0 +0, row 38631; E1026 ep3 snapshot (0, 0), (16,
///   500); MRO ep2 snapshot (0, 0), (11, 50), (16, 450));
/// - [`Self::Instance`] (an event instance's forced range, TT020_nar):
///   IgnoredSurrender with the top-up, then Racing with 0 (MRO snapshot (0,
///   450) then RPC 16 +0 at 2941.480; RPC 0 +405 at 2978.081 row 154839,
///   then 16 +0 at 2978.282 row 154851).
///
/// Whether the fines travel in the creation snapshot or as RPCs after `[36]`
/// depends on whether the mode is created already active (TT020 row 154829
/// was created at 95 and topped up by RPC; rows 152846 and 157051 carry the
/// top-up in their snapshots).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Activation {
    IgnoredSurrender,
    NoSurrender,
    Instance,
}
impl Activation {
    pub fn actions(self) -> &'static [Action] {
        match self {
            Self::IgnoredSurrender => &[Action::IgnoredSurrender],
            Self::NoSurrender => &[Action::Racing, Action::IgnoredSurrender],
            Self::Instance => &[Action::IgnoredSurrender, Action::Racing],
        }
    }
}

/// The compiled pursuit rules.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// `CopFineTracker` (escapegamemode #16).
    pub periodic_fine_time: f32,
    pub heat_levels: Vec<i32>,
    pub rep_per_heat: Vec<i32>,
    pub visual_heat_per_heat: Vec<i32>,
    pub near_cop_radius: f32,
    pub near_cop_fine_influence: f32,
    pub far_cop_radius: f32,
    pub far_cop_fine_influence: f32,
    /// `CopAudioInterface` (escapegamemode #15).
    pub cop_ambience_inner_radius: f32,
    /// `HeatEscalation` (escapegamemode #22).
    pub surrender_heat_level_threshold: i32,
    pub heat_level_defs: Vec<HeatLevelDef>,
    pub tracker: Tracker,
    /// `PursuitHeatManager` (copslogic #26).
    pub manager_range: HeatRange,
    pub max_heat_per_outlaw_thread: Vec<i32>,
    /// `CooldownGameModeState` (cooldown prefab #5): evade time by visual heat.
    pub evade_time: Curve,
    pub crash_time_penalty: f32,
    pub result: ResultTimings,
}

impl Rules {
    /// The heat of a total fine: how many `HeatLevels` thresholds it has
    /// reached (official: 195 -> 1, 1525 -> 3, 3000 -> 4, 5000 -> 5, 8000 ->
    /// 6, each on the row where the running total crosses). Activation is the
    /// exception: field 16 takes [`Self::activation_heat`] in the `[36]` row,
    /// before the top-up fine reaches 500 (drag 832.583 row 41887, top-up
    /// row 41891; MRO ep3 row 127600, top-up 2469.368).
    pub fn heat(&self, total_fine: i64) -> usize {
        self.heat_levels
            .iter()
            .take_while(|&&l| i64::from(l) <= total_fine)
            .count()
    }
    /// The heat after the authored range: the escape mode never reports a
    /// heat outside `[minimum, maximum]` (official TT020_nar: `values
    /// [5, 5, 7]` at creation with 500 fine, which alone is heat 2). None for
    /// an invalid range (a negative bound, or a minimum above the maximum:
    /// how the client combines an instance minimum above the thread cap is
    /// not observed).
    pub fn clamped_heat(&self, total_fine: i64, range: HeatRange) -> Option<usize> {
        if !range.valid() {
            return None;
        }
        let heat = self.heat(total_fine) as i64;
        Some(heat.clamp(i64::from(range.minimum), i64::from(range.maximum)) as usize)
    }
    /// `VisualHeatPerHeat` at `heat` (the last entry past the end).
    pub fn visual_heat(&self, heat: usize) -> i32 {
        let v = &self.visual_heat_per_heat;
        v[heat.min(v.len() - 1)]
    }
    /// `RepPerHeat` at `heat` (the last entry past the end).
    pub fn rep(&self, heat: usize) -> i32 {
        let v = &self.rep_per_heat;
        v[heat.min(v.len() - 1)]
    }
    /// The total an activation brings the fine up to: the threshold of heat
    /// 2 (official: every `[36]` activation ends at a total of exactly 500;
    /// see [`Activation`]).
    pub fn activation_total(&self) -> i32 {
        self.heat_levels[1]
    }
    /// The heat field 16 takes in the `[36]` row (official: 2, before the
    /// top-up fine arrives).
    pub fn activation_heat(&self) -> usize {
        self.heat(i64::from(self.activation_total()))
    }
    /// The activation fines for a running `total`, in order: each of the
    /// cause's actions with `max(0, activation_total - running total)`.
    /// Inferred (fits all eleven official activations); untraced in the
    /// client. A total already at or above 500 gives zero amounts (never
    /// observed).
    pub fn activation_fines(&self, total: i64, cause: Activation) -> Vec<(Action, i32)> {
        let target = i64::from(self.activation_total());
        let mut running = total;
        cause
            .actions()
            .iter()
            .map(|&action| {
                let amount = (target - running).max(0);
                running += amount;
                (action, amount as i32)
            })
            .collect()
    }
    /// The heat cap with `threads` outlaw threads unlocked (the last entry
    /// past the end).
    pub fn thread_cap(&self, threads: usize) -> i32 {
        let v = &self.max_heat_per_outlaw_thread;
        v[threads.min(v.len() - 1)]
    }
    /// Cooldown length in seconds at a heat: the evade curve read at the
    /// heat's visual heat. MATCHED, not traced: official cooldowns from the
    /// last `[47,48,50]` to code 3 are 10.0 s at heat 2, 15.0 s at 3 and
    /// 20.0-20.1 s at 5 and 6, which this reading reproduces at integer
    /// visual heat. How the native state evaluates the curve (its x-axis and
    /// the easing rows' third column, which holds non-zero values, likely
    /// tangents) and the prefab's timer length (Math #10: Input(-1699486414)
    /// minus EvadeTime) are not traced; `CrashTimePenalty` is not modelled.
    pub fn evade_seconds(&self, heat: usize) -> Option<f32> {
        self.evade_time.evaluate(self.visual_heat(heat) as f32)
    }
    pub fn fine(&self, action: Action) -> &Fine {
        &self.tracker.fines[action as usize]
    }
    /// The escape REP of a finished pursuit at `heat` (the capped heat,
    /// `+0x1d8`) with total fine `total`: TRACED, `0x144569600(RepPerHeat,
    /// HeatLevels, heat, total)`, written to `CopFineTracker +0x220`
    /// (`Rep`, hash 0x0b880a82) and wired to the evaded prefab's Rep, then
    /// `pursuitscoring_escaped` Score. With `e = min(heat, len(R) - 1)`:
    /// `base = R[e - 1]` (0 at `e = 0`); past the levels table it is `base`;
    /// otherwise `base + trunc((R[e] - base) * frac)` with `frac =
    /// clamp((total - L[e - 1]) / (L[e] - L[e - 1]), 0, 1)` in float (`L[-1]`
    /// read as 0). The total is the tracker's 32-bit integer (`+0x1d4`) and
    /// every difference is taken in 32-bit integers before its conversion
    /// (`sub eax, r10d; cvtdq2ps`, 0x144569640-0x144569655): `(total -
    /// L[e - 1]) / (L[e] - L[e - 1])`. A NaN fraction reads as 0 (`jb` on
    /// an unordered compare, 0x14456965f). Official checks: E1026 ep3 heat
    /// 2, 810 -> 379; drag ep4 heat 4, 23,040 -> 5,000.
    pub fn escape_rep(&self, heat: usize, total: i64) -> i32 {
        let (r, l) = (&self.rep_per_heat, &self.heat_levels);
        let e = heat.min(r.len() - 1);
        let base = if e == 0 { 0 } else { r[e - 1] };
        if e >= l.len() {
            return base;
        }
        let lo = if e == 0 { 0 } else { l[e - 1] };
        let span = l[e].wrapping_sub(lo) as f32;
        let above = (total as i32).wrapping_sub(lo) as f32;
        let frac = above / span;
        let frac = if frac.is_nan() || frac < 0.0 {
            0.0
        } else {
            frac.min(1.0)
        };
        base.wrapping_add((r[e].wrapping_sub(base) as f32 * frac) as i32)
    }
}

fn field<'a>(o: &'a Object, name: &str) -> Result<&'a Value, Error> {
    o.fields
        .get(name)
        .ok_or_else(|| bad(&format!("pursuit field {name}")))
}
fn int(o: &Object, name: &str) -> Result<i32, Error> {
    match field(o, name)? {
        Value::Int32(v) => Ok(*v),
        _ => Err(bad(&format!("pursuit Int32 {name}"))),
    }
}
fn float(o: &Object, name: &str) -> Result<f32, Error> {
    match field(o, name)? {
        Value::Float32(v) if v.is_finite() => Ok(*v),
        _ => Err(bad(&format!("pursuit finite float {name}"))),
    }
}
fn ints(o: &Object, name: &str) -> Result<Vec<i32>, Error> {
    field(o, name)?
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_LEVELS)
        .ok_or_else(|| bad(&format!("pursuit list {name}")))?
        .iter()
        .map(|v| match v {
            Value::Int32(n) => Ok(*n),
            _ => Err(bad(&format!("pursuit list {name} entry"))),
        })
        .collect()
}
fn one<'a>(objects: &'a [Object], class: &str) -> Result<&'a Object, Error> {
    let mut found = objects.iter().filter(|o| o.class == class);
    match (found.next(), found.next()) {
        (Some(o), None) => Ok(o),
        _ => Err(bad(&format!("pursuit needs exactly one {class}"))),
    }
}

/// `FineDescriptor` rows, one per action, in enum order.
pub fn tracker(o: &Object) -> Result<Tracker, Error> {
    if o.class != "IllegalActivityTrackerEntityData" {
        return Err(bad("pursuit tracker class"));
    }
    let rows = field(o, "FineDescriptors")?
        .as_array()
        .ok_or_else(|| bad("pursuit fine descriptors"))?;
    if rows.len() != Action::ALL.len() {
        return Err(bad("pursuit fine descriptor count"));
    }
    let mut fines = Vec::with_capacity(rows.len());
    for (row, action) in rows.iter().zip(Action::ALL) {
        let f = row
            .as_fields()
            .ok_or_else(|| bad("pursuit fine descriptor row"))?;
        let get = |name: &str| {
            f.get(name)
                .ok_or_else(|| bad("pursuit fine descriptor field"))
        };
        let (value, name) = match get("Action")? {
            Value::Enum { value, name } => (*value, name.as_deref()),
            _ => return Err(bad("pursuit fine action")),
        };
        if value != action as i32 || name.is_some_and(|n| n != action.name()) {
            return Err(bad("pursuit fine descriptor order"));
        }
        let limit = match get("Limiter")?.as_enum_name() {
            Some("FL_None") => Limit::None,
            Some("FL_Timer") => Limit::Timer,
            Some("FL_OncePerChase") => Limit::OncePerChase,
            _ => return Err(bad("pursuit fine limiter")),
        };
        let amount = match get("Amount")? {
            Value::Int32(v) if *v >= 0 => *v,
            _ => return Err(bad("pursuit fine amount")),
        };
        let limit_time = match get("LimitTime")? {
            Value::Float32(v) if v.is_finite() && *v >= 0. => *v,
            _ => return Err(bad("pursuit fine limit time")),
        };
        let flag = |name: &str| get(name)?.as_bool().ok_or_else(|| bad("pursuit fine flag"));
        fines.push(Fine {
            action,
            amount,
            limit,
            limit_time,
            pursuit_trigger: flag("IsPursuitTrigger")?,
            no_surrender: flag("IsNoSurrender")?,
            no_siren_blip: flag("NoSirenBlip")?,
        });
    }
    Ok(Tracker {
        fines,
        excessive_speeding_extra_fine: int(o, "ExcessiveSpeedingExtraFine")?,
        client_vis_update_time: float(o, "ClientVisUpdateTime")?,
        server_vis_decay_time: float(o, "ServerVisDecayTime")?,
        fine_remember_time: float(o, "FineRememberTime")?,
        cop_hit_remember_time: float(o, "CopHitRememberTime")?,
    })
}

/// The evade-time curve: its two leading `(x, y)` points. The remaining rows
/// are the easing table; only their first two columns are checked (x = y in
/// [0, 1]). Their third column (installed 13.71, -3.43, 0, 3.43, -13.71) is
/// not read, so the straight segment matches the curve at its knots only.
fn evade_curve(o: &Object) -> Result<Curve, Error> {
    let rows = field(o, "EvadeTime")?
        .as_array()
        .ok_or_else(|| bad("pursuit evade curve"))?;
    let vector = |v: &Value| -> Result<[f32; 3], Error> {
        let f = v.as_fields().ok_or_else(|| bad("pursuit evade row"))?;
        let c = |n: &str| match f.get(n) {
            Some(Value::Float32(x)) if x.is_finite() => Ok(*x),
            _ => Err(bad("pursuit evade component")),
        };
        Ok([c("x")?, c("y")?, c("z")?])
    };
    let rows = rows.iter().map(vector).collect::<Result<Vec<_>, _>>()?;
    let [first, last, easing @ ..] = rows.as_slice() else {
        return Err(bad("pursuit evade curve shape"));
    };
    // Installed: (1,10), (5,30), then five easing rows x = y in [0, 1].
    if easing.len() != 5
        || easing
            .iter()
            .any(|r| (r[0] - r[1]).abs() > 1e-6 || !(0. ..=1.).contains(&r[0]))
        || last[0] <= first[0]
    {
        return Err(bad("pursuit evade curve easing"));
    }
    Ok(Curve {
        points: vec![(first[0], first[1]), (last[0], last[1])],
    })
}

/// Validate and assemble the rules from their four installed objects.
pub fn compile(
    fine_tracker: &Object,
    escalation: &Object,
    illegal_activity: &Object,
    heat_manager: &Object,
    cooldown: &Object,
    result: &Object,
    audio: &Object,
) -> Result<Rules, Error> {
    for (o, class) in [
        (fine_tracker, "CopFineTrackerEntityData"),
        (escalation, "HeatEscalationEntityData"),
        (heat_manager, "PursuitHeatManagerEntityData"),
        (cooldown, "CooldownGameModeStateEntityData"),
        (result, "PursuitResultControllerEntityData"),
        (audio, "CopAudioInterfaceEntityData"),
    ] {
        if o.class != class {
            return Err(bad("pursuit rules class"));
        }
    }
    let heat_levels = ints(fine_tracker, "HeatLevels")?;
    let rep_per_heat = ints(fine_tracker, "RepPerHeat")?;
    let visual_heat_per_heat = ints(fine_tracker, "VisualHeatPerHeat")?;
    if heat_levels.len() < 2
        || heat_levels.windows(2).any(|w| w[0] >= w[1])
        || heat_levels[0] <= 0
        || rep_per_heat.len() != heat_levels.len()
        || visual_heat_per_heat.len() != heat_levels.len()
        || visual_heat_per_heat.windows(2).any(|w| w[0] > w[1])
    {
        return Err(bad("pursuit heat tables"));
    }
    let defs = field(escalation, "HeatLevelDefs")?
        .as_array()
        .filter(|a| a.len() <= MAX_LEVELS)
        .ok_or_else(|| bad("pursuit heat level definitions"))?
        .iter()
        .map(|v| {
            let f = v.as_fields().ok_or_else(|| bad("pursuit heat level row"))?;
            Ok(HeatLevelDef {
                cop_limit: match f.get("CopLimit") {
                    Some(Value::Int32(n)) => *n,
                    _ => return Err(bad("pursuit cop limit")),
                },
                allow_ram: f
                    .get("AllowRamManeuvers")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| bad("pursuit ram flag"))?,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let manager_range = HeatRange {
        minimum: int(heat_manager, "MinHeatLevel")?,
        maximum: int(heat_manager, "MaxHeatLevel")?,
    };
    let caps = ints(heat_manager, "MaxHeatPerOutlawThreadUnlocked")?;
    if caps.windows(2).any(|w| w[0] > w[1]) || caps[0] < 1 {
        return Err(bad("pursuit outlaw thread caps"));
    }
    let evade_time = evade_curve(cooldown)?;
    let timings = ResultTimings {
        in_summary: float(result, "TimeInSummary")?,
        in_fine: float(result, "TimeInFine")?,
        before_ticking_fine: float(result, "TimeBeforeTickingFine")?,
        ticking_fine: float(result, "TimeTickingFine")?,
        in_debt: float(result, "TimeInDebt")?,
        before_ticking_debt: float(result, "TimeBeforeTickingDebt")?,
        ticking_debt: float(result, "TimeTickingDebt")?,
    };
    Ok(Rules {
        cop_ambience_inner_radius: float(audio, "CopAmbienceInnerRadius")?,
        periodic_fine_time: float(fine_tracker, "PeriodicFineTime")?,
        heat_levels,
        rep_per_heat,
        visual_heat_per_heat,
        near_cop_radius: float(fine_tracker, "NearCopRadius")?,
        near_cop_fine_influence: float(fine_tracker, "NearCopFineInfluence")?,
        far_cop_radius: float(fine_tracker, "FarCopRadius")?,
        far_cop_fine_influence: float(fine_tracker, "FarCopFineInfluence")?,
        surrender_heat_level_threshold: int(escalation, "SurrenderHeatLevelThreshold")?,
        heat_level_defs: defs,
        tracker: tracker(illegal_activity)?,
        manager_range,
        max_heat_per_outlaw_thread: caps,
        evade_time,
        crash_time_penalty: float(cooldown, "CrashTimePenalty")?,
        result: timings,
    })
}

/// The escape and cooldown states' timings the host applies to the
/// client's reports (escapegamemodestateprefab `EscapeGameModeState`,
/// cooldowngamemodestateprefab `CooldownGameModeState`). Content values;
/// how the native states use them is not traced. The research note's
/// section 11 matches them to the official rows: the cooldown starts
/// `time_hidden_until_cooldown` after the last cop the client reported as
/// seeing the racer lost it, and not before `time_before_cooldown_allowed
/// + time_hidden_until_cooldown` after the mode's creation; a re-spot
/// follows a cop's report after between `min_spotted_time` and
/// `max_spotted_time`.
#[derive(Clone, Debug, PartialEq)]
pub struct EscapeTimings {
    pub time_hidden_until_cooldown: f32,
    pub time_before_cooldown_allowed: f32,
    pub min_spotted_time: f32,
    pub max_spotted_time: f32,
    pub surrender_request_min_time: f32,
    pub surrender_request_max_time: f32,
    pub min_surrender_prompt_time: f32,
    pub bust_time: f32,
    pub bust_escape_time: f32,
    pub loudhailer_busting_threshold: f32,
    pub busting_enabled: bool,
    /// The cooldown state's target-spot rule (police-r13 review).
    pub target_spot: TargetSpot,
    /// The escape state's lost-sight inputs (lane-sight).
    pub lost_sight: LostSight,
}

/// The escape state's lost-sight distances, the cooldown state's roadblock
/// radius and the cop crash detector's time (lane-sight; their use is
/// TRACED in the escape update 0x14466c3e0, the cooldown update
/// 0x14466d860 and the crash detector 0x1446161a0; `server::pursuit::host`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LostSight {
    /// EscapeGameModeStateEntityData `CooldownDistThreshold` (data+0x8c): a
    /// chasing cop nearer than this keeps the hidden time full while a cop
    /// sees the racer.
    pub cooldown_dist_threshold: f32,
    /// EscapeGameModeStateEntityData `CooldownVisibleRadiusToRoadblocks`
    /// (data+0x98): the racer within this of a blocking roadblock keeps the
    /// hidden time full.
    pub cooldown_visible_radius_to_roadblocks: f32,
    /// CooldownGameModeStateEntityData `VisibleRadiusToRoadblocks`
    /// (data+0x54): the roadblock's spotted-time record sees the racer
    /// within this.
    pub visible_radius_to_roadblocks: f32,
    /// CopCrashDetectorEntityData `CrashDetectTime` (copslogic #8,
    /// data+0x18): a cop upside down this long has crashed.
    pub crash_detect_time: f32,
}
impl LostSight {
    /// The installed values (escapegamemodestateprefab #20,
    /// cooldowngamemodestateprefab #5, copslogic #8), for fixtures and
    /// tests; the server reads them from the installation.
    pub const INSTALLED: Self = Self {
        cooldown_dist_threshold: 250.0,
        cooldown_visible_radius_to_roadblocks: 40.0,
        visible_radius_to_roadblocks: 40.0,
        crash_detect_time: 0.75,
    };
}

/// The cooldown state's target-spot distances and engine-off spotted times
/// (CooldownGameModeStateEntityData `TargetSpot*`,
/// `Min/MaxSpottedTimeEngineOff`). Their use in the re-spot is TRACED
/// (0x14466d0d2-0x14466d174, 0x14466d530, 0x14466d640;
/// `server::pursuit::host`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetSpot {
    pub low_speed: f32,
    pub min_distance_at_low_speed: f32,
    pub max_distance_at_low_speed: f32,
    pub high_speed: f32,
    pub min_distance_at_high_speed: f32,
    pub max_distance_at_high_speed: f32,
    pub min_distance_engine_off: f32,
    pub max_distance_engine_off: f32,
    pub min_spotted_time_engine_off: f32,
    pub max_spotted_time_engine_off: f32,
}
impl TargetSpot {
    /// The installed `gameplay/cops/gamemodes/cooldowngamemodestateprefab`
    /// values (object #5), for fixtures and tests; the server reads them
    /// from the installation ([`escape_timings`]).
    pub const INSTALLED: Self = Self {
        low_speed: 10.0,
        min_distance_at_low_speed: 30.0,
        max_distance_at_low_speed: 120.0,
        high_speed: 50.0,
        min_distance_at_high_speed: 40.0,
        max_distance_at_high_speed: 200.0,
        min_distance_engine_off: 15.0,
        max_distance_engine_off: 90.0,
        min_spotted_time_engine_off: 2.0,
        max_spotted_time_engine_off: 6.0,
    };
}

/// Validate and assemble [`EscapeTimings`] from the escape state, the
/// cooldown state and the cop crash detector.
pub fn escape_timings(
    escape: &Object,
    cooldown: &Object,
    crash: &Object,
) -> Result<EscapeTimings, Error> {
    if escape.class != "EscapeGameModeStateEntityData"
        || cooldown.class != "CooldownGameModeStateEntityData"
        || crash.class != "CopCrashDetectorEntityData"
    {
        return Err(bad("pursuit escape timings class"));
    }
    let seconds = |o: &Object, name: &str| -> Result<f32, Error> {
        let v = float(o, name)?;
        if v < 0. {
            return Err(bad(&format!("pursuit negative time {name}")));
        }
        Ok(v)
    };
    let t = EscapeTimings {
        time_hidden_until_cooldown: seconds(escape, "TimeHiddenUntilCooldown")?,
        time_before_cooldown_allowed: seconds(escape, "TimeBeforeCooldownAllowed")?,
        min_spotted_time: seconds(cooldown, "MinSpottedTime")?,
        max_spotted_time: seconds(cooldown, "MaxSpottedTime")?,
        surrender_request_min_time: seconds(escape, "SurrenderRequestMinTime")?,
        surrender_request_max_time: seconds(escape, "SurrenderRequestMaxTime")?,
        min_surrender_prompt_time: seconds(escape, "MinSurrenderPromptTime")?,
        bust_time: seconds(escape, "BustTime")?,
        bust_escape_time: seconds(escape, "BustEscapeTime")?,
        loudhailer_busting_threshold: float(escape, "LoudhailerBustingThreshold")?,
        busting_enabled: field(escape, "BustingEnabled")?
            .as_bool()
            .ok_or_else(|| bad("pursuit BustingEnabled"))?,
        target_spot: TargetSpot {
            low_speed: seconds(cooldown, "TargetSpotLowSpeed")?,
            min_distance_at_low_speed: seconds(cooldown, "TargetSpotMinDistanceAtLowSpeed")?,
            max_distance_at_low_speed: seconds(cooldown, "TargetSpotMaxDistanceAtLowSpeed")?,
            high_speed: seconds(cooldown, "TargetSpotHighSpeed")?,
            min_distance_at_high_speed: seconds(cooldown, "TargetSpotMinDistanceAtHighSpeed")?,
            max_distance_at_high_speed: seconds(cooldown, "TargetSpotMaxDistanceAtHighSpeed")?,
            min_distance_engine_off: seconds(cooldown, "TargetSpotMinDistanceEngineOff")?,
            max_distance_engine_off: seconds(cooldown, "TargetSpotMaxDistanceEngineOff")?,
            min_spotted_time_engine_off: seconds(cooldown, "MinSpottedTimeEngineOff")?,
            max_spotted_time_engine_off: seconds(cooldown, "MaxSpottedTimeEngineOff")?,
        },
        lost_sight: LostSight {
            cooldown_dist_threshold: seconds(escape, "CooldownDistThreshold")?,
            cooldown_visible_radius_to_roadblocks: seconds(
                escape,
                "CooldownVisibleRadiusToRoadblocks",
            )?,
            visible_radius_to_roadblocks: seconds(cooldown, "VisibleRadiusToRoadblocks")?,
            crash_detect_time: seconds(crash, "CrashDetectTime")?,
        },
    };
    let s = t.target_spot;
    // The re-spot divides by each of these spans (host docs).
    if t.min_spotted_time > t.max_spotted_time
        || t.surrender_request_min_time > t.surrender_request_max_time
        || s.low_speed >= s.high_speed
        || s.min_distance_at_low_speed >= s.max_distance_at_low_speed
        || s.min_distance_at_high_speed >= s.max_distance_at_high_speed
        || s.min_distance_engine_off >= s.max_distance_engine_off
        || s.min_spotted_time_engine_off > s.max_spotted_time_engine_off
    {
        return Err(bad("pursuit escape timing ranges"));
    }
    Ok(t)
}

/// The escape state's surrender prompt thresholds (`EscapeGameModeState`
/// #20 of escapegamemodestateprefab). TRACED use, `updatePrompt`
/// 0x14466cb40: state 0 -> 1 when the racer drops below `start_speed_mph`,
/// with the deadline `elapsed + min_prompt_time`; state 1 activates once
/// past the deadline above `end_speed_mph`; `allowed_without_stopping`
/// caps state 0 and `allowed_total` the whole prompt (seconds from the
/// mode's creation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prompt {
    pub start_speed_mph: f32,
    pub end_speed_mph: f32,
    pub delay_time: f32,
    pub min_prompt_time: f32,
    pub allowed_without_stopping: f32,
    pub allowed_total: f32,
}

/// Validate and read [`Prompt`] from the escape state.
pub fn prompt(escape: &Object) -> Result<Prompt, Error> {
    if escape.class != "EscapeGameModeStateEntityData" {
        return Err(bad("pursuit prompt class"));
    }
    let value = |name: &str| -> Result<f32, Error> {
        let v = float(escape, name)?;
        if v < 0. {
            return Err(bad(&format!("pursuit negative prompt value {name}")));
        }
        Ok(v)
    };
    let p = Prompt {
        start_speed_mph: value("SurrenderStartSpeedMph")?,
        end_speed_mph: value("SurrenderEndSpeedMph")?,
        delay_time: value("SurrenderPromptDelayTime")?,
        min_prompt_time: value("MinSurrenderPromptTime")?,
        allowed_without_stopping: value("SurrenderAllowedTimeWithoutStopping")?,
        allowed_total: value("SurrenderAllowedTimeTotal")?,
    };
    if p.allowed_without_stopping > p.allowed_total {
        return Err(bad("pursuit prompt caps"));
    }
    Ok(p)
}

/// The illegalactivityplb's road-driving query (#34) and the speed limit
/// its `Float` (#20, `DefaultValue` 70.0) overrides it with through the
/// query's `SpeedLimitOverride` property (traced: the host query
/// 0x1446a0b10 uses the override when above 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlbRoad {
    pub configuration: nfs_world::scoring::road::Configuration,
    pub speed_limit_override: f32,
}

/// One of the illegalactivityplb's two query Hooning chains (EBX
/// `gameplay/cops/illegalactivityplb`, police-r13 hooning trace §1): the
/// query's output is CompareFloat A (`TriggerOnPropertyChange`, B =
/// `threshold`); its `A>B` starts a self-restarting Delay of `delay`
/// seconds and impulses `impulses` EventSplitters, as does the Delay's Out;
/// each splitter's OnImpulse is the interface's Hooning; its `A<=B` resets
/// the Delay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoonChain<C> {
    pub configuration: C,
    pub threshold: f32,
    pub delay: f32,
    pub impulses: u32,
}

/// The plb's donut (#30 into CompareFloat #7, four splitters) and burnout
/// (#29 into #8, two splitters) Hooning chains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlbHooning {
    pub donut: HoonChain<nfs_world::scoring::donut::Configuration>,
    pub burnout: HoonChain<nfs_world::scoring::burnout::Configuration>,
}

/// Event and port name hashes of the Hooning chains.
mod hoon {
    pub const HOONING: u32 = 0x7335_af43;
    pub const ON_IMPULSE: u32 = 0xf7ce_107f;
    pub const IMPULSE: u32 = 0x66b8_ed9e;
    pub const GREATER: u32 = 0x0b87_bdd8;
    pub const LESS_EQUAL: u32 = 0x7c7f_6a47;
    pub const OUT: u32 = 0x0b87_df4b;
    pub const IN: u32 = 0x0059_7302;
    pub const RESET: u32 = 0x0db4_b330;
    pub const RESTART: u32 = 0x4db6_54d2;
    /// CompareFloat's `A` property.
    pub const A: u32 = 0x0002_b5e4;
}

/// A heat-instance range, validated.
pub fn heat_range(o: &Object) -> Result<HeatRange, Error> {
    if o.class != "PursuitHeatInstanceEntityData" {
        return Err(bad("pursuit heat instance class"));
    }
    let range = HeatRange {
        minimum: int(o, "MinHeatLevel")?,
        maximum: int(o, "MaxHeatLevel")?,
    };
    if range.minimum < 0 || range.maximum < range.minimum {
        return Err(bad("pursuit heat instance range"));
    }
    Ok(range)
}

impl AssetIndex {
    /// The pursuit rules of the installation. The copslogic's PursuitManager
    /// must launch the escape game mode the fine tracker is read from.
    pub fn pursuit_rules(&mut self) -> Result<Rules, Error> {
        let logic = self.assets.objects(COPS_LOGIC)?.to_vec();
        let manager = one(&logic, "PursuitManagerEntityData")?;
        let mode = field(manager, "GameMode")?
            .as_pointer()
            .ok_or_else(|| bad("pursuit game mode pointer"))?;
        let mode = self
            .assets
            .target(COPS_LOGIC, mode)?
            .ok_or_else(|| bad("pursuit game mode"))?;
        if mode != (ESCAPE_GAME_MODE.to_owned(), 0) {
            return Err(bad("pursuit manager launches another game mode"));
        }
        let escape = self.assets.objects(ESCAPE_GAME_MODE)?.to_vec();
        let cooldown = self.assets.objects(COOLDOWN_STATE)?.to_vec();
        let result = self.assets.objects(BUSTED_SEQUENCE)?.to_vec();
        compile(
            one(&escape, "CopFineTrackerEntityData")?,
            one(&escape, "HeatEscalationEntityData")?,
            one(&logic, "IllegalActivityTrackerEntityData")?,
            one(&logic, "PursuitHeatManagerEntityData")?,
            one(&cooldown, "CooldownGameModeStateEntityData")?,
            one(&result, "PursuitResultControllerEntityData")?,
            one(&escape, "CopAudioInterfaceEntityData")?,
        )
    }

    /// The escape and cooldown states' timings ([`EscapeTimings`]).
    pub fn pursuit_escape_timings(&mut self) -> Result<EscapeTimings, Error> {
        let escape = self.assets.objects(ESCAPE_STATE)?.to_vec();
        let cooldown = self.assets.objects(COOLDOWN_STATE)?.to_vec();
        let logic = self.assets.objects(COPS_LOGIC)?.to_vec();
        escape_timings(
            one(&escape, "EscapeGameModeStateEntityData")?,
            one(&cooldown, "CooldownGameModeStateEntityData")?,
            one(&logic, "CopCrashDetectorEntityData")?,
        )
    }

    /// Persisted objectives driving the Completed output of the five Outlaw chapters.
    pub fn pursuit_outlaw_finales(&mut self) -> Result<Vec<u64>, Error> {
        use crate::graph::{Graph, Site};

        let completed = self.identity.progression.ports["completed"];
        let stable = self.identity.progression.ports["stable_id"];
        let mut graph = Graph::new(&mut self.assets);
        (1..=5)
            .map(|chapter| {
                let root = Site::root(&format!(
                    "gameplay/progression/missionchapters/outlaw{chapter:02}"
                ));
                let interface = Site {
                    key: graph.target_field(&root, "Interface")?,
                    ..root
                };
                let sources = graph.property_sources(&interface, completed)?;
                let [finale] = sources.as_slice() else {
                    return Err(bad("outlaw chapter completion source"));
                };
                if finale.port != completed
                    || graph.object(&finale.site)?.class != "RaceObjectiveEntityData"
                {
                    return Err(bad("outlaw chapter completion objective"));
                }
                crate::chapter_notifications::stable(&mut graph, stable, &finale.site)
            })
            .collect()
    }

    /// The surrender prompt thresholds ([`Prompt`]).
    pub fn pursuit_prompt(&mut self) -> Result<Prompt, Error> {
        let escape = self.assets.objects(ESCAPE_STATE)?.to_vec();
        prompt(one(&escape, "EscapeGameModeStateEntityData")?)
    }

    /// The illegalactivityplb's road query and its override ([`PlbRoad`]):
    /// exactly one query in the plb, whose `SpeedLimitOverride` property
    /// has exactly one source, a `FloatEntityData`.
    pub fn pursuit_plb_road(&mut self) -> Result<PlbRoad, Error> {
        use crate::graph::{Graph, Site};
        let mut graph = Graph::new(&mut self.assets);
        let rows = graph.read(Site::root(ghosts::ILLEGAL_ACTIVITY))?;
        let mut queries = rows
            .iter()
            .filter(|r| r.object.class == "RaceVehicleRoadDrivingQueryEntityData");
        let (Some(query), None) = (queries.next(), queries.next()) else {
            return Err(bad("pursuit plb needs exactly one road query"));
        };
        let configuration = crate::scoring::road::compile(&query.object)?;
        let sources =
            graph.property_sources(&query.site, nfs_world::scoring::road::SPEED_LIMIT_OVERRIDE)?;
        let [source] = sources.as_slice() else {
            return Err(bad("pursuit plb speed override source"));
        };
        let float = graph.object(&source.site)?;
        if float.class != "FloatEntityData" {
            return Err(bad("pursuit plb speed override class"));
        }
        let speed_limit_override = match float.fields.get("DefaultValue") {
            Some(Value::Float32(v)) if v.is_finite() && *v >= 0. => *v,
            _ => return Err(bad("pursuit plb speed override value")),
        };
        Ok(PlbRoad {
            configuration,
            speed_limit_override,
        })
    }

    /// Categories of the pursuit's own EventDetails, used by free-roam admission rules.
    pub fn pursuit_mode_categories(&mut self) -> Result<std::collections::BTreeSet<u32>, Error> {
        use crate::graph::{Graph, Site};
        let mut graph = Graph::new(&mut self.assets);
        let mut matches = Vec::new();
        for node in graph.read(Site::root(COPS_LOGIC))? {
            if node.object.class == "EventDetailsEntityData"
                && graph.target_field(&node.site, "Id")? == ("gameplay/gamemodes/pursuit".into(), 0)
            {
                matches.push(node.site);
            }
        }
        let [details] = matches.as_slice() else {
            return Err(bad("pursuit event details"));
        };
        crate::events::intro::results::categories(&mut graph, details)
    }

    /// The categories the illegalactivityplb's Racing input tests: the
    /// `CategoryHash` of every category of its ParticipantContextReporters
    /// (EBX: Or #23 over #25 `authoredevent` and #24 `spontaneousevent`
    /// into CompareBool #6, whose OnTrue is the interface's Racing). The
    /// plb must hold exactly two reporters.
    pub fn pursuit_plb_racing(&mut self) -> Result<std::collections::BTreeSet<u32>, Error> {
        let reporters =
            crate::scoring::context_reporter::read(&mut self.assets, ghosts::ILLEGAL_ACTIVITY)?;
        if reporters.len() != 2 || reporters.iter().any(|r| r.categories.is_empty()) {
            return Err(bad("pursuit plb racing reporters"));
        }
        Ok(reporters
            .iter()
            .flat_map(|r| r.categories.iter().copied())
            .collect())
    }

    /// The plb's donut and burnout Hooning chains ([`PlbHooning`]), read
    /// from its event graph: every EventSplitter whose OnImpulse is the
    /// interface's Hooning (the drift delays, the other Hooning sources,
    /// are not splitters) belongs to the CompareFloat whose `A>B` impulses
    /// it and to that compare's Delay, whose Out impulses it too; the
    /// compare's `A` source is the query. Each chain must be complete: the
    /// compare on property change, its `A>B` into the Delay's In and `A<=B`
    /// into its Reset, the Delay's Out into its own Restart, splitters that
    /// are not RunOnce.
    pub fn pursuit_plb_hooning(&mut self) -> Result<PlbHooning, Error> {
        use crate::graph::{Graph, Site};
        let mut graph = Graph::new(&mut self.assets);
        let rows = graph.read(Site::root(ghosts::ILLEGAL_ACTIVITY))?;
        let mut interfaces = rows
            .iter()
            .filter(|r| r.object.class == "IllegalActivityInterfaceEntityData");
        let (Some(interface), None) = (interfaces.next(), interfaces.next()) else {
            return Err(bad("pursuit plb needs exactly one activity interface"));
        };
        // (compare, delay, splitters)
        let mut chains: Vec<(Site, Site, u32)> = Vec::new();
        for (splitter, event) in graph.event_sources(&interface.site, hoon::HOONING)? {
            let object = graph.object(&splitter)?;
            if object.class != "EventSplitterEntityData" {
                continue;
            }
            if event != hoon::ON_IMPULSE
                || !matches!(object.fields.get("RunOnce"), Some(Value::Bool(false)))
            {
                return Err(bad("pursuit plb hooning splitter"));
            }
            let (mut compare, mut delay) = (None, None);
            for (site, event) in graph.event_sources(&splitter, hoon::IMPULSE)? {
                match (graph.object(&site)?.class.as_str(), event) {
                    ("CompareFloatEntityData", hoon::GREATER) if compare.is_none() => {
                        compare = Some(site)
                    }
                    ("DelayEntityData", hoon::OUT) if delay.is_none() => delay = Some(site),
                    _ => return Err(bad("pursuit plb hooning splitter source")),
                }
            }
            let (Some(compare), Some(delay)) = (compare, delay) else {
                return Err(bad("pursuit plb hooning splitter sources"));
            };
            match chains.iter().position(|(c, _, _)| *c == compare) {
                Some(i) if chains[i].1 == delay => chains[i].2 += 1,
                Some(_) => return Err(bad("pursuit plb hooning delays")),
                None if chains.len() < 4 => chains.push((compare, delay, 1)),
                None => return Err(bad("pursuit plb hooning chain count")),
            }
        }
        let mut donut = None;
        let mut burnout = None;
        for (compare, delay, impulses) in chains {
            let c = graph.object(&compare)?;
            if !matches!(
                c.fields.get("TriggerOnPropertyChange"),
                Some(Value::Bool(true))
            ) {
                return Err(bad("pursuit plb hooning compare trigger"));
            }
            let threshold = float(&c, "B")?;
            let d = graph.object(&delay)?;
            let seconds = float(&d, "Delay")?;
            let wired = |graph: &mut Graph<'_, _>, port: u32, from: &Site, event: u32| {
                graph
                    .event_sources(&delay, port)
                    .map(|s| s.iter().any(|(site, e)| site == from && *e == event))
            };
            if !(wired(&mut graph, hoon::IN, &compare, hoon::GREATER)?
                && wired(&mut graph, hoon::RESET, &compare, hoon::LESS_EQUAL)?
                && wired(&mut graph, hoon::RESTART, &delay, hoon::OUT)?)
                || seconds <= 0.0
            {
                return Err(bad("pursuit plb hooning delay wiring"));
            }
            let sources = graph.property_sources(&compare, hoon::A)?;
            let [source] = sources.as_slice() else {
                return Err(bad("pursuit plb hooning compare source"));
            };
            let query = graph.object(&source.site)?;
            match (query.class.as_str(), source.port) {
                (crate::scoring::donut::CLASS, nfs_world::scoring::donut::TIME_IN_DONUT)
                    if donut.is_none() =>
                {
                    donut = Some(HoonChain {
                        configuration: crate::scoring::donut::compile(&query)?,
                        threshold,
                        delay: seconds,
                        impulses,
                    })
                }
                ("RaceVehicleBurnoutQueryEntityData", nfs_world::scoring::burnout::TIME)
                    if burnout.is_none() =>
                {
                    burnout = Some(HoonChain {
                        configuration: crate::scoring::burnout::compile(&query)?,
                        threshold,
                        delay: seconds,
                        impulses,
                    })
                }
                _ => return Err(bad("pursuit plb hooning query")),
            }
        }
        match (donut, burnout) {
            (Some(donut), Some(burnout)) => Ok(PlbHooning { donut, burnout }),
            _ => Err(bad("pursuit plb needs a donut and a burnout chain")),
        }
    }

    /// The forced heat range of an event instance's schematic: every
    /// `PursuitHeatInstance` in it, which must agree. None when it has none.
    pub fn pursuit_heat_instance(&mut self, schematic: &str) -> Result<Option<HeatRange>, Error> {
        let objects = self.assets.objects(schematic)?;
        let ranges = objects
            .iter()
            .filter(|o| o.class == "PursuitHeatInstanceEntityData")
            .map(heat_range)
            .collect::<Result<Vec<_>, _>>()?;
        if ranges.len() > MAX_INSTANCES {
            return Err(bad("pursuit heat instance count"));
        }
        match ranges.split_first() {
            None => Ok(None),
            Some((first, rest)) if rest.iter().all(|r| r == first) => Ok(Some(*first)),
            Some(_) => Err(bad("pursuit heat instances disagree")),
        }
    }
}

pub mod ghosts;
#[cfg(test)]
mod ghosts_installed_tests;
pub mod instance;
pub mod roadblocks;
pub mod slots;
#[cfg(test)]
mod tests;
