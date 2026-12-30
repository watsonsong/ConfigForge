// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::borrow::Cow;

use crate::{
    data::{DataRow, DataTable, DataValue, ResolvedValue},
    meta::{LinkedFieldMeta, LinkedTableMeta, TableKind},
};

use super::ExportTableView;

pub(crate) fn key_value_for_view<'a>(
    table_view: &'a ExportTableView<'_, '_>,
    visible_row_index: usize,
    field_name: &str,
) -> Cow<'a, str> {
    let raw = || {
        Cow::Borrowed(
            table_view
                .raw_cell(visible_row_index, field_name)
                .unwrap_or_default(),
        )
    };
    table_view
        .resolved_value(visible_row_index, field_name)
        .and_then(|value| value.scalar_export_text())
        .unwrap_or_else(raw)
}

/// A sorted copy of integer values proves uniqueness without per-row strings.
/// Any missing, unsupported or duplicate value goes through the diagnostic
/// path, which preserves first occurrence and original spelling.
pub(super) fn distinct_integer_keys(
    view: &ExportTableView<'_, '_>,
    field: &LinkedFieldMeta<'_>,
) -> bool {
    use crate::data::ScalarValue;

    use crate::meta::PrimitiveFieldType as Ty;

    let name = field.meta.name.as_str();
    if !matches!(
        field.primitive_type(),
        Some(Ty::Int | Ty::Int32 | Ty::Int64 | Ty::UInt | Ty::UInt32 | Ty::UInt64)
    ) {
        return false;
    }
    // Large verified or resolved integer columns have already passed type/range checks.
    // One bit per candidate ID avoids sorting, even for shuffled rows.
    // On sparse/negative values fall back to the full-width sort below.
    if view.visible_rows.len() >= 4096
        && (view.has_verified_scalars() || view.resolved_table().is_some())
    {
        let mut words = vec![0u64; view.visible_rows.len().div_ceil(8)];
        let mut complete = true;
        for i in 0..view.visible_rows.len() {
            let key = if view.has_verified_scalars() {
                view.raw_cell(i, name).and_then(|s| s.parse::<usize>().ok())
            } else {
                match view.resolved_value(i, name).map(|v| &v.value) {
                    Some(DataValue::Scalar(ScalarValue::Int(n))) => usize::try_from(*n).ok(),
                    Some(DataValue::Scalar(ScalarValue::UInt(n))) => usize::try_from(*n).ok(),
                    _ => None,
                }
            };
            let Some(key) = key else {
                complete = false;
                break;
            };
            let Some(word) = words.get_mut(key / 64) else {
                complete = false;
                break;
            };
            let bit = 1u64 << (key % 64);
            if *word & bit != 0 {
                return false;
            }
            *word |= bit;
        }
        if complete {
            return true;
        }
    }
    let mut keys = Vec::with_capacity(view.visible_rows.len());
    for i in 0..view.visible_rows.len() {
        let parsed;
        let scalar = if view.has_verified_scalars() {
            let Some(raw) = view.raw_cell(i, name) else {
                return false;
            };
            let Ok(value) = crate::data::typed_value::parse_scalar_field_value(
                &view.table.name,
                i + 1,
                name,
                field,
                raw,
            ) else {
                return false;
            };
            parsed = value;
            &parsed
        } else if let Some(DataValue::Scalar(value)) =
            view.resolved_value(i, name).map(|v| &v.value)
        {
            value
        } else {
            return false;
        };
        // A column has one integer domain. Signed order is irrelevant to equality.
        keys.push(match scalar {
            ScalarValue::Int(n) => n.cast_unsigned(),
            ScalarValue::UInt(n) => *n,
            _ => return false,
        });
    }
    keys.sort_unstable();
    keys.windows(2).all(|pair| pair[0] != pair[1])
}

/// Equality for unique keys must survive decoding by the generated reader.
/// Keep raw lookup for FK/override identity and diagnostic display.
pub(super) fn unique_key(
    view: &ExportTableView<'_, '_>,
    index: usize,
    row: &DataRow,
    fields: &[LinkedFieldMeta<'_>],
) -> Vec<String> {
    fields
        .iter()
        .map(|field| {
            let name = &field.meta.name;
            if let Some(ResolvedValue {
                value: DataValue::Scalar(scalar),
                ..
            }) = view.resolved_value(index, name)
            {
                return canonical_scalar(scalar);
            }
            let raw = raw_cell_ref(row, name);
            // A different invalid cell may have prevented resolution of the whole table.
            if view.visible_resolved_row(index).is_none()
                && !raw.is_empty()
                && let Ok(scalar) = crate::data::typed_value::parse_scalar_field_value(
                    &view.table.name,
                    index + 1,
                    name,
                    field,
                    raw,
                )
            {
                return canonical_scalar(&scalar);
            }
            raw.to_owned()
        })
        .collect()
}

pub(super) fn canonical_scalar(value: &crate::data::ScalarValue) -> String {
    match value {
        crate::data::ScalarValue::Float(n) if *n == 0.0 => "0".to_owned(),
        _ => value.to_export_string(),
    }
}

pub(super) fn borrowed_cell_key<'a>(
    row: &'a DataRow,
    fields: &[LinkedFieldMeta<'_>],
) -> Vec<&'a str> {
    fields
        .iter()
        .map(|field| raw_cell_ref(row, &field.meta.name))
        .collect()
}

