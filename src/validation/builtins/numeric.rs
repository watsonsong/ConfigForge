// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::common::{
    ScalarFieldKind, resolved_data_value, scalar_field_kind, validator_config_error,
};
use crate::{
    data::{DataValue, ScalarValue},
    meta::ValidatorMeta,
    validation::ExportTableView,
};
use std::{cmp::Ordering, fmt};

/// Finite scalar or TOML bound. Keep integer comparisons independent of f64 precision.
#[derive(Debug, Clone, Copy)]
pub(super) enum Number {
    Int(i64),
    UInt(u64),
    Float(f64),
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(i) => i.fmt(f),
            Self::UInt(i) => i.fmt(f),
            Self::Float(v) => v.fmt(f),
        }
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.partial_cmp(other) == Some(Ordering::Equal)
    }
}

impl PartialOrd for Number {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (*self, *other) {
            (Self::UInt(a), Self::UInt(b)) => Some(a.cmp(&b)),
            (Self::UInt(a), Self::Int(b)) => Some(i128::from(a).cmp(&i128::from(b))),
            (Self::UInt(i), Self::Float(f)) => Some(
                i128::from(i)
                    .cmp(&(f as i128))
                    .then(0.0_f64.partial_cmp(&f.fract())?),
            ),
            (_, Self::UInt(_)) => other.partial_cmp(self).map(Ordering::reverse),
            (Self::Int(a), Self::Int(b)) => Some(a.cmp(&b)),
            (Self::Float(a), Self::Float(b)) => a.partial_cmp(&b),
            // The cast saturates outside i128, still strictly beyond every i64.
            (Self::Int(i), Self::Float(f)) => Some(
                i128::from(i)
                    .cmp(&(f as i128))
                    .then(0.0_f64.partial_cmp(&f.fract())?),
            ),
            (Self::Float(_), Self::Int(_)) => other.partial_cmp(self).map(Ordering::reverse),
        }
    }
}

impl Number {
    pub(super) fn checked_add(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::UInt(a), Self::UInt(b)) => a.checked_add(b).map(Self::UInt),
            (Self::UInt(a), Self::Int(b)) | (Self::Int(b), Self::UInt(a)) => {
                a.checked_add_signed(b).map(Self::UInt)
            }
            (Self::Int(a), Self::Int(b)) => a.checked_add(b).map(Self::Int),
            (Self::Float(a), Self::Float(b)) if (a + b).is_finite() => Some(Self::Float(a + b)),
            _ => None,
        }
    }

    pub(super) fn within(self, target: Self, epsilon: Self) -> bool {
        if epsilon == Self::Int(0) {
            return self == target;
        }
        match (self, target) {
            (Self::UInt(i), Self::Float(f)) | (Self::Float(f), Self::UInt(i)) => {
                mixed_within(i.into(), f, epsilon)
            }
            (Self::UInt(_), _) | (_, Self::UInt(_)) => self == target,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => Self::Float((a - b).abs()) <= epsilon,
            (Self::Float(f), Self::Int(i)) | (Self::Int(i), Self::Float(f)) => {
                mixed_within(i.into(), f, epsilon)
            }
        }
    }

    pub(super) fn exact_float(i: i64) -> Option<f64> {
        let f = i as f64;
        (Self::Int(i) == Self::Float(f)).then_some(f)
    }
}

/// Orient the distance as i - f >= 0. Compare i <= f + epsilon
/// without rounding either the integer or the sum at a tolerance boundary.
fn mixed_within(i: i128, f: f64, epsilon: Number) -> bool {
    let (i, f) = if i < f as i128 || (i == f as i128 && f.fract() > 0.0) {
        (-i, -f)
    } else {
        (i, f)
    };
    let (whole, frac) = match epsilon {
        Number::Int(n) => (i128::from(n), 0.0),
        Number::UInt(n) => (i128::from(n), 0.0),
        Number::Float(e) => {
            // At this scale even one ULP exceeds the full range of i64.
            if e >= i128::MAX as f64 || -f >= i128::MAX as f64 {
                return e > -f || (e == -f && i <= 0);
            }
            (e as i128, e.fract())
        }
    };
    let boundary = (f as i128).saturating_add(whole);
    match i.cmp(&boundary) {
        Ordering::Less => true,
        Ordering::Equal => f.fract() >= -frac,
        // A carry is possible only for positive fractions. Subtract the larger
        // fraction from one so the comparison at exactly one stays exact.
        Ordering::Greater => i == boundary + 1 && f.fract().min(frac) >= 1.0 - f.fract().max(frac),
    }
}

