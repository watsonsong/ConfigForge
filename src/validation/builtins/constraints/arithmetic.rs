// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::super::common::{
    ScalarFieldKind, field_visible, optional_string, optional_string_array, parent_missing,
    resolved_data_value, scalar_field_kind, validate_allowed_params, validator_field,
};
use super::{Run, invalid};
use crate::{
    Result,
    data::{DataValue, ScalarValue},
    meta::{LinkedTableMeta, ValidatorMeta},
};

enum Op {
    Sum,
    Product,
    Difference,
}
pub(super) struct Spec {
    fields: Vec<String>,
    op: Op,
    add: Option<String>,
    min: i128,
    max: i128,
}
const KIND: &str = "arithmetic";

impl Spec {
    pub(super) fn compile(meta: &ValidatorMeta, table: &LinkedTableMeta<'_>) -> Result<Self> {
        validate_allowed_params(KIND, meta)?;
        let fields = optional_string_array(meta, KIND, "fields")?.unwrap_or_default();
        if fields.len() < 2 {
            return Err(invalid(KIND, "fields", "at least two integer fields"));
        }
        let add = optional_string(meta, KIND, "add_field")?;
        for path in fields.iter().chain(&add) {
            if scalar_field_kind(validator_field(table, KIND, path)?) != Some(ScalarFieldKind::Int)
            {
                return Err(invalid(KIND, path, "an integer field"));
            }
        }
        let op = match optional_string(meta, KIND, "op")?
            .as_deref()
            .unwrap_or("sum")
        {
            "sum" => Op::Sum,
            "product" => Op::Product,
            "difference" => Op::Difference,
            _ => return Err(invalid(KIND, "op", "sum, product or difference")),
        };
        let bound = |key: &str| {
            meta.params
                .get(key)
                .map(|v| {
                    v.as_integer()
                        .map(i128::from)
                        .ok_or_else(|| invalid(KIND, key, "an integer"))
                })
                .transpose()
        };
        let (min, max) = (bound("min")?, bound("max")?);
        if (min.is_none() && max.is_none()) || min.zip(max).is_some_and(|(a, b)| a > b) {
            return Err(invalid(
                KIND,
                "min/max",
                "at least one bound with min <= max",
            ));
        }
        Ok(Self {
            fields,
            op,
            add,
            min: min.unwrap_or(i128::MIN),
            max: max.unwrap_or(i128::MAX),
        })
    }
    pub(super) fn validate(&self, run: &mut Run<'_, '_, '_>) {
        let paths = || self.fields.iter().chain(&self.add);
        if paths().any(|p| !field_visible(run.view, p, run.tags)) {
            return;
        }
        for i in 0..run.view.visible_rows.len() {
            if paths().any(|p| parent_missing(run.view, i, p)) {
                continue;
            }
            let read = |p: &str| match resolved_data_value(run.view, i, p) {
                Some(DataValue::Scalar(ScalarValue::Int(n))) => Ok(i128::from(*n)),
                _ => Err(format!("missing integer {p}")),
            };
            let result = (|| {
                let mut acc = read(&self.fields[0])?;
                for path in &self.fields[1..] {
                    let n = read(path)?;
                    acc = match self.op {
                        Op::Sum => acc.checked_add(n),
                        Op::Product => acc.checked_mul(n),
                        Op::Difference => acc.checked_sub(n),
                    }
                    .ok_or("integer overflow")?;
                }
                if let Some(path) = &self.add {
                    acc = acc.checked_add(read(path)?).ok_or("integer overflow")?;
                }
                Ok::<_, String>(acc)
            })();
            let actual = match result {
                Ok(n) if (self.min..=self.max).contains(&n) => continue,
                Ok(n) => n.to_string(),
                Err(message) => message,
            };
            run.issues.push(run.issue(
                run.location(i, &self.fields[0]),
                actual,
                format!("{}..={}", self.min, self.max),
            ));
        }
    }
}
