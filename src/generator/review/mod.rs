// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod compare;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

use crate::{
    ConfigForgeError, DiagnosticLocation, Result,
    data_artifact::{ExportedTablePayload, build_exported_table_payload},
    diagnostic::code::CF_VALIDATION_REFERENCE_QUERY,
    meta::{LinkedMetaModel, TargetTags},
    validation::{ExportTableView, ExportValidationView, row_links, validation_diagnostic_error},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    schema_version: u32,
    target: String,
    tags: Vec<String>,
    tables: BTreeMap<String, Table>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    primary_key: Vec<String>,
    rows: Vec<Row>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    key: Vec<String>,
    values: BTreeMap<String, Value>,
    source: Source,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fields: BTreeMap<String, Source>,
    references: Vec<Link>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    path: String,
    sheet: Option<String>,
    row: Option<usize>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    table: String,
    key: Vec<String>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    field: String,
    relation: String,
    index: String,
    target: Id,
}

fn invalid(message: impl Into<String>) -> ConfigForgeError {
    validation_diagnostic_error(
        CF_VALIDATION_REFERENCE_QUERY,
        "validation.snapshot",
        message,
        DiagnosticLocation::default(),
        "review snapshot",
        "compatible target with unique visible keys",
        "Validate the project and regenerate both snapshots.",
    )
}

fn source(view: &ExportTableView<'_, '_>, i: usize, field: Option<&str>, root: &Path) -> Source {
    let mut loc = DiagnosticLocation {
        field: field.map(str::to_owned),
        source_row_number: view.visible_rows[i].source_row_number,
        ..Default::default()
    };
    view.table
        .enrich_location(view.visible_rows[i].row_index, &mut loc);
    let path = loc.source_path.unwrap_or_default();
    Source {
        path: path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/"),
        sheet: loc.source_sheet,
        row: loc.source_row_number,
    }
}

fn key_for(fields: &[String], values: &BTreeMap<String, Value>) -> Result<Vec<String>> {
    fields
        .iter()
        .map(|f| match values.get(f) {
            Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.clone()),
            _ => Err(invalid(format!("missing or invalid primary key field {f}"))),
        })
        .collect()
}

pub(crate) fn snapshot<'a>(
    root: &Path,
    name: &str,
    model: &'a LinkedMetaModel<'a>,
    view: &ExportValidationView<'a, '_>,
    tags: &TargetTags,
) -> Result<Snapshot> {
    let mut tables = BTreeMap::new();
    for table in &view.tables {
        table.check_resolution(Some(tags))?;
        let mut rows = Vec::new();
        let mut primary_key = Vec::new();
        match build_exported_table_payload(table)? {
            ExportedTablePayload::Collection(payload) => {
                let primary = table
                    .meta
                    .primary_index()
                    .filter(|index| {
                        index.meta.is_exported_for(tags)
                            && index
                                .fields
                                .iter()
                                .all(|f| table.is_field_visible(&f.meta.name))
                    })
                    .ok_or_else(|| {
                        invalid(format!(
                            "{} requires a visible primary index",
                            table.table.name
                        ))
                    })?;
                primary_key = primary.fields.iter().map(|f| f.meta.name.clone()).collect();
                for (i, row) in payload.rows().iter().enumerate() {
                    let values = row
                        .iter()
                        .map(|(k, v)| Ok((k.clone(), serde_json::to_value(v)?)))
                        .collect::<Result<_>>()?;
                    rows.push(Row {
                        key: key_for(&primary_key, &values)?,
                        values,
                        source: source(table, i, None, root),
                        fields: BTreeMap::new(),
                        references: vec![],
                    });
                }
            }
            ExportedTablePayload::Object(payload) => {
                let fields = payload
                    .keys()
                    .map(|f| (f.clone(), source(table, 0, Some(f), root)))
                    .collect();
                let values = payload
                    .into_iter()
                    .map(|(k, v)| Ok((k, serde_json::to_value(v)?)))
                    .collect::<Result<_>>()?;
                rows.push(Row {
                    key: vec![],
                    values,
                    source: source(table, 0, None, root),
                    fields,
                    references: vec![],
                });
            }
        }
        tables.insert(table.table.name.clone(), Table { primary_key, rows });
    }
    // Resolve secondary and composite indexes to primary identities before serializing.
    for table in &view.tables {
        for (i, links) in row_links(model, view, table, tags)?.into_iter().enumerate() {
            let mut references: Vec<_> = links
                .into_iter()
                .map(|link| {
                    let key = tables[&link.table].rows[link.target_row].key.clone();
                    Link {
                        field: link.field,
                        relation: link.relation,
                        index: link.index,
                        target: Id {
                            table: link.table,
                            key,
                        },
                    }
                })
                .collect();
            references.sort();
            tables
                .get_mut(&table.table.name)
                .expect("visible table")
                .rows[i]
                .references = references;
        }
    }
    let result = Snapshot {
        schema_version: 1,
        target: name.into(),
        tags: tags.iter().map(str::to_owned).collect(),
        tables,
    };
    result.graph()?;
    Ok(result)
}
