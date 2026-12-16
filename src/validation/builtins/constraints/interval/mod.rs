// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod analysis;
mod value;

use super::super::{
    common::{
        ScalarFieldKind, linked_field, optional_string, required_string, scalar_field_kind,
        validate_allowed_params,
    },
    table_common::{GroupByConfig, GroupKey},
};
use super::{Rule, Run, ValidatorFactory, invalid};
use crate::{
    Result,
    data::DataValue,
    diagnostic::code,
    meta::{LinkedTableMeta, ValidatorMeta},
    validation::{ExportTableView, ValidationIssueLocation},
};
use analysis::{Bounds, Group, Span};
use std::collections::{BTreeMap, HashMap};
use value::{Mode, Point};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Input {
    table: String,
    start: String,
    end: String,
    mode: Mode,
}

pub(super) struct Spec {
    input: Input,
    bounds: Bounds,
    grouping: Option<GroupByConfig>,
    limits: Option<(Point, Point)>,
}

impl Spec {
    pub(super) fn compile(
        rule: Rule,
        meta: &ValidatorMeta,
        table: &LinkedTableMeta<'_>,
    ) -> Result<Self> {
        let kind = rule.kind();
        let date = matches!(rule, Rule::DateRange);
        let coverage = matches!(rule, Rule::Coverage);
        let allowed: &[&str] = if date {
            &["start", "end", "mode"]
        } else if coverage {
            &["start", "end", "mode", "bounds", "group_by", "min", "max"]
        } else {
            &["start", "end", "mode", "bounds", "group_by"]
        };
        validate_allowed_params(kind, meta, allowed)?;
        let start = required_string(meta, kind, "start")?;
        let end = required_string(meta, kind, "end")?;
        let left = scalar_field_kind(linked_field(table, kind, &start)?);
        let right = scalar_field_kind(linked_field(table, kind, &end)?);
        if start == end || left != right {
            return Err(invalid(
                kind,
                "start/end",
                "two distinct fields of the same type",
            ));
        }
        let mode = optional_string(meta, kind, "mode")?;
        let mode = match (
            mode.as_deref()
                .unwrap_or(if date { "datetime" } else { "numeric" }),
            left,
        ) {
            ("numeric", Some(ScalarFieldKind::Int)) if !date => Mode::Int,
            ("numeric", Some(ScalarFieldKind::Float)) if !date => Mode::Float,
            ("datetime", Some(ScalarFieldKind::String)) => Mode::DateTime,
            ("unix_seconds", Some(ScalarFieldKind::Int)) => Mode::UnixSeconds,
            ("unix_millis", Some(ScalarFieldKind::Int)) => Mode::UnixMillis,
            _ => {
                return Err(invalid(
                    kind,
                    "mode",
                    if date {
                        "datetime on string fields or unix_seconds/unix_millis on int fields"
                    } else {
                        "numeric on int/float, datetime on string or unix_seconds/unix_millis on int"
                    },
                ));
            }
        };
        let bounds = match optional_string(meta, kind, "bounds")?.as_deref() {
            Some("closed") => Bounds::Closed,
            Some("left_closed") | None => Bounds::LeftClosed,
            _ => return Err(invalid(kind, "bounds", "closed or left_closed")),
        };
        let limits = if coverage {
            let limit = |key: &str| {
                meta.params
                    .get(key)
                    .and_then(|v| mode.limit(v))
                    .ok_or_else(|| invalid(kind, key, mode.expected()))
            };
            let (lo, hi) = (limit("min")?, limit("max")?);
            if !bounds.valid(lo, hi) {
                return Err(invalid(
                    kind,
                    "min/max",
                    "a non-empty range in ascending order",
                ));
            }
            Some((lo, hi))
        } else {
            None
        };
        let grouping = if date {
            None
        } else {
            Some(GroupByConfig::compile(meta, table, kind)?)
        };
        Ok(Self {
            input: Input {
                table: table.meta.name.clone(),
                start,
                end,
                mode,
            },
            bounds,
            limits,
            grouping,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>, cache: &mut Cache) {
        let input = &self.input;
        if !run.operands_visible([input.start.as_str(), input.end.as_str()].into_iter()) {
            return;
        }
        let parsed = cache
            .inputs
            .entry(input.clone())
            .or_insert_with(|| Parsed::new(input, run.view));
        for (index, row) in parsed.rows.iter().enumerate() {
            let (field, actual, expected) = match row {
                Row::Invalid { field, actual } => (field, actual.clone(), input.mode.expected()),
                Row::Missing(field) => (field, "missing".into(), "both endpoints or neither"),
                Row::Valid(start, end) if !self.bounds.valid(*start, *end) => (
                    &input.end,
                    self.bounds.describe(*start, *end),
                    if self.bounds == Bounds::Closed {
                        "start <= end"
                    } else {
                        "start < end"
                    },
                ),
                _ => continue,
            };
            let mut issue = run.issue(run.location(index, field), actual, expected.into());
            if !matches!(run.rule, Rule::DateRange) {
                issue.code = code::CF_VALIDATION_INVALID_INTERVAL.into();
            }
            let other = if *field == input.start {
                &input.end
            } else {
                &input.start
            };
            issue.related_locations.push(run.location(index, other));
            // Multiple rules may use the same malformed endpoints. Prefer the
            // blocking issue, then the explicit date_range diagnostic.
            if let Some(&slot) = parsed.reported.get(&index) {
                let old = &mut run.issues[slot];
                if issue.severity < old.severity
                    || (issue.severity == old.severity && matches!(run.rule, Rule::DateRange))
                {
                    *old = issue;
                }
            } else {
                parsed.reported.insert(index, run.issues.len());
                run.issues.push(issue);
            }
        }
        let Some(grouping) = &self.grouping else {
            return;
        };
        let groups = parsed
            .groups
            .entry((self.bounds, grouping.clone()))
            .or_insert_with(|| analyze(run.view, &parsed.rows, self.bounds, grouping));
        for (key, group) in groups {
            let label = key.label();
            if matches!(run.rule, Rule::NoOverlap) {
                for &(earlier, later) in &group.overlaps {
                    let Row::Valid(a, b) = parsed.rows[later] else {
                        unreachable!()
                    };
                    let Row::Valid(c, d) = parsed.rows[earlier] else {
                        unreachable!()
                    };
                    let mut issue = run.issue(
                        run.location(later, &input.start),
                        self.bounds.describe(a, b),
                        format!("no overlap with {} in {label}", self.bounds.describe(c, d)),
                    );
                    issue.context.insert("group".into(), label.clone());
                    issue
                        .related_locations
                        .push(run.location(earlier, &input.end));
                    run.issues.push(issue);
                }
            } else if !group.invalid {
                group.gaps(self.bounds, self.limits, |text, previous, next| {
                    let location = if let Some(i) = next {
                        run.location(i, &input.start)
                    } else if let Some(i) = previous {
                        run.location(i, &input.end)
                    } else if let Some(i) = group.first_row {
                        run.location(i, &input.start)
                    } else {
                        ValidationIssueLocation {
                            table: Some(input.table.clone()),
                            field: Some(input.start.clone()),
                            ..Default::default()
                        }
                    };
                    let expected = self.limits.map_or_else(
                        || format!("continuous intervals in {label}"),
                        |(lo, hi)| {
                            format!("coverage of {} in {label}", self.bounds.describe(lo, hi))
                        },
                    );
                    let mut issue = run.issue(location, format!("uncovered {text}"), expected);
                    issue.context.insert("group".into(), label.clone());
                    issue.context.insert("gap".into(), text);
                    if let (Some(i), Some(_)) = (previous, next) {
                        issue.related_locations.push(run.location(i, &input.end));
                    }
                    run.issues.push(issue);
                });
            }
        }
    }
}

#[derive(Default)]
pub(in crate::validation) struct Cache {
    inputs: HashMap<Input, Parsed>,
}

#[derive(Default)]
struct Parsed {
    rows: Vec<Row>,
    reported: HashMap<usize, usize>,
    groups: HashMap<(Bounds, GroupByConfig), BTreeMap<GroupKey, Group>>,
}

enum Row {
    Empty,
    Failed,
    Missing(String),
    Invalid { field: String, actual: String },
    Valid(Point, Point),
}

impl Parsed {
    fn new(input: &Input, view: &ExportTableView<'_, '_>) -> Self {
        let rows = view
            .visible_rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                if view.visible_resolved_row(i).is_none()
                    || [&input.start, &input.end]
                        .iter()
                        .any(|f| view.field_error(row.row_index, f).is_some())
                {
                    return Row::Failed;
                }
                let get = |field: &str| view.resolved_value(i, field).map(|v| &v.value);
                let (a, b) = match (get(&input.start), get(&input.end)) {
                    (None, None) => return Row::Empty,
                    (None, _) => return Row::Missing(input.start.clone()),
                    (_, None) => return Row::Missing(input.end.clone()),
                    (Some(DataValue::Scalar(a)), Some(DataValue::Scalar(b))) => (a, b),
                    _ => return Row::Failed,
                };
                let Some(start) = input.mode.parse(a) else {
                    return Row::Invalid {
                        field: input.start.clone(),
                        actual: a.to_export_string(),
                    };
                };
                let Some(end) = input.mode.parse(b) else {
                    return Row::Invalid {
                        field: input.end.clone(),
                        actual: b.to_export_string(),
                    };
                };
                Row::Valid(start, end)
            })
            .collect();
        Self {
            rows,
            ..Default::default()
        }
    }
}

fn analyze(
    view: &ExportTableView<'_, '_>,
    rows: &[Row],
    bounds: Bounds,
    grouping: &GroupByConfig,
) -> BTreeMap<GroupKey, Group> {
    let mut groups = BTreeMap::<GroupKey, Group>::new();
    if grouping.is_empty() {
        groups.insert(GroupKey::WholeTable, Group::default());
    }
    for (i, row) in rows.iter().enumerate() {
        let group = groups.entry(grouping.key_for(view, i)).or_default();
        group.first_row.get_or_insert(i);
        match *row {
            Row::Valid(start, end) if bounds.valid(start, end) => group.spans.push(Span {
                start,
                end,
                first: i,
                last: i,
            }),
            Row::Empty => (),
            _ => group.invalid = true,
        }
    }
    for group in groups.values_mut() {
        group.analyze(bounds);
    }
    groups
}
