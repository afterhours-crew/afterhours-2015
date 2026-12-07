// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::{feature_steps, item_content::ItemContent, story::editing::Options};
use nfs_storage::GarageSlots;
use nfs_world_core::items::{Guid, OWNED};
use std::path::PathBuf;
use std::sync::OnceLock;

const FEATURE: &str = include_str!("../../../../../specs/prologue/starter-car-choice.feature");

struct Starters {
    items: ItemContent,
    progression: Catalog,
    settings: Settings,
    objective: u64,
    models: BTreeMap<&'static str, Guid>,
}

fn installed() -> &'static Starters {
    static DATA: OnceLock<Starters> = OnceLock::new();
    DATA.get_or_init(|| {
        let dir = PathBuf::from(
            std::env::var_os("AFTERHOURS_SPEC_CONTENT").expect("set AFTERHOURS_SPEC_CONTENT"),
        );
        let read = |file: &str| {
            serde_json::from_reader::<_, serde_json::Value>(
                std::fs::File::open(dir.join(file)).unwrap(),
            )
            .unwrap()
        };
        let data = read("progression-content.json");
        let (progression, settings) = crate::progression::checkpoint_rules(&data).unwrap();
        let options = Options::parse(&data, &progression, settings)
            .unwrap()
            .unwrap();
        let vehicles = read("vehicle-profiles.json");
        let mut models = BTreeMap::new();
        for (name, blueprint) in [
            ("Mustang", "Car_Ford_MustangFoxbody_1990"),
            ("Civic", "Car_Honda_CivicTypeR_2000"),
            ("BRZ", "Car_Subaru_BRZPremium_2014"),
        ] {
            let model = vehicles["vehicles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["blueprint"].as_str().unwrap().rsplit('/').next() == Some(blueprint))
                .unwrap();
            let matches: Vec<_> = options
                .starters
                .iter()
                .filter(|s| {
                    model["definitions"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d.as_str() == Some(s))
                })
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "{name} must identify exactly one offered starter"
            );
            models.insert(
                name,
                u128::from_str_radix(matches[0], 16).unwrap().to_be_bytes(),
            );
        }
        Starters {
            items: ItemContent::load(&dir.join("item-content.json")).unwrap(),
            progression,
            settings,
            objective: options.selection.parse().unwrap(),
            models,
        }
    })
}

