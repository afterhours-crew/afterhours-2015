// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A cop takes the list of its creation again after a pursuit
//! (`PoliceGoals::Restore`; proposal
//! `specs/proposals/police-goal-lists-at-a-pursuits-outcome.md`).
use super::*;
use nfs_content::pursuit::{
    HeatRange,
    instance::{EventInstance, InstancePatrol},
    slots::{Patrol, Sample},
};
use nfs_world::replication::{
    Initial, Update, players::ai::PoliceGoals, target_goal::LookForLawbreakers,
};

/// The route index of the constructed instance's one patrol, as official
/// cop 6866's (`TrafficGoal(68, 5373, 2)` of 3).
pub(crate) const ROUTE: u16 = 2;
/// The constructed instance's game mode.
const MODE: u16 = 42;

/// [`cop_fixture`] with one requested cop of a constructed event instance
/// (one AutoSpawn-false patrol, route [`ROUTE`] of 3): the population, the
/// world, the cop's participant and the route goal its creation gave it
/// (allocation serial 0).
pub(crate) fn instance_cop(connection: u8) -> (Population, Players, u16, traffic::Initial) {
    let (mut p, mut world, c) = cop_fixture(connection);
    p.set_traffic_percent(0);
    p.set_cop_slots(Arc::new(CopSlots::default()));
    let scene = name_key(b"constructed/gameplay").unwrap();
    let instance = Arc::new(EventInstance {
        range: HeatRange::new(5, 7),
        patrols: vec![InstancePatrol {
            asset: "constructed/layer".into(),
            object: 53,
            serializer: 7,
            patrol: Patrol {
                persona: CopVehicle::Unspecified,
                local_index: ROUTE,
                required_heat: 0,
                auto_spawn: false,
                samples: (0..8)
                    .map(|i| Sample {
                        position: [300. + 100. * i as f32, 0., 0.],
                        forward: [1., 0., 0.],
                    })
                    .collect(),
            },
        }],
        random_positions: false,
        patrol_count: 3,
    });
    p.set_instance(Some((MODE, scene, instance)));
    assert!(p.force_patrol(MODE, scene, 7));
    let forced = p
        .advance(&mut world, connection, 100, &c, input(50, &[focus()]))
        .unwrap();
    let cop = forced.spawned.expect("the forced patrol's cop").participant;
    let level = p.instance.as_ref().unwrap().level.unwrap();
    let route = traffic::Initial {
        asset: Asset {
            bundle: level.id,
            type_id: PATROL_CLASS,
            local_index: ROUTE,
        },
        catalog: Catalog::new(level.id, &[(PATROL_CLASS, 3)]).unwrap(),
        allocation_serial: 0,
        asset_mode: 2,
    };
    (p, world, cop, route)
}

/// The goals `cop`'s actor names, with their allocation serials cleared.
pub(crate) fn goals_of(p: &Population, world: &Players, connection: u8, cop: u16) -> Vec<Initial> {
    let key = p.cop_key(cop).unwrap();
    let actor = world.ai_ids(connection, 100, key).unwrap().actor;
    let Update::Actor(actor) = &world.objects().get(actor).unwrap().current else {
        panic!("not an actor");
    };
    actor
        .references_a
        .iter()
        .flatten()
        .map(
            |&goal| match world.objects().get(goal).unwrap().initial.clone() {
                Initial::TrafficGoal(mut g) => {
                    g.allocation_serial = 0;
                    Initial::TrafficGoal(g)
                }
                Initial::LookForLawbreakersGoal(mut g) => {
                    g.allocation_serial = 0;
                    Initial::LookForLawbreakersGoal(g)
                }
                Initial::WanderGoal(mut g) => {
                    g.allocation_serial = 0;
                    Initial::WanderGoal(g)
                }
                other => other,
            },
        )
        .collect()
}

/// The patrol pair of an instance cop: its route's TrafficGoal and the
/// targetless LookForLawbreakersGoal.
pub(crate) fn patrol_pair(route: &traffic::Initial) -> [Initial; 2] {
    [
        Initial::TrafficGoal(route.clone()),
        Initial::LookForLawbreakersGoal(LookForLawbreakers {
            allocation_serial: 0,
            target: 0,
            flag: true,
        }),
    ]
}

