// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::options::JavaCodegenOptions;
use super::types::JavaNames;
use crate::Result;
use crate::code_artifact::LazyLoadStep;
use crate::generator::{CodeModel, CodeTable, CodeTableKind, CodeWriterLike};

pub(super) fn render_object_loader(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
) -> Result<()> {
    let row_type = names.row_type_name(&table.name)?;
    if let Some(revision) = table.schema_revision {
        content.raw_fmt(format_args!(
            "    private static final long {}_EXPECTED_SCHEMA_REVISION = Long.parseUnsignedLong(\"{revision}\");\n",
            names.type_name(&table.name)?.to_uppercase()
        ));
        content.raw("\n");
    }
    content.raw_fmt(format_args!(
        "    private static {} load{}(ConfigForgeRuntimeDataLoader loader) {{\n",
        row_type,
        names.type_name(&table.name)?
    ));
    let revision_constant = format!(
        "{}_EXPECTED_SCHEMA_REVISION",
        names.type_name(&table.name)?.to_uppercase()
    );
    content.raw_fmt(format_args!(
        "        ConfigForgeRuntimeDataReader reader = loader.open({:?});\n",
        table.data_file
    ));
    content.raw("        try {\n");
    if table.schema_revision.is_some() {
        content.raw_fmt(format_args!(
            "            Long schemaRevision = reader.schemaRevision();\n            if (schemaRevision != null && schemaRevision.longValue() != {revision_constant}) {{\n                throw new ConfigForgeRuntimeException(\"Schema revision mismatch for '{}' expected \" + {revision_constant} + \", got \" + schemaRevision);\n            }}\n",
            table.data_file
        ));
    }
    content.raw_fmt(format_args!(
        "            {row_type} value = {}(reader);\n",
        names.read_type_function_name(&format!("{}_row", table.name))?
    ));
    content.raw("            reader.ensureExhausted();\n");
    content.raw("            return value;\n");
    content.raw("        } catch (RuntimeException error) {\n");
    content.raw_fmt(format_args!(
        "            throw new ConfigForgeRuntimeException(\"Failed to load object '{}'\", error);\n",
        table.data_file
    ));
    content.raw("        }\n");
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_game_data_class(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    names: &JavaNames,
    options: &JavaCodegenOptions,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    content.raw_fmt(format_args!(
        "    public static{} class {} implements GameDataAccess {{\n",
        final_modifier,
        names.game_data_class_name()
    ));
    let loading = model.loading_plan();
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "        private final {} {};\n",
            java_table_data_type(table, names)?,
            names.field_name(&table.name)?
        ));
    }
    content.raw_fmt(format_args!(
        "\n        private {}(\n",
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "            {} {}{}\n",
            java_table_data_type(table, names)?,
            names.local_name(&table.name)?,
            comma
        ));
    }
    content.raw("        ) {\n");
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "            this.{} = {};\n",
            names.field_name(&table.name)?,
            names.local_name(&table.name)?
        ));
    }
    content.raw("        }\n");
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "\n        @Override\n        public {} {}() {{ return {}; }}\n",
            java_table_data_type(table, names)?,
            names.getter_name(&table.name)?,
            names.field_name(&table.name)?
        ));
    }
    content.raw("\n        public void linkAll() {\n");
    for table in model.tables.iter().filter(|table| table.has_relations()) {
        match table.kind {
            CodeTableKind::Collection => content.raw_fmt(format_args!(
                "            {}.link(this);\n",
                names.field_name(&table.name)?
            )),
            CodeTableKind::Object => {
                for relation in table.relations() {
                    let foreign_key = relation.foreign_key;
                    content.raw_fmt(format_args!(
                        "            {}.{}(this);\n",
                        names.field_name(&table.name)?,
                        names.relation_function_name(foreign_key)?
                    ));
                }
            }
        }
    }
    content.raw("        }\n");
    content.raw_fmt(format_args!(
        "\n        private static {} fromLoaded(\n",
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "            {} {}{}\n",
            java_table_data_type(table, names)?,
            names.local_name(&table.name)?,
            comma
        ));
    }
    content.raw_fmt(format_args!(
        "        ) {{\n            {} data = new {}(\n",
        names.game_data_class_name(),
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "                {}{}\n",
            names.local_name(&table.name)?,
            comma
        ));
    }
    content
        .raw("            );\n            data.linkAll();\n            return data;\n        }\n");
    content.raw_fmt(format_args!(
        "\n        public static {} load(ConfigForgeRuntimeDataLoader loader) {{\n",
        names.game_data_class_name()
    ));
    content.raw("            return fromLoaded(\n");
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        let load_expr = java_table_load_expression(table, names, "loader")?;
        content.raw_fmt(format_args!("                {load_expr}{comma}\n"));
    }
    content.raw("            );\n");
    content.raw("        }\n");
    content.raw_fmt(format_args!(
        "\n        public static {} loadLazy(ConfigForgeRuntimeDataLoader loader) {{\n            return new {}(loader);\n        }}\n",
        names.lazy_game_data_class_name(),
        names.lazy_game_data_class_name()
    ));
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_lazy_game_data_class(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    names: &JavaNames,
    options: &JavaCodegenOptions,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    content.raw_fmt(format_args!(
        "    public static{} class {} implements GameDataAccess {{\n",
        final_modifier,
        names.lazy_game_data_class_name()
    ));
    content.raw("        private final ConfigForgeRuntimeDataLoader loader;\n");
    let loading = model.loading_plan();
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "        private {} {};\n",
            java_table_data_type(table, names)?,
            names.field_name(&table.name)?
        ));
    }
    content.raw_fmt(format_args!(
        "\n        public {}(ConfigForgeRuntimeDataLoader loader) {{\n            if (loader == null) {{\n                throw new ConfigForgeRuntimeException(\"LazyGameData requires a runtime data loader\");\n            }}\n            this.loader = loader;\n        }}\n",
        names.lazy_game_data_class_name()
    ));
    for table in loading.tables() {
        let data_type = java_table_data_type(table, names)?;
        let field_name = names.field_name(&table.name)?;
        let getter = names.getter_name(&table.name)?;
        let load_expr = java_table_load_expression(table, names, "loader")?;
        content.raw_fmt(format_args!("\n        @Override\n        public synchronized {data_type} {getter}() {{\n            if ({field_name} != null) {{\n                return {field_name};\n            }}\n"));
        for step in LazyLoadStep::ON_MISS {
            match step {
                LazyLoadStep::LoadAndValidate => content.raw_fmt(format_args!(
                    "            {data_type} loaded = {load_expr};\n"
                )),
                LazyLoadStep::Publish => {
                    content.raw_fmt(format_args!("            {field_name} = loaded;\n"))
                }
            }
        }
        content.raw("            return loaded;\n        }\n");
    }
    content.raw_fmt(format_args!(
        "\n        public {} preloadAll() {{\n            return {}.fromLoaded(\n",
        names.game_data_class_name(),
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "                {}(){}\n",
            names.getter_name(&table.name)?,
            comma
        ));
    }
    content.raw("            );\n        }\n");
    content.raw("    }\n\n");
    Ok(())
}

pub(super) fn render_game_data_access_interface(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    names: &JavaNames,
) -> Result<()> {
    content.raw("    public interface GameDataAccess {\n");
    for table in &model.tables {
        content.raw_fmt(format_args!(
            "        {} {}();\n",
            java_table_data_type(table, names)?,
            names.getter_name(&table.name)?
        ));
    }
    content.raw("    }\n\n");
    Ok(())
}

fn java_table_data_type(table: &CodeTable, names: &JavaNames) -> Result<String> {
    match table.kind {
        CodeTableKind::Object => names.row_type_name(&table.name),
        CodeTableKind::Collection => names.repository_type_name(&table.name),
    }
}

fn java_table_load_expression(
    table: &CodeTable,
    names: &JavaNames,
    loader: &str,
) -> Result<String> {
    match table.kind {
        CodeTableKind::Collection => Ok(format!(
            "{}.load({loader})",
            names.repository_type_name(&table.name)?
        )),
        CodeTableKind::Object => Ok(format!("load{}({loader})", names.type_name(&table.name)?)),
    }
}