pub(super) fn verified_number(
    view: &ExportTableView<'_, '_>,
    index: usize,
    field: &crate::meta::LinkedFieldMeta<'_>,
    raw: &str,
) -> Result<Option<Number>, ()> {
    let path = &field.meta.name;
    match crate::data::typed_value::parse_scalar_field_value(
        &view.table.name,
        index + 1,
        path,
        field,
        raw,
    ) {
        Ok(ScalarValue::Int(n)) => Ok(Some(Number::Int(n))),
        Ok(ScalarValue::UInt(n)) => Ok(Some(Number::UInt(n))),
        Ok(ScalarValue::Float(n)) => Ok(Some(Number::Float(n))),
        _ => Err(()),
    }
}
pub(super) fn numeric_field(
    view: &ExportTableView<'_, '_>,
    index: usize,
    path: &str,
) -> Result<Option<Number>, ()> {
    match resolved_data_value(view, index, path) {
        Some(DataValue::Scalar(ScalarValue::UInt(i))) => Ok(Some(Number::UInt(*i))),
        Some(DataValue::Scalar(ScalarValue::Int(i))) => Ok(Some(Number::Int(*i))),
        Some(DataValue::Scalar(ScalarValue::Float(f))) if f.is_finite() => {
            Ok(Some(Number::Float(*f)))
        }
        Some(_) => Err(()),
        None => {
            // Unprepared views may only have raw cells. Respect the declared domain.
            let raw = view.raw_cell(index, path).unwrap_or_default();
            if raw.trim().is_empty() {
                return Ok(None);
            }
            if view.has_verified_scalars() {
                // Reuse the resolver's signed/unsigned split, including values above i64::MAX.
                let field = view.meta.field(path).ok_or(())?;
                return verified_number(view, index, field, raw);
            }
            match view.meta.field(path).and_then(scalar_field_kind) {
                Some(ScalarFieldKind::Int) => raw.parse().ok().map(Number::Int),
                Some(ScalarFieldKind::Float) => raw
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(Number::Float),
                _ => None,
            }
            .map(Some)
            .ok_or(())
        }
    }
}

pub(super) fn optional_numeric(
    meta: &ValidatorMeta,
    kind: &str,
    key: &str,
) -> crate::Result<Option<Number>> {
    let Some(value) = meta.params.get(key) else {
        return Ok(None);
    };
    if let Some(n) = value
        .as_str()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|n| *n > i64::MAX as u64)
    {
        return Ok(Some(Number::UInt(n)));
    }
    if let Some(value) = value.as_integer() {
        return Ok(Some(Number::Int(value)));
    }
    if let Some(value) = value.as_float()
        && value.is_finite()
    {
        return Ok(Some(Number::Float(value)));
    }
    Err(validator_config_error(
        kind,
        format!("validator `{kind}` parameter `{key}` must be finite integer or float"),
        value.to_string(),
        "finite integer or float",
        "Use a finite numeric value for this validator parameter.",
    ))
}

#[cfg(test)]
mod tests {
    use super::Number::{self, Float, Int};

    #[test]
    fn mixed_comparisons_keep_signed_extremes_and_fractional_parts() {
        let big = 1_i64 << 53;
        assert!(Int(big + 1) > Float(big as f64));
        assert!(Float(-(big as f64)) > Int(-big - 1));
        assert!(Int(i64::MAX) < Float(2_f64.powi(63)));
        assert_eq!(Int(i64::MIN), Float(-2_f64.powi(63)));
        assert!(Int(0) > Float(-0.25));
        assert!(Int(0) < Float(0.25));
        assert_eq!(Int(0), Float(-0.0));
        assert_eq!(Number::exact_float(big + 1), None);
        assert_eq!(Number::exact_float(big + 2), Some((big + 2) as f64));
    }

    #[test]
    fn tolerance_and_overflow() {
        let big = 1_i64 << 53;
        assert!(!Int(big + 1).within(Float(big as f64), Float(0.5)));
        assert!(Int(big + 1).within(Float(big as f64), Int(1)));
        assert!(!Int(1).within(Float(f64::MAX), Float(1e100)));
        assert!(!Int(big + 1).within(Float(0.0), Int(big)));
        assert!(!Int(0).within(Float(-0.75), Float(0.74)));
        assert!(Int(1).within(Float(0.75), Float(0.25)));
        assert!(!Int(-1).within(Float(-0.75), Float(0.24999999999999997)));
        assert!(!Int(-1).within(Float(f64::MAX), Float(f64::MAX)));
        assert!(Float(0.1 + 0.2).within(Float(0.3), Float(1e-12)));
        assert_eq!(Int(i64::MIN).checked_add(Int(-1)), None);
        assert_eq!(Float(f64::MAX).checked_add(Float(f64::MAX)), None);
    }
}
