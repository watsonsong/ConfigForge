// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::RustNames;
use crate::{
    Result,
    code_artifact::{CodeIndex, CodeWriterLike},
};

const ORDERED: &[&str] = &[
    "first",
    "last",
    "lower_bound",
    "upper_bound",
    "floor",
    "ceil",
    "prev",
    "next",
    "range",
];

pub(super) fn prefixes(index: &CodeIndex) -> Vec<&'static str> {
    let mut methods = Vec::new();
    if index.ordered || !index.order_by.is_empty() {
        methods.extend_from_slice(ORDERED);
    }
    if let Some(interval) = &index.interval {
        methods.push(if interval.allow_overlap {
            "iter_active"
        } else {
            "match"
        });
    }
    if !index.unique && !index.fields.is_empty() {
        methods.push("random");
    }
    if index.weight.is_some() {
        methods.extend(["choose_filtered", "choose_unique"]);
    }
    methods
}

fn tuple(parts: Vec<String>) -> String {
    if parts.len() == 1 {
        parts.join("")
    } else {
        format!("({})", parts.join(", "))
    }
}

// Compare borrowed components, including strings, without allocating lookup keys.
fn sort_key(index: &CodeIndex, names: &RustNames<'_>, source: &str, bound: bool) -> Result<String> {
    let columns: Vec<_> = if index.ordered {
        index.fields.iter().map(|f| (f, false)).collect()
    } else {
        index.order_by.iter().map(|(f, d)| (f, *d)).collect()
    };
    let mut parts = Vec::new();
    for (i, (field, desc)) in columns.iter().enumerate() {
        let value = if !bound {
            format!("&{source}.{}", names.field_name(&field.name)?)
        } else if columns.len() == 1 {
            format!("&{source}")
        } else {
            format!("&{source}.{i}")
        };
        parts.push(if *desc {
            format!("std::cmp::Reverse({value})")
        } else {
            value
        });
    }
    Ok(tuple(parts))
}

pub(super) fn build(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    if index.ordered {
        let key = sort_key(index, names, "rows[i]", false)?;
        // Each equal-key bucket preserves input order even when HashMap traversal varies.
        let ids = if index.filter.is_empty() {
            "(0..rows.len())".to_owned()
        } else {
            format!("{storage}.values().flatten().copied()")
        };
        out.raw_fmt(format_args!("        let mut sorted_{storage}: Vec<usize> = {ids}.collect();\n        sorted_{storage}.sort_by_key(|&i| {key});\n"));
    } else if !index.order_by.is_empty() {
        let key = sort_key(index, names, "rows[i]", false)?;
        out.raw_fmt(format_args!(
            "        for group in {storage}.values_mut() {{ group.sort_by_key(|&i| {key}); }}\n"
        ));
    }
    Ok(())
}

