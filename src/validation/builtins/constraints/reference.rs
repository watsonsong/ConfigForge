// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        field_value, field_visible, linked_table, optional_bool, optional_string, parent_missing,
        required_string, scalar_field_kind, validate_allowed_params, validator_field,
    },
    condition::RowCondition,
};
use super::{Run, fragments::Conditions, invalid};
use crate::{
    Result,
    meta::{LinkedIndexMeta, LinkedMetaModel, LinkedTableMeta, ValidatorMeta},
    validation::ValidationContext,
};
use std::collections::HashMap;

const KIND: &str = "foreign_key";
struct Target<'a> {
    path: &'a str,
    paths: Vec<String>,
    target: String,
    index: &'a LinkedIndexMeta<'a>,
    conditions: Conditions,
    predicate: Option<RowCondition>,
    allow_empty: bool,
    export: bool,
}

impl<'a> Target<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        path: &'a str,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        validate_allowed_params(KIND, meta)?;
        let field = validator_field(table, KIND, path)?;
        let paths = if let Some(fields) =
            super::super::common::optional_string_array(meta, KIND, "fields")?
        {
            let (parent, anchor) = path
                .rsplit_once('.')
                .ok_or_else(|| invalid(KIND, "fields", "a struct member"))?;
            if fields.len() < 2
                || fields[0] != anchor
                || fields.iter().any(|n| n.contains(['.', '[', ']']))
                || fields
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != fields.len()
            {
                return Err(invalid(
                    KIND,
                    "fields",
                    "distinct direct members starting with the declaring member",
                ));
            }
            fields.iter().map(|f| format!("{parent}.{f}")).collect()
        } else {
            vec![path.to_owned()]
        };
        let mut export = true;
        if paths.len() == 1
            && let Some(fk) = &field.meta.foreign_key
            && (path.contains("[]")
                || path
                    .split_once('.')
                    .is_some_and(|(root, _)| table.fragment(root).is_some()))
        {
            if fk.linked_field.is_some() || field.meta.validators.iter().any(|v| v.kind == KIND) {
                return Err(invalid(
                    KIND,
                    path,
                    "one nested reference declaration without linked_field",
                ));
            }
            export = fk.export;
        }
        let target = required_string(meta, KIND, "target_table")?;
        let other = linked_table(model, KIND, &target)?;
        let index = match optional_string(meta, KIND, "target_index")? {
            Some(name) => other.index(&name),
            None => other.primary_index(),
        }
        .filter(|i| i.meta.unique && i.fields.len() == paths.len())
        .ok_or_else(|| invalid(KIND, "target_index", "a unique index of matching arity"))?;
        let mut optional = true;
        for (source, key) in paths.iter().zip(&index.fields) {
            let member = validator_field(table, KIND, source)?;
            optional &= !member.meta.required;
            if scalar_field_kind(member).is_none()
                || scalar_field_kind(member) != scalar_field_kind(key)
                || member.foreign_key_enum_name() != key.foreign_key_enum_name()
            {
                return Err(invalid(
                    KIND,
                    source,
                    "a scalar matching the target key type",
                ));
            }
        }
        let conditions = Conditions::compile(meta, other)?;
        let predicate = meta
            .params
            .get("target_when")
            .map(|v| RowCondition::compile(KIND, other, v))
            .transpose()?;
        let allow_empty = optional_bool(meta, KIND, "allow_empty")?.unwrap_or(optional);
        Ok(Self {
            path,
            paths,
            target,
            index,
            conditions,
            predicate,
            allow_empty,
            export,
        })
    }

    fn visible(
        &self,
        view: &crate::validation::ExportTableView<'_, '_>,
        tags: Option<&crate::meta::TargetTags>,
    ) -> bool {
        self.paths.iter().all(|p| field_visible(view, p, tags))
    }

    fn source_paths(&self, anchor: &str) -> Vec<String> {
        let Some((prefix, _)) = anchor.rsplit_once('.') else {
            return vec![anchor.into()];
        };
        self.paths
            .iter()
            .map(|p| format!("{prefix}.{}", p.rsplit('.').next().unwrap_or(p)))
            .collect()
    }

    fn target_key(
        &self,
        view: &crate::validation::ExportTableView<'_, '_>,
        row: usize,
    ) -> Vec<String> {
        self.index
            .fields
            .iter()
            .map(|f| field_value(view, row, &f.meta.name))
            .collect()
    }

    fn validate(
        &self,
        run: &mut Run<'_, 'a, '_>,
        ctx: &ValidationContext<'a, '_>,
        rows: impl Iterator<Item = (usize, std::borrow::Cow<'a, str>)>,
        branch: Option<&str>,
    ) {
        if (run.tags.is_some() && !self.export) || !self.visible(run.view, run.tags) {
            return;
        }
        let key = &self.index.fields[0].meta.name;
        let Some(target) = ctx.export_view.table(&self.target).filter(|view| {
            run.tags.is_none_or(|t| self.index.meta.is_exported_for(t))
                && self
                    .index
                    .fields
                    .iter()
                    .all(|f| view.is_field_visible(&f.meta.name))
                && self.conditions.visible(view.meta, run.tags)
                && self.predicate.as_ref().is_none_or(|p| p.visible(view))
        }) else {
            run.config_error(
                self.path,
                "visible target table, index and condition operands",
            );
            return;
        };
        let lookup: HashMap<_, _> = (0..target.visible_rows.len())
            .map(|i| (self.target_key(target, i), i))
            .collect();
        for (i, path) in rows {
            let field_path = path.as_ref();
            if parent_missing(run.view, i, field_path) {
                continue;
            }
            let paths = self.source_paths(field_path);
            let values: Vec<_> = paths.iter().map(|p| field_value(run.view, i, p)).collect();
            let missing = values.iter().position(|v| v.trim().is_empty());
            let empty = values.iter().all(|v| v.trim().is_empty());
            if empty && self.allow_empty {
                continue;
            }
            let found = lookup.get(&values).copied().filter(|_| missing.is_none());
            let expected = if missing.is_some() && !empty {
                "a complete composite key".into()
            } else if let Some(row) = found {
                if let Some(reason) = self.conditions.violation(target, row) {
                    reason
                } else if self
                    .predicate
                    .as_ref()
                    .is_some_and(|p| !p.matches(target, row))
                {
                    "target satisfying target_when".into()
                } else {
                    continue;
                }
            } else {
                format!("existing {}.{} key", self.target, self.index.meta.name)
            };
            let primary = missing.unwrap_or(0);
            let mut issue = run.issue(
                run.location(i, &paths[primary]),
                values.join(", "),
                expected,
            );
            if paths.len() > 1 {
                for (n, p) in paths.iter().enumerate() {
                    if n != primary {
                        issue.related_locations.push(run.location(i, p));
                    }
                }
                issue.hint = Some(format!(
                    "请按 {} 的顺序填写 {}，并核对 {} 表的 {} 索引。",
                    self.index
                        .fields
                        .iter()
                        .map(|f| f.meta.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    paths.join(", "),
                    self.target,
                    self.index.meta.name
                ));
            }
            if let Some(case) = branch {
                issue.context.insert("discriminator".into(), case.into());
                issue
                    .context
                    .insert("target_table".into(), self.target.clone());
                issue.explanation =
                    Some(format!("类型 {case} 的引用未通过 {} 表校验。", self.target));
                if paths.len() == 1 {
                    issue.hint = Some("核对类型、目标编号和目标行条件。".into());
                }
            }
            if let Some(row) = found {
                issue
                    .related_locations
                    .push(Run::view_location(target, row, key));
            }
            run.issues.push(issue);
        }
    }
}

// Dispatch rows once, then use the same target lookup and conditions as a fixed FK.
pub(super) struct Spec<'a> {
    discriminator: Option<String>,
    cases: HashMap<String, usize>,
    targets: Vec<(String, Target<'a>)>,
}
impl<'a> Spec<'a> {
    pub(super) fn compile(
        meta: &ValidatorMeta,
        table: &'a LinkedTableMeta<'a>,
        path: &'a str,
        model: &'a LinkedMetaModel<'a>,
    ) -> Result<Self> {
        use crate::meta::{LinkedField, PrimitiveFieldType as P};
        validate_allowed_params(KIND, meta)?;
        let mut cases = HashMap::new();
        if !meta.params.contains_key("cases") && !meta.params.contains_key("discriminator") {
            return Ok(Self {
                discriminator: None,
                cases,
                targets: vec![(String::new(), Target::compile(meta, table, path, model)?)],
            });
        }
        if meta.params.keys().any(|k| {
            !matches!(
                k.as_str(),
                "discriminator" | "cases" | "allow_empty" | "fields"
            )
        }) {
            return Err(invalid(KIND, "cases", "no fixed target parameters"));
        }
        let name = required_string(meta, KIND, "discriminator")?;
        let name = if path.contains("[]") || meta.params.contains_key("fields") {
            let (parent, _) = path
                .rsplit_once('.')
                .ok_or_else(|| invalid(KIND, "fields", "a struct member"))?;
            format!("{parent}.{name}")
        } else {
            name
        };
        let field = validator_field(table, KIND, &name)?;
        if !field.meta.required {
            return Err(invalid(KIND, "discriminator", "a required scalar"));
        }
        // Every branch is checked even when its type currently has no rows.
        let items = meta
            .params
            .get("cases")
            .and_then(crate::ConfigValue::as_array)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid(KIND, "cases", "a nonempty array"))?;
        let mut targets = Vec::new();
        for item in items {
            let params = item
                .as_table()
                .filter(|t| {
                    t.keys().all(|k| {
                        matches!(
                            k.as_str(),
                            "value"
                                | "target_table"
                                | "target_index"
                                | "requires"
                                | "excludes"
                                | "target_when"
                        )
                    })
                })
                .ok_or_else(|| invalid(KIND, "cases", "branch parameters"))?;
            let key = match (&field.linked_field, params.get("value")) {
                (
                    LinkedField::Primitive(
                        P::Int32 | P::UInt32 | P::Int64 | P::UInt64 | P::UInt | P::Int,
                    ),
                    Some(crate::ConfigValue::Integer(n)),
                ) => n.to_string(),
                (LinkedField::Primitive(P::String), Some(crate::ConfigValue::String(s))) => {
                    s.clone()
                }
                (LinkedField::Enum(e), Some(crate::ConfigValue::String(s)))
                    if e.values.iter().any(|v| v.name == *s) =>
                {
                    s.clone()
                }
                _ => {
                    return Err(invalid(
                        KIND,
                        "cases.value",
                        "a constant matching the discriminator",
                    ));
                }
            };
            if cases.insert(key.clone(), targets.len()).is_some() {
                return Err(invalid(KIND, "cases.value", "distinct constants"));
            }
            let mut branch = meta.clone();
            branch
                .params
                .retain(|k, _| k == "allow_empty" || k == "fields");
            branch.params.extend(
                params
                    .iter()
                    .filter(|(k, _)| k.as_str() != "value")
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
            targets.push((key, Target::compile(&branch, table, path, model)?));
        }
        Ok(Self {
            discriminator: Some(name),
            cases,
            targets,
        })
    }
    pub(super) fn validate(&self, run: &mut Run<'_, 'a, '_>, ctx: &ValidationContext<'a, '_>) {
        use super::super::common::resolved_data_value;
        use crate::{data::DataValue, validation::key_policy::canonical_scalar};
        let first = &self.targets[0].1;
        let Some(name) = &self.discriminator else {
            let view = run.view;
            let rows = (0..view.visible_rows.len()).flat_map(|i| {
                super::super::common::occurrences(view, i, first.path).map(move |p| (i, p))
            });
            return first.validate(run, ctx, rows, None);
        };
        if !first.visible(run.view, run.tags) {
            return;
        }
        if !field_visible(run.view, name, run.tags) {
            run.config_error(name, "visible discriminator");
            return;
        }
        let mut buckets = vec![Vec::new(); self.targets.len()];
        let view = run.view;
        for (i, row, path) in view.visible_rows.iter().enumerate().flat_map(|(i, row)| {
            super::super::common::occurrences(view, i, first.path).map(move |p| (i, row, p))
        }) {
            let sibling = path
                .rsplit_once('.')
                .filter(|_| first.path.contains("[]") || first.paths.len() > 1)
                .map(|(parent, _)| format!("{parent}.{}", name.rsplit('.').next().unwrap_or(name)));
            let name = sibling.as_deref().unwrap_or(name);
            if parent_missing(run.view, i, &path)
                || run.view.field_error(row.row_index, first.path).is_some()
                || run.view.field_error(row.row_index, name).is_some()
                || (first.allow_empty
                    && first
                        .source_paths(&path)
                        .iter()
                        .all(|p| field_value(run.view, i, p).trim().is_empty()))
            {
                continue;
            }
            let Some(DataValue::Scalar(d)) = resolved_data_value(run.view, i, name) else {
                continue;
            };
            let key = canonical_scalar(d);
            if let Some(&j) = self.cases.get(&key) {
                buckets[j].push((i, path));
            } else {
                let mut issue = run.issue(
                    run.location(i, name),
                    key.clone(),
                    "a configured discriminator".into(),
                );
                issue.explanation = Some(format!("类型 {key} 未配置引用目标。"));
                issue.context.insert("discriminator".into(), key);
                issue.hint = Some("核对类型或补充对应的外键分支。".into());
                run.issues.push(issue);
            }
        }
        for ((key, target), rows) in self.targets.iter().zip(buckets) {
            target.validate(run, ctx, rows.into_iter(), Some(key));
        }
    }
}

// Reverse lookups use exactly the same typed targets and discriminator cases
// as validation. A target predicate is a business check, not part of identity.
pub(in crate::validation) struct FieldReference<'a> {
    spec: Spec<'a>,
    relation: &'a str,
    keys: Vec<Option<Vec<String>>>,
}

