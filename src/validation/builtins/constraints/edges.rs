// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        ComparisonKey, ScalarFieldKind, linked_field, nested, optional_bool, optional_string,
        required_string, resolved_data_value, scalar_field_kind, validate_allowed_params,
    },
    compare::CompareOp,
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Run, invalid};
use crate::{
    Result,
    data::DataValue,
    meta::{LinkedField, LinkedTableMeta, PrimitiveFieldType as P, ValidatorMeta},
    validation::{ExportTableView, key_policy::canonical_scalar},
};
use std::collections::{HashMap, HashSet};

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key {
    table: String,
    groups: GroupByConfig,
    key: String,
    field: String,
}
struct Compare {
    left: String,
    right: String,
    op: CompareOp,
    kind: ScalarFieldKind,
    skip: bool,
}
pub(super) struct Spec {
    key: Key,
    ignore_missing: bool,
    compare: Option<Compare>,
}
struct Edge {
    from: usize,
    pos: usize,
    to: Option<usize>,
    source: String,
    target: String,
    group: usize,
}
#[derive(Default)]
struct Index {
    edges: Vec<Edge>,
    pairs: HashSet<(usize, usize)>,
    groups: Vec<String>,
    invalid: HashSet<usize>,
    duplicates: Vec<(usize, usize)>,
}
#[derive(Default)]
pub(in crate::validation) struct Cache(HashMap<Key, Index>);

impl Key {
    fn build(&self, view: &ExportTableView<'_, '_>) -> Index {
        let mut index = Index::default();
        for (group, rows) in GroupedRows::from_table_view(view, &self.groups).iter() {
            let id = index.groups.len();
            index.groups.push(group.label());
            let mut nodes = HashMap::new();
            let mut ambiguous = HashSet::new();
            let mut incomplete = false;
            let mut sources = vec![];
            for row in rows {
                let i = row.visible_row_index;
                if !self.groups.valid_row(view, i) {
                    continue;
                }
                let Some(DataValue::Scalar(s)) = resolved_data_value(view, i, &self.key) else {
                    incomplete = true;
                    continue;
                };
                let key = canonical_scalar(s);
                let first = *nodes.entry(key.clone()).or_insert(i);
                if first != i {
                    index.duplicates.push((i, first));
                    ambiguous.insert(key);
                    continue;
                }
                sources.push((i, key));
            }
            for (i, source) in sources {
                if ambiguous.contains(&source) {
                    continue;
                }
                if view
                    .field_error(view.visible_rows[i].row_index, &self.field)
                    .is_some()
                {
                    index.invalid.insert(i);
                    continue;
                }
                let Some(DataValue::Array(values)) = resolved_data_value(view, i, &self.field)
                else {
                    index.invalid.insert(i);
                    continue;
                };
                let mut seen = HashSet::new();
                for (pos, v) in values.iter().enumerate() {
                    let DataValue::Scalar(s) = &v.value else {
                        continue;
                    };
                    let target = canonical_scalar(s);
                    if ambiguous.contains(&target) || !seen.insert(target.clone()) {
                        continue;
                    }
                    let to = nodes.get(&target).copied();
                    if let Some(j) = to {
                        index.pairs.insert((i, j));
                    } else if incomplete {
                        continue;
                    }
                    index.edges.push(Edge {
                        from: i,
                        pos,
                        to,
                        source: source.clone(),
                        target,
                        group: id,
                    });
                }
            }
        }
        index
    }
}

