// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{linked_table, required_string},
    condition::RowCondition,
};
use super::{Run, invalid};
use crate::{
    Result,
    meta::{
        LinkedField, LinkedForeignKeyMeta, LinkedIndexMeta, LinkedMetaModel, LinkedTableMeta,
        TableKind, ValidatorMeta,
    },
    validation::{
        ExportTableView, ValidationContext, ValidationIssueLocation,
        key_policy::{raw_cell_key, raw_labeled_key},
    },
};

use std::collections::HashMap;
// A duplicate target key has no unambiguous operand. Index validation owns that error.
pub(super) type Lookup = HashMap<Vec<String>, Option<usize>>;
pub(in crate::validation) type Cache = HashMap<(String, String), Lookup>;

type Binding<'a> = (
    &'a LinkedForeignKeyMeta<'a>,
    &'a LinkedTableMeta<'a>,
    &'a LinkedIndexMeta<'a>,
);
pub(super) fn bind<'a>(
    meta: &ValidatorMeta,
    table: &'a LinkedTableMeta<'a>,
    model: &'a LinkedMetaModel<'a>,
    kind: &str,
) -> Result<Binding<'a>> {
    let relation = required_string(meta, kind, "relation")?;
    let fk = table
        .foreign_key(&relation)
        .filter(|fk| {
            !fk.fields
                .iter()
                .any(|f| matches!(f.linked_field, LinkedField::List(_)))
        })
        .ok_or_else(|| invalid(kind, "relation", "a declared single-valued foreign key"))?;
    let target = linked_table(model, kind, fk.target_table_name)?;
    let index = target
        .index(fk.target_index_name)
        .filter(|idx| idx.meta.unique || idx.meta.primary)
        .ok_or_else(|| invalid(kind, "relation", "a unique target index"))?;
    Ok((fk, target, index))
}

pub(super) fn lookup<'c>(
    cache: &'c mut Cache,
    fk: &LinkedForeignKeyMeta<'_>,
    index: &LinkedIndexMeta<'_>,
    target: &ExportTableView<'_, '_>,
) -> &'c Lookup {
    cache
        .entry((fk.target_table_name.into(), fk.target_index_name.into()))
        .or_insert_with(|| {
            let mut map = Lookup::new();
            for (i, row) in target.visible_rows.iter().enumerate() {
                let key = raw_cell_key(&target.table.rows[row.row_index], &index.fields);
                map.entry(key)
                    .and_modify(|hit| *hit = None)
                    .or_insert(Some(i));
            }
            map
        })
}

pub(super) struct Spec<'a> {
    pub fk: &'a LinkedForeignKeyMeta<'a>,
    index: &'a LinkedIndexMeta<'a>,
    condition: Option<RowCondition>,
}
pub(super) struct Group {
    pub label: String,
    pub parent_index: usize,
    pub parent: ValidationIssueLocation,
    pub rows: Vec<usize>,
    pub uncertain: usize,
    key: Vec<String>,
}
pub(super) struct Groups {
    pub selected: Vec<Group>,
}