impl<'a> FieldReference<'a> {
    pub(in crate::validation) fn incoming(
        model: &'a LinkedMetaModel<'a>,
        source: &crate::validation::ExportTableView<'a, '_>,
        target: &crate::validation::ExportTableView<'a, '_>,
        wanted: usize,
        tags: &crate::meta::TargetTags,
    ) -> Result<Vec<Self>> {
        let mut out = Vec::new();
        let mut cache = HashMap::new();
        for (path, relation, spec) in visible_specs(model, source, tags)? {
            let mut keys = Vec::new();
            for (_, branch) in &spec.targets {
                if !branch.export || branch.target != target.table.name {
                    keys.push(None);
                    continue;
                }
                if !branch.visible(source, Some(tags)) {
                    keys.push(None);
                    continue;
                }
                let key = &branch.index.meta.name;
                if !branch.index.meta.is_exported_for(tags)
                    || !branch
                        .index
                        .fields
                        .iter()
                        .all(|f| target.is_field_visible(&f.meta.name))
                {
                    return Err(invalid(KIND, path, "a visible target index"));
                }
                let value = branch.target_key(target, wanted);
                if value.iter().any(|v| v.trim().is_empty()) {
                    keys.push(None);
                    continue;
                }
                if !*cache.entry(key).or_insert_with(|| {
                    (0..target.visible_rows.len())
                        .all(|i| i == wanted || branch.target_key(target, i) != value)
                }) {
                    return Err(invalid(KIND, path, "an unambiguous target key"));
                }
                keys.push(Some(value));
            }
            if keys.iter().any(Option::is_some) {
                out.push(Self {
                    spec,
                    relation,
                    keys,
                });
            }
        }
        Ok(out)
    }

