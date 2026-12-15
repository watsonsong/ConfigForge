// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::{HashMap, HashSet};

use super::common::{
    linked_table, optional_string_array, validate_allowed_params, validator_config_error,
};
use crate::{
    Result,
    data::DataValue,
    meta::{
        LinkedField, LinkedForeignKeyMeta, LinkedIndexMeta, LinkedMetaModel, ValidationSeverity,
        ValidatorMeta,
    },
    validation::{
        ExportTableView, ValidationContext, ValidationIssue,
        diagnostic::ValidationIssueLocation,
        key_policy::{raw_cell_key, unique_key},
        registry::{CompiledValidator, ValidatorFactory, ValidatorLocation, ValidatorScope},
    },
};

pub(crate) struct NoCycleFactory;

struct NoCycle<'a> {
    table: &'a str,
    config: &'a ValidatorMeta,
    primary: &'a LinkedIndexMeta<'a>,
    relations: Vec<&'a LinkedForeignKeyMeta<'a>>,
}

impl ValidatorFactory for NoCycleFactory {
    fn kind(&self) -> &'static str {
        "no_cycle"
    }
    fn scope(&self) -> ValidatorScope {
        ValidatorScope::Table
    }
    fn compile<'a>(
        &self,
        meta: &'a ValidatorMeta,
        location: ValidatorLocation<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Box<dyn CompiledValidator<'a> + 'a>> {
        let kind = self.kind();
        let invalid = |value: &str| {
            validator_config_error(
                kind,
                format!(
                    "no_cycle requires distinct self-referencing foreign keys targeting the primary index, got `{value}`"
                ),
                value,
                "non-empty relations array",
                "List the names of self-referencing foreign keys in relations.",
            )
        };
        let ValidatorLocation::Table { table_name } = location else {
            return Err(invalid("field"));
        };
        let table = linked_table(model, kind, table_name)?;
        validate_allowed_params(kind, meta, &["relations"])?;
        let primary = table.primary_index().ok_or_else(|| invalid(table_name))?;
        let names = optional_string_array(meta, kind, "relations")?
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("relations"))?;
        let mut selected = HashSet::new();
        for name in &names {
            let fk = table.foreign_key(name).ok_or_else(|| invalid(name))?;
            if !selected.insert(fk.name)
                || fk.target_table_name != table_name
                || fk.target_index_name != primary.meta.name
            {
                return Err(invalid(name));
            }
        }
        let relations = table
            .foreign_keys
            .iter()
            .filter(|fk| selected.contains(fk.name))
            .collect();
        Ok(Box::new(NoCycle {
            table: table_name,
            config: meta,
            primary,
            relations,
        }))
    }
}

struct Edge {
    to: usize,
    field: String,
}

// Iterative Kosaraju. A reverse traversal records a real forward path back to
// its root, so each component yields one witness without enumerating cycles.
fn cycles(graph: &[Vec<Edge>]) -> Vec<Vec<(usize, usize)>> {
    let n = graph.len();
    let mut reverse = vec![Vec::new(); n];
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let mut stack = Vec::new();
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push((start, 0));
        while let Some((u, i)) = stack.pop() {
            if let Some(edge) = graph[u].get(i) {
                reverse[edge.to].push((u, i));
                stack.push((u, i + 1));
                if !seen[edge.to] {
                    seen[edge.to] = true;
                    stack.push((edge.to, 0));
                }
            } else {
                order.push(u)
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    let mut back = vec![0; n];
    let mut result = Vec::new();
    for root in order.into_iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        component[root] = root;
        let mut pending = vec![root];
        while let Some(v) = pending.pop() {
            for &(u, i) in &reverse[v] {
                if component[u] == usize::MAX {
                    component[u] = root;
                    back[u] = i;
                    pending.push(u);
                }
            }
        }
        if let Some(i) = graph[root].iter().position(|e| component[e.to] == root) {
            let mut path = vec![(root, i)];
            let mut v = graph[root][i].to;
            while v != root {
                path.push((v, back[v]));
                v = graph[v][back[v]].to;
            }
            result.push(path);
        }
    }
    result
}

impl NoCycle<'_> {
    fn graph(&self, view: &ExportTableView<'_, '_>) -> (Vec<String>, Vec<Vec<Edge>>) {
        let n = view.visible_rows.len();
        let mut labels = vec![String::new(); n];
        let mut graph: Vec<Vec<Edge>> = (0..n).map(|_| Vec::new()).collect();
        let mut targets = HashMap::new();
        let mut identities = HashMap::new();
        let mut valid = vec![false; n];
        for (i, label) in labels.iter_mut().enumerate() {
            let Some(row) = view.visible_raw_row(i) else {
                continue;
            };
            let fields = &self.primary.fields;
            let key = raw_cell_key(row, fields);
            if key.iter().any(|s| s.trim().is_empty())
                || fields
                    .iter()
                    .any(|f| view.resolved_value(i, &f.meta.name).is_none())
            {
                continue;
            }
            // FK identity uses raw cells, uniqueness uses canonical scalar values.
            if let Some(previous) = identities.insert(unique_key(view, i, row, fields), i) {
                valid[previous] = false;
                continue;
            }
            valid[i] = true;
            *label = if key.len() == 1 {
                key[0].clone()
            } else {
                format!("{key:?}")
            };
            targets.insert(key, i);
        }
        for (i, edges) in graph.iter_mut().enumerate() {
            if !valid[i] {
                continue;
            }
            let Some(row) = view.visible_raw_row(i) else {
                continue;
            };
            let mut add = |key: Vec<String>, field: String| {
                if let Some(&to) = targets.get(&key)
                    && valid[to]
                {
                    edges.push(Edge { to, field });
                }
            };
            for fk in &self.relations {
                let field = &fk.fields[0];
                if matches!(field.linked_field, LinkedField::List(_)) {
                    if let Some(value) = view.resolved_value(i, &field.meta.name)
                        && let DataValue::Array(elements) = &value.value
                    {
                        for (index, element) in elements.iter().enumerate() {
                            if let Some(key) = element.scalar_export_string() {
                                add(vec![key], format!("{}[{index}]", field.meta.name));
                            }
                        }
                    }
                } else {
                    add(raw_cell_key(row, &fk.fields), field.meta.name.clone());
                }
            }
        }
        (labels, graph)
    }
}