/// OBSERVED mro-easy, time_trial_020_nar: the three instance patrol cops
/// name their route's TrafficGoal and a LookForLawbreakersGoal `{0, true}`
/// again at their pursuit's code 3 (actor 6867 `[7043, 7044]` at 2970.082
/// with the search triple 6955 to 6957 deleted in the row; 7068 `[7256,
/// 7257]` at 3008.882; 7288 `[7430, 7431]` at 3049.781): the route of
/// their creation (6869 / 7071 / 7290, `(68, 5373, 2 / 1 / 0)` of 3), in
/// ONE Actor record with `flag_a` and `references_b` absent.
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn an_instance_patrol_cop_takes_its_patrol_pair_again_in_place_of_its_goals() {
    let (p, mut world, cop, route) = instance_cop(1);
    assert_eq!(goals_of(&p, &world, 1, cop), patrol_pair(&route));
    let key = p.cop_key(cop).unwrap();
    let actor = world.ai_ids(1, 100, key).unwrap().actor;
    let racer = world.player_participants().next().unwrap();
    let search = world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Search(racer))
        .unwrap();
    assert_eq!(search.goals.len(), 3);
    let resumed = world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Restore)
        .unwrap();
    // The search triple goes in the same change; the actor names the pair
    // in its one record.
    assert_eq!(resumed.deleted, search.goals);
    assert_eq!(resumed.goals.len(), 2);
    let named: Vec<_> = resumed.records.iter().filter(|r| r.id == actor).collect();
    let [record] = named.as_slice() else {
        panic!("one Actor record, found {named:?}");
    };
    let Update::Actor(update) = &record.update else {
        panic!("not an actor update");
    };
    assert_eq!(update.references_a.as_deref(), Some(&resumed.goals[..]));
    assert_eq!((update.flag_a, &update.references_b), (None, &None));
    assert_eq!(goals_of(&p, &world, 1, cop), patrol_pair(&route));
}

/// The list is the cop's own, not the pool's: the instance's cop keeps its
/// route when the event's game mode, and with it the pool, is gone
/// (official cop 7287: its pursuit's code 3 at 3049.681 comes 8.199 s after
/// the time trial mode 6766 was deleted, and it takes `TrafficGoal(68,
/// 5373, 0)` again at 3049.781). A cop created with the
/// LookForLawbreakersGoal alone takes that goal alone again (OBSERVED
/// mro-easy actor 1478: `[5813]` before its chase, `[6218]` at 2760.577;
/// actor 1904 `[2696]` at 554.949; E1026 actor 1229 `[1719]` at 301.793).
// Proposal: specs/proposals/police-goal-lists-at-a-pursuits-outcome.md (no scenario states this yet)
#[test]
fn a_cop_takes_the_list_of_its_creation_again_also_after_the_events_end() {
    let (mut p, mut world, c) = cop_fixture(1);
    let placed = fill(&mut p, &mut world, &c, 1, 100, 1);
    let cop = placed[0].participant;
    let racer = world.player_participants().next().unwrap();
    let before = goals_of(&p, &world, 1, cop);
    assert!(
        matches!(before.as_slice(), [Initial::LookForLawbreakersGoal(g)] if g.target == 0 && g.flag),
        "{before:?}"
    );
    let key = p.cop_key(cop).unwrap();
    world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Chase(racer))
        .unwrap();
    world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Restore)
        .unwrap();
    assert_eq!(goals_of(&p, &world, 1, cop), before);

    let (mut p, mut world, cop, route) = instance_cop(1);
    let racer = world.player_participants().next().unwrap();
    // A participant that is no cop of the population has no cop key, so the
    // pursuit's goal steps give it nothing (round 32's assertion, kept).
    assert!(p.cop_key(racer).is_none());
    // The event's game mode is gone: the pool goes, the cop and its route stay.
    let key = p.cop_key(cop).unwrap();
    let search = world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Search(racer))
        .unwrap();
    p.set_instance(None);
    assert!(p.instance.is_none());
    let resumed = world
        .set_ai_police_goals(1, 100, key, PoliceGoals::Restore)
        .unwrap();
    assert_eq!(resumed.deleted, search.goals);
    assert_eq!(goals_of(&p, &world, 1, cop), patrol_pair(&route));
}
