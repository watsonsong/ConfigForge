// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{ValidationContext, ValidationIssue, registry::validator_config_error};
use crate::{Result, meta::ValidatorMeta};

enum Part {
    Text(String),
    Slot(String),
}
struct Template(Vec<Part>);
pub(super) struct Templates {
    title: Option<Template>,
    explanation: Option<Template>,
    hint: Option<Template>,
}

fn supported(meta: &ValidatorMeta, key: &str) -> bool {
    match key {
        "table" | "field" | "record_key" | "row" | "target" | "actual" | "expected"
        | "related_row" | "rule" => true,
        "relation" | "parent_table" | "detail_table" => {
            matches!(meta.kind.as_str(), "group_count" | "continuous")
                && meta.params.contains_key("relation")
        }
        "lengths" => meta.kind == "same_length",
        "element" => matches!(
            meta.kind.as_str(),
            "list_contains" | "unique_across_lists" | "unique_within_list"
        ),
        "conflicts" => {
            meta.kind == "compare"
                && meta.params.get("mode").and_then(crate::ConfigValue::as_str) == Some("set")
        }
        "order_value" => meta.kind == "range" && meta.params.contains_key("position"),
        "discriminator" | "target_table" => {
            meta.kind == "foreign_key" && meta.params.contains_key("cases")
        }
        "source_key" | "target_key" => {
            meta.kind == "symmetric_relation" || meta.params.contains_key("edges")
        }
        "group" => {
            meta.params.contains_key("position")
                || meta.params.contains_key("edges")
                || matches!(
                    meta.kind.as_str(),
                    "symmetric_relation"
                        | "group_count"
                        | "unique_across_lists"
                        | "sum"
                        | "weighted_sum"
                        | "continuous"
                        | "monotonic"
                )
        }
        "index" => {
            matches!(
                meta.kind.as_str(),
                "list_contains" | "unique_across_lists" | "unique_within_list"
            ) || matches!(meta.kind.as_str(), "compare" | "required_when")
                && meta
                    .params
                    .get(if meta.kind == "compare" {
                        "left"
                    } else {
                        "field"
                    })
                    .and_then(crate::ConfigValue::as_str)
                    .is_some_and(|p| p.contains("[]"))
                || (meta.kind == "compare"
                    && meta.params.get("mode").and_then(crate::ConfigValue::as_str)
                        == Some("pairwise"))
        }
        "left_value" | "right_value" | "op" => {
            matches!(meta.kind.as_str(), "compare" | "cross_table_compare")
                && (key == "op"
                    || meta.params.get("mode").and_then(crate::ConfigValue::as_str) != Some("set"))
        }
        _ => false,
    }
}

impl Template {
    fn compile(meta: &ValidatorMeta, field: &str, text: &str) -> Result<Self> {
        let error = |reason: &str| {
            validator_config_error(
                &meta.kind,
                format!("{}.report.{field}: {reason}", meta.kind),
                text,
                "valid report template",
                "Use named slots or double braces for literal braces.",
            )
        };
        if text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(error("unexpected control character"));
        }
        if text.trim().is_empty() {
            return Err(error("empty template"));
        }
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '{' | '}' if chars.next_if_eq(&ch).is_some() => literal.push(ch),
                '}' => return Err(error("unexpected }")),
                '{' => {
                    let mut key = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(c) => key.push(c),
                            None => return Err(error("unclosed slot")),
                        }
                    }
                    if !supported(meta, &key) {
                        return Err(error(&format!("unsupported slot {key}")));
                    }
                    parts.push(Part::Text(std::mem::take(&mut literal)));
                    parts.push(Part::Slot(key));
                }
                _ => literal.push(ch),
            }
        }
        parts.push(Part::Text(literal));
        Ok(Self(parts))
    }
    fn render(&self, i: &ValidationIssue, ctx: &ValidationContext<'_, '_>) -> Option<String> {
        let mut out = String::new();
        for part in &self.0 {
            match part {
                Part::Text(t) => out.push_str(t),
                Part::Slot(k) => {
                    let value = match k.as_str() {
                        "table" => i
                            .location
                            .table
                            .as_deref()
                            .and_then(|t| ctx.export_view.table(t))
                            .and_then(|v| v.meta.meta.desc.clone())
                            .or_else(|| i.location.table.clone()),
                        "field" => i
                            .location
                            .table
                            .as_deref()
                            .and_then(|t| ctx.export_view.table(t))
                            .and_then(|v| {
                                v.meta
                                    .field(i.location.field.as_deref()?.split('[').next()?)
                            })
                            .and_then(|f| f.meta.desc.clone())
                            .or_else(|| i.location.field.clone()),
                        "record_key" => i.record_key.clone(),
                        "row" => i.location.source_row_number.map(|n| n.to_string()),
                        "related_row" => i
                            .related_locations
                            .first()?
                            .source_row_number
                            .map(|n| n.to_string()),
                        "actual" => i.current_value.clone(),
                        "expected" => i.expected.clone(),
                        "rule" => Some(i.validator.clone()),
                        "target" => i.target.clone(),
                        _ => i.context.get(k).cloned(),
                    }?;
                    out.extend(value.chars().filter(|c| !c.is_control()).take(512));
                }
            }
        }
        (!out.trim().is_empty()).then_some(out)
    }
}

