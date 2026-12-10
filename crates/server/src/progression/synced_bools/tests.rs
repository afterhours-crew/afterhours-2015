// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nfs_content::messages::{Catalog, Managers, Message};
use serde_json::json;

/// The constructed invitations of the gates below, on the normal manager.
pub(crate) const INVITE: u32 = 71;
pub(crate) const OTHER: u32 = 72;
/// The constructed main objective the gates watch (active once intro
/// objective 20 completed).
pub(crate) const OBJECTIVE: u64 = 30;
/// Field 3: And(read INVITE, OBJECTIVE active), the `gameplay/syncedand`
/// shape with one sender; field 5: And(Or(read INVITE, read OTHER),
/// OBJECTIVE active), the shape with several senders; field 6: a Bool role
/// whose input is not committed state (no condition).
pub(crate) const GATE: usize = 3;
pub(crate) const EITHER: usize = 5;
pub(crate) const UNMODELLED: usize = 6;

pub(crate) fn node(field: usize) -> nfs_content::progression::entities::Identity {
    nfs_content::progression::entities::Identity {
        asset: "constructed/gate".into(),
        index: 1,
        instances: vec![("constructed/main".into(), field)],
    }
}

/// The combined progression content with three Bool roles on the main
/// ghost: two modelled gates and one unmodelled role.
pub(crate) fn gated() -> serde_json::Value {
    let read = |hash: u32| json!({"Fact":{"MessageRead":{"hash":hash,"manager":3}}});
    let active = json!({"Fact":{"Active":OBJECTIVE}});
    let mut v = crate::progression::tests::combined();
    let serializers = v["entities"]["content"]["profiles"][0]["serializers"]
        .as_array_mut()
        .unwrap();
    serializers.extend([json!("bool_property"), json!("bool_property")]);
    let roles = v["entities"]["branches"][0]["roles"]
        .as_array_mut()
        .unwrap();
    // The channel on the constructed session's startup scene (909).
    roles[1]["scene_content_key"] = json!(909);
    roles[GATE] = json!({"kind":"bool","node":node(GATE),
        "condition":{"ops":[read(INVITE), active.clone(), {"All":[0,1]}]}});
    roles.push(json!({"kind":"bool","node":node(EITHER),
        "condition":{"ops":[read(INVITE), read(OTHER), {"Any":[0,1]}, active, {"All":[2,3]}]}}));
    roles.push(json!({"kind":"bool","node":node(UNMODELLED)}));
    v
}

/// The two invitations, persisted, on managers 3 (normal) and 4.
pub(crate) fn messages() -> crate::messages::Content {
    crate::messages::Content {
        catalog: Catalog::new(
            3,
            [(INVITE, 10), (OTHER, 11)]
                .into_iter()
                .map(|(hash, flat)| {
                    (
                        (format!("constructed/{hash}"), 0),
                        Message {
                            name: format!("constructed/{hash}"),
                            hash,
                            flat,
                            persisted: true,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
        managers: Managers {
            scene_key: 909,
            normal: 3,
            underground: 4,
        },
        licensed: vec![],
        active: vec![],
        power: vec![],
        result: vec![],
        unlocks: None,
        unrestored: Default::default(),
        chapters: Default::default(),
        reminders: vec![],
        out_driving: vec![],
        result_latches: vec![],
        won_feedback: vec![],
        result_forks: vec![],
    }
}

/// The persistent tables with readable message rows.
pub(crate) fn tables() -> crate::persistent::Catalog {
    let mut definition = crate::progression::tests::table_definition();
    for table in definition["tables"].as_array_mut().unwrap() {
        if table["name"] == "StaticMessage" || table["name"] == "UgStaticMessages" {
            let column = if table["name"] == "StaticMessage" {
                "Asset"
            } else {
                "MessageHash"
            };
            table["columns"] = json!([
                {"name":column,"key":crate::persistent::key(column),"value_type":"int","default":"0"},
                {"name":"Read","key":crate::persistent::key("Read"),"value_type":"int","default":"0"}
            ]);
        }
    }
    crate::persistent::Catalog::from_json(&definition).unwrap()
}

#[test]
fn modelled_fields_need_their_message_state_and_unmodelled_ones_have_no_value() {
    let (_, _, snapshot) = crate::progression::tests::local();
    let loaded = tables().view(&snapshot).unwrap();
    let content = Content::from_json(&gated()).unwrap();
    // No message content: a read flag cannot be answered, so both gates are
    // unavailable (false), never silently unread.
    let without = content.synced_bools(&loaded).unwrap();
    assert_eq!(
        without.values,
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
    assert_eq!(without.unavailable, [GATE, EITHER]);
    // With the managers: nothing read, the objective inactive: false.
    let with = content.with_messages(messages());
    let values = with.synced_bools(&loaded).unwrap();
    assert_eq!(
        values.values,
        BTreeMap::from([(GATE, false), (EITHER, false)])
    );
    assert!(values.unavailable.is_empty());
    // A message the catalog does not know is unavailable, not unread.
    let mut unknown = messages();
    unknown.catalog = Catalog::new(3, vec![]).unwrap();
    let values = Content::from_json(&gated())
        .unwrap()
        .with_messages(unknown)
        .synced_bools(&loaded)
        .unwrap();
    assert_eq!(values.unavailable, [GATE, EITHER]);
    // A construction without modelled Bools evaluates nothing.
    let plain = Content::from_json(&crate::progression::tests::combined()).unwrap();
    assert_eq!(plain.synced_bools(&loaded).unwrap(), SyncedBools::default());
}

#[test]
fn a_condition_reading_an_unknown_objective_is_refused_with_the_content() {
    let mut v = gated();
    v["entities"]["branches"][0]["roles"][GATE]["condition"]["ops"][1] =
        json!({"Fact":{"Active":999}});
    assert!(Content::from_json(&v).is_err());
}
