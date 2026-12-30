// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    data::{DataRow, DataTable},
    meta::LinkedIndexMeta,
    validation::{
        ExportTableView,
        key_policy::{borrowed_cell_key, raw_cell_ref},
    },
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ForeignKeyTargetViewScope {
    Full,
    Target,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ForeignKeyTargetKeyCacheKey {
    target_table_name: String,
    target_index_name: String,
    view_scope: ForeignKeyTargetViewScope,
}

pub(super) struct ForeignKeyTargetKeyCache<'data> {
    view_scope: ForeignKeyTargetViewScope,
    keys_by_target: HashMap<ForeignKeyTargetKeyCacheKey, ForeignKeyTargetKeySet<'data>>,
    #[cfg(test)]
    build_count: usize,
}

impl<'data> ForeignKeyTargetKeyCache<'data> {
    pub(super) fn new(view_scope: ForeignKeyTargetViewScope) -> Self {
        Self {
            view_scope,
            keys_by_target: HashMap::new(),
            #[cfg(test)]
            build_count: 0,
        }
    }

    pub(super) fn get_or_build(
        &mut self,
        target_table_name: &str,
        target_table: &'data DataTable,
        target_index: &LinkedIndexMeta<'_>,
        target_table_view: Option<&ExportTableView<'_, '_>>,
    ) -> &ForeignKeyTargetKeySet<'data> {
        let cache_key = ForeignKeyTargetKeyCacheKey {
            target_table_name: target_table_name.to_owned(),
            target_index_name: target_index.meta.name.clone(),
            view_scope: self.view_scope,
        };
        if !self.keys_by_target.contains_key(&cache_key) {
            let target_keys =
                ForeignKeyTargetKeySet::build(target_table, target_index, target_table_view);
            self.keys_by_target.insert(cache_key.clone(), target_keys);
            #[cfg(test)]
            {
                self.build_count += 1;
            }
        }
        self.keys_by_target
            .get(&cache_key)
            .expect("target key cache entry should exist")
    }

    #[cfg(test)]
    fn build_count(&self) -> usize {
        self.build_count
    }
}

