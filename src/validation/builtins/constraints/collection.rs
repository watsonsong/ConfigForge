// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        linked_field, optional_bool, optional_string_array, required_string, resolved_data_value,
        validate_allowed_params,
    },
    compare::CompareOp,
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Rule, Run, ValidatorFactory, invalid};
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    meta::{LinkedField, LinkedTableMeta, PrimitiveFieldType as P, ValidatorMeta},
    validation::key_policy::canonical_scalar,
};
use std::collections::{HashMap, HashSet};

pub(super) struct Spec {
    fields: Vec<String>,
    check: Check,
}
enum Check {
    Same,
    Pair(CompareOp),
    Set { disjoint: bool },
    Contains(bool),
    Across(GroupByConfig, bool),
}

impl Spec {
    pub(super) fn compile(rule: Rule, m: &ValidatorMeta, t: &LinkedTableMeta<'_>) -> Result<Self> {
        let k = rule.kind();
        validate_allowed_params(k, m)?;
        let field = |name| required_string(m, k, name);
        let mut fields = Vec::new();
        let check = match rule {
            Rule::Same => {
                fields = optional_string_array(m, k, "fields")?.unwrap_or_default();
                if fields.len() < 2 || fields.iter().collect::<HashSet<_>>().len() != fields.len() {
                    return Err(invalid(k, "fields", "two or more distinct lists"));
                }
                Check::Same
            }
            Rule::Pair => {
                if m.params.contains_key("skip_if_either_empty") {
                    return Err(invalid(k, "skip_if_either_empty", "scalar mode"));
                }
                fields.extend([field("left")?, field("right")?]);
                if m.params.get("mode").and_then(crate::ConfigValue::as_str) == Some("set") {
                    Check::Set {
                        disjoint: match field("op")?.as_str() {
                            "subset" => false,
                            "disjoint" => true,
                            _ => return Err(invalid(k, "op", "subset or disjoint")),
                        },
                    }
                } else {
                    Check::Pair(
                        CompareOp::parse(&field("op")?)
                            .ok_or_else(|| invalid(k, "op", "a comparison operator"))?,
                    )
                }
            }
            Rule::Contains => {
                fields.extend([field("field")?, field("value_field")?]);
                Check::Contains(optional_bool(m, k, "expected")?.unwrap_or(true))
            }
            Rule::Across => {
                fields.push(field("field")?);
                if let Some(groups) = optional_string_array(m, k, "group_by")? {
                    if groups.is_empty()
                        || groups.iter().collect::<HashSet<_>>().len() != groups.len()
                    {
                        return Err(invalid(k, "group_by", "distinct group fields"));
                    }
                    fields.extend(groups);
                }
                Check::Across(
                    GroupByConfig::compile(m, t, k)?,
                    optional_bool(m, k, "empty_as_default")?.unwrap_or(false),
                )
            }
            _ => unreachable!(),
        };
        let mut first = None;
        for (n, path) in fields.iter().enumerate() {
            let ty = &linked_field(t, k, path)?.linked_field;
            if n > 0 && matches!(check, Check::Across(..)) {
                if matches!(ty, LinkedField::Primitive(P::Float)) {
                    return Err(invalid(k, path, "non-floating group key"));
                }
                continue;
            }
            let elem = match ty {
                _ if n == 1 && matches!(check, Check::Contains(_)) => ty,
                LinkedField::List(e) => e.as_ref(),
                _ => return Err(invalid(k, path, "a scalar list")),
            };
            if matches!(check, Check::Same) && matches!(elem, LinkedField::Struct(_)) {
                continue;
            }
            if !matches!(
                elem,
                LinkedField::Primitive(
                    P::Int32
                        | P::UInt32
                        | P::Int64
                        | P::UInt64
                        | P::UInt
                        | P::Int
                        | P::Float
                        | P::Bool
                        | P::String
                        | P::Text
                        | P::Asset
                ) | LinkedField::Enum(_)
            ) {
                return Err(invalid(k, path, "scalar values"));
            }
            if matches!(
                check,
                Check::Contains(_) | Check::Across(..) | Check::Set { .. }
            ) && matches!(elem, LinkedField::Primitive(P::Float))
            {
                return Err(invalid(k, path, "non-floating membership key"));
            }
            if matches!(check, Check::Pair(_)) && matches!(elem, LinkedField::Primitive(P::Bool)) {
                return Err(invalid(k, path, "comparable values"));
            }
            if !matches!(check, Check::Same) && first.is_some_and(|f| f != elem) {
                return Err(invalid(k, path, "matching element types"));
            }
            first = Some(elem);
        }
        Ok(Self { fields, check })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !run.operands_visible(self.fields.iter().map(String::as_str)) {
            return;
        }
        let field = &self.fields[0];
        let view = run.view;
        if let Check::Across(groups, default) = &self.check {
            for (group, rows) in GroupedRows::from_table_view(view, groups).iter() {
                let mut seen = HashMap::new();
                for row in rows {
                    let i = row.visible_row_index;
                    if self
                        .fields
                        .iter()
                        .any(|f| view.field_error(row.row_index, f).is_some())
                    {
                        continue;
                    }
                    if self.fields[1..]
                        .iter()
                        .any(|f| resolved_data_value(view, i, f).is_none())
                    {
                        continue;
                    }
                    let Some(DataValue::Array(values)) = resolved_data_value(view, i, field) else {
                        continue;
                    };
                    let mut local = HashSet::new();
                    let entries = values
                        .iter()
                        .enumerate()
                        .filter_map(|(pos, v)| match &v.value {
                            DataValue::Scalar(s) => Some((Some(canonical_scalar(s)), Some(pos))),
                            _ => None,
                        })
                        .chain((values.is_empty() && *default).then_some((None, None)));
                    for (key, pos) in entries {
                        if !local.insert(key.clone()) {
                            continue;
                        }
                        let path = pos.map_or_else(|| field.clone(), |p| format!("{field}[{p}]"));
                        let loc = run.location(i, &path);
                        let Some(previous) = seen.get(&key) else {
                            seen.insert(key, loc);
                            continue;
                        };
                        let value = key.unwrap_or_else(|| "默认项".into());
                        let mut issue =
                            run.issue(loc, value.clone(), format!("unique in {}", group.label()));
                        issue.related_locations.push(previous.clone());
                        issue.explanation =
                            Some(format!("{} 中的 {value} 已在另一行配置。", group.label()));
                        issue.context.insert("group".into(), group.label());
                        issue.context.insert("element".into(), value);
                        if let Some(p) = pos {
                            issue.context.insert("index".into(), (p + 1).to_string());
                        }
                        run.issues.push(issue);
                    }
                }
            }
            return;
        }
        for (i, row) in view.visible_rows.iter().enumerate() {
            if self
                .fields
                .iter()
                .any(|f| view.field_error(row.row_index, f).is_some())
            {
                continue;
            }
            let Some(DataValue::Array(left)) = resolved_data_value(view, i, field) else {
                continue;
            };
            if let Check::Contains(expected) = self.check {
                let Some(DataValue::Scalar(value)) = resolved_data_value(view, i, &self.fields[1])
                else {
                    continue;
                };
                let pos = left
                    .iter()
                    .position(|v| matches!(&v.value,DataValue::Scalar(s) if s==value));
                if pos.is_some() != expected {
                    let path = pos.map_or_else(|| field.clone(), |p| format!("{field}[{p}]"));
                    let action = if expected { "包含" } else { "排除" };
                    let key = canonical_scalar(value);
                    let mut issue = run.issue(
                        run.location(i, &path),
                        key.clone(),
                        format!("{action} {key}"),
                    );
                    issue.explanation = Some(format!(
                        "{field} 应{action} {} 的值 {key}。",
                        self.fields[1]
                    ));
                    issue.context.insert("element".into(), key);
                    if let Some(p) = pos {
                        issue.context.insert("index".into(), (p + 1).to_string());
                    }
                    issue
                        .related_locations
                        .push(run.location(i, &self.fields[1]));
                    run.issues.push(issue);
                }
                continue;
            }
            if let Check::Set { disjoint } = self.check {
                let Some(DataValue::Array(right)) = resolved_data_value(view, i, &self.fields[1])
                else {
                    continue;
                };
                let right = right
                    .iter()
                    .enumerate()
                    .rev()
                    .filter_map(|(n, v)| match &v.value {
                        DataValue::Scalar(s) => Some((canonical_scalar(s), n)),
                        _ => None,
                    })
                    .collect::<HashMap<_, _>>();
                let mut seen = HashSet::new();
                let mut conflicts = Vec::new();
                let mut locations = Vec::new();
                for (p, v) in left.iter().enumerate() {
                    let DataValue::Scalar(s) = &v.value else {
                        continue;
                    };
                    let key = canonical_scalar(s);
                    if right.contains_key(&key) == disjoint && seen.insert(key.clone()) {
                        locations.push(run.location(i, &format!("{field}[{p}]")));
                        if let Some(j) = right.get(&key) {
                            locations.push(run.location(i, &format!("{}[{j}]", self.fields[1])));
                        }
                        conflicts.push(key);
                    }
                }
                if !conflicts.is_empty() {
                    let text = conflicts.join(", ");
                    let op = if disjoint { "disjoint" } else { "subset" };
                    let mut issue = run.issue(
                        locations.remove(0),
                        text.clone(),
                        format!("{field} {op} {}", self.fields[1]),
                    );
                    issue.related_locations = locations;
                    issue
                        .context
                        .extend([("conflicts".into(), text.clone()), ("op".into(), op.into())]);
                    issue.explanation = Some(if disjoint {
                        format!("两列同时包含 {text}。")
                    } else {
                        format!("{} 缺少 {text}。", self.fields[1])
                    });
                    issue.hint = Some(
                        if disjoint {
                            "核对冲突项，每项只保留在一个列表。"
                        } else {
                            "核对左列选项是否都在右列允许范围内。"
                        }
                        .into(),
                    );
                    run.issues.push(issue);
                }
                continue;
            }
            let Some(lengths) = self
                .fields
                .iter()
                .map(|f| match resolved_data_value(view, i, f) {
                    Some(DataValue::Array(a)) => Some(a.len()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if lengths.iter().any(|n| *n != left.len()) {
                let text = self
                    .fields
                    .iter()
                    .zip(lengths)
                    .map(|(f, n)| format!("{f}={n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut issue =
                    run.issue(run.location(i, field), text.clone(), "equal lengths".into());
                issue.code = crate::diagnostic::code::CF_VALIDATION_SAME_LENGTH.into();
                issue.explanation = Some(format!("各列数量不一致，{text}。"));
                issue.context.insert("lengths".into(), text);
                issue
                    .context
                    .insert("length_rule".into(), run.meta.kind.clone());
                issue
                    .related_locations
                    .extend(self.fields[1..].iter().map(|f| run.location(i, f)));
                run.issues.push(issue);
                continue;
            }
            let Check::Pair(op) = self.check else {
                continue;
            };
            let Some(DataValue::Array(right)) = resolved_data_value(view, i, &self.fields[1])
            else {
                continue;
            };
            for (p, (a, b)) in left.iter().zip(right).enumerate() {
                let (DataValue::Scalar(a), DataValue::Scalar(b)) = (&a.value, &b.value) else {
                    continue;
                };
                let ord = match (a, b) {
                    (ScalarValue::UInt(x), ScalarValue::UInt(y)) => x.cmp(y),
                    (ScalarValue::Int(x), ScalarValue::UInt(y)) => {
                        i128::from(*x).cmp(&i128::from(*y))
                    }
                    (ScalarValue::UInt(x), ScalarValue::Int(y)) => {
                        i128::from(*x).cmp(&i128::from(*y))
                    }
                    (ScalarValue::Int(x), ScalarValue::Int(y)) => x.cmp(y),
                    (ScalarValue::Float(x), ScalarValue::Float(y)) => {
                        let Some(ord) = x.partial_cmp(y) else {
                            continue;
                        };
                        ord
                    }
                    _ => canonical_scalar(a).cmp(&canonical_scalar(b)),
                };
                if op.matches(ord) {
                    continue;
                }
                let (a, b) = (canonical_scalar(a), canonical_scalar(b));
                let mut issue = run.issue(
                    run.location(i, &format!("{field}[{p}]")),
                    a.clone(),
                    format!("{} {b}", op.as_str()),
                );
                issue
                    .related_locations
                    .push(run.location(i, &format!("{}[{p}]", self.fields[1])));
                issue.explanation = Some(format!(
                    "第 {} 项不满足 {field} ({a}) {} {} ({b})。",
                    p + 1,
                    op.as_str(),
                    self.fields[1]
                ));
                issue.hint = Some("核对对应项的数值与两列的排列顺序。".into());
                issue.context.extend([
                    ("index".into(), (p + 1).to_string()),
                    ("left_value".into(), a),
                    ("right_value".into(), b),
                    ("op".into(), op.as_str().into()),
                ]);
                run.issues.push(issue);
            }
        }
    }
}
