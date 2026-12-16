// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::{
    common::{
        ScalarFieldKind, linked_field, optional_number, required_string, resolved_data_value,
        scalar_field_kind, validate_allowed_params,
    },
    table_common::{GroupByConfig, GroupedRows},
};
use super::{Run, invalid};
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    meta::{LinkedTableMeta, ValidatorMeta},
};

const KIND: &str = "weighted_sum";
pub(super) struct Spec {
    value: String,
    weight: String,
    grouping: GroupByConfig,
    initial: Sum,
}

#[derive(Clone, Copy)]
enum Sum {
    Integer {
        total: i64,
        equals: i64,
        tolerance: i64,
    },
    Float {
        total: f64,
        equals: f64,
        tolerance: f64,
    },
}

impl Sum {
    fn add(
        &mut self,
        value: &ScalarValue,
        weight: &ScalarValue,
    ) -> std::result::Result<(), &'static str> {
        match self {
            Self::Integer { total, .. } => {
                let (ScalarValue::Int(v), ScalarValue::Int(w)) = (value, weight) else {
                    return Err("integer operands");
                };
                if *w < 0 {
                    return Err("non-negative weight");
                }
                *total = v
                    .checked_mul(*w)
                    .and_then(|p| total.checked_add(p))
                    .ok_or("product and sum within i64 range")?;
            }
            Self::Float { total, .. } => {
                let number = |x: &ScalarValue| match x {
                    ScalarValue::Int(i) => super::super::numeric::Number::exact_float(*i)
                        .ok_or("integer exactly representable as float"),
                    ScalarValue::Float(f) if f.is_finite() => Ok(*f),
                    _ => Err("finite operands"),
                };
                let w = number(weight)?;
                if w < 0.0 {
                    return Err("non-negative weight");
                }
                let next = *total + number(value)? * w;
                if !next.is_finite() {
                    return Err("finite product and sum");
                }
                *total = next;
            }
        }
        Ok(())
    }

    fn mismatch(self) -> Option<(String, String)> {
        match self {
            Self::Integer {
                total,
                equals,
                tolerance,
            } if total.abs_diff(equals) > tolerance as u64 => {
                Some((total.to_string(), format!("{equals} ± {tolerance}")))
            }
            Self::Float {
                total,
                equals,
                tolerance,
            } if (total - equals).abs() > tolerance => {
                Some((total.to_string(), format!("{equals} ± {tolerance}")))
            }
            _ => None,
        }
    }
}

impl Spec {
    pub(super) fn compile(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params(KIND, meta)?;
        let value = required_string(meta, KIND, "value")?;
        let weight = required_string(meta, KIND, "weight")?;
        let mut integer = true;
        for name in [&value, &weight] {
            let kind = scalar_field_kind(linked_field(table, KIND, name)?)
                .filter(|k| k.is_numeric())
                .ok_or_else(|| invalid(KIND, name, "a numeric scalar"))?;
            integer &= kind == ScalarFieldKind::Int;
        }
        let initial = if integer {
            let int = |key: &str| {
                meta.params
                    .get(key)
                    .and_then(|v| v.as_integer())
                    .ok_or_else(|| invalid(KIND, key, "an integer"))
            };
            let equals = int("equals")?;
            let tolerance = if meta.params.contains_key("tolerance") {
                int("tolerance")?
            } else {
                0
            };
            if tolerance < 0 {
                return Err(invalid(KIND, "tolerance", "a non-negative integer"));
            }
            Sum::Integer {
                total: 0,
                equals,
                tolerance,
            }
        } else {
            let equals = optional_number(meta, KIND, "equals")?
                .ok_or_else(|| invalid(KIND, "equals", "a finite number"))?;
            let tolerance = optional_number(meta, KIND, "tolerance")?.unwrap_or_default();
            if tolerance < 0.0 {
                return Err(invalid(KIND, "tolerance", "a non-negative number"));
            }
            Sum::Float {
                total: 0.0,
                equals,
                tolerance,
            }
        };
        Ok(Self {
            value,
            weight,
            initial,
            grouping: GroupByConfig::compile(meta, table, KIND)?,
        })
    }

    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        if !run.operands_visible([self.value.as_str(), self.weight.as_str()].into_iter()) {
            return;
        }
        let groups = GroupedRows::from_table_view(run.view, &self.grouping);
        for (key, rows) in groups.iter() {
            let mut sum = self.initial;
            let mut invalid = false;
            for row in rows {
                let i = row.visible_row_index;
                if [&self.value, &self.weight]
                    .iter()
                    .any(|name| run.view.field_error(row.row_index, name).is_some())
                {
                    invalid = true;
                    continue;
                }
                let get = |name: &str| resolved_data_value(run.view, i, name);
                let (v, w) = (get(&self.value), get(&self.weight));
                let (field, other, actual, expected) = match (v, w) {
                    (Some(DataValue::Scalar(a)), Some(DataValue::Scalar(b))) => {
                        let Err(reason) = sum.add(a, b) else {
                            continue;
                        };
                        (
                            &self.weight,
                            &self.value,
                            format!("{} × {}", a.to_export_string(), b.to_export_string()),
                            reason,
                        )
                    }
                    (None, _) => (&self.value, &self.weight, "missing".into(), "numeric value"),
                    _ => (
                        &self.weight,
                        &self.value,
                        "missing".into(),
                        "numeric weight",
                    ),
                };
                invalid = true;
                let mut issue = run.issue(run.location(i, field), actual, expected.into());
                issue.related_locations.push(run.location(i, other));
                issue.context.insert("group".into(), key.label());
                run.issues.push(issue);
            }
            if !invalid && let Some((actual, expected)) = sum.mismatch() {
                let i = rows[0].visible_row_index;
                let mut issue = run.issue(
                    run.location(i, &self.value),
                    actual,
                    format!("{expected} in {}", key.label()),
                );
                issue.related_locations.push(run.location(i, &self.weight));
                issue.context.insert("group".into(), key.label());
                run.issues.push(issue);
            }
        }
    }
}