pub(crate) fn raw_cell_key(row: &DataRow, fields: &[LinkedFieldMeta<'_>]) -> Vec<String> {
    fields
        .iter()
        .map(|field| raw_cell_value(row, &field.meta.name))
        .collect()
}

pub(crate) fn raw_cell_value(row: &DataRow, field_name: &str) -> String {
    raw_cell_ref(row, field_name).to_owned()
}

pub(super) fn raw_cell_ref<'a>(row: &'a DataRow, field_name: &str) -> &'a str {
    row.get(field_name).map(String::as_str).unwrap_or_default()
}

pub(crate) fn scalar_export_value(
    resolved_value: Option<&ResolvedValue>,
    raw_cell: Option<&str>,
) -> String {
    resolved_value
        .and_then(|value| value.scalar_export_string())
        .or_else(|| raw_cell.map(str::to_owned))
        .unwrap_or_default()
}

pub(crate) use crate::data::resolved_path_value;

pub(crate) fn raw_record_key(
    table_meta: &LinkedTableMeta<'_>,
    row: Option<&DataRow>,
) -> Option<String> {
    let row = row?;
    let index = table_meta.primary_index()?;
    raw_labeled_key(row, &index.fields)
}

pub(crate) fn raw_record_key_or_row_fallback(
    table_meta: &LinkedTableMeta<'_>,
    table: &DataTable,
    row_index: usize,
    row: &DataRow,
) -> String {
    match table_meta.meta.kind {
        TableKind::Object => "<object>".to_owned(),
        TableKind::Collection => raw_record_key(table_meta, Some(row)).unwrap_or_else(|| {
            table
                .row_source(row_index)
                .map(|source| format!("row={}", source.source_row_number))
                .unwrap_or_else(|| format!("row={}", row_index + 1))
        }),
    }
}

pub(super) fn raw_labeled_key(row: &DataRow, fields: &[LinkedFieldMeta<'_>]) -> Option<String> {
    let parts = fields
        .iter()
        .map(|field| {
            row.get(&field.meta.name)
                .map(|value| format!("{}={value}", field.meta.name))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(parts.join(","))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use crate::{
        data::DataTable,
        meta::MetaModel,
        validation::{ExportTableView, VisibleRow},
    };

    use super::*;

    #[test]
    fn key_policy_keeps_raw_and_scalar_export_distinct() {
        let meta = MetaModel::from_toml_str(
            r#"
                [[tables]]
                name = "items"
                sources = [{ path = "items.csv" }]
                primary_index = "by_id"

                [[tables.fields]]
                name = "id"
                type = "int"
                default = 1

                [[tables.indexes]]
                name = "by_id"
                fields = ["id"]
                unique = true
                primary = true
            "#,
        )
        .expect("meta should load");
        let linked_meta = meta.link().expect("meta should link");
        let table_meta = linked_meta.table("items").expect("items table");
        let table = DataTable::new(
            "items",
            vec![
                BTreeMap::from([("id".to_owned(), "01".to_owned())]),
                BTreeMap::new(),
            ],
        );
        let resolved_table = crate::data::DataResolver::resolve_table(table_meta, &table, None)
            .expect("table should resolve");
        let view = ExportTableView::new(
            table_meta,
            &table,
            BTreeSet::from(["id"]),
            vec![
                VisibleRow {
                    row_index: 0,
                    source_row_number: Some(1),
                },
                VisibleRow {
                    row_index: 1,
                    source_row_number: Some(2),
                },
            ],
            Some(resolved_table),
        );

        assert_eq!(view.raw_cell(0, "id").unwrap_or_default(), "01");
        assert_eq!(key_value_for_view(&view, 0, "id"), "01");
        assert_eq!(view.raw_cell(1, "id").unwrap_or_default(), "");
        assert_eq!(key_value_for_view(&view, 1, "id"), "1");
        assert_eq!(raw_cell_key(&table.rows[0], &table_meta.fields), vec!["01"]);
        assert_eq!(
            raw_record_key(table_meta, table.rows.first()).as_deref(),
            Some("id=01")
        );
    }
}
