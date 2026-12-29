// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::RustNames;
use crate::{
    Result,
    code_artifact::{CodeIndex, CodeWriterLike},
    meta::IndexValue,
};

pub(super) fn insert(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    if !index.filter.is_empty() {
        let terms = index
            .filter
            .iter()
            .map(|(name, value)| {
                let literal = match value {
                    IndexValue::Bool(v) => v.to_string(),
                    IndexValue::Int(v) => v.to_string(),
                    IndexValue::String(v) => format!("{v:?}"),
                };
                Ok(format!("row.{} == {literal}", names.field_name(name)?))
            })
            .collect::<Result<Vec<_>>>()?;
        out.raw_fmt(format_args!("            if {} {{\n", terms.join(" && ")));
    }
    if index.inverted {
        let field = names.field_name(&index.fields[0].name)?;
        out.raw_fmt(format_args!(
            "            for value in &row.{field} {{
                let bucket = {storage}.entry(value.clone()).or_insert_with(Vec::new);
                if bucket.last() != Some(&row_index) {{ bucket.push(row_index); }}
            }}\n"
        ));
    } else {
        let key = names.rust_key_expr(index)?;
        out.raw_fmt(format_args!(
            "            {storage}.entry({key}).or_insert_with(Vec::new).push(row_index);\n"
        ));
    }
    if !index.filter.is_empty() {
        out.raw("            }\n");
    }
    Ok(())
}

pub(super) fn build_interval(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let Some(interval) = &index.interval else {
        return Ok(());
    };
    let storage = names.index_storage_name(index)?;
    let start = names.field_name(&interval.start.name)?;
    let end = names.field_name(&interval.end)?;
    let invalid = if interval.closed { ">" } else { ">=" };
    let error = format!("invalid interval in {}", index.name);
    out.raw_fmt(format_args!(
        "        for group in {storage}.values_mut() {{
            group.sort_by_key(|&i| rows[i].{start});
            if group.iter().any(|&i| rows[i].{start} {invalid} rows[i].{end}) {{
                return Err(RuntimeDataError::schema_mismatch({error:?}.to_owned()));
            }}
"
    ));
    if !interval.allow_overlap {
        let overlap = if interval.closed { ">=" } else { ">" };
        let error = format!("overlapping intervals in {}", index.name);
        out.raw_fmt(format_args!("            if group.windows(2).any(|pair| rows[pair[0]].{end} {overlap} rows[pair[1]].{start}) {{
                return Err(RuntimeDataError::schema_mismatch({error:?}.to_owned()));
            }}
"));
    }
    out.raw("        }\n");
    Ok(())
}

pub(super) fn render_interval(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
    row: &str,
    params: &str,
    args: &[String],
) -> Result<()> {
    let Some(interval) = &index.interval else {
        return Ok(());
    };
    let start = names.field_name(&interval.start.name)?;
    let end = names.field_name(&interval.end)?;
    let ty = names.rust_field_type(&interval.start)?;
    let storage = names.index_storage_name(index)?;
    let key = if args.len() == 1 {
        args[0].clone()
    } else {
        format!("({})", args.join(", "))
    };
    let cmp = if interval.closed { "<=" } else { "<" };
    let body = format!(
        "        let ids = self.{storage}.get(&{key}).map(Vec::as_slice).unwrap_or_default();
        let pos = ids.partition_point(|&i| self.rows[i].{start} <= point);"
    );
    if interval.allow_overlap {
        let name = names.query_name(index, "iter_active")?;
        out.raw_fmt(format_args!(
            "    pub fn {name}(&self{params}, point: {ty}) -> impl Iterator<Item=&{row}> + Clone {{
{body}
        ids[..pos].iter().map(move |&i| &self.rows[i]).filter(move |row| point {cmp} row.{end})
    }}\n\n"
        ));
    } else {
        let name = names.query_name(index, "match")?;
        out.raw_fmt(format_args!(
            "    pub fn {name}(&self{params}, point: {ty}) -> Option<&{row}> {{
{body}
        let row = &self.rows[*ids[..pos].last()?];
        (point {cmp} row.{end}).then_some(row)
    }}\n\n"
        ));
    }
    Ok(())
}

// Preserve surviving ticket order after removing the entire winning group.
pub(super) fn exclusion(
    index: &CodeIndex,
    names: &RustNames<'_>,
    weight: &str,
) -> Result<(String, String)> {
    if index.distinct_by.is_empty() {
        return Ok((String::new(), format!("total -= row.{weight} as i64;")));
    }
    let fields = index
        .distinct_by
        .iter()
        .map(|n| names.field_name(n))
        .collect::<Result<Vec<_>>>()?;
    let refs = fields
        .iter()
        .map(|f| format!("&item.{f}"))
        .collect::<Vec<_>>()
        .join(", ");
    let same = fields
        .iter()
        .map(|f| format!("item.{f} == row.{f}"))
        .collect::<Vec<_>>()
        .join(" && ");
    Ok((
        format!(
            "if rows.clone().map(|item| ({refs},)).collect::<std::collections::HashSet<_>>().len() < count {{ return None; }}"
        ),
        format!(
            "total -= row.{weight} as i64;
            candidates.retain(|item| {{
                if {same} {{ total -= item.{weight} as i64; false }} else {{ true }}
            }});"
        ),
    ))
}