impl<'a> Spec<'a> {
    pub fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        let k = meta.kind.as_str();
        if meta.params.contains_key("group_by") {
            return Err(invalid(k, "group_by", "either relation or group_by"));
        }
        let (fk, parent, index) = bind(meta, table, model, k)?;
        if table.meta.kind != TableKind::Collection || parent.meta.kind != TableKind::Collection {
            return Err(invalid(k, "relation", "two collection tables"));
        }
        let condition = meta
            .params
            .get("parent_when")
            .map(|v| RowCondition::compile(k, parent, v))
            .transpose()?;
        Ok(Self {
            fk,
            index,
            condition,
        })
    }

    pub fn annotate(&self, issue: &mut super::ValidationIssue, label: &str, detail: &str) {
        issue.context.extend([
            ("group".into(), label.into()),
            ("relation".into(), self.fk.name.into()),
            ("parent_table".into(), self.fk.target_table_name.into()),
            ("detail_table".into(), detail.into()),
        ]);
    }

    pub fn collect(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        cache: &mut Cache,
        possible_match: impl Fn(usize) -> bool,
    ) -> Option<Groups> {
        let fk = self.fk;
        let Some(parent) = ctx.export_view.table(fk.target_table_name) else {
            run.config_error("relation", "visible parent table");
            return None;
        };
        if run
            .tags
            .is_some_and(|tags| !fk.is_exported_for(tags) || !self.index.meta.is_exported_for(tags))
            || fk
                .fields
                .iter()
                .any(|f| !run.view.is_field_visible(&f.meta.name))
            || self
                .index
                .fields
                .iter()
                .any(|f| !parent.is_field_visible(&f.meta.name))
        {
            run.config_error("relation", "visible foreign key and parent index");
            return None;
        }
        if self.condition.as_ref().is_some_and(|w| !w.visible(parent)) {
            run.config_error("parent_when", "visible parent condition fields");
            return None;
        }
        let hits = lookup(cache, fk, self.index, parent);
        // Build the full unique lookup before applying parent_when. A filter must never resolve a duplicate key.
        let mut buckets = vec![None; parent.visible_rows.len()];
        let mut selected = Vec::new();
        for (i, row) in parent.visible_rows.iter().enumerate() {
            let raw = &parent.table.rows[row.row_index];
            let key = raw_cell_key(raw, &self.index.fields);
            if hits.get(&key) != Some(&Some(i))
                || key.iter().any(|k| k.trim().is_empty())
                || self
                    .index
                    .fields
                    .iter()
                    .any(|f| parent.field_error(row.row_index, &f.meta.name).is_some())
                || self
                    .condition
                    .as_ref()
                    .is_some_and(|w| w.try_matches(parent, i) != Some(true))
            {
                continue;
            }
            let Some(label) = raw_labeled_key(raw, &self.index.fields) else {
                continue;
            };
            buckets[i] = Some(selected.len());
            selected.push(Group {
                parent_index: i,
                label,
                parent: Run::view_location(parent, i, &self.index.fields[0].meta.name),
                rows: Vec::new(),
                uncertain: 0,
                key,
            });
        }
        // Bucket invalid keys by the positions of their known components.
        // Bound the number of projections even for adversarially wide keys.
        const MAX_PROJECTIONS: usize = 16;
        let mut projections: HashMap<Vec<usize>, HashMap<Vec<String>, usize>> = HashMap::new();
        let mut fallback = 0;
        for (i, row) in run.view.visible_rows.iter().enumerate() {
            if fk
                .fields
                .iter()
                .any(|f| run.view.field_error(row.row_index, &f.meta.name).is_some())
            {
                if possible_match(i) {
                    let positions: Vec<_> = fk
                        .fields
                        .iter()
                        .enumerate()
                        .filter_map(|(n, f)| {
                            run.view
                                .field_error(row.row_index, &f.meta.name)
                                .is_none()
                                .then_some(n)
                        })
                        .collect();
                    if projections.len() >= MAX_PROJECTIONS && !projections.contains_key(&positions)
                    {
                        fallback += 1;
                    } else {
                        let key = raw_cell_key(&run.view.table.rows[row.row_index], &fk.fields);
                        let known = positions.iter().map(|&n| key[n].clone()).collect();
                        *projections
                            .entry(positions)
                            .or_default()
                            .entry(known)
                            .or_default() += 1;
                    }
                }
                continue;
            }
            let key = raw_cell_key(&run.view.table.rows[row.row_index], &fk.fields);
            if let Some(&Some(j)) = hits.get(&key)
                && let Some(bucket) = buckets[j]
            {
                selected[bucket].rows.push(i);
            }
        }
        for group in &mut selected {
            group.uncertain = fallback;
            for (positions, counts) in &projections {
                let known: Vec<_> = positions.iter().map(|&n| group.key[n].clone()).collect();
                group.uncertain += counts.get(&known).copied().unwrap_or_default();
            }
        }
        Some(Groups { selected })
    }
}