impl Spec {
    pub(super) fn compile(m: &ValidatorMeta, t: &LinkedTableMeta<'_>) -> Result<Self> {
        let k = m.kind.as_str();
        validate_allowed_params(k, m)?;
        let inner;
        let (params, compare) = if k == "cross_table_compare" {
            if m.params.contains_key("relation") {
                return Err(invalid(k, "edges", "exactly one of edges or relation"));
            }
            inner = nested(m, "edges", &["group_by", "field", "key", "missing"])?;
            let left = required_string(m, k, "left")?;
            let right = required_string(m, k, "right")?;
            let a = linked_field(t, k, &left)?;
            let b = linked_field(t, k, &right)?;
            let kind = scalar_field_kind(a)
                .filter(|ty| ty.is_comparable() && a.linked_field == b.linked_field)
                .ok_or_else(|| invalid(k, "left/right", "matching comparable scalar fields"))?;
            let op = CompareOp::parse(&required_string(m, k, "op")?)
                .ok_or_else(|| invalid(k, "op", "comparison operator"))?;
            (
                &inner,
                Some(Compare {
                    left,
                    right,
                    kind,
                    op,
                    skip: optional_bool(m, k, "skip_if_either_empty")?.unwrap_or(true),
                }),
            )
        } else {
            (m, None)
        };
        let key = required_string(params, k, "key")?;
        let field = required_string(params, k, "field")?;
        let node = linked_field(t, k, &key)?;
        if scalar_field_kind(node).is_none()
            || matches!(node.linked_field, LinkedField::Primitive(P::Float))
            || !matches!(&linked_field(t,k,&field)?.linked_field,LinkedField::List(e) if **e==node.linked_field)
        {
            return Err(invalid(
                k,
                "key/field",
                "a non-floating scalar key and matching list",
            ));
        }
        let ignore_missing = match optional_string(params, k, "missing")?.as_deref() {
            None | Some("error") => false,
            Some("ignore") => true,
            _ => return Err(invalid(k, "missing", "error or ignore")),
        };
        Ok(Self {
            key: Key {
                table: t.meta.name.clone(),
                groups: GroupByConfig::checked(params, t)?,
                key,
                field,
            },
            ignore_missing,
            compare,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>, cache: &mut Cache) {
        let key = &self.key;
        if !run.operands_visible(
            key.groups
                .names()
                .chain([key.key.as_str(), key.field.as_str()]),
        ) {
            return;
        }
        if let Some(c) = &self.compare
            && !run.operands_visible([c.left.as_str(), c.right.as_str()].into_iter())
        {
            return;
        }
        let view = run.view;
        let index = cache
            .0
            .entry(key.clone())
            .or_insert_with(|| key.build(view));
        let identity = || {
            format!(
                "edges:{:?}:{}:{}",
                key.groups.names().collect::<Vec<_>>(),
                key.key,
                key.field
            )
        };
        {
            for &(i, j) in &index.duplicates {
                let mut issue = run.issue(
                    run.location(i, &key.key),
                    "duplicate node".into(),
                    "unique group key".into(),
                );
                issue.context.insert("structure".into(), identity());
                issue.related_locations.push(run.location(j, &key.key));
                issue.explanation = Some("同组节点编号重复，无法确定引用目标。".into());
                run.issues.push(issue);
            }
        }
        for edge in &index.edges {
            let i = edge.from;
            let path = format!("{}[{}]", key.field, edge.pos);
            let mut issue = match (edge.to, &self.compare) {
                (None, _) if self.ignore_missing => continue,
                (None, _) => {
                    let mut issue = run.issue(
                        run.location(i, &path),
                        edge.target.clone(),
                        "existing group node".into(),
                    );
                    issue.explanation = Some(format!("当前组找不到节点 {}。", edge.target));
                    issue
                }
                (Some(j), None) => {
                    if index.invalid.contains(&j) || index.pairs.contains(&(j, i)) {
                        continue;
                    }
                    let mut issue = run.issue(
                        run.location(i, &path),
                        edge.target.clone(),
                        format!("{} → {}", edge.target, edge.source),
                    );
                    issue.related_locations.push(run.location(j, &key.field));
                    issue.explanation = Some(format!(
                        "{} 指向 {}，对方未配置反向关系。",
                        edge.source, edge.target
                    ));
                    issue
                }
                (Some(j), Some(c)) => {
                    if i > j
                        && c.left == c.right
                        && matches!(c.op, CompareOp::Eq | CompareOp::Ne)
                        && index.pairs.contains(&(j, i))
                    {
                        continue;
                    }
                    if view
                        .field_error(view.visible_rows[i].row_index, &c.left)
                        .is_some()
                        || view
                            .field_error(view.visible_rows[j].row_index, &c.right)
                            .is_some()
                    {
                        continue;
                    }
                    let left = ComparisonKey::read(view, i, &c.left, c.kind);
                    let right = ComparisonKey::read(view, j, &c.right, c.kind);
                    if left.is_empty() || right.is_empty() {
                        if c.skip {
                            continue;
                        }
                    } else if left.partial_cmp(&right).is_none_or(|o| c.op.matches(o)) {
                        continue;
                    }
                    let mut issue = run.issue(
                        run.location(i, &c.left),
                        left.to_string(),
                        format!("{} {right}", c.op.as_str()),
                    );
                    issue.related_locations.push(run.location(j, &c.right));
                    issue.context.extend([
                        ("left_value".into(), left.to_string()),
                        ("right_value".into(), right.to_string()),
                        ("op".into(), c.op.as_str().into()),
                    ]);
                    issue.explanation = Some(format!(
                        "节点 {} 与 {} 的字段值不满足 {left} {} {right}。",
                        edge.source,
                        edge.target,
                        c.op.as_str()
                    ));
                    issue
                }
            };
            if edge.to.is_none() {
                issue.context.insert("structure".into(), identity());
            }
            issue.context.extend([
                ("source_key".into(), edge.source.clone()),
                ("target_key".into(), edge.target.clone()),
                ("group".into(), index.groups[edge.group].clone()),
            ]);
            run.issues.push(issue);
        }
    }
}
