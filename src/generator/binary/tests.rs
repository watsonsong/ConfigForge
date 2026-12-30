// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use crate::{
    data::DataTable,
    data_artifact::RuntimeTableFormat,
    meta::{MetaModel, TargetTags},
    runtime_contract::binary_schema_revision,
};

use super::{
    BinaryDataExporter,
    wire::{FORMAT_VERSION, HEADER_SIZE, MAGIC, PresenceSlot, write_optional_bitmap},
};

#[test]
fn optional_bitmap_skips_required_slots_and_packs_optional_presence() {
    let mut bytes = Vec::new();

    write_optional_bitmap(
        &mut bytes,
        [
            PresenceSlot {
                optional: false,
                present: true,
            },
            PresenceSlot {
                optional: true,
                present: true,
            },
            PresenceSlot {
                optional: true,
                present: false,
            },
            PresenceSlot {
                optional: true,
                present: true,
            },
        ],
    )
    .expect("bitmap should write");

    assert_eq!(bytes, vec![0b0000_0101]);
}

#[test]
fn optional_bitmap_extends_to_multiple_bytes() {
    let mut bytes = Vec::new();
    let slots = (0..10).map(|index| PresenceSlot {
        optional: true,
        present: index == 0 || index == 8 || index == 9,
    });

    write_optional_bitmap(&mut bytes, slots).expect("bitmap should write");

    assert_eq!(bytes, vec![0b0000_0001, 0b0000_0011]);
}

#[test]
fn writes_header_and_collection_rows() {
    let meta = MetaModel::from_toml_str(
        r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"
                required = true

                [[tables.fields]]
                name = "name"
                type = "string"
                required = false
            "#,
    )
    .unwrap();
    let linked = meta.link().unwrap();
    let table_meta = linked.table("items").unwrap();
    let table = DataTable::new(
        "items",
        vec![BTreeMap::from([
            ("id".to_owned(), "7".to_owned()),
            ("name".to_owned(), "Potion".to_owned()),
        ])],
    );

    let bytes = BinaryDataExporter
        .test_bytes(
            &crate::data::ExportTableView::for_target(table_meta, &table, &TargetTags::default()),
            &TargetTags::default(),
        )
        .unwrap();

    assert_eq!(&bytes[0..4], MAGIC);
    assert_eq!(
        u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
        FORMAT_VERSION
    );
    assert_eq!(
        u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
        HEADER_SIZE
    );
    assert_eq!(
        u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
        binary_schema_revision(table_meta, &TargetTags::default())
    );
    assert_eq!(bytes[16], 1); // row_count
    assert_eq!(bytes[17], 0b0000_0001); // id required, name optional present
    assert_eq!(bytes[18], 14); // zigzag(7)
    assert_eq!(bytes[19], 6);
    assert_eq!(&bytes[20..26], b"Potion");
}

#[test]
fn optional_bitmap_flushes_full_blocks_and_resets_padding() {
    for count in [0_usize, 1, 255, 256, 257, 512, 521] {
        let mut expected = vec![0_u8; count.div_ceil(8)];
        let mut slots = Vec::new();
        for index in 0..count {
            slots.push(PresenceSlot {
                optional: false,
                present: true,
            });
            let present = index % 3 == 0;
            if present {
                expected[index / 8] |= 1 << (index % 8);
            }
            slots.push(PresenceSlot {
                optional: true,
                present,
            });
        }
        let mut bytes = Vec::new();
        write_optional_bitmap(&mut bytes, slots).unwrap();
        assert_eq!(bytes, expected);
    }
}

