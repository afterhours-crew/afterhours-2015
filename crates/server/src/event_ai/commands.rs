// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_world::replication::{Initial, Update, goto_waypoint, pacing};
use std::collections::BTreeMap;

/// One event's route commands and shared pacing group. Opponent simulation stays
/// delegated after its route completes; the event supplies its next command.
#[derive(Clone, Debug)]
pub struct Commands {
    connection: u8,
    persona: u64,
    human: u16,
    pacing: Option<u16>,
    members: Vec<u16>,
    routes: BTreeMap<u16, Route>,
    /// Started for a human racing without opponents.
    solo: bool,
    /// The driver's race route and pacing value while police hold the car.
    arrested: Option<(goto_waypoint::Initial, pacing::Entry)>,
}

#[derive(Clone, Copy, Debug)]
struct Route {
    actor: u16,
    goal: u16,
    car: Option<u64>,
}

fn extend(out: &mut ai::GoalChanges, changes: ai::GoalChanges) {
    out.records.extend(changes.records);
    out.deleted.extend(changes.deleted);
    out.goals.extend(changes.goals);
}

impl Commands {
    /// Create all commands atomically. The human must have released intro
    /// control. Opponents replace their intro commands, preserving their cars.
    /// Pacing values are calculated by the caller, in human-then-grid order.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        players: &mut Players,
        connection: u8,
        persona: u64,
        human: u16,
        racers: &Racers,
        route: goto_waypoint::Initial,
        skills: &[f32],
    ) -> Result<(Self, ai::GoalChanges), Error> {
        if racers.members.is_empty() {
            return Err(Error::Shape);
        }
        Self::start_members(
            players,
            connection,
            persona,
            human,
            &racers.members,
            route,
            skills,
        )
    }

    /// The native route and pacing command with one human member: an event
    /// without opponents (E1288: official 0-opponent time trials create the
    /// group with the human alone at 0.5 and its route goal in the countdown
    /// frame).
    pub fn start_player(
        players: &mut Players,
        connection: u8,
        persona: u64,
        human: u16,
        route: goto_waypoint::Initial,
        skill: f32,
    ) -> Result<(Self, ai::GoalChanges), Error> {
        Self::start_members(players, connection, persona, human, &[], route, &[skill])
    }

    #[allow(clippy::too_many_arguments)]
    fn start_members(
        players: &mut Players,
        connection: u8,
        persona: u64,
        human: u16,
        racers: &[Member],
        route: goto_waypoint::Initial,
        skills: &[f32],
    ) -> Result<(Self, ai::GoalChanges), Error> {
        if racers.len() > nfs_world::race_pacing::MAX_OPPONENTS
            || skills.len() != racers.len() + 1
            || skills.iter().any(|v| !v.is_finite())
            || !route.progress_updates
            || route.waypoint != 0
        {
            return Err(Error::Shape);
        }
        let actor = players
            .owned_actor(connection, persona, human)
            .ok_or(Error::UnknownObject)?;
        for member in racers {
            if players.ai_ids(connection, persona, member.selection.car_key) != Some(member.ids) {
                return Err(Error::UnknownObject);
            }
        }
        let members: Vec<_> = std::iter::once(human)
            .chain(racers.iter().map(|m| m.ids.participant))
            .collect();
        let mut world = players.clone();
        let pacing = world.create_ai_pacing_group(
            connection,
            persona,
            members
                .iter()
                .zip(skills)
                .map(|(&participant, &skill)| pacing::Entry {
                    participant,
                    value: skill.to_bits(),
                })
                .collect(),
        )?;
        let group = pacing.id;
        let mut changes = ai::GoalChanges {
            records: vec![pacing],
            ..Default::default()
        };
        let first =
            world.start_player_race_goals(connection, persona, human, route.clone(), group)?;
        let mut routes = BTreeMap::from([(
            human,
            Route {
                actor,
                goal: first.goals[0],
                car: None,
            },
        )]);
        extend(&mut changes, first);
        for member in racers {
            let assigned = world.replace_ai_goals(
                connection,
                persona,
                member.selection.car_key,
                vec![(
                    Initial::GotoWaypointGoal(route.clone()),
                    Update::GotoWaypointGoal(goto_waypoint::Update::Progress(Some([0, 0]))),
                )],
                Some(group),
            )?;
            routes.insert(
                member.ids.participant,
                Route {
                    actor: member.ids.actor,
                    goal: assigned.goals[0],
                    car: Some(member.selection.car_key),
                },
            );
            extend(&mut changes, assigned);
        }
        *players = world;
        Ok((
            Self {
                connection,
                persona,
                human,
                pacing: Some(group),
                members,
                routes,
                solo: racers.is_empty(),
                arrested: None,
            },
            changes,
        ))
    }

    /// The active route command to correlate a crossing or withdrawal with AI telemetry.
    pub fn waypoint_goal(&self, participant: u16) -> Option<u16> {
        self.routes.get(&participant).map(|r| r.goal)
    }

    pub fn pacing(&self) -> Option<u16> {
        self.pacing
    }

    /// Current command members, in their original human-then-grid order.
    pub fn members(&self) -> &[u16] {
        &self.members
    }

    fn check(&self, players: &Players, participant: u16, route: Route) -> Result<(), Error> {
        let group = self.pacing.ok_or(Error::UnknownObject)?;
        let owned = match route.car {
            Some(key) => players
                .ai_ids(self.connection, self.persona, key)
                .is_some_and(|ids| ids.participant == participant && ids.actor == route.actor),
            None => {
                participant == self.human
                    && players.owned_actor(self.connection, self.persona, participant)
                        == Some(route.actor)
            }
        };
        if !owned
            || !players.objects().get(route.actor).is_some_and(|object| {
                matches!(&object.current, Update::Actor(a)
                if a.references_a.as_deref() == Some(&[route.goal, group]))
            })
        {
            return Err(Error::UnknownObject);
        }
        Ok(())
    }

    /// Apply accepted channel progress. A finish releases only this route.
    /// Repeated finish/release is inert and cannot remove another command.
    pub fn crossed(
        &mut self,
        players: &mut Players,
        participant: u16,
        crossing: nfs_world::race_progress::Crossing,
    ) -> Result<ai::GoalChanges, Error> {
        let Some(&route) = self.routes.get(&participant) else {
            return Ok(ai::GoalChanges::default());
        };
        self.check(players, participant, route)?;
        if let Some(pair) = crossing.goal_progress {
            let record = players.change(
                route.goal,
                Update::GotoWaypointGoal(goto_waypoint::Update::Progress(Some(pair))),
            )?;
            return Ok(ai::GoalChanges {
                records: record.into_iter().collect(),
                ..Default::default()
            });
        }
        if crossing.finish.is_none() {
            return Err(Error::Shape);
        }
        self.withdraw_or_clear(players, participant)
    }

    pub fn driver_is_arrested(&self) -> bool {
        self.arrested.is_some()
    }

    /// An arrest takes the driver's orders away, including a pacing group if
    /// its last remaining member is the driver (MRO after its opponent finished).
    pub fn arrest_driver(
        &mut self,
        players: &mut Players,
    ) -> Result<Option<ai::GoalChanges>, Error> {
        let Some(route) = self.routes.get(&self.human) else {
            return Ok(None);
        };
        let Some(Initial::GotoWaypointGoal(course)) =
            players.objects().get(route.goal).map(|o| &o.initial)
        else {
            return Err(Error::TypeMismatch);
        };
        let Some(Update::AiPacingGroup(group)) = self
            .pacing
            .and_then(|g| players.objects().get(g))
            .map(|o| &o.current)
        else {
            return Err(Error::TypeMismatch);
        };
        let entry = *group
            .entries
            .iter()
            .flatten()
            .find(|e| e.participant == self.human)
            .ok_or(Error::Shape)?;
        let course = course.clone();
        let changes = if self.members == [self.human] {
            self.clear(players)?
        } else {
            self.withdraw(players, self.human)?
        };
        self.arrested = Some((course, entry));
        Ok(Some(changes))
    }

    /// The arrest result releases the driver onto the same course. The new
    /// order starts at waypoint zero; the race keeps its checkpoint history.
    pub fn release_driver(
        &mut self,
        players: &mut Players,
    ) -> Result<Option<ai::GoalChanges>, Error> {
        let Some((course, entry)) = &self.arrested else {
            return Ok(None);
        };
        let mut world = players.clone();
        let mut changes = ai::GoalChanges::default();
        let group = match self.pacing {
            Some(group) => {
                let Some(Update::AiPacingGroup(pacing)) =
                    world.objects().get(group).map(|o| &o.current)
                else {
                    return Err(Error::TypeMismatch);
                };
                let mut entries = pacing.entries.clone().ok_or(Error::Shape)?;
                entries.insert(0, *entry);
                changes.records.extend(world.change(
                    group,
                    Update::AiPacingGroup(pacing::Update {
                        entries: Some(entries),
                    }),
                )?);
                group
            }
            None => {
                let group =
                    world.create_ai_pacing_group(self.connection, self.persona, vec![*entry])?;
                let id = group.id;
                changes.records.push(group);
                id
            }
        };
        let assigned = world.start_player_race_goals(
            self.connection,
            self.persona,
            self.human,
            course.clone(),
            group,
        )?;
        let goal = assigned.goals[0];
        let actor = assigned.records.last().ok_or(Error::Shape)?.id;
        extend(&mut changes, assigned);
        *players = world;
        self.pacing = Some(group);
        self.members.insert(0, self.human);
        self.routes.insert(
            self.human,
            Route {
                actor,
                goal,
                car: None,
            },
        );
        self.arrested = None;
        Ok(Some(changes))
    }

    /// [`Self::withdraw`], except that a human racing alone takes the whole
    /// command with it: its route goal is released and the group deleted, as
    /// the official host deletes a lone human's group at its finish (E1288
    /// TT020; the exact moment is inferred). Groups with opponents keep
    /// their remaining members.
    pub fn withdraw_or_clear(
        &mut self,
        players: &mut Players,
        participant: u16,
    ) -> Result<ai::GoalChanges, Error> {
        if self.solo && self.members == [participant] {
            return self.clear(players);
        }
        self.withdraw(players, participant)
    }

    /// Release one route and its pacing membership, whether it finished or left
    /// the racing state through DNF. Successor goals remain the caller's choice.
    pub fn withdraw(
        &mut self,
        players: &mut Players,
        participant: u16,
    ) -> Result<ai::GoalChanges, Error> {
        let Some(&route) = self.routes.get(&participant) else {
            return Ok(ai::GoalChanges::default());
        };
        self.check(players, participant, route)?;
        // Releasing a member removes its serialized pacing entry as well as its
        // route. Stage both changes so a malformed group cannot partly finish.
        let group = self.pacing.ok_or(Error::UnknownObject)?;
        let Some(Update::AiPacingGroup(pacing::Update {
            entries: Some(entries),
        })) = players.objects().get(group).map(|object| &object.current)
        else {
            return Err(Error::TypeMismatch);
        };
        if entries.iter().map(|e| e.participant).collect::<Vec<_>>() != self.members {
            return Err(Error::Shape);
        }
        let entries = entries
            .iter()
            .copied()
            .filter(|e| e.participant != participant)
            .collect();
        let mut world = players.clone();
        let mut changes = self.release(&mut world, participant, route)?;
        changes.records.extend(world.change(
            group,
            Update::AiPacingGroup(pacing::Update {
                entries: Some(entries),
            }),
        )?);
        *players = world;
        self.routes.remove(&participant);
        self.members.retain(|&p| p != participant);
        Ok(changes)
    }

    fn release(
        &self,
        players: &mut Players,
        participant: u16,
        route: Route,
    ) -> Result<ai::GoalChanges, Error> {
        match route.car {
            Some(key) => players.replace_ai_goals(self.connection, self.persona, key, vec![], None),
            None => players.release_player_race_goals(
                self.connection,
                self.persona,
                participant,
                route.goal,
                self.pacing.ok_or(Error::UnknownObject)?,
            ),
        }
    }

    /// Update the remaining command members. Finished racers no longer affect
    /// group size, rank or reference-player selection.
    pub fn pace(&self, players: &mut Players, skills: &[f32]) -> Result<Option<Record>, Error> {
        let group = self.pacing.ok_or(Error::UnknownObject)?;
        if skills.len() != self.members.len() || skills.iter().any(|v| !v.is_finite()) {
            return Err(Error::Shape);
        }
        for (&participant, &route) in &self.routes {
            self.check(players, participant, route)?;
        }
        let entries = self
            .members
            .iter()
            .zip(skills)
            .map(|(&participant, &skill)| pacing::Entry {
                participant,
                value: skill.to_bits(),
            })
            .collect();
        players.change(
            group,
            Update::AiPacingGroup(pacing::Update {
                entries: Some(entries),
            }),
        )
    }

    /// Re-send the group's current entries unchanged. A lone human's group is
    /// refreshed on the same cadence with the same entry until its finish
    /// (E1288 TT020: 59 refreshes of `[human: 0.5]` every 2.0-2.1 s); its
    /// stored state does not change, so [`Self::pace`] would send nothing.
    pub fn refresh(&self, players: &Players) -> Result<Record, Error> {
        let group = self.pacing.ok_or(Error::UnknownObject)?;
        for (&participant, &route) in &self.routes {
            self.check(players, participant, route)?;
        }
        let Some(Update::AiPacingGroup(current)) =
            players.objects().get(group).map(|object| &object.current)
        else {
            return Err(Error::TypeMismatch);
        };
        if current
            .entries
            .as_ref()
            .map(|entries| entries.iter().map(|e| e.participant).collect::<Vec<_>>())
            != Some(self.members.clone())
        {
            return Err(Error::Shape);
        }
        let record = Record {
            id: group,
            initial: None,
            update: Update::AiPacingGroup(current.clone()),
        };
        record.encode()?;
        Ok(record)
    }

    /// Cancellation and event teardown release remaining routes before the
    /// pacing group. Already finished cars keep their successor commands.
    pub fn clear(&mut self, players: &mut Players) -> Result<ai::GoalChanges, Error> {
        let Some(group) = self.pacing else {
            return Ok(ai::GoalChanges::default());
        };
        let mut world = players.clone();
        let mut changes = ai::GoalChanges::default();
        for (&participant, &route) in &self.routes {
            self.check(&world, participant, route)?;
            extend(&mut changes, self.release(&mut world, participant, route)?);
        }
        if world.remove_ai_pacing_group(self.connection, self.persona, group)? {
            changes.deleted.push(group);
        }
        *players = world;
        self.routes.clear();
        self.members.clear();
        self.pacing = None;
        Ok(changes)
    }
}