impl<'a> CompiledValidator<'a> for NoCycle<'a> {
    fn kind(&self) -> &'static str {
        "no_cycle"
    }
    fn validate<'data>(
        &self,
        ctx: &ValidationContext<'a, 'data>,
        issues: &mut Vec<ValidationIssue>,
    ) {
        let Some(view) = ctx.export_view.table(self.table) else {
            return;
        };
        let empty = crate::meta::TargetTags::empty();
        let tags = ctx.target_tags.as_ref().unwrap_or(&empty);
        if !self.config.export_when.matches(tags) {
            return;
        }
        let name = self.config.name.as_deref().unwrap_or(self.kind());
        if ctx.target_tags.is_some()
            && let Some(fk) = self.relations.iter().find(|fk| !fk.is_exported_for(tags))
        {
            issues.push(ValidationIssue::new(
                crate::diagnostic::code::CF_VALIDATION_INVALID_CONFIG,
                ValidationSeverity::Error,
                name,
                format!("no_cycle relation `{}` is hidden for this target", fk.name),
                ValidationIssueLocation {
                    table: Some(self.table.into()),
                    ..Default::default()
                },
            ));
            return;
        }
        // The FK pass already diagnoses invalid visibility. Do not read hidden cells.
        if ctx.target_tags.is_some()
            && (!self.primary.meta.is_exported_for(tags)
                || self
                    .primary
                    .fields
                    .iter()
                    .chain(self.relations.iter().flat_map(|fk| &fk.fields))
                    .any(|field| !view.is_field_visible(&field.meta.name)))
        {
            return;
        }
        let (labels, graph) = self.graph(view);
        for path in cycles(&graph) {
            let mut keys = path
                .iter()
                .map(|&(u, _)| labels[u].as_str())
                .collect::<Vec<_>>();
            keys.push(keys[0]);
            let witness = keys.join(" → ");
            let mut locations = path.iter().map(|&(u, i)| {
                let row = &view.visible_rows[u];
                let mut location = ValidationIssueLocation {
                    table: Some(self.table.into()),
                    field: Some(graph[u][i].field.clone()),
                    row_index: Some(row.row_index),
                    source_row_number: row.source_row_number,
                    ..Default::default()
                };
                view.table.enrich_location(row.row_index, &mut location);
                location
            });
            let message = self
                .config
                .message
                .as_deref()
                .unwrap_or("cyclic dependency");
            let mut issue = ValidationIssue::new(
                "validator.no_cycle",
                self.config.severity,
                name,
                format!("{message}: {witness}"),
                locations.next().expect("cycle has an edge"),
            );
            issue.related_locations.extend(locations);
            issue.current_value = Some(witness);
            issue.expected = Some("acyclic dependencies".into());
            issue.target = ctx
                .target_tags
                .as_ref()
                .map(|t| t.iter().collect::<Vec<_>>().join(","));
            issues.push(issue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_chain_and_shared_leaves_are_acyclic() {
        let edge = |to| Edge {
            to,
            field: String::new(),
        };
        let mut graph: Vec<_> = (1..100_000).map(|to| vec![edge(to)]).collect();
        graph.push(Vec::new());
        graph[0].extend([edge(2), edge(2)]);
        assert!(cycles(&graph).is_empty());
        graph[99999].push(edge(99999));
        assert_eq!(cycles(&graph), vec![vec![(99999, 0)]]);
    }

    #[test]
    fn witnesses_follow_edges_in_each_component() {
        let graph = [vec![2], vec![0], vec![1, 3], vec![3]].map(|row| {
            row.into_iter()
                .map(|to| Edge {
                    to,
                    field: String::new(),
                })
                .collect()
        });
        let paths = cycles(&graph);
        assert_eq!(paths.len(), 2);
        for path in paths {
            for (idx, &(u, i)) in path.iter().enumerate() {
                assert_eq!(graph[u][i].to, path[(idx + 1) % path.len()].0);
            }
        }
    }
}
