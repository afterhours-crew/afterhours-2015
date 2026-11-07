// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

#[test]
fn versioned_pending_table_rejects_ambiguous_or_unbounded_state() {
    let row = Pending {
        hash: u32::MAX,
        signal: u64::MAX,
        part: Some(u32::MAX),
        order: u16::MAX,
    };
    let table = store([row]).unwrap();
    assert_eq!(pending(Some(&table)).unwrap(), [row]);
    for (column, value) in [
        ("Version", Value::Int(0)),
        ("Version", Value::Int(1)),
        ("Version", Value::Int(3)),
        ("Order", Value::Int(-1)),
        ("Order", Value::Int(65_536)),
        ("Order", Value::String("0".into())),
        ("Signal", Value::String("01".into())),
        ("Signal", Value::String("0".into())),
        ("Signal", Value::String("18446744073709551616".into())),
        ("Kind", Value::Int(0)),
        ("Kind", Value::Int(2)),
        ("Part", Value::Int(0)),
        ("Extra", Value::Int(1)),
    ] {
        let mut bad = table.clone();
        bad.rows
            .get_mut(&u64::from(row.hash))
            .unwrap()
            .insert(key(column), value);
        assert!(pending(Some(&bad)).is_err(), "{column}");
    }
    for hash in [0, u64::from(u32::MAX) + 1] {
        let mut bad = table.clone();
        let cells = bad.rows.pop_first().unwrap().1;
        bad.rows.insert(hash, cells);
        assert!(pending(Some(&bad)).is_err());
    }
    assert!(store((1..=65).map(|hash| Pending { hash, ..row })).is_err());
}

#[test]
fn version_one_rows_read_with_order_zero_and_are_rewritten_as_version_two() {
    let row = Pending {
        hash: 7,
        signal: 9,
        part: Some(3),
        order: 0,
    };
    let mut legacy = store([row]).unwrap();
    let cells = legacy.rows.get_mut(&7).unwrap();
    cells.insert(key("Version"), Value::Int(1));
    cells.remove(&key("Order"));
    assert_eq!(pending(Some(&legacy)).unwrap(), [row]);
    assert_eq!(
        store(pending(Some(&legacy)).unwrap()).unwrap().rows[&7][&key("Version")],
        Value::Int(2)
    );
    // A version 1 row has no order column.
    legacy
        .rows
        .get_mut(&7)
        .unwrap()
        .insert(key("Order"), Value::Int(0));
    assert!(pending(Some(&legacy)).is_err());
}

/// A part installed on a car does not count against a new offer of its
/// definition (the starter car's stock ExhaustManifold, E1026); a second
/// copy the player holds itself still suppresses the message.
#[test]
fn an_installed_copy_does_not_suppress_a_new_offers_part_message() {
    let policy = Policy::new(
        None,
        [([7; 16], 0x401c_0c8e)].into(),
        [(
            226_242_923,
            Trigger::Part {
                include: false,
                ids: BTreeSet::new(),
            },
        )]
        .into(),
    )
    .unwrap();
    let record = |id: u64, owner: Option<u64>, state: u8| nfs_storage::ItemRecord {
        id: nfs_storage::ItemId::new(id).unwrap(),
        definition: nfs_storage::DefinitionGuid(if id == 1 { [9; 16] } else { [7; 16] }),
        owner: owner.map(|o| nfs_storage::ItemId::new(o).unwrap()),
        state,
        buy_price: 960,
        sell_price: 624,
        default_items: vec![],
        sub_items: vec![],
        derived: vec![],
    };
    let catalog = InventoryCatalog::new([], vec![]).unwrap();
    let offer = record(3, None, items::PURCHASABLE);
    for (held, announced) in [
        (
            vec![
                record(1, None, items::OWNED),
                record(2, Some(1), items::OWNED),
            ],
            true,
        ),
        (vec![record(2, None, items::OWNED)], false),
    ] {
        let snapshot = Snapshot {
            generation: 4,
            updated_at: nfs_storage::Timestamp(0),
            items: held.into_iter().map(|r| (r.id, r)).collect(),
            garage: None,
            tables: BTreeMap::new(),
        };
        let ops = policy
            .operations(
                &snapshot,
                &catalog,
                &Batch {
                    id: 1,
                    expected_generation: 4,
                    ops: vec![Op::Insert(offer.clone())],
                },
            )
            .unwrap();
        let rows = match ops.as_slice() {
            [Op::SetTable(_, table)] => pending(Some(table)).unwrap(),
            [] => vec![],
            other => panic!("{other:?}"),
        };
        let expected = Pending {
            hash: 226_242_923,
            signal: 5,
            part: Some(0x401c_0c8e),
            order: 0,
        };
        assert_eq!(rows, if announced { vec![expected] } else { vec![] });
    }
}

#[test]
fn configuration_and_restored_rows_must_describe_the_same_senders_and_parts() {
    let rule = Trigger::Part {
        include: false,
        ids: BTreeSet::new(),
    };
    let policy = Policy::new(None, [([2; 16], 200)].into(), [(100, rule.clone())].into()).unwrap();
    let row = Pending {
        hash: 100,
        signal: 5,
        part: Some(200),
        order: 0,
    };
    assert_eq!(policy.pending(Some(&store([row]).unwrap())).unwrap(), [row]);
    for bad in [
        Pending { hash: 101, ..row },
        Pending { part: None, ..row },
        Pending {
            part: Some(201),
            ..row
        },
    ] {
        assert!(policy.pending(Some(&store([bad]).unwrap())).is_err());
    }
    assert!(Policy::new(None, BTreeMap::new(), [(100, rule.clone())].into()).is_err());
    assert!(
        Policy::new(
            None,
            [([2; 16], 200), ([3; 16], 200)].into(),
            [(100, rule)].into()
        )
        .is_err()
    );
    assert!(
        Policy::new(
            None,
            BTreeMap::new(),
            [(100, Trigger::Categories { mask: 1 })].into()
        )
        .is_err()
    );
}
