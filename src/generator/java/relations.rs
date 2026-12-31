// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{types::JavaNames, validation_error};
use crate::Result;
use crate::generator::ir::CodeRelationCardinality;
use crate::generator::{CodeField, CodeModel, CodeTable, CodeWriterLike};

pub(super) fn render_relation_members(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    model: &CodeModel,
    names: &JavaNames,
) -> Result<()> {
    if !table.has_relations() {
        return Ok(());
    }
    content.raw("\n");
    for relation in table.relations() {
        let foreign_key = relation.foreign_key;
        let cache = names.relation_cache_field_name(foreign_key)?;
        match relation.cardinality {
            CodeRelationCardinality::One | CodeRelationCardinality::OptionalOne => {
                content.raw_fmt(format_args!("        private volatile int {cache} = -1;\n"));
            }
            CodeRelationCardinality::Many => {
                content.raw_fmt(format_args!("        private volatile int[] {cache};\n"));
            }
        }
    }
    content.raw("\n");
    let row_type = names.row_type_name(&table.name)?;
    for relation in table.relations() {
        let foreign_key = relation.foreign_key;
        let (target_table, target_index) = relation
            .resolve(model)
            .map_err(|error| validation_error(error.message()))?;
        let method = names.relation_function_name(foreign_key)?;
        let cache = names.relation_cache_field_name(foreign_key)?;
        let target_row = names.row_type_name(&target_table.name)?;
        let target_getter = names.getter_name(&target_table.name)?;
        let target_index_lookup = names.index_row_index_function_name(target_index)?;
        let args = foreign_key
            .fields
            .iter()
            .map(|field| relation_arg(field, names))
            .collect::<Result<Vec<_>>>()?
            .join(", ");
        match relation.cardinality {
            CodeRelationCardinality::One => {
                content.raw_fmt(format_args!(
                    "        public {target_row} {method}(GameDataAccess data) {{\n            if ({cache} >= 0) {{\n                return data.{target_getter}().rowAt({cache});\n            }}\n            int targetIndex = data.{target_getter}().{target_index_lookup}({args});\n            if (targetIndex < 0) {{\n                throw new ConfigForgeRuntimeException(\"Missing relation target for {row_type}.{method}\");\n            }}\n            synchronized (this) {{ if ({cache} < 0) {cache} = targetIndex; }}\n            return data.{target_getter}().rowAt({cache});\n        }}\n\n"
                ));
            }
            CodeRelationCardinality::OptionalOne => {
                let guard = relation
                    .key_plan()
                    .optional_key_fields
                    .into_iter()
                    .map(|field| Ok(format!("{}() == null", names.getter_name(&field.name)?)))
                    .collect::<Result<Vec<_>>>()?
                    .join(" || ");
                content.raw_fmt(format_args!(
                    "        public {target_row} {method}(GameDataAccess data) {{\n"
                ));
                if !guard.is_empty() {
                    content.raw_fmt(format_args!(
                        "            if ({guard}) {{\n                return null;\n            }}\n"
                    ));
                }
                content.raw_fmt(format_args!(
                    "            if ({cache} >= 0) {{\n                return data.{target_getter}().rowAt({cache});\n            }}\n            int targetIndex = data.{target_getter}().{target_index_lookup}({args});\n            if (targetIndex < 0) {{\n                throw new ConfigForgeRuntimeException(\"Missing relation target for {row_type}.{method}\");\n            }}\n            synchronized (this) {{ if ({cache} < 0) {cache} = targetIndex; }}\n            return data.{target_getter}().rowAt({cache});\n        }}\n\n"
                ));
            }
            CodeRelationCardinality::Many => {
                let field = foreign_key.fields.first().ok_or_else(|| {
                    validation_error(format!(
                        "foreign key `{}` has no source fields",
                        foreign_key.name
                    ))
                })?;
                let getter = names.getter_name(&field.name)?;
                content.raw_fmt(format_args!(
                    "        public List<{target_row}> {method}(GameDataAccess data) {{\n            if ({cache} == null) {{\n                List<Integer> indexes = new ArrayList<>();\n                for (long key : {getter}()) {{\n                    int targetIndex = data.{target_getter}().{target_index_lookup}(key);\n                    if (targetIndex >= 0) {{\n                        indexes.add(targetIndex);\n                    }}\n                }}\n                int[] resolved = new int[indexes.size()];\n                for (int index = 0; index < resolved.length; index++) {{\n                    resolved[index] = indexes.get(index);\n                }}\n                synchronized (this) {{ if ({cache} == null) {cache} = resolved; }}\n            }}\n            List<{target_row}> result = new ArrayList<>({cache}.length);\n            for (int targetIndex : {cache}) {{\n                result.add(data.{target_getter}().rowAt(targetIndex));\n            }}\n            return Collections.unmodifiableList(result);\n        }}\n\n"
                ));
            }
        }
    }
    Ok(())
}

fn relation_arg(field: &CodeField, names: &JavaNames) -> Result<String> {
    Ok(format!("{}()", names.getter_name(&field.name)?))
}
