// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::RustNames;
use crate::{
    Result,
    code_artifact::{CodeIndex, CodeModel, CodeTypeRef, CodeWriterLike},
    meta::LinkedMetaModel,
};

pub(super) struct Reverse {
    pub target: String,
    pub method: String,
    source: String,
    lookup: String,
    arguments: String,
    guard: String,
}

pub(super) fn plan(
    model: &mut CodeModel,
    meta: &LinkedMetaModel<'_>,
    names: &RustNames<'_>,
) -> Result<Vec<Reverse>> {
    let mut result = Vec::new();
    for source in &mut model.tables {
        let Some(raw) = meta.table(&source.name) else {
            continue;
        };
        for fk in &source.foreign_keys {
            let Some(method) = raw
                .foreign_keys
                .iter()
                .find(|r| r.name == fk.name)
                .and_then(|r| r.declared_at.reverse_field())
            else {
                continue;
            };
            let Some(target) = meta
                .table(&fk.target_table)
                .and_then(|t| t.index(&fk.target_index))
            else {
                continue;
            };
            let mut args = Vec::new();
            let mut guard = String::new();
            for field in &target.fields {
                let name = names.field_name(&field.meta.name)?;
                if field.meta.required {
                    args.push(format!("self.{name}.clone()"));
                } else {
                    guard.push_str(&format!("        let Some(value{}) = &self.{name} else {{ return Ok(Vec::new()); }};\n",args.len()));
                    args.push(format!("value{}.clone()", args.len()));
                }
            }
            let mut fields = fk.fields.clone();
            let inverted = if let [field] = fields.as_mut_slice()
                && let CodeTypeRef::List(item) = &field.code_type
            {
                field.code_type = item.as_ref().clone();
                true
            } else {
                false
            };
            // A filtered or sorted group would change membership or source order.
            let existing = source.indexes.iter().position(|idx| {
                !idx.unique
                    && idx.filter.is_empty()
                    && idx.order_by.is_empty()
                    && idx.interval.is_none()
                    && idx.inverted == inverted
                    && idx.fields == fields
            });
            let pos = existing.unwrap_or_else(|| {
                source.indexes.push(CodeIndex {
                    name: format!("by_reverse_{}", fk.name),
                    fields,
                    inverted,
                    ..Default::default()
                });
                source.indexes.len() - 1
            });
            result.push(Reverse {
                target: fk.target_table.clone(),
                method: names.reverse_name(method)?,
                source: source.name.clone(),
                lookup: names.index_function_name(&source.indexes[pos])?,
                arguments: args.join(", "),
                guard,
            });
        }
    }
    Ok(result)
}

impl Reverse {
    pub(super) fn render(
        &self,
        out: &mut impl CodeWriterLike,
        names: &RustNames<'_>,
    ) -> Result<()> {
        let row = names.row_type_name(&self.source)?;
        let repo = names.field_name(&self.source)?;
        out.raw_fmt(format_args!("    pub fn {}<'a>(&self, data: &'a impl GameDataAccess) -> RuntimeDataResult<Vec<&'a {row}>> {{
{}        Ok(data.{repo}()?.{}({}))
    }}\n\n",self.method,self.guard,self.lookup,self.arguments));
        Ok(())
    }
}