#[test]
fn verified_scalars_match_full_binary_for_sparse_rows_and_numeric_boundaries() {
    use crate::validation::{
        TargetValidation, validate_batched_export, validate_target_for_export,
    };
    let model = MetaModel::from_toml_str(
        r#"
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        fields = [
            { name = "z", type = "int", required = true },
            { name = "flag", type = "bool" },
            { name = "label", type = "string" },
            { name = "amount", type = "uint64" },
            { name = "delta", type = "int64" },
            { name = "price", type = "float" }
        ]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let rows = (0..4101)
        .map(|i| {
            let mut row = crate::DataRow::from([
                ("z".into(), "-9007199254740991".into()),
                ("price".into(), "-0.0".into()),
                ("amount".into(), u64::MAX.to_string()),
                ("delta".into(), i64::MIN.to_string()),
            ]);
            if i % 2 == 0 {
                row.insert("flag".into(), "1".into());
            }
            if i % 3 == 0 {
                row.insert("label".into(), format!("物品{i}"));
            }
            row
        })
        .collect::<Vec<_>>();
    let data = crate::DataSet::new(vec![DataTable::new("items", rows)]);
    let tags = TargetTags::empty();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let assets = Default::default();
    let TargetValidation::Valid(full) =
        validate_target_for_export(&linked, &assets, &tags, &data, &pool).unwrap()
    else {
        panic!("invalid reference")
    };
    let TargetValidation::Valid(batched) =
        validate_batched_export(&linked, &assets, &tags, &data, &pool).unwrap()
    else {
        panic!("invalid batches")
    };
    let reference = full.view().table("items").unwrap();
    let candidate = batched.view().table("items").unwrap();
    assert!(candidate.has_verified_scalars());
    assert_eq!(
        BinaryDataExporter.test_bytes(reference, &tags).unwrap(),
        BinaryDataExporter.test_bytes(candidate, &tags).unwrap()
    );
}

#[test]
fn structs_and_list_elements_use_declaration_order_and_independent_bitmaps() {
    let model = MetaModel::from_toml_str(
        r#"
        [[structs]]
        name = "Entry"
        fields = [
            { name = "z", type = "int" },
            { name = "hidden", type = "int", export = false },
            { name = "a", type = "int", required = true },
            { name = "b", type = "bool" }
        ]
        [[tables]]
        name = "items"
        sources = [{ path = "items.csv" }]
        fields = [
            { name = "entry", type = "Entry" },
            { name = "entries", type = "Entry[]" }
        ]
    "#,
    )
    .unwrap();
    let linked = model.link().unwrap();
    let tags = TargetTags::empty();
    let table = DataTable::new(
        "items",
        vec![crate::DataRow::from([
            ("entry".into(), r#"{"a":2,"z":-1,"hidden":7}"#.into()),
            (
                "entries".into(),
                r#"[{"b":true,"a":3},{"a":4},{"z":5,"a":-2,"b":false}]"#.into(),
            ),
        ])],
    );
    let view = crate::data::ExportTableView::for_target(&linked.tables[0], &table, &tags);
    let bytes = BinaryDataExporter.test_bytes(&view, &tags).unwrap();
    assert_eq!(
        &bytes[usize::from(HEADER_SIZE)..],
        &[
            1, 3, // one row, both fields present
            1, 1, 4, // z, a
            3, // list length
            2, 6, 1, // a, b
            0, 8, // a
            3, 10, 3, 0, // z, a, b
        ]
    );
}

#[test]
fn wide_layout_uses_schema_order_and_falls_back_for_a_sparse_middle_row() {
    use crate::validation::{
        TargetValidation, validate_batched_export, validate_target_for_export,
    };
    use std::fmt::Write;
    let mut schema = String::from(
        r#"
        [[tables]]
        name = "items"
        sources = [{path = "items.csv"}]
    "#,
    );
    let mut row = crate::DataRow::new();
    for i in (0..20).rev() {
        writeln!(schema, "[[tables.fields]]\nname = \"c{i}\"\ntype = \"int\"").unwrap();
        row.insert(format!("c{i}"), i.to_string());
    }
    let model = MetaModel::from_toml_str(&schema).unwrap();
    let linked = model.link().unwrap();
    let mut rows = vec![row; 4100];
    rows[2048].remove("c10");
    let data = crate::DataSet::new(vec![DataTable::new("items", rows)]);
    let tags = TargetTags::empty();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let assets = Default::default();
    let TargetValidation::Valid(full) =
        validate_target_for_export(&linked, &assets, &tags, &data, &pool).unwrap()
    else {
        panic!("invalid full view")
    };
    let TargetValidation::Valid(batch) =
        validate_batched_export(&linked, &assets, &tags, &data, &pool).unwrap()
    else {
        panic!("invalid batch view")
    };
    assert!(batch.view().tables[0].has_verified_scalars());
    let expected = [255, 255, 15]
        .into_iter()
        .chain((0..20).rev().map(|i| i * 2))
        .collect::<Vec<u8>>();
    let sparse = [255, 253, 15]
        .into_iter()
        .chain((0..20).rev().filter(|&i| i != 10).map(|i| i * 2))
        .collect::<Vec<u8>>();
    for view in [&full.view().tables[0], &batch.view().tables[0]] {
        let bytes = BinaryDataExporter.test_bytes(view, &tags).unwrap();
        let mut payload = &bytes[usize::from(HEADER_SIZE)..];
        assert_eq!(&payload[..2], &[0x84, 0x20]);
        payload = &payload[2..];
        for i in 0..4100 {
            let record = if i == 2048 { &sparse } else { &expected };
            assert_eq!(&payload[..record.len()], record);
            payload = &payload[record.len()..];
        }
        assert!(payload.is_empty());
    }
}
