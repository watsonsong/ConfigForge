// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::data::ScalarValue;
use std::fmt;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) enum Mode {
    Int,
    Float,
    DateTime,
    UnixSeconds,
    UnixMillis,
}

// All endpoints in a group are compiled to one domain. Only finite floats
// enter the ordering, and integer ranks never pass through f64.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) enum Point {
    Int(i64),
    Float(f64),
    Time(OffsetDateTime),
    Unix(i64),
}

impl Mode {
    fn integer(self, value: i64) -> Option<Point> {
        match self {
            Self::Int => Some(Point::Int(value)),
            Self::UnixSeconds | Self::UnixMillis => {
                let scale = if self == Self::UnixSeconds {
                    1_000_000_000
                } else {
                    1_000_000
                };
                OffsetDateTime::from_unix_timestamp_nanos(i128::from(value) * scale).ok()?;
                Some(Point::Unix(value))
            }
            _ => None,
        }
    }

    pub(super) fn parse(self, value: &ScalarValue) -> Option<Point> {
        match value {
            ScalarValue::Int(i) => self.integer(*i),
            ScalarValue::Float(n) if self == Self::Float && n.is_finite() => Some(Point::Float(*n)),
            ScalarValue::String(text) if self == Self::DateTime => parse_time(text),
            _ => None,
        }
    }

    pub(super) fn limit(self, value: &crate::ConfigValue) -> Option<Point> {
        match self {
            Self::DateTime => parse_time(value.as_str()?),
            Self::Float => {
                let n = value.as_float().or_else(|| {
                    value
                        .as_integer()
                        .and_then(super::super::super::numeric::Number::exact_float)
                })?;
                n.is_finite().then_some(Point::Float(n))
            }
            _ => self.integer(value.as_integer()?),
        }
    }

    pub(super) fn expected(self) -> &'static str {
        match self {
            Self::Int => "an integer",
            Self::Float => "a finite number",
            Self::DateTime => "RFC 3339 with explicit offset and up to 9 fractional digits",
            Self::UnixSeconds => "Unix seconds within the supported date range",
            Self::UnixMillis => "Unix milliseconds within the supported date range",
        }
    }
}

fn parse_time(text: &str) -> Option<Point> {
    // Reject precision loss instead of silently rounding two distinct endpoints.
    if !matches!(text.as_bytes().get(10), Some(b'T' | b't'))
        || text
            .split_once('.')
            .is_some_and(|(_, tail)| tail.bytes().take_while(u8::is_ascii_digit).count() > 9)
    {
        return None;
    }
    let time = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    Some(Point::Time(time))
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(i) | Self::Unix(i) => i.fmt(f),
            Self::Float(v) => v.fmt(f),
            Self::Time(t) => f.write_str(&t.format(&Rfc3339).map_err(|_| fmt::Error)?),
        }
    }
}
