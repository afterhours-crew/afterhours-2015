// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::pursuit::{Pursuit, free_roam_range};
use nfs_content::pursuit::{Action as Offence, Activation};

const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/outlaw-roadblock-objective.feature"
));
const OBJECTIVE: u64 = 2_566_646_229_725_851_176;

fn encounter(smashes: usize, escape: bool) -> PursuitResult {
    let rules = crate::pursuit::tests::rules();
    let range = free_roam_range(&rules, 1).unwrap();
    let (mut pursuit, _) =
        Pursuit::create(rules, 0., range, &[(Offence::Speeding, 50)], None).unwrap();
    pursuit.activate(7., Activation::IgnoredSurrender).unwrap();
    // Deploying a roadblock or hitting a police car must not add another smash.
    pursuit.fine(8., Offence::RoadblockDeploy, 0).unwrap();
    pursuit.fine(9., Offence::CopSmash, 0).unwrap();
    for i in 0..smashes {
        pursuit
            .fine(10. + i as f64, Offence::RoadblockSmash, 0)
            .unwrap();
    }
    if escape {
        pursuit.lost_sight(20.).unwrap();
        pursuit.advance(80.).unwrap();
    } else {
        pursuit.busted(20., 1_000).unwrap();
    }
    let result = pursuit.result().unwrap();
    assert_eq!(result.roadblocks, smashes as u32);
    result
}

fn check(id: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = std::env::temp_dir().join(format!(
        "afterhours-{id}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut f = runtime.block_on(offer_with(OBJECTIVE, Some(chapter(OBJECTIVE)), Some(&dir)));
    let saved = |f: &Offer| {
        let repo = nfs_storage::SqliteRepository::open_existing_directory(&dir).unwrap();
        f.progression
            .catalog
            .story_policy(f.progression.settings)
            .objective(&repo.snapshot(f.account).unwrap(), OBJECTIVE)
            .unwrap()
    };
    crate::feature_steps::run(
        FEATURE,
        id,
        || None,
        |count, keyword, text| {
            match (keyword, text) {
                (
                    "Given",
                    "the driver has read the invitation for the active Outlaw 02 roadblock objective",
                ) => {
                    assert_eq!(
                        f.listener.players.player_participants().collect::<Vec<_>>(),
                        [f.participant]
                    );
                    assert!(saved(&f).active);
                    let hash = hash(&f, "outlaw_02_obj01_msg_invite_01");
                    let manager = Manager::Normal;
                    runtime.block_on(deliver(&mut f, Action::Message { hash, manager }));
                    // The same successful chase while the invitation is unread earns no completion.
                    runtime.block_on(report(&mut f, encounter(2, true)));
                    let before = saved(&f);
                    assert!(before.active && !before.completed);
                    runtime.block_on(deliver(
                        &mut f,
                        Action::MessageRead {
                            hash,
                            manager,
                            read: true,
                        },
                    ));
                    let messages = nfs_services::messages::rows(
                        &f.repository.snapshot(f.account).unwrap().tables,
                        manager.table(),
                    )
                    .unwrap();
                    assert!(
                        messages
                            .iter()
                            .any(|message| message.hash == hash && message.read)
                    );
                }
                ("Given", "the driver smashes one roadblock in one pursuit") => *count = Some(1),
                ("Given", "the driver smashes two roadblocks in one pursuit") => *count = Some(2),
                ("Given", "the driver smashes three roadblocks in one pursuit") => *count = Some(3),
                ("When", "the driver escapes the police" | "police arrest the driver") => {
                    let result = encounter(
                        count.take().unwrap(),
                        text == "the driver escapes the police",
                    );
                    runtime.block_on(report(&mut f, result));
                }
                ("Then", "the driver’s saved career shows the roadblock objective completed") => {
                    let after = saved(&f);
                    assert!(after.completed && after.played && !after.active);
                }
                (
                    "Then",
                    "the driver’s saved career shows the roadblock objective still active and incomplete",
                ) => {
                    let after = saved(&f);
                    assert!(after.active && !after.completed && !after.played);
                }
                _ => return false,
            }
            true
        },
    );
    drop(f);
    std::fs::remove_dir_all(dir).unwrap();
}

// Spec: PUR-OBJ-RBL-001
#[test]
#[ignore = "requires the installed Outlaw 02 chapter and invitation"]
fn executes_pur_obj_rbl_001() {
    check("PUR-OBJ-RBL-001");
}

// Spec: PUR-OBJ-RBL-002
#[test]
#[ignore = "requires the installed Outlaw 02 chapter and invitation"]
fn executes_pur_obj_rbl_002() {
    check("PUR-OBJ-RBL-002");
}

// Spec: PUR-OBJ-RBL-003
#[test]
#[ignore = "requires the installed Outlaw 02 chapter and invitation"]
fn executes_pur_obj_rbl_003() {
    check("PUR-OBJ-RBL-003");
}

// Spec: PUR-OBJ-RBL-004
#[test]
#[ignore = "requires the installed Outlaw 02 chapter and invitation"]
fn executes_pur_obj_rbl_004() {
    check("PUR-OBJ-RBL-004");
}