    pub(in crate::validation) fn visit(
        &self,
        source: &crate::validation::ExportTableView<'_, '_>,
        i: usize,
        mut emit: impl FnMut(&str, &str),
    ) {
        self.spec.visit(source, i, |branch, path, key| {
            if self.keys[branch].as_ref() == Some(&key) {
                emit(self.relation, path);
            }
        });
    }
}

type VisibleSpec<'a> = (&'a str, &'a str, Spec<'a>);

fn visible_specs<'a>(
    model: &'a LinkedMetaModel<'a>,
    source: &crate::validation::ExportTableView<'a, '_>,
    tags: &crate::meta::TargetTags,
) -> Result<Vec<VisibleSpec<'a>>> {
    let table = source.meta;
    let mut out = Vec::new();
    for (path, meta) in table.field_validators() {
        if meta.kind != KIND
            || !meta.export_when.matches(tags)
            || !field_visible(source, path, Some(tags))
        {
            continue;
        }
        let spec = Spec::compile(meta, table, path, model)?;
        if spec
            .discriminator
            .as_ref()
            .is_some_and(|name| !field_visible(source, name, Some(tags)))
        {
            continue;
        }
        out.push((path, meta.name.as_deref().unwrap_or(path), spec));
    }
    Ok(out)
}

impl Spec<'_> {
    fn visit(
        &self,
        source: &crate::validation::ExportTableView<'_, '_>,
        i: usize,
        mut emit: impl FnMut(usize, &str, Vec<String>),
    ) {
        use super::super::common::{occurrences, resolved_data_value, sibling_path};
        use crate::{data::DataValue, validation::key_policy::canonical_scalar};
        for path in occurrences(source, i, self.targets[0].1.path) {
            if parent_missing(source, i, &path) {
                continue;
            }
            let branch = if let Some(name) = &self.discriminator {
                let Some(DataValue::Scalar(value)) =
                    resolved_data_value(source, i, &sibling_path(&path, name))
                else {
                    continue;
                };
                let Some(&branch) = self.cases.get(&canonical_scalar(value)) else {
                    continue;
                };
                branch
            } else {
                0
            };
            let values = self.targets[branch]
                .1
                .source_paths(&path)
                .iter()
                .map(|p| field_value(source, i, p))
                .collect();
            emit(branch, &path, values);
        }
    }
}

