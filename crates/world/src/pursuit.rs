// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sans-IO police pursuit state machine: activation, fine accumulation, heat
//! escalation, cooldown/escape, busting, surrender and cop AI directives.
//!
//! Parameters come from installed Frostbite content (`CopFineTrackerEntityData`,
//! `HeatEscalationEntityData`, `IllegalActivityTrackerEntityData`,
//! `EscapeGameModeStateEntityData`). Persistence and wire transport remain in
//! `nfs-services` and `nfs-server`.
use std::collections::BTreeMap;

/// Maximum single tick step (seconds) so a stalled clock never jumps directly
/// from start to busted/escaped in one update.
const MAX_DT_SECONDS: f32 = 1.0;

/// Default cooldown evasion duration (seconds) when not overridden.
pub const DEFAULT_COOLDOWN_DURATION: f32 = 15.0;
/// Default speeding infraction threshold (m/s, ~130 km/h).
pub const DEFAULT_SPEEDING_MPS: f32 = 36.0;
/// Default excessive speeding threshold (m/s, ~220 km/h).
pub const DEFAULT_EXCESSIVE_SPEEDING_MPS: f32 = 61.0;
/// Default patrol sight range (meters).
pub const DEFAULT_SIGHT_RANGE: f32 = 140.0;
/// Default base periodic fine added each `periodic_fine_time` interval.
pub const DEFAULT_PERIODIC_BASE_FINE: u32 = 50;
/// Conversion factor from km/h (used by authored bust speed rules) to m/s.
pub const KMH_TO_MPS: f32 = 1000.0 / 3600.0;
/// Speed (m/s, ~32 km/h / 20 mph) at or below which the interactive Pay Fine prompt opens.
pub const DEFAULT_SURRENDER_START_SPEED_MPS: f32 = 8.94;
/// Speed (m/s, ~48 km/h / 30 mph) above which an open Pay Fine prompt closes.
pub const DEFAULT_SURRENDER_END_SPEED_MPS: f32 = 13.41;
/// Maximum distance (meters) from a cruiser within which the Pay Fine prompt can open.
pub const DEFAULT_SURRENDER_RANGE_M: f32 = 65.0;
/// Maximum seconds allowed to pull over before escalating to resisting arrest.
pub const DEFAULT_SURRENDER_ALLOWED_TIME_S: f32 = 30.0;
/// Penalty fine added when escalating from pull-over to resisting arrest if no
/// authored `IGNORED_SURRENDER` / `RESISTED_ARREST` rule is present.
pub const DEFAULT_RESISTING_ARREST_FINE: u32 = 500;

