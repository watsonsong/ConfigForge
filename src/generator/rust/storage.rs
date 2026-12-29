// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::RustNames;
use crate::{
    Result,
    code_artifact::{CodeIndex, CodeModel, CodeWriterLike},
    meta::IndexMeta,
};

// Membership and row order determine bucket compatibility. A weight column
// affects the cumulative values, but never the underlying row handles.
fn compatible(a: &CodeIndex, b: &CodeIndex) -> bool {
    a.unique == b.unique
        && a.dense == b.dense
        && a.ordered == b.ordered
        && a.inverted == b.inverted
        && a.interval == b.interval
        && a.fields == b.fields
        && a.filter == b.filter
        && a.order_by == b.order_by
}

pub(super) fn plan(model: &mut CodeModel) {
    for table in &mut model.tables {
        for i in 0..table.indexes.len() {
            let (previous, tail) = table.indexes.split_at_mut(i);
            let index = &mut tail[0];
            index.storage_owner = previous
                .iter()
                .find(|other| compatible(index, other))
                .map(|other| other.name.clone());
            if index.prefix_sum {
                index.prefix_owner = previous
                    .iter()
                    .find(|other| {
                        other.prefix_sum && other.weight == index.weight && compatible(index, other)
                    })
                    .map(|other| other.name.clone());
            }
        }
    }
}

pub(super) fn prefix_name(index: &CodeIndex, names: &RustNames<'_>) -> Result<String> {
    Ok(format!(
        "prefix_{}",
        names.field_name(index.prefix_owner.as_deref().unwrap_or(&index.name))?
    ))
}

pub(super) fn dense_init(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    let field = names.field_name(&index.fields[0].name)?;
    let error = format!("dense index {} spans too many slots", index.name);
    let ratio = IndexMeta::DENSE_MAX_RATIO;
    let cap = IndexMeta::DENSE_MAX_SLOTS;
    out.raw_fmt(format_args!(
        r#"        let mut {storage} = {{
            let mut low = rows.first().map_or(0, |row| i128::from(row.{field}));
            let mut high = low;
            for row in &rows {{
                let value = i128::from(row.{field});
                low = low.min(value);
                high = high.max(value);
            }}
            let span = if rows.is_empty() {{ 0 }} else {{ high - low + 1 }};
            if span > rows.len().saturating_mul({ratio}).min({cap}) as i128 {{
                return Err(RuntimeDataError::schema_mismatch({error:?}.to_owned()));
            }}
            (low, vec![usize::MAX; span as usize])
        }};
"#
    ));
    Ok(())
}

pub(super) fn dense_insert(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    let field = names.field_name(&index.fields[0].name)?;
    let error = format!("duplicate unique index {}", index.name);
    out.raw_fmt(format_args!("            {{
                let slot = &mut {storage}.1[(i128::from(row.{field}) - {storage}.0) as usize];
                if *slot != usize::MAX {{ return Err(RuntimeDataError::schema_mismatch({error:?}.to_owned())); }}
                *slot = row_index;
            }}\n"));
    Ok(())
}

// A weighted row belongs to at most one bucket. Its original handle can
// therefore address the prefix directly, without a second key map.
pub(super) fn build_prefix(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    let prefix = prefix_name(index, names)?;
    let Some(weight) = &index.weight else {
        return Ok(());
    };
    let field = names.field_name(weight)?;
    out.raw_fmt(format_args!(
        r#"        let mut {prefix} = vec![0_i64; rows.len()];
        for ids in {storage}.values() {{
            let mut total = 0_i64;
            for &i in ids {{
                let Some(weight) = i64::try_from(rows[i].{field}).ok() else {{ break }};
                if weight <= 0 {{ break; }}
                let Some(next) = total.checked_add(weight) else {{ break }};
                total = next;
                {prefix}[i] = total;
            }}
        }}
"#
    ));
    Ok(())
}

pub(super) fn prefix_methods(
    out: &mut impl CodeWriterLike,
    index: &CodeIndex,
    names: &RustNames<'_>,
    params: &str,
    draw: &str,
    row: &str,
) -> Result<()> {
    let storage = names.index_storage_name(index)?;
    let prefix = prefix_name(index, names)?;
    let [total, choose, _] = names.weighted_names(index)?;
    let key = names.rust_lookup_key(index)?;
    out.raw_fmt(format_args!(
        r#"    pub fn {total}(&self, {params}) -> Option<i64> {{
        let ids = self.{storage}.get(&{key})?;
        let total = self.{prefix}[*ids.last()?];
        (total > 0).then_some(total)
    }}

    pub fn {choose}(&self, {params}, {draw}: impl FnOnce(i64) -> i64) -> Option<&{row}> {{
        let ids = self.{storage}.get(&{key})?;
        let total = self.{prefix}[*ids.last()?];
        if total == 0 {{ return None; }}
        let ticket = {draw}(total);
        if !(0..total).contains(&ticket) {{ return None; }}
        let pos = ids.partition_point(|&i| self.{prefix}[i] <= ticket);
        self.rows.get(*ids.get(pos)?)
    }}

"#
    ));
    Ok(())
}