pub(in crate::validation) fn collect_links<'a>(
    model: &'a LinkedMetaModel<'a>,
    view: &crate::validation::ExportValidationView<'a, '_>,
    source: &crate::validation::ExportTableView<'a, '_>,
    tags: &crate::meta::TargetTags,
    links: &mut [Vec<crate::validation::RowLink>],
) -> Result<()> {
    let mut indexes = HashMap::new();
    for (path, relation, spec) in visible_specs(model, source, tags)? {
        for (_, branch) in &spec.targets {
            if !branch.export || !branch.visible(source, Some(tags)) {
                continue;
            }
            let target = view
                .table(&branch.target)
                .ok_or_else(|| invalid(KIND, path, "a visible target table"))?;
            if !branch.index.meta.is_exported_for(tags)
                || branch
                    .index
                    .fields
                    .iter()
                    .any(|f| !target.is_field_visible(&f.meta.name))
            {
                return Err(invalid(KIND, path, "a visible target index"));
            }
            let id = (branch.target.clone(), branch.index.meta.name.clone());
            if let std::collections::hash_map::Entry::Vacant(entry) = indexes.entry(id) {
                let mut lookup = HashMap::new();
                for j in 0..target.visible_rows.len() {
                    let key = branch.target_key(target, j);
                    if key.iter().all(|v| !v.trim().is_empty()) && lookup.insert(key, j).is_some() {
                        return Err(invalid(KIND, path, "an unambiguous target key"));
                    }
                }
                entry.insert(lookup);
            }
        }
        for (i, row) in links.iter_mut().enumerate() {
            let mut missing = false;
            spec.visit(source, i, |n, field, key| {
                let branch = &spec.targets[n].1;
                if !branch.export
                    || !branch.visible(source, Some(tags))
                    || (branch.allow_empty && key.iter().all(|v| v.trim().is_empty()))
                {
                    return;
                }
                let id = (branch.target.clone(), branch.index.meta.name.clone());
                if let Some(&target_row) = indexes[&id].get(&key) {
                    row.push(crate::validation::RowLink {
                        field: field.into(),
                        relation: relation.into(),
                        table: id.0,
                        index: id.1,
                        target_row,
                    });
                } else {
                    missing = true;
                }
            });
            if missing {
                return Err(invalid(KIND, path, "an existing reference target"));
            }
        }
    }
    Ok(())
}
