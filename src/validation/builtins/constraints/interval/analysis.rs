// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::value::Point;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) enum Bounds {
    Closed,
    LeftClosed,
}

impl Bounds {
    pub(super) fn valid(self, start: Point, end: Point) -> bool {
        start < end || (self == Self::Closed && start == end)
    }
    pub(super) fn describe(self, start: Point, end: Point) -> String {
        format!(
            "[{start}, {end}{}",
            if self == Self::Closed { ']' } else { ')' }
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub start: Point,
    pub end: Point,
    pub first: usize,
    pub last: usize,
}

#[derive(Default)]
pub(super) struct Group {
    pub first_row: Option<usize>,
    pub invalid: bool,
    pub spans: Vec<Span>,
    pub overlaps: Vec<(usize, usize)>,
}

impl Group {
    // Merge connected spans while keeping the row that owns the furthest
    // endpoint. A nested interval must not hide conflicts with the outer one.
    pub(super) fn analyze(&mut self, bounds: Bounds) {
        let mut rows = std::mem::take(&mut self.spans);
        rows.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .expect("finite endpoints")
                .then(a.first.cmp(&b.first))
        });
        for row in rows {
            if let Some(previous) = self.spans.last_mut() {
                let overlaps = bounds.valid(row.start, previous.end);
                if overlaps {
                    self.overlaps.push((previous.last, row.first));
                }
                let adjacent = matches!((bounds,previous.end,row.start),
                    (Bounds::Closed,Point::Int(a),Point::Int(b)) if a.checked_add(1)==Some(b));
                if overlaps || row.start == previous.end || adjacent {
                    if row.end > previous.end {
                        previous.end = row.end;
                        previous.last = row.last;
                    }
                    continue;
                }
            }
            self.spans.push(row);
        }
    }

    // Walk the complement of the merged union inside the requested bounds.
    // With no explicit limits, only internal holes between rows count.
    pub(super) fn gaps(
        &self,
        bounds: Bounds,
        limits: Option<(Point, Point)>,
        mut emit: impl FnMut(String, Option<usize>, Option<usize>),
    ) {
        let closed = bounds == Bounds::Closed;
        let (min, max) = match limits {
            Some(limits) => limits,
            None => match (self.spans.first(), self.spans.last()) {
                (Some(first), Some(last)) => (first.start, last.end),
                _ => return,
            },
        };
        let mut cursor = min;
        let mut previous = None;
        for span in &self.spans {
            if !bounds.valid(min, span.end) {
                continue;
            }
            if !bounds.valid(span.start, max) {
                break;
            }
            if span.start > cursor
                && let Some(text) = hole(cursor, span.start, previous.is_none() || !closed, false)
            {
                emit(text, previous, Some(span.first));
            }
            if span.end >= max {
                return;
            }
            cursor = span.end;
            previous = Some(span.last);
        }
        if let Some(text) = hole(cursor, max, previous.is_none() || !closed, closed) {
            emit(text, previous, None);
        }
    }
}

fn hole(start: Point, end: Point, include_start: bool, include_end: bool) -> Option<String> {
    if let (Point::Int(a), Point::Int(b)) = (start, end) {
        let lo = if include_start { a } else { a.checked_add(1)? };
        let hi = if include_end { b } else { b.checked_sub(1)? };
        return (lo <= hi).then(|| format!("[{lo}, {hi}]"));
    }
    (start < end || (start == end && include_start && include_end)).then(|| {
        format!(
            "{}{start}, {end}{}",
            if include_start { '[' } else { '(' },
            if include_end { ']' } else { ')' }
        )
    })
}