/// Authored fine action IDs from `IllegalActivityTrackerEntityData`.
pub mod actions {
    pub const IGNORED_SURRENDER: u32 = 0;
    pub const RESISTED_ARREST: u32 = 1;
    pub const SPOTTED: u32 = 2;
    pub const COP_JOIN: u32 = 3;
    pub const COP_SMASH: u32 = 4;
    pub const COP_GRIND: u32 = 5;
    pub const COP_TAKEDOWN: u32 = 6;
    pub const VEHICLE_COLLISION: u32 = 7;
    pub const VEHICLE_NEAR_MISS: u32 = 8;
    pub const SPEEDING: u32 = 9;
    pub const EXCESSIVE_SPEEDING: u32 = 10;
    pub const WRONG_WAY: u32 = 12;
    pub const OBJECT_SMASH: u32 = 15;
    pub const RACING: u32 = 16;
    pub const HOONING: u32 = 17;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidConfig,
    ClockReversed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FineLimiter {
    None,
    Timer,
    OncePerChase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FineRule {
    pub action: u32,
    pub amount: u32,
    pub limiter: FineLimiter,
    pub limit_time: f32,
    pub is_pursuit_trigger: bool,
    pub is_no_surrender: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub fine_rules: Vec<FineRule>,
    pub excessive_speeding_extra_fine: u32,
    pub periodic_fine_time: f32,
    pub periodic_base_fine: u32,
    pub heat_levels: Vec<u32>,
    pub rep_per_heat: Vec<u32>,
    pub visual_heat_per_heat: Vec<u8>,
    pub cop_limits: Vec<u8>,
    pub near_cop_radius: f32,
    pub near_cop_fine_influence: f32,
    pub far_cop_radius: f32,
    pub far_cop_fine_influence: f32,
    pub surrender_heat_level_threshold: u8,
    pub bust_time: f32,
    pub bust_escape_time: f32,
    pub bust_min_target_speed: f32,
    pub bust_max_target_speed: f32,
    pub busting_multiple_cop_bonus: f32,
    pub bust_target_begin_max_range: f32,
    pub bust_target_end_min_range: f32,
    pub cooldown_dist_threshold: f32,
    pub time_hidden_until_cooldown: f32,
    pub time_before_cooldown_allowed: f32,
    pub cooldown_duration: f32,
    pub max_heat: u8,
    pub speeding_mps: f32,
    pub excessive_speeding_mps: f32,
    pub sight_range: f32,
}

impl Config {
    pub fn validate(&self) -> Result<(), Error> {
        let n = self.heat_levels.len();
        if n == 0
            || self.rep_per_heat.len() != n
            || self.visual_heat_per_heat.len() != n
            || self.cop_limits.is_empty()
            || self.fine_rules.is_empty()
        {
            return Err(Error::InvalidConfig);
        }
        for v in [
            self.periodic_fine_time,
            self.bust_time,
            self.bust_escape_time,
            self.cooldown_dist_threshold,
            self.cooldown_duration,
            self.sight_range,
        ] {
            if !v.is_finite() || v <= 0.0 {
                return Err(Error::InvalidConfig);
            }
        }
        for v in [
            self.near_cop_radius,
            self.near_cop_fine_influence,
            self.far_cop_radius,
            self.far_cop_fine_influence,
            self.bust_min_target_speed,
            self.bust_max_target_speed,
            self.busting_multiple_cop_bonus,
            self.bust_target_begin_max_range,
            self.bust_target_end_min_range,
            self.time_hidden_until_cooldown,
            self.time_before_cooldown_allowed,
            self.speeding_mps,
            self.excessive_speeding_mps,
        ] {
            if !v.is_finite() || v < 0.0 {
                return Err(Error::InvalidConfig);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Idle,
    Chasing,
    Cooldown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CopGoal {
    /// Stationary cruiser parked at a police station (`LookForLawbreakersGoal` only).
    Parked,
    /// Roaming cruiser patrolling city roads (`WanderGoal` + `LookForLawbreakersGoal`).
    Patrol,
    Chase,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopObservation {
    pub participant: u16,
    pub position: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickInput<'a> {
    pub now_ms: u64,
    pub player_position: [f32; 3],
    pub player_speed_mps: f32,
    pub cops: &'a [CopObservation],
    /// Explicit infraction action IDs observed since the last tick (e.g.
    /// `actions::COP_SMASH`, `actions::VEHICLE_COLLISION`).
    pub infractions: &'a [u32],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    pub phase: Phase,
    pub in_pursuit: bool,
    pub heat: u8,
    pub visual_heat: u8,
    pub fine: u32,
    pub rep_preview: u32,
    pub bust_progress: f32,
    pub cooldown_progress: f32,
    pub desired_cops: u8,
    pub duration_ms: u64,
    pub siren_active: bool,
    pub cop_goal: CopGoal,
    pub surrender_eligible: bool,
    pub surrender_prompt: bool,
    pub resisting_arrest: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Escaped {
        fine: u32,
        rep: u32,
        heat: u8,
        visual_heat: u8,
        duration_ms: u64,
    },
    Busted {
        fine: u32,
        heat: u8,
        visual_heat: u8,
        duration_ms: u64,
    },
    Surrendered {
        fine: u32,
        heat: u8,
        visual_heat: u8,
        duration_ms: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Activated {
        trigger_action: u32,
        fine: u32,
        heat: u8,
        visual_heat: u8,
    },
    FineAdded {
        action: u32,
        amount: u32,
    },
    HeatChanged {
        heat: u8,
        visual_heat: u8,
        desired_cops: u8,
    },
    EnteredCooldown,
    ReturnedToChase,
    ResistingArrest {
        fine: u32,
        heat: u8,
        visual_heat: u8,
    },
    Completed(Outcome),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TickOutput {
    pub snapshot: Snapshot,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug)]
pub struct Engine {
    config: Config,
    phase: Phase,
    last_ms: Option<u64>,
    started_ms: u64,
    fine: u32,
    heat: u8,
    bust_progress: f32,
    hidden_seconds: f32,
    cooldown_seconds: f32,
    periodic_accumulator: f32,
    /// Last trigger time (ms) per action ID for `FineLimiter::Timer` and
    /// `FineLimiter::OncePerChase`.
    action_history: BTreeMap<u32, u64>,
    surrender_eligible: bool,
    surrender_prompt: bool,
    surrender_elapsed_s: f32,
    resisting_arrest: bool,
}

impl Engine {
    pub fn new(config: Config) -> Result<Self, Error> {
        config.validate()?;
        Ok(Self {
            config,
            phase: Phase::Idle,
            last_ms: None,
            started_ms: 0,
            fine: 0,
            heat: 0,
            bust_progress: 0.0,
            hidden_seconds: 0.0,
            cooldown_seconds: 0.0,
            periodic_accumulator: 0.0,
            action_history: BTreeMap::new(),
            surrender_eligible: false,
            surrender_prompt: false,
            surrender_elapsed_s: 0.0,
            resisting_arrest: false,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn set_max_heat(&mut self, max_heat: u8) {
        self.config.max_heat = max_heat;
        if self.phase != Phase::Idle {
            self.heat = self.compute_heat();
        }
    }

    /// Abort any active pursuit without emitting an escape/bust outcome (e.g.
    /// garage return, event launch, or disconnect).
    pub fn abort(&mut self) -> bool {
        let was_active = self.phase != Phase::Idle;
        self.reset_state();
        was_active
    }

    /// Trigger a surrender outcome when allowed by the current heat threshold.
    pub fn surrender(&mut self, now_ms: u64) -> Option<Outcome> {
        if self.phase != Phase::Chasing || self.heat > self.config.surrender_heat_level_threshold {
            return None;
        }
        let outcome = Outcome::Surrendered {
            fine: self.fine,
            heat: self.heat,
            visual_heat: self.visual_heat(),
            duration_ms: now_ms.saturating_sub(self.started_ms),
        };
        self.reset_state();
        Some(outcome)
    }

    pub fn snapshot(&self, now_ms: u64) -> Snapshot {
        let in_pursuit = self.phase != Phase::Idle;
        let cop_goal = match self.phase {
            Phase::Idle => CopGoal::Patrol,
            Phase::Chasing => CopGoal::Chase,
            Phase::Cooldown => CopGoal::Search,
        };
        Snapshot {
            phase: self.phase,
            in_pursuit,
            heat: if in_pursuit { self.heat } else { 0 },
            visual_heat: if in_pursuit { self.visual_heat() } else { 0 },
            fine: if in_pursuit { self.fine } else { 0 },
            rep_preview: if in_pursuit { self.rep_for_heat() } else { 0 },
            bust_progress: self.bust_progress,
            cooldown_progress: if self.phase == Phase::Cooldown {
                (self.cooldown_seconds / self.config.cooldown_duration).clamp(0.0, 1.0)
            } else {
                0.0
            },
            desired_cops: if in_pursuit {
                self.cop_limit_for_heat()
            } else {
                1
            },
            duration_ms: if in_pursuit {
                now_ms.saturating_sub(self.started_ms)
            } else {
                0
            },
            siren_active: self.phase == Phase::Chasing,
            cop_goal,
            surrender_eligible: self.surrender_eligible,
            surrender_prompt: self.surrender_prompt,
            resisting_arrest: self.resisting_arrest,
        }
    }

    pub fn advance(&mut self, input: TickInput<'_>) -> Result<TickOutput, Error> {
        let dt = match self.last_ms {
            None => {
                self.last_ms = Some(input.now_ms);
                0.0
            }
            Some(prev) => {
                if input.now_ms < prev {
                    return Err(Error::ClockReversed);
                }
                self.last_ms = Some(input.now_ms);
                ((input.now_ms - prev) as f32 / 1000.0).min(MAX_DT_SECONDS)
            }
        };

        let mut events = Vec::new();
        let min_cop_dist = nearest_cop_distance(input.player_position, input.cops);

        // Combine explicit infractions with automatic speeding detection when
        // a patrol/pursuit cop is within sight range.
        let mut all_infractions: Vec<u32> = input.infractions.to_vec();
        if min_cop_dist.is_some_and(|d| d <= self.config.sight_range) {
            if input.player_speed_mps >= self.config.excessive_speeding_mps {
                all_infractions.push(actions::EXCESSIVE_SPEEDING);
            } else if input.player_speed_mps >= self.config.speeding_mps {
                all_infractions.push(actions::SPEEDING);
            }
        }

        if self.phase == Phase::Idle {
            if let Some(trigger) = self.find_trigger(&all_infractions, min_cop_dist) {
                self.start_pursuit(input.now_ms, trigger, &mut events);
            }
            return Ok(TickOutput {
                snapshot: self.snapshot(input.now_ms),
                events,
            });
        }

        // Apply infraction fines while in pursuit.
        let prev_heat = self.heat;
        for &action in &all_infractions {
            if let Some(amount) = self.apply_infraction(action, input.now_ms) {
                events.push(Event::FineAdded { action, amount });
            }
        }

        match self.phase {
            Phase::Idle => {}
            Phase::Chasing => {
                // Periodic fine scaled by nearby cop proximity. During the
                // pull-over grace period keep the gentle base fine; once grace
                // ends (resisting arrest), scale by visual heat so active
                // chases climb steadily from Heat 1 through Heat 5.
                self.periodic_accumulator += dt;
                while self.periodic_accumulator >= self.config.periodic_fine_time {
                    self.periodic_accumulator -= self.config.periodic_fine_time;
                    let mult = self.cop_fine_multiplier(input.player_position, input.cops);
                    let base = if self.surrender_eligible {
                        self.config.periodic_base_fine
                    } else {
                        self.config
                            .periodic_base_fine
                            .max(250)
                            .saturating_mul(u32::from(self.visual_heat().max(1)))
                    };
                    let delta = ((base as f32) * mult).round().max(1.0) as u32;
                    self.fine = self.fine.saturating_add(delta);
                    events.push(Event::FineAdded {
                        action: actions::SPOTTED,
                        amount: delta,
                    });
                }
                self.update_heat(prev_heat, &mut events);

                // Pull-over / fine payment at low heat vs resisting-arrest escalation.
                if self.surrender_eligible {
                    self.surrender_elapsed_s += dt;
                    let cop_collision = all_infractions.contains(&actions::COP_SMASH);
                    let escalated = cop_collision
                        || self.heat > self.config.surrender_heat_level_threshold
                        || self.surrender_elapsed_s >= DEFAULT_SURRENDER_ALLOWED_TIME_S;
                    if escalated {
                        self.surrender_eligible = false;
                        self.surrender_prompt = false;
                        self.resisting_arrest = true;
                        let heat_before = self.heat;
                        if self.rule(actions::RESISTED_ARREST).is_some() {
                            if let Some(amount) =
                                self.apply_infraction(actions::RESISTED_ARREST, input.now_ms)
                            {
                                events.push(Event::FineAdded {
                                    action: actions::RESISTED_ARREST,
                                    amount,
                                });
                            }
                        } else if self.rule(actions::IGNORED_SURRENDER).is_some() {
                            if let Some(amount) =
                                self.apply_infraction(actions::IGNORED_SURRENDER, input.now_ms)
                            {
                                events.push(Event::FineAdded {
                                    action: actions::IGNORED_SURRENDER,
                                    amount,
                                });
                            }
                        } else {
                            self.fine = self.fine.saturating_add(DEFAULT_RESISTING_ARREST_FINE);
                            events.push(Event::FineAdded {
                                action: actions::RESISTED_ARREST,
                                amount: DEFAULT_RESISTING_ARREST_FINE,
                            });
                        }
                        self.update_heat(heat_before, &mut events);
                        events.push(Event::ResistingArrest {
                            fine: self.fine,
                            heat: self.heat,
                            visual_heat: self.visual_heat(),
                        });
                    } else {
                        // Show the interactive Pay Fine prompt only while slowed
                        // down near a cruiser (20 mph start / 30 mph end hysteresis).
                        // Fine payment only occurs on explicit player confirmation
                        // via `Engine::surrender`, never automatically on a timer.
                        let surrender_range =
                            self.config.far_cop_radius.max(DEFAULT_SURRENDER_RANGE_M);
                        let near_cop = min_cop_dist.is_some_and(|d| d <= surrender_range);
                        let speed_ok = if self.surrender_prompt {
                            input.player_speed_mps <= DEFAULT_SURRENDER_END_SPEED_MPS
                        } else {
                            input.player_speed_mps <= DEFAULT_SURRENDER_START_SPEED_MPS
                        };
                        self.surrender_prompt = near_cop && speed_ok;
                    }
                }

                // Check busting progression (only active once resisting arrest or
                // ineligible for low-heat pull-over).
                if !self.surrender_eligible {
                    let bust_range = if self.bust_progress > 0.0 {
                        self.config.bust_target_end_min_range
                    } else {
                        self.config.bust_target_begin_max_range
                    };
                    let busting_cops =
                        count_cops_within(input.player_position, input.cops, bust_range);
                    if busting_cops > 0
                        && input.player_speed_mps <= self.config.bust_max_target_speed
                    {
                        let speed_factor = if input.player_speed_mps
                            <= self.config.bust_min_target_speed
                        {
                            1.0
                        } else {
                            let span = (self.config.bust_max_target_speed
                                - self.config.bust_min_target_speed)
                                .max(0.001);
                            let t = ((input.player_speed_mps - self.config.bust_min_target_speed)
                                / span)
                                .clamp(0.0, 1.0);
                            1.0 - 0.75 * t
                        };
                        let cop_bonus = 1.0
                            + (busting_cops.saturating_sub(1) as f32)
                                * self.config.busting_multiple_cop_bonus;
                        self.bust_progress = (self.bust_progress
                            + (dt / self.config.bust_time) * speed_factor * cop_bonus)
                            .clamp(0.0, 1.0);
                    } else if self.bust_progress > 0.0 {
                        self.bust_progress =
                            (self.bust_progress - dt / self.config.bust_escape_time).max(0.0);
                    }
                }

                if self.bust_progress >= 1.0 {
                    let outcome = Outcome::Busted {
                        fine: self.fine,
                        heat: self.heat,
                        visual_heat: self.visual_heat(),
                        duration_ms: input.now_ms.saturating_sub(self.started_ms),
                    };
                    self.reset_state();
                    events.push(Event::Completed(outcome));
                    return Ok(TickOutput {
                        snapshot: self.snapshot(input.now_ms),
                        events,
                    });
                }

                // Check transition to cooldown when cops lose sight.
                let elapsed_s = input.now_ms.saturating_sub(self.started_ms) as f32 / 1000.0;
                let hidden = min_cop_dist.is_none_or(|d| d > self.config.cooldown_dist_threshold);
                if elapsed_s >= self.config.time_before_cooldown_allowed && hidden {
                    self.hidden_seconds += dt;
                    if self.hidden_seconds >= self.config.time_hidden_until_cooldown {
                        self.phase = Phase::Cooldown;
                        self.cooldown_seconds = 0.0;
                        self.bust_progress = 0.0;
                        events.push(Event::EnteredCooldown);
                    }
                } else {
                    self.hidden_seconds = 0.0;
                }
            }
            Phase::Cooldown => {
                self.update_heat(prev_heat, &mut events);
                let spotted =
                    min_cop_dist.is_some_and(|d| d <= self.config.cooldown_dist_threshold);
                if spotted {
                    self.phase = Phase::Chasing;
                    self.hidden_seconds = 0.0;
                    self.cooldown_seconds = 0.0;
                    events.push(Event::ReturnedToChase);
                } else {
                    self.cooldown_seconds += dt;
                    if self.cooldown_seconds >= self.config.cooldown_duration {
                        let outcome = Outcome::Escaped {
                            fine: self.fine,
                            rep: self.rep_for_heat(),
                            heat: self.heat,
                            visual_heat: self.visual_heat(),
                            duration_ms: input.now_ms.saturating_sub(self.started_ms),
                        };
                        self.reset_state();
                        events.push(Event::Completed(outcome));
                        return Ok(TickOutput {
                            snapshot: self.snapshot(input.now_ms),
                            events,
                        });
                    }
                }
            }
        }

        Ok(TickOutput {
            snapshot: self.snapshot(input.now_ms),
            events,
        })
    }

    fn find_trigger(&self, infractions: &[u32], min_cop_dist: Option<f32>) -> Option<u32> {
        for &action in infractions {
            let Some(rule) = self.rule(action) else {
                continue;
            };
            if !rule.is_pursuit_trigger {
                continue;
            }
            // Direct cop collision always triggers; other triggers require a
            // cop within sight range.
            if action == actions::COP_SMASH
                || min_cop_dist.is_some_and(|d| d <= self.config.sight_range)
            {
                return Some(action);
            }
        }
        None
    }

    fn start_pursuit(&mut self, now_ms: u64, trigger: u32, events: &mut Vec<Event>) {
        self.reset_state();
        self.phase = Phase::Chasing;
        self.started_ms = now_ms;
        // Initial spotted fine + trigger infraction fine.
        let spotted_amt = self.apply_infraction(actions::SPOTTED, now_ms);
        let trigger_amt = self.apply_infraction(trigger, now_ms);
        self.heat = self.compute_heat();
        let no_surrender = self.rule(trigger).is_some_and(|r| r.is_no_surrender);
        self.surrender_eligible =
            !no_surrender && self.heat <= self.config.surrender_heat_level_threshold;
        self.surrender_prompt = false;
        self.resisting_arrest = !self.surrender_eligible;
        events.push(Event::Activated {
            trigger_action: trigger,
            fine: self.fine,
            heat: self.heat,
            visual_heat: self.visual_heat(),
        });
        if let Some(amount) = spotted_amt {
            events.push(Event::FineAdded {
                action: actions::SPOTTED,
                amount,
            });
        }
        if let Some(amount) = trigger_amt {
            events.push(Event::FineAdded {
                action: trigger,
                amount,
            });
        }
    }

    fn apply_infraction(&mut self, action: u32, now_ms: u64) -> Option<u32> {
        let rule = self.rule(action)?.clone();
        match rule.limiter {
            FineLimiter::None => {}
            FineLimiter::OncePerChase => {
                if self.action_history.contains_key(&action) {
                    return None;
                }
            }
            FineLimiter::Timer => {
                if let Some(&prev_ms) = self.action_history.get(&action) {
                    let elapsed = now_ms.saturating_sub(prev_ms) as f32 / 1000.0;
                    if elapsed < rule.limit_time {
                        return None;
                    }
                }
            }
        }
        self.action_history.insert(action, now_ms);
        let extra = if action == actions::EXCESSIVE_SPEEDING {
            self.config.excessive_speeding_extra_fine
        } else {
            0
        };
        let amount = rule.amount.saturating_add(extra);
        self.fine = self.fine.saturating_add(amount);
        Some(amount)
    }

    fn update_heat(&mut self, prev_heat: u8, events: &mut Vec<Event>) {
        let next = self.compute_heat();
        if next != prev_heat {
            self.heat = next;
            events.push(Event::HeatChanged {
                heat: self.heat,
                visual_heat: self.visual_heat(),
                desired_cops: self.cop_limit_for_heat(),
            });
        }
    }

    fn compute_heat(&self) -> u8 {
        let mut level = 0usize;
        for (idx, &threshold) in self.config.heat_levels.iter().enumerate() {
            if self.fine >= threshold {
                level = idx;
            } else {
                break;
            }
        }
        let capped = level.min(usize::from(self.config.max_heat));
        capped.min(self.config.heat_levels.len() - 1) as u8
    }

    fn visual_heat(&self) -> u8 {
        let idx = usize::from(self.heat).min(self.config.visual_heat_per_heat.len() - 1);
        self.config.visual_heat_per_heat[idx]
    }

    fn rep_for_heat(&self) -> u32 {
        let idx = usize::from(self.heat).min(self.config.rep_per_heat.len() - 1);
        self.config.rep_per_heat[idx]
    }

    fn cop_limit_for_heat(&self) -> u8 {
        let idx = usize::from(self.heat).min(self.config.cop_limits.len() - 1);
        self.config.cop_limits[idx].max(1)
    }

    fn cop_fine_multiplier(&self, player: [f32; 3], cops: &[CopObservation]) -> f32 {
        let mut bonus = 0.0f32;
        for cop in cops {
            let d = distance(player, cop.position);
            if d <= self.config.near_cop_radius {
                bonus += self.config.near_cop_fine_influence;
            } else if d <= self.config.far_cop_radius {
                bonus += self.config.far_cop_fine_influence;
            }
        }
        1.0 + bonus
    }

    fn rule(&self, action: u32) -> Option<&FineRule> {
        self.config.fine_rules.iter().find(|r| r.action == action)
    }

    fn reset_state(&mut self) {
        self.phase = Phase::Idle;
        self.started_ms = 0;
        self.fine = 0;
        self.heat = 0;
        self.bust_progress = 0.0;
        self.hidden_seconds = 0.0;
        self.cooldown_seconds = 0.0;
        self.periodic_accumulator = 0.0;
        self.action_history.clear();
        self.surrender_eligible = false;
        self.surrender_prompt = false;
        self.surrender_elapsed_s = 0.0;
        self.resisting_arrest = false;
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn nearest_cop_distance(player: [f32; 3], cops: &[CopObservation]) -> Option<f32> {
    cops.iter()
        .map(|c| distance(player, c.position))
        .filter(|d| d.is_finite())
        .fold(None, |acc, d| Some(acc.map_or(d, |a: f32| a.min(d))))
}

fn count_cops_within(player: [f32; 3], cops: &[CopObservation], radius: f32) -> usize {
    cops.iter()
        .filter(|c| distance(player, c.position) <= radius)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            fine_rules: vec![
                FineRule {
                    action: actions::SPOTTED,
                    amount: 100,
                    limiter: FineLimiter::None,
                    limit_time: 0.0,
                    is_pursuit_trigger: false,
                    is_no_surrender: false,
                },
                FineRule {
                    action: actions::COP_SMASH,
                    amount: 150,
                    limiter: FineLimiter::Timer,
                    limit_time: 5.0,
                    is_pursuit_trigger: true,
                    is_no_surrender: false,
                },
                FineRule {
                    action: actions::SPEEDING,
                    amount: 50,
                    limiter: FineLimiter::Timer,
                    limit_time: 5.0,
                    is_pursuit_trigger: true,
                    is_no_surrender: false,
                },
                FineRule {
                    action: actions::EXCESSIVE_SPEEDING,
                    amount: 75,
                    limiter: FineLimiter::Timer,
                    limit_time: 5.0,
                    is_pursuit_trigger: true,
                    is_no_surrender: false,
                },
                FineRule {
                    action: actions::COP_TAKEDOWN,
                    amount: 2500,
                    limiter: FineLimiter::None,
                    limit_time: 0.0,
                    is_pursuit_trigger: false,
                    is_no_surrender: false,
                },
            ],
            excessive_speeding_extra_fine: 20,
            periodic_fine_time: 5.0,
            periodic_base_fine: 50,
            heat_levels: vec![100, 500, 1500, 3000, 5000],
            rep_per_heat: vec![0, 100, 1000, 2500, 5000],
            visual_heat_per_heat: vec![1, 1, 1, 2, 2],
            cop_limits: vec![1, 1, 2, 2, 3],
            near_cop_radius: 15.0,
            near_cop_fine_influence: 0.25,
            far_cop_radius: 30.0,
            far_cop_fine_influence: 0.1,
            surrender_heat_level_threshold: 1,
            bust_time: 4.0,
            bust_escape_time: 2.0,
            bust_min_target_speed: 10.0,
            bust_max_target_speed: 20.0,
            busting_multiple_cop_bonus: 0.2,
            bust_target_begin_max_range: 15.0,
            bust_target_end_min_range: 20.0,
            cooldown_dist_threshold: 250.0,
            time_hidden_until_cooldown: 4.0,
            time_before_cooldown_allowed: 5.0,
            cooldown_duration: 10.0,
            max_heat: 4,
            speeding_mps: 33.5,
            excessive_speeding_mps: 49.0,
            sight_range: 140.0,
        }
    }

    #[test]
    fn activation_escalation_cooldown_and_escape() {
        let mut engine = Engine::new(test_config()).unwrap();
        let cop_near = [CopObservation {
            participant: 40,
            position: [10.0, 0.0, 0.0],
        }];

        // Below speeding threshold: remains Idle.
        let out = engine
            .advance(TickInput {
                now_ms: 1000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 20.0,
                cops: &cop_near,
                infractions: &[],
            })
            .unwrap();
        assert_eq!(out.snapshot.phase, Phase::Idle);
        assert!(!out.snapshot.in_pursuit);

        // Speeding past cop activates pursuit.
        let out = engine
            .advance(TickInput {
                now_ms: 2000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 40.0,
                cops: &cop_near,
                infractions: &[],
            })
            .unwrap();
        assert_eq!(out.snapshot.phase, Phase::Chasing);
        assert!(out.snapshot.in_pursuit);
        assert_eq!(out.snapshot.fine, 150); // SPOTTED 100 + SPEEDING 50
        assert!(out.snapshot.siren_active);
        assert_eq!(out.snapshot.cop_goal, CopGoal::Chase);

        // Takedown (+2500) + resisting-arrest escalation (+500) escalates heat to level 3 (fine 3150 -> threshold 3000, cop_limit 2).
        let out = engine
            .advance(TickInput {
                now_ms: 3000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 40.0,
                cops: &cop_near,
                infractions: &[actions::COP_TAKEDOWN],
            })
            .unwrap();
        assert_eq!(out.snapshot.heat, 3);
        assert_eq!(out.snapshot.desired_cops, 2);
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, Event::HeatChanged { heat: 3, .. }))
        );

        // Lose cops (> 250m away) after time_before_cooldown_allowed (5s) + hidden (4s).
        let cop_far = [CopObservation {
            participant: 40,
            position: [400.0, 0.0, 0.0],
        }];
        let mut t = 3000u64;
        let mut entered_cooldown = false;
        for _ in 0..10 {
            t += 1000;
            let out = engine
                .advance(TickInput {
                    now_ms: t,
                    player_position: [0.0, 0.0, 0.0],
                    player_speed_mps: 40.0,
                    cops: &cop_far,
                    infractions: &[],
                })
                .unwrap();
            if out.events.contains(&Event::EnteredCooldown) {
                entered_cooldown = true;
                assert_eq!(out.snapshot.phase, Phase::Cooldown);
                assert_eq!(out.snapshot.cop_goal, CopGoal::Search);
                assert!(!out.snapshot.siren_active);
                break;
            }
        }
        assert!(entered_cooldown);

        // Stay hidden for cooldown_duration (10s) -> Escaped!
        let mut escaped = None;
        for _ in 0..12 {
            t += 1000;
            let out = engine
                .advance(TickInput {
                    now_ms: t,
                    player_position: [0.0, 0.0, 0.0],
                    player_speed_mps: 40.0,
                    cops: &cop_far,
                    infractions: &[],
                })
                .unwrap();
            for e in out.events {
                if let Event::Completed(outcome) = e {
                    escaped = Some(outcome);
                }
            }
            if escaped.is_some() {
                assert_eq!(out.snapshot.phase, Phase::Idle);
                break;
            }
        }
        match escaped.expect("expected escape outcome") {
            Outcome::Escaped {
                fine, rep, heat, ..
            } => {
                assert!(fine >= 3150);
                assert_eq!(heat, 3);
                assert_eq!(rep, 2500);
            }
            other => panic!("expected Escaped, got {other:?}"),
        }
    }

    #[test]
    fn busting_accumulates_when_slow_near_cop_and_decays_when_escaping() {
        let mut engine = Engine::new(test_config()).unwrap();
        let cop_close = [CopObservation {
            participant: 40,
            position: [5.0, 0.0, 0.0],
        }];

        // Trigger via cop smash, then ram again to escalate to resisting arrest.
        for t in [1000, 1100] {
            engine
                .advance(TickInput {
                    now_ms: t,
                    player_position: [0.0, 0.0, 0.0],
                    player_speed_mps: 5.0,
                    cops: &cop_close,
                    infractions: &[actions::COP_SMASH],
                })
                .unwrap();
        }

        // Advance 2s stopped -> bust_progress ~ 0.5.
        for t in [2000, 3000] {
            let out = engine
                .advance(TickInput {
                    now_ms: t,
                    player_position: [0.0, 0.0, 0.0],
                    player_speed_mps: 0.0,
                    cops: &cop_close,
                    infractions: &[],
                })
                .unwrap();
            assert_eq!(out.snapshot.phase, Phase::Chasing);
            assert!(out.snapshot.bust_progress > 0.2);
        }

        // Pull away fast for 1s -> bust progress decays.
        let out = engine
            .advance(TickInput {
                now_ms: 4000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 30.0,
                cops: &cop_close,
                infractions: &[],
            })
            .unwrap();
        assert!(out.snapshot.bust_progress < 0.1);

        // Stop again near cop until busted (~4s).
        let mut busted = None;
        for step in 1..=6 {
            let out = engine
                .advance(TickInput {
                    now_ms: 4000 + step * 1000,
                    player_position: [0.0, 0.0, 0.0],
                    player_speed_mps: 0.0,
                    cops: &cop_close,
                    infractions: &[],
                })
                .unwrap();
            for e in out.events {
                if let Event::Completed(outcome) = e {
                    busted = Some(outcome);
                }
            }
            if busted.is_some() {
                assert_eq!(out.snapshot.phase, Phase::Idle);
                break;
            }
        }
        match busted.expect("expected busted outcome") {
            Outcome::Busted { fine, .. } => assert!(fine >= 250),
            other => panic!("expected Busted, got {other:?}"),
        }
    }

    #[test]
    fn pull_over_pays_fine_and_resisting_arrest_escalates() {
        let mut engine = Engine::new(test_config()).unwrap();
        let cop_close = [CopObservation {
            participant: 41,
            position: [5.0, 0.0, 0.0],
        }];

        // Trigger low-heat speeding pursuit -> surrender is eligible, prompt waits until slowed.
        let out = engine
            .advance(TickInput {
                now_ms: 1000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 40.0,
                cops: &cop_close,
                infractions: &[],
            })
            .unwrap();
        assert!(out.snapshot.in_pursuit);
        assert!(out.snapshot.surrender_eligible);
        assert!(!out.snapshot.surrender_prompt);
        assert!(!out.snapshot.resisting_arrest);

        // Stop near cruiser for 2s -> prompt opens, NO auto-payment, no bust progress.
        let out1 = engine
            .advance(TickInput {
                now_ms: 2000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 0.0,
                cops: &cop_close,
                infractions: &[],
            })
            .unwrap();
        assert!(out1.snapshot.surrender_prompt);
        assert_eq!(out1.snapshot.bust_progress, 0.0);
        let out2 = engine
            .advance(TickInput {
                now_ms: 3000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 0.0,
                cops: &cop_close,
                infractions: &[],
            })
            .unwrap();
        assert_eq!(out2.snapshot.phase, Phase::Chasing);
        assert!(out2.snapshot.surrender_prompt);
        assert!(out2.events.is_empty());

        // Explicit player confirmation pays the fine and ends the pursuit.
        let outcome = engine.surrender(3500);
        assert!(matches!(
            outcome,
            Some(Outcome::Surrendered { fine: 150, .. })
        ));
        assert_eq!(engine.snapshot(3500).phase, Phase::Idle);

        // New speeding pursuit, then hit the cop -> escalates to ResistingArrest!
        let _ = engine
            .advance(TickInput {
                now_ms: 5000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 40.0,
                cops: &cop_close,
                infractions: &[],
            })
            .unwrap();
        let out = engine
            .advance(TickInput {
                now_ms: 6000,
                player_position: [0.0, 0.0, 0.0],
                player_speed_mps: 20.0,
                cops: &cop_close,
                infractions: &[actions::COP_SMASH],
            })
            .unwrap();
        assert!(!out.snapshot.surrender_prompt);
        assert!(out.snapshot.resisting_arrest);
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, Event::ResistingArrest { .. }))
        );
        // Fine jumped by COP_SMASH (150) + resisting arrest penalty (500).
        assert!(out.snapshot.fine >= 800);
    }
}
