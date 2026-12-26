// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod algorithms;
mod links;
mod references;
pub(crate) use links::{RowLink, row_links};
pub(crate) use references::{Reference, references};

use super::{
    ExportTableView, ValidationIssueLocation,
    key_policy::{raw_cell_key, unique_key},
};
use crate::{
    data::DataValue,
    meta::{LinkedField, LinkedForeignKeyMeta, LinkedIndexMeta},
};
use std::{cell::OnceCell, collections::HashMap};

pub(super) type EdgePath = Vec<(usize, usize)>;
pub(super) struct Edge {
    pub(super) to: usize,
    pub(super) field: String,
}

pub(super) struct Graph {
    pub(super) labels: Vec<String>,
    pub(super) targets: HashMap<Vec<String>, usize>,
    pub(super) edges: Vec<Vec<Edge>>,
    pub(super) incoming: Vec<Vec<(usize, usize)>>,
    pub(super) complete: bool,
    cycles: OnceCell<Vec<EdgePath>>,
    longest: OnceCell<EdgePath>,
}

// Cache lifetime is one plan execution. FK declaration order canonicalizes selections.
#[derive(Default)]
pub(super) struct GraphCache {
    graphs: HashMap<(String, Vec<String>), CachedGraph>,
}

pub(super) struct CachedGraph {
    pub(super) graph: Graph,
    pub(super) cycle_issues: Option<std::ops::Range<usize>>,
}

impl GraphCache {
    pub(super) fn get(
        &mut self,
        view: &ExportTableView<'_, '_>,
        primary: &LinkedIndexMeta<'_>,
        relations: &[&LinkedForeignKeyMeta<'_>],
    ) -> &mut CachedGraph {
        let key = (
            view.table.name.clone(),
            relations.iter().map(|fk| fk.name.to_owned()).collect(),
        );
        self.graphs.entry(key).or_insert_with(|| CachedGraph {
            graph: Graph::build(view, primary, relations),
            cycle_issues: None,
        })
    }
}

// Emit one occurrence per FK value, including repeated list elements. Return
// false for invalid input: callers must not infer missing paths from partial data.
fn visit_keys(
    view: &ExportTableView<'_, '_>,
    index: usize,
    fk: &LinkedForeignKeyMeta<'_>,
    mut visit: impl FnMut(Vec<String>, String),
) -> bool {
    let Some(row) = view.visible_raw_row(index) else {
        return false;
    };
    let field = &fk.fields[0].meta.name;
    if fk.fields.iter().any(|f| {
        view.field_error(view.visible_rows[index].row_index, &f.meta.name)
            .is_some()
    }) {
        return false;
    }
    if matches!(fk.fields[0].linked_field, LinkedField::List(_)) {
        let Some(value) = view.resolved_value(index, field) else {
            return fk.allow_empty;
        };
        let DataValue::Array(elements) = &value.value else {
            return false;
        };
        for (i, item) in elements.iter().enumerate() {
            let Some(key) = item.scalar_export_string() else {
                return false;
            };
            visit(vec![key], format!("{field}[{i}]"));
        }
        fk.allow_empty || !elements.is_empty()
    } else {
        let key = raw_cell_key(row, &fk.fields);
        if key.iter().any(|v| v.trim().is_empty()) {
            return fk.allow_empty && key.iter().all(|v| v.trim().is_empty());
        }
        visit(key, field.clone());
        true
    }
}

pub(super) fn location(
    view: &ExportTableView<'_, '_>,
    index: usize,
    field: &str,
) -> ValidationIssueLocation {
    let row = &view.visible_rows[index];
    let mut result = ValidationIssueLocation {
        table: Some(view.table.name.clone()),
        field: Some(field.into()),
        row_index: Some(row.row_index),
        source_row_number: row.source_row_number,
        ..Default::default()
    };
    view.table.enrich_location(row.row_index, &mut result);
    result
}

fn unique_targets(
    view: &ExportTableView<'_, '_>,
    index: &LinkedIndexMeta<'_>,
) -> HashMap<Vec<String>, usize> {
    let n = view.visible_rows.len();
    let mut targets = HashMap::with_capacity(n);
    let mut identities = HashMap::new();
    let mut valid = vec![false; n];
    for i in 0..n {
        let Some(row) = view.visible_raw_row(i) else {
            continue;
        };
        let fields = &index.fields;
        let key = raw_cell_key(row, fields);
        if key.iter().any(|s| s.trim().is_empty())
            || fields
                .iter()
                .any(|f| view.resolved_value(i, &f.meta.name).is_none())
        {
            continue;
        }
        // FK lookup uses raw spellings. Exclude all ambiguous typed identities.
        if let Some(previous) = identities.insert(unique_key(view, i, row, fields), i) {
            valid[previous] = false;
            continue;
        }
        valid[i] = true;
        targets.insert(key, i);
    }
    targets.retain(|_, i| valid[*i]);
    targets
}

impl Graph {
    fn build(
        view: &ExportTableView<'_, '_>,
        primary: &LinkedIndexMeta<'_>,
        relations: &[&LinkedForeignKeyMeta<'_>],
    ) -> Self {
        let n = view.visible_rows.len();
        let targets = unique_targets(view, primary);
        let mut labels = vec![String::new(); n];
        for (key, &index) in &targets {
            labels[index] = if key.len() == 1 {
                key[0].clone()
            } else {
                format!("{key:?}")
            };
        }
        let mut complete = targets.len() == n;
        let mut edges: Vec<Vec<Edge>> = (0..n).map(|_| Vec::new()).collect();
        for (index, list) in edges.iter_mut().enumerate() {
            if labels[index].is_empty() {
                continue;
            }
            for fk in relations {
                let parsed = visit_keys(view, index, fk, |key, field| {
                    if let Some(&to) = targets.get(&key) {
                        list.push(Edge { to, field })
                    } else {
                        complete = false
                    }
                });
                complete &= parsed;
            }
        }
        let incoming = algorithms::incoming(&edges);
        Self {
            labels,
            targets,
            edges,
            incoming,
            complete,
            cycles: OnceCell::new(),
            longest: OnceCell::new(),
        }
    }

    pub(super) fn cycles(&self) -> &[EdgePath] {
        self.cycles
            .get_or_init(|| algorithms::cycles(&self.edges, &self.incoming))
    }

    pub(super) fn witness(&self, path: &[(usize, usize)]) -> String {
        let mut keys = path
            .iter()
            .map(|&(u, _)| self.labels[u].as_str())
            .collect::<Vec<_>>();
        if let Some(&(u, i)) = path.last() {
            keys.push(&self.labels[self.edges[u][i].to])
        }
        keys.join(" → ")
    }
}