// Spec: STY-EDIT-001
#[test]
#[ignore = "uses the prepared installed starter catalogue"]
fn executes_sty_edit_001() {
    let data = installed();
    let policy = Policy {
        catalog: &data.progression,
        settings: data.settings,
    };
    let path = std::env::temp_dir().join(format!("afterhours-skip-spec-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let who = account(65);
    let mut chosen = None;
    feature_steps::run(
        include_str!("../../../../../specs/story/save-tools.feature"),
        "STY-EDIT-001",
        || (),
        |_, kind, step| {
            match (kind, step) {
                ("Given", "the player selects a starter car in the Skip Prologue action") => {
                    chosen = Some(data.models["BRZ"]);
                    let repo = SqliteRepository::open_owned_directory(&path).unwrap();
                    let initial = init(&repo, who);
                    repo.apply(
                        who,
                        &Batch {
                            id: 2,
                            expected_generation: initial.generation,
                            ops: vec![Op::SetGarage(GarageSlots::default())],
                        },
                        Timestamp(2),
                    )
                    .unwrap();
                }
                ("When", "the server applies the skip and reloads the account") => {
                    let repo = SqliteRepository::open_existing_directory(&path).unwrap();
                    let save = repo.snapshot(who).unwrap();
                    let edit = policy
                        .jump_with_vehicle(
                            &save,
                            save.generation,
                            policy.next_operation(&save).unwrap(),
                            Checkpoint::AfterIntro,
                            Some((
                                data.items.inventory().unwrap(),
                                data.objective,
                                chosen.unwrap(),
                            )),
                        )
                        .unwrap();
                    apply(&repo, who, edit);
                }
                (
                    "Then",
                    "the career starts after the prologue with the chosen starter in the active garage slot",
                ) => {
                    let repo = SqliteRepository::open_existing_directory(&path).unwrap();
                    let save = repo.snapshot(who).unwrap();
                    assert!(policy.objective(&save, data.objective).unwrap().completed);
                    assert_eq!(
                        save.tables[&key("ProgressionStats")].rows[&0][&key("IntroCompleted")],
                        Value::Int(1)
                    );
                    let active = &save.items[&save.garage.unwrap().0[0].unwrap()];
                    assert_eq!(
                        (active.definition.0, active.state),
                        (chosen.unwrap(), OWNED)
                    );
                }
                _ => return false,
            }
            true
        },
    );
    std::fs::remove_dir_all(path).unwrap();
}

fn run(id: &str) {
    let data = installed();
    let policy = Policy {
        catalog: &data.progression,
        settings: data.settings,
    };
    let catalog = data.items.inventory().unwrap();
    let who = account(43);
    feature_steps::run(
        FEATURE,
        id,
        || (MemoryRepository::default(), None),
        |(repo, choice), kind, step| {
            match (kind, step) {
                ("Given", "the career is ready for starter selection") => {
                    let initial = init(repo, who);
                    repo.apply(
                        who,
                        &Batch {
                            id: 2,
                            expected_generation: initial.generation,
                            ops: vec![Op::SetGarage(GarageSlots::default())],
                        },
                        Timestamp(2),
                    )
                    .unwrap();
                    let save = repo.snapshot(who).unwrap();
                    let ready = policy
                        .jump(
                            &save,
                            save.generation,
                            policy.next_operation(&save).unwrap(),
                            Checkpoint::Objective(data.objective),
                        )
                        .unwrap();
                    let save = apply(repo, who, ready);
                    assert!(policy.objective(&save, data.objective).unwrap().active);
                    assert!(save.items.is_empty());
                }
                ("When", action) => {
                    let name = match action {
                        "the player confirms a starter choice" => "Civic",
                        _ => match action
                            .strip_prefix("the player selects the ")
                            .and_then(|v| v.strip_suffix(" as their starter car"))
                        {
                            Some(name) => name,
                            None => return false,
                        },
                    };
                    let definition = data.models[name];
                    let grant = policy
                        .claim_selection(
                            repo,
                            who,
                            data.objective,
                            definition,
                            catalog,
                            Timestamp(3),
                        )
                        .unwrap();
                    let selection = policy
                        .select_reward(&grant.snapshot, data.objective, grant.receipt)
                        .unwrap();
                    apply(repo, who, selection);
                    *choice = Some(definition);
                }
                ("Then", "the chosen car is owned and occupies the active garage slot") => {
                    let save = repo.snapshot(who).unwrap();
                    let car = &save.items[&save.garage.unwrap().0[0].unwrap()];
                    assert_eq!(
                        (car.definition.0, car.state, car.owner),
                        (choice.unwrap(), OWNED, None)
                    );
                }
                ("Then", "the driver receives none of the other starter cars") => {
                    let save = repo.snapshot(who).unwrap();
                    let owned: Vec<_> = save
                        .items
                        .values()
                        .filter(|i| data.models.values().any(|m| m == &i.definition.0))
                        .collect();
                    assert_eq!(owned.len(), 1);
                    assert_eq!(owned[0].definition.0, choice.unwrap());
                }
                ("Then", outcome) => {
                    let Some(name) = outcome
                        .strip_prefix("the parts fitted to the saved ")
                        .and_then(|s| {
                            s.strip_suffix(" match the starter equipment defined for that model")
                        })
                    else {
                        return false;
                    };
                    let selected = data.models[name];
                    let save = repo.snapshot(who).unwrap();
                    let car = &save.items[&save.garage.unwrap().0[0].unwrap()];
                    assert_eq!(car.definition.0, selected);
                    let actual: Vec<_> = car
                        .sub_items
                        .iter()
                        .map(|id| {
                            let part = &save.items[id];
                            assert_eq!((part.owner, part.state), (Some(car.id), OWNED));
                            part.definition.0
                        })
                        .collect();
                    let expected = &catalog.definition(&selected).unwrap().sub_items;
                    assert!(!expected.is_empty());
                    assert_eq!(&actual, expected);
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: PRO-CAR-001
// Spec: PRO-CAR-001
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_pro_car_001() {
    run("PRO-CAR-001");
}

// Executes: PRO-CAR-003
// Spec: PRO-CAR-003
#[test]
#[ignore = "requires AFTERHOURS_SPEC_CONTENT"]
fn executes_pro_car_003() {
    run("PRO-CAR-003");
}