pub(super) enum ForeignKeyTargetKeySet<'data> {
    Decimal(Vec<u64>),
    Single(HashSet<&'data str>),
    Composite(HashSet<Vec<&'data str>>),
}

// Raw FK identity is textual. Only the unique decimal spelling may use
// a bit number. In particular "+1", "01" and "1" must remain distinct.
fn decimal_slot(text: &str) -> Option<(usize, u64)> {
    if !text.as_bytes().first()?.is_ascii_digit() || (text.starts_with('0') && text.len() > 1) {
        return None;
    }
    let n = text.parse::<usize>().ok()?;
    Some((n / 64, 1u64 << (n % 64)))
}

fn decimal_keys(
    table: &DataTable,
    view: Option<&ExportTableView<'_, '_>>,
    name: &str,
    count: usize,
) -> Option<Vec<u64>> {
    // Bound speculative storage by visible rows, never by the largest ID.
    if count < 4096 {
        return None;
    }
    let mut bits = vec![0; count.div_ceil(8)];
    for i in 0..count {
        let index = view.map_or(i, |v| v.visible_rows[i].row_index);
        let (word, bit) = decimal_slot(raw_cell_ref(table.rows.get(index)?, name))?;
        *bits.get_mut(word)? |= bit;
    }
    Some(bits)
}

impl<'data> ForeignKeyTargetKeySet<'data> {
    fn build(
        target_table: &'data DataTable,
        target_index: &LinkedIndexMeta<'_>,
        target_table_view: Option<&ExportTableView<'_, '_>>,
    ) -> Self {
        // Borrow keys only for this validation pass, from the same filtered rows.
        let count = target_table_view.map_or(target_table.rows.len(), |v| v.visible_rows.len());
        if target_index.fields.len() == 1 {
            let field = &target_index.fields[0];
            if let Some(bits) =
                decimal_keys(target_table, target_table_view, &field.meta.name, count)
            {
                return Self::Decimal(bits);
            }
            let mut keys = HashSet::with_capacity(count);
            for_each_target_row(target_table, target_table_view, |row| {
                keys.insert(raw_cell_ref(row, &field.meta.name));
            });
            return Self::Single(keys);
        }

        let mut keys = HashSet::with_capacity(count);
        for_each_target_row(target_table, target_table_view, |row| {
            keys.insert(borrowed_cell_key(row, &target_index.fields));
        });
        Self::Composite(keys)
    }

    pub(super) fn contains_single(&self, key: &str) -> bool {
        match self {
            Self::Decimal(bits) => decimal_slot(key)
                .is_some_and(|(word, bit)| bits.get(word).is_some_and(|w| w & bit != 0)),
            Self::Single(keys) => keys.contains(key),
            Self::Composite(_) => false,
        }
    }

    pub(super) fn contains_composite(&self, key: &[&str]) -> bool {
        match self {
            Self::Decimal(_) | Self::Single(_) => false,
            Self::Composite(keys) => keys.contains(key),
        }
    }
}

fn for_each_target_row<'data>(
    target_table: &'data DataTable,
    target_table_view: Option<&ExportTableView<'_, '_>>,
    mut visit: impl FnMut(&'data DataRow),
) {
    match target_table_view {
        Some(view) => {
            // Target-specific validation must reject references to rows filtered out for that target.
            for visible_row in &view.visible_rows {
                if let Some(row) = target_table.rows.get(visible_row.row_index) {
                    visit(row);
                }
            }
        }
        None => {
            for row in &target_table.rows {
                visit(row);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use crate::{data::DataTable, meta::MetaModel};

    use super::*;
    use crate::validation::{ExportTableView, VisibleRow};

    fn linked_items_meta() -> MetaModel {
        MetaModel::from_toml_str(
            r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]

                [[tables.fields]]
                name = "id"
                type = "int"

                [[tables.fields]]
                name = "region"
                type = "string"

                [[tables.indexes]]
                name = "by_id"
                fields = ["id"]
                unique = true

                [[tables.indexes]]
                name = "by_id_region"
                fields = ["id", "region"]
                unique = true
            "#,
        )
        .expect("meta should load")
    }

    fn items_table() -> DataTable {
        DataTable::new(
            "items",
            vec![
                BTreeMap::from([
                    ("id".to_owned(), "1".to_owned()),
                    ("region".to_owned(), "cn".to_owned()),
                ]),
                BTreeMap::from([
                    ("id".to_owned(), "2".to_owned()),
                    ("region".to_owned(), "us".to_owned()),
                ]),
            ],
        )
    }

    #[test]
    fn target_key_cache_reuses_single_index_builds_and_keeps_composite_separate() {
        let meta = linked_items_meta();
        let linked_meta = meta.link().expect("meta should link");
        let table_meta = linked_meta.table("items").expect("table should link");
        let by_id = table_meta.index("by_id").expect("single index should link");
        let by_id_region = table_meta
            .index("by_id_region")
            .expect("composite index should link");
        let table = items_table();
        let mut cache = ForeignKeyTargetKeyCache::new(ForeignKeyTargetViewScope::Full);

        {
            let keys = cache.get_or_build("items", &table, by_id, None);
            assert!(keys.contains_single("1"));
            assert!(keys.contains_single("2"));
            assert!(!keys.contains_composite(&["1"]));
        }
        assert_eq!(cache.build_count(), 1);

        {
            let keys = cache.get_or_build("items", &table, by_id, None);
            assert!(keys.contains_single("1"));
        }
        assert_eq!(cache.build_count(), 1);

        {
            let keys = cache.get_or_build("items", &table, by_id_region, None);
            assert!(keys.contains_composite(&["1", "cn"]));
            assert!(keys.contains_composite(&["2", "us"]));
            assert!(!keys.contains_single("1"));
        }
        assert_eq!(cache.build_count(), 2);
    }

    #[test]
    fn decimal_bitmap_uses_visible_rows_and_exact_spelling() {
        let model = linked_items_meta();
        let linked = model.link().unwrap();
        let meta = linked.table("items").unwrap();
        let index = meta.index("by_id").unwrap();
        let mut table = DataTable::new(
            "items",
            (0..4097)
                .map(|n| DataRow::from([("id".into(), n.to_string())]))
                .collect(),
        );
        let visible = (0..4097)
            .filter(|&i| i != 3)
            .map(|i| VisibleRow {
                row_index: i,
                source_row_number: None,
            })
            .collect();
        let view = ExportTableView::new(meta, &table, BTreeSet::from(["id"]), visible, None);
        let keys = ForeignKeyTargetKeySet::build(&table, index, Some(&view));
        assert!(matches!(keys, ForeignKeyTargetKeySet::Decimal(_)));
        for key in ["0", "1", "63", "64", "4096"] {
            assert!(keys.contains_single(key));
        }
        for key in [
            "3",
            "00",
            "01",
            "+1",
            " 1",
            "-1",
            "",
            "32768",
            "18446744073709551616",
        ] {
            assert!(!keys.contains_single(key));
        }
        assert!(!keys.contains_composite(&["1"]));
        for key in ["+1", "01", "-1", "9999999999"] {
            table.rows[4096].insert("id".into(), key.into());
            let keys = ForeignKeyTargetKeySet::build(&table, index, None);
            assert!(matches!(keys, ForeignKeyTargetKeySet::Single(_)));
            assert!(keys.contains_single(key));
        }
    }

    #[test]
    fn target_key_cache_respects_target_view_scope_rows() {
        let meta = linked_items_meta();
        let linked_meta = meta.link().expect("meta should link");
        let table_meta = linked_meta.table("items").expect("table should link");
        let by_id = table_meta.index("by_id").expect("single index should link");
        let table = items_table();
        let visible_fields = BTreeSet::from(["id", "region"]);
        let visible_rows = vec![VisibleRow {
            row_index: 0,
            source_row_number: Some(1),
        }];
        let table_view =
            ExportTableView::new(table_meta, &table, visible_fields, visible_rows, None);
        let mut cache = ForeignKeyTargetKeyCache::new(ForeignKeyTargetViewScope::Target);

        let keys = cache.get_or_build("items", &table, by_id, Some(&table_view));

        assert!(keys.contains_single("1"));
        assert!(!keys.contains_single("2"));
        assert_eq!(cache.build_count(), 1);

        let composite = table_meta
            .index("by_id_region")
            .expect("composite index should link");
        let keys = cache.get_or_build("items", &table, composite, Some(&table_view));
        assert!(keys.contains_composite(&["1", "cn"]));
        assert!(!keys.contains_composite(&["2", "us"]));
        assert_eq!(cache.build_count(), 2);
    }
}
