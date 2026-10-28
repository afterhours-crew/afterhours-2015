// This Source Code Form is subject to the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use crate::{records, session::Lock, testing};
use nfs_services::persistent::key;
use nfs_storage::{
    AccountId, Batch, InventoryRepository, Op, SqliteRepository, Timestamp, tables::Table,
};
use serde_json::json;

fn setup() -> (
    std::path::PathBuf,
    std::path::PathBuf,
    SqliteRepository,
    AccountId,
) {
    let data = testing::scratch("story-read");
    let directory = data.join("artifacts").join("account");
    let repo = SqliteRepository::open_owned_directory(&directory).unwrap();
    let account = AccountId::from_owned_config([21; 16]).unwrap();
    repo.open(account).unwrap();
    repo.apply(
        account,
        &Batch {
            id: 1,
            expected_generation: 0,
            ops: vec![
                Op::SetTable(key("ProgressionObjective"), Table::default()),
                Op::SetTable(key("ProgressionStats"), Table::default()),
            ],
        },
        Timestamp(1),
    )
    .unwrap();
    records::write_new_json(
        &data.join("account.json"),
        &records::AccountRecord::post_intro(account.hex()),
    )
    .unwrap();
    let content = data.join("content");
    std::fs::create_dir(&content).unwrap();
    std::fs::write(content.join("progression-content.json"),serde_json::to_vec(&json!({
        "format":"nfs-progression-entities","version":1,"build_sha256":nfs_services::SUPPORTED_BUILD_SHA256,
        "restoration":{"version":1,"build_sha256":nfs_services::SUPPORTED_BUILD_SHA256,"source":{"path":"constructed","sha256":"00".repeat(32)},
        "branches":[{"name":"main","objectives":[{"id":1,"active":{"completed":9007199254740993u64}}],"ints":[]},
        {"name":"intro","objectives":[{"id":9007199254740993u64,"label":"Authored first step","active":{"constant":true}}],"ints":[]}]},
        "settings":{"consumer_beta":false}
    })).unwrap()).unwrap();
    (data, content, repo, account)
}

#[test]
fn report_reads_saved_rules_and_exact_ids_without_writing_and_while_session_runs() {
    let (data, content, repo, account) = setup();
    let before = repo.snapshot(account).unwrap();
    let view = report(&data, None, Some(&content)).unwrap();
    assert_eq!(view.current_checkpoint, "9007199254740993");
    assert_eq!(view.generation, "1");
    assert_eq!(view.checkpoints[0].label, "Authored first step");
    assert!(!view.session_running && !view.can_edit && !view.checkpoints[0].selectable);
    let lock = Lock::acquire(&data).unwrap();
    assert!(report(&data, None, Some(&content)).unwrap().session_running);
    assert_eq!(repo.snapshot(account).unwrap(), before);
    crate::contract::testing::validate("story", &view);
    drop(lock);
    let lease = repo.writer_lease(account).unwrap();
    assert!(report(&data, None, Some(&content)).unwrap().session_running);
    assert_eq!(repo.snapshot(account).unwrap(), before);
    drop(lease);
    drop(repo);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn missing_bad_or_oversized_catalog_never_changes_the_account() {
    let (data, content, repo, account) = setup();
    let before = repo.snapshot(account).unwrap();
    let file = content.join("progression-content.json");
    for bytes in [b"{}".to_vec(), vec![b' '; 512 * 1024 + 1]] {
        std::fs::write(&file, bytes).unwrap();
        assert!(report(&data, None, Some(&content)).is_err());
        assert_eq!(repo.snapshot(account).unwrap(), before);
    }
    std::fs::remove_file(&file).unwrap();
    assert!(report(&data, None, Some(&content)).is_err());
    drop(repo);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn preview_starters_carry_the_decoded_car_pictures_and_their_set() {
    use crate::profile::images::{self, tests as fixtures};
    use nfs_services::story::editing::Starter;
    const CAR: &str = "0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a";
    const UNPICTURED: &str = "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b";
    let preview = Preview {
        version: 1,
        account_id: "01".repeat(16),
        generation: "4".into(),
        source_checkpoint: "7".into(),
        target_checkpoint: "after-intro".into(),
        operation_id: "5".into(),
        plan_id: "a".repeat(64),
        completes: vec![],
        reopens: vec![],
        can_apply: false,
        reasons: vec!["Choose a first car to skip past the car choice.".into()],
        starters: [CAR, UNPICTURED]
            .map(|id| Starter {
                id: id.into(),
                name: None,
            })
            .into(),
        starter: None,
    };
    // Before `car-images` has run there is no set and no picture.
    let none = PreviewReport::new(preview.clone(), &profile::content::Content::default());
    assert_eq!(none.car_images, None);
    assert!(none.starters.iter().all(|s| s.image.is_none()));
    crate::contract::testing::validate("story-preview", &none);

    let (data, game) = fixtures::data_with_content("story-preview-images");
    fixtures::write_installation(&game, &[(CAR, "A_MED", "A_LARGE"), (UNPICTURED, "", "")]);
    let prepared = images::prepare(
        &data,
        fixtures::FINGERPRINT,
        &game,
        nfs_frostbite::Limits::default(),
    )
    .unwrap();
    let content = profile::content::Content {
        car_images: images::load(&data, fixtures::FINGERPRINT).unwrap(),
        ..Default::default()
    };
    let report = PreviewReport::new(preview, &content);
    assert_eq!(report.car_images.as_ref(), Some(&prepared.cached.directory));
    let image = report.starters[0].image.clone().unwrap();
    let medium = image.medium.unwrap();
    assert!(medium.path.starts_with(&prepared.cached.directory) && medium.path.is_file());
    assert!(medium.file.starts_with("car-images/") && medium.file.ends_with(".png"));
    assert!(image.large.is_some());
    assert_eq!(
        report.starters[1].image, None,
        "the set has no picture for it"
    );
    assert_eq!(report.starters[0].id, CAR);
    assert_eq!(report.plan_id, "a".repeat(64));
    crate::contract::testing::validate("story-preview", &report);
    std::fs::remove_dir_all(data).unwrap();
    std::fs::remove_dir_all(game).unwrap();
}