pub(super) fn render(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
    row: &str,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    let args = (0..index.fields.len())
        .map(|i| format!("key{i}"))
        .collect::<Vec<_>>();
    let params = index
        .fields
        .iter()
        .zip(&args)
        .map(|(f, arg)| Ok(format!(", {arg}: {}", names.rust_field_type(f)?)))
        .collect::<Result<String>>()?;
    super::advanced::render_interval(out, index, names, row, &params, &args)?;
    if !index.unique && !index.fields.is_empty() {
        let iter = names.index_iter_name(index)?;
        let random = names.query_name(index, "random")?;
        let call = args.join(", ");
        out.raw_fmt(format_args!(r#"    pub fn {random}(&self{params}, draw: impl FnOnce(usize) -> usize) -> Option<&{row}> {{
        let mut rows = self.{iter}({call});
        let n = rows.len();
        if n == 0 {{ return None; }}
        rows.nth(draw(n))
    }}

"#));
        if let Some(weight) = &index.weight {
            let weight = names.field_name(weight)?;
            let [_, _, sum] = names.weighted_names(index)?;
            let filtered = names.query_name(index, "choose_filtered")?;
            let (precheck, remove) = super::advanced::exclusion(index, names, &weight)?;
            let unique = names.query_name(index, "choose_unique")?;
            out.raw_fmt(format_args!(r#"    pub fn {filtered}(&self{params}, mut keep: impl FnMut(&{row}) -> bool, draw: impl FnOnce(i64) -> i64) -> Option<&{row}> {{
        let candidates: Vec<_> = self.{iter}({call}).filter(|row| keep(row)).collect();
        let total = Self::{sum}(candidates.iter().copied())?;
        let mut ticket = draw(total);
        if !(0..total).contains(&ticket) {{ return None; }}
        candidates.into_iter().find(|row| {{
            ticket -= row.{weight} as i64;
            ticket < 0
        }})
    }}

    pub fn {unique}(&self{params}, count: usize, mut draw: impl FnMut(i64) -> i64) -> Option<Vec<&{row}>> {{
        if count == 0 {{ return Some(Vec::new()); }}
        let rows = self.{iter}({call});
        if count > rows.len() {{ return None; }}
        {precheck}
        let mut total = Self::{sum}(rows.clone())?;
        let mut candidates: Vec<_> = rows.collect();
        let mut chosen = Vec::with_capacity(count);
        for _ in 0..count {{
            let mut ticket = draw(total);
            if !(0..total).contains(&ticket) {{ return None; }}
            let hit = candidates.iter().position(|row| {{
                ticket -= row.{weight} as i64;
                ticket < 0
            }})?;
            let row = candidates.remove(hit);
            {remove}
            chosen.push(row);
        }}
        Some(chosen)
    }}

"#));
        }
    }
    if !index.ordered && index.order_by.is_empty() {
        return Ok(());
    }
    let (params, slice, ty) = if index.ordered {
        (
            String::new(),
            format!("self.sorted_{storage}.as_slice()"),
            names.rust_key_type(index)?,
        )
    } else {
        let ty = tuple(
            index
                .order_by
                .iter()
                .map(|(f, _)| names.rust_field_type(f))
                .collect::<Result<_>>()?,
        );
        (
            params,
            format!(
                "self.{storage}.get(&{}).map(Vec::as_slice).unwrap_or_default()",
                tuple(args)
            ),
            ty,
        )
    };
    let key = sort_key(index, names, "self.rows[i]", false)?;
    let lower = sort_key(index, names, "lower", true)?;
    let upper = sort_key(index, names, "upper", true)?;
    for &op in ORDERED {
        let name = names.query_name(index, op)?;
        let mut signature = format!("    pub fn {name}(&self{params}");
        if !matches!(op, "first" | "last") {
            signature.push_str(&format!(", lower: {ty}"));
        }
        if op == "range" {
            signature.push_str(&format!(", upper: {ty}"));
        }
        let result = if matches!(op, "range" | "lower_bound" | "upper_bound") {
            format!("impl ExactSizeIterator<Item = &{row}> + Clone")
        } else {
            format!("Option<&{row}>")
        };
        out.raw_fmt(format_args!(
            "{signature}) -> {result} {{\n        let ids = {slice};\n"
        ));
        if !matches!(op, "first" | "last") {
            let cmp = if matches!(op, "floor" | "next" | "upper_bound") {
                "<="
            } else {
                "<"
            };
            out.raw_fmt(format_args!(
                "        let pos = ids.partition_point(|&i| {key} {cmp} {lower});\n"
            ));
        }
        let expr = match op {
            "range" => {
                out.raw_fmt(format_args!(
                    "        let end = ids.partition_point(|&i| {key} < {upper});\n"
                ));
                "ids[pos..end.max(pos)].iter().map(move |&i| &self.rows[i])"
            }
            "lower_bound" | "upper_bound" => "ids[pos..].iter().map(move |&i| &self.rows[i])",
            "first" => "ids.first().map(|&i| &self.rows[i])",
            "last" => "ids.last().map(|&i| &self.rows[i])",
            "floor" | "prev" => "ids[..pos].last().map(|&i| &self.rows[i])",
            _ => "ids.get(pos).map(|&i| &self.rows[i])",
        };
        out.raw_fmt(format_args!("        {expr}\n    }}\n\n"));
    }
    Ok(())
}
