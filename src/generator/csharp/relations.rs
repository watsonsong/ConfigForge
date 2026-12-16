// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::types::CSharpNames;
use super::validation_error;
use crate::Result;
use crate::generator::ir::CodeRelationCardinality;
use crate::generator::{CodeModel, CodeTable, CodeWriterLike};

pub(super) fn render_row_relation_methods(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    model: &CodeModel,
    names: &CSharpNames,
) -> Result<()> {
    if !table.has_relations() {
        return Ok(());
    }
    let row_type = names.row_type_name(&table.name)?;
    content.raw_fmt(format_args!(
        "    public partial class {row_type}\n    {{\n"
    ));
    for relation in table.relations() {
        let foreign_key = relation.foreign_key;
        let cache = names.relation_cache_field_name(foreign_key)?;
        match relation.cardinality {
            CodeRelationCardinality::One | CodeRelationCardinality::OptionalOne => {
                content.raw_fmt(format_args!("        private int {cache} = -1;\n"));
            }
            CodeRelationCardinality::Many => {
                content.raw_fmt(format_args!("        private int[]? {cache};\n"));
            }
        }
    }
    content.raw("\n");
    for relation in table.relations() {
        let foreign_key = relation.foreign_key;
        let (target_table, target_index) = relation
            .resolve(model)
            .map_err(|error| validation_error(error.message()))?;
        let method = names.relation_function_name(foreign_key)?;
        let target_row = names.row_type_name(&target_table.name)?;
        let target_property = names.property_name(&target_table.name)?;
        let target_lookup = names.index_function_name(target_index)?;
        let args = foreign_key
            .fields
            .iter()
            .map(|field| {
                let prop = names.property_name(&field.name)?;
                if !field.required && names.is_value_type(&field.code_type) {
                    Ok(format!("{prop}.Value"))
                } else {
                    Ok(prop)
                }
            })
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        match relation.cardinality {
            CodeRelationCardinality::One => {
                content.raw_fmt(format_args!(
                    "        public {target_row} {method}(IGameDataAccess data)\n        {{\n            return data.{target_property}.{target_lookup}({args}) ?? throw new ConfigForgeRuntimeException(\"Missing relation target for {row_type}.{method}\");\n        }}\n\n"
                ));
            }
            CodeRelationCardinality::OptionalOne => {
                let guard = relation
                    .key_plan()
                    .optional_key_fields
                    .into_iter()
                    .map(|field| {
                        let prop = names.property_name(&field.name)?;
                        if names.is_value_type(&field.code_type) {
                            Ok(format!("!{prop}.HasValue"))
                        } else {
                            Ok(format!("{prop} is null"))
                        }
                    })
                    .collect::<Result<Vec<_>>>()?
                    .join(" || ");
                content.raw_fmt(format_args!(
                    "        public {target_row}? {method}(IGameDataAccess data)\n        {{\n"
                ));
                if !guard.is_empty() {
                    content.raw_fmt(format_args!(
                        "            if ({guard})\n            {{\n                return null;\n            }}\n"
                    ));
                }
                content.raw_fmt(format_args!(
                    "            return data.{target_property}.{target_lookup}({args});\n        }}\n\n"
                ));
            }
            CodeRelationCardinality::Many => {
                let field = foreign_key.fields.first().ok_or_else(|| {
                    validation_error(format!(
                        "foreign key `{}` has no source fields",
                        foreign_key.name
                    ))
                })?;
                let prop = names.property_name(&field.name)?;
                content.raw_fmt(format_args!(
                    "        public IReadOnlyList<{target_row}> {method}(IGameDataAccess data)\n        {{\n            var rows = new List<{target_row}>();\n            foreach (var key in {prop})\n            {{\n                var row = data.{target_property}.{target_lookup}(key);\n                if (row != null)\n                {{\n                    rows.Add(row);\n                }}\n            }}\n            return rows;\n        }}\n\n"
                ));
            }
        }
    }
    content.raw("    }\n\n");
    Ok(())
}