impl Templates {
    pub(super) fn compile(meta: &ValidatorMeta) -> Result<Option<Self>> {
        let Some(r) = &meta.report else {
            return Ok(None);
        };
        let parse = |field, s: &Option<String>| {
            s.as_deref()
                .map(|v| Template::compile(meta, field, v))
                .transpose()
        };
        Ok(Some(Self {
            title: parse("title", &r.title)?,
            explanation: parse("explanation", &r.explanation)?,
            hint: parse("hint", &r.hint)?,
        }))
    }
    pub(super) fn apply(&self, i: &mut ValidationIssue, ctx: &ValidationContext<'_, '_>) {
        if i.code == crate::diagnostic::code::CF_VALIDATION_INVALID_CONFIG {
            return;
        }
        if i.record_key.is_none()
            && let (Some(table), Some(index)) = (&i.location.table, i.location.row_index)
            && let Some(view) = ctx.export_view.table(table)
            && view.meta.primary_index().is_some_and(|idx| {
                idx.fields
                    .iter()
                    .all(|f| view.is_field_visible(&f.meta.name))
                    && ctx
                        .target_tags
                        .as_ref()
                        .is_none_or(|tags| idx.meta.is_exported_for(tags))
            })
        {
            i.record_key = super::key_policy::raw_record_key(view.meta, view.table.rows.get(index));
        }
        if let Some(v) = self.title.as_ref().and_then(|t| t.render(i, ctx)) {
            i.context.insert("report.title".into(), v);
        }
        if let Some(v) = self.explanation.as_ref().and_then(|t| t.render(i, ctx)) {
            i.context.insert("report.explanation".into(), v.clone());
            i.explanation = Some(v);
        }
        if let Some(v) = self.hint.as_ref().and_then(|t| t.render(i, ctx)) {
            i.hint = Some(v);
        }
    }
}

pub(super) fn merge_lengths(issues: &mut Vec<ValidationIssue>) {
    use crate::meta::ValidationSeverity;
    let mut rows = std::collections::HashMap::new();
    for (idx, i) in issues.iter().enumerate() {
        if i.context
            .get("length_rule")
            .is_some_and(|k| k == "same_length")
        {
            rows.entry((i.location.table.clone(), i.location.row_index))
                .or_insert_with(Vec::new)
                .push(idx);
        }
    }
    if rows.is_empty() {
        return;
    }
    let mut skip = std::collections::HashSet::new();
    for n in 0..issues.len() {
        let pair = &issues[n];
        if !pair
            .context
            .get("length_rule")
            .is_some_and(|k| k == "compare")
        {
            continue;
        }
        let Some(group) = rows.get(&(pair.location.table.clone(), pair.location.row_index)) else {
            continue;
        };
        let Some(&idx) = group.iter().find(|&&idx| {
            let base = &issues[idx];
            (base.severity == ValidationSeverity::Error || base.severity == pair.severity)
                && std::iter::once(&pair.location)
                    .chain(&pair.related_locations)
                    .all(|loc| {
                        std::iter::once(&base.location)
                            .chain(&base.related_locations)
                            .any(|v| v.field == loc.field)
                    })
        }) else {
            continue;
        };
        let rule = pair.validator.clone();
        let hint = pair.hint.clone();
        let base = &mut issues[idx];
        base.context
            .entry("also_checked_by".into())
            .and_modify(|s| s.push_str(&format!(", {rule}")))
            .or_insert(rule);
        if let Some(h) = hint {
            if let Some(existing) = &mut base.hint {
                existing.push_str(&format!(" {h}"));
            } else {
                base.hint = Some(h);
            }
        }
        skip.insert(n);
    }
    let mut n = 0;
    issues.retain(|_| {
        n += 1;
        !skip.contains(&(n - 1))
    });
}
