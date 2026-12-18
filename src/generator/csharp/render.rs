// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::adapter::render_standard_runtime_adapters;
use super::options::{CSharpCodegenOptions, validate_runtime_interface_options};
use super::relations::render_row_relation_methods;
use super::repository::{
    csharp_table_data_type, render_compound_key_type, render_game_data_access_interface,
    render_lazy_game_data_class, render_table_class,
};
use super::runtime::render_runtime_contract;
use super::symbols::validate_generated_symbols;
use super::types::CSharpNames;
use super::{CSharpCodeGenerator, LANGUAGE};
use crate::Result;
use crate::generator::ir::require_non_empty_index_fields;
use crate::generator::{
    CodeExportInput, CodeField, CodeFragmentPayload, CodeTable, CodeTableKind, CodeTypeRef,
    CodeWriterLike, I18nFunctionReturn, I18nMode, I18nOptions, ReaderShapePlan, build_code_model,
    write_file_header,
};

pub(super) fn render_csharp_code(
    generator: &CSharpCodeGenerator,
    content: &mut impl CodeWriterLike,
    input: &CodeExportInput<'_>,
) -> Result<()> {
    let options = input
        .target
        .options
        .language_options::<CSharpCodegenOptions>(LANGUAGE)?;
    validate_runtime_interface_options(&options)?;
    let names = CSharpNames::new(input, &options)?;
    let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
    require_non_empty_index_fields(&model)?;
    validate_generated_symbols(&model, &names)?;

    write_file_header(generator, content, input);
    content.newline();
    if options.nullable {
        content.raw("#nullable enable\n\n");
    }
    content.raw("using System;\nusing System.Collections.Generic;\n");
    render_custom_csharp_usings(content, &options.using);
    render_csharp_i18n_using(content, &input.target.options.i18n);
    content.raw("\n");
    content.raw_fmt(format_args!("namespace {}\n{{\n", names.namespace()));
    render_csharp_i18n_prelude(content, &input.target.options.i18n);
    render_runtime_contract(content, &model.enums, &names)?;
    if options.emit_runtime_adapters {
        render_standard_runtime_adapters(content);
    }
    let partial = if options.emit_partial { " partial" } else { "" };
    let class_modifier = format!("{}{}", names.access_modifier(), partial);

    for code_enum in &model.enums {
        content.raw_fmt(format_args!(
            "    {} enum {}\n    {{\n",
            names.access_modifier(),
            names.type_name(&code_enum.name)?
        ));
        for value in &code_enum.values {
            content.raw_fmt(format_args!(
                "        {},\n",
                names.enum_value_name(&value.name)?
            ));
        }
        content.raw("    }\n\n");
    }

    for code_struct in &model.structs {
        render_csharp_class(
            content,
            &class_modifier,
            &names.type_name(&code_struct.name)?,
            (&code_struct.fields, &code_struct.lookups),
            &names,
            &input.target.options.i18n,
            &code_struct.name,
        )?;
        render_read_method(
            content,
            &names.type_name(&code_struct.name)?,
            &code_struct.fields,
            &names,
        )?;
    }

    for table in &model.tables {
        for fragment in &table.fragments {
            if matches!(fragment.payload, CodeFragmentPayload::Struct { .. }) {
                continue;
            }
            render_csharp_class(
                content,
                &class_modifier,
                &names.fragment_type_name(&table.name, &fragment.name)?,
                (&fragment.fields, &[]),
                &names,
                &input.target.options.i18n,
                &format!("{}.{}", table.name, fragment.name),
            )?;
            render_read_method(
                content,
                &names.fragment_type_name(&table.name, &fragment.name)?,
                &fragment.fields,
                &names,
            )?;
        }
        render_csharp_row_class(
            content,
            names.access_modifier(),
            partial,
            &names.row_type_name(&table.name)?,
            table,
            &names,
            &input.target.options.i18n,
        )?;
        render_row_relation_methods(content, table, &model, &names)?;
        render_row_read_method(content, &names.row_type_name(&table.name)?, table, &names)?;
        if table.kind == CodeTableKind::Collection {
            for index in table.indexes.iter().filter(|index| index.fields.len() > 1) {
                render_compound_key_type(
                    content,
                    &table.name,
                    index,
                    names.access_modifier(),
                    &names,
                )?;
            }
            render_table_class(content, names.access_modifier(), partial, table, &names)?;
        }
    }

    render_game_data_access_interface(content, &model, names.access_modifier(), &names)?;

    content.raw_fmt(format_args!(
        "    {}{} class {} : IGameDataAccess\n    {{\n",
        names.access_modifier(),
        partial,
        names.game_data_class_name()
    ));
    let loading = model.loading_plan();
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "        public {} {} {{ get; }}\n",
            match table.kind {
                CodeTableKind::Object => names.row_type_name(&table.name)?,
                CodeTableKind::Collection => names.repository_type_name(&table.name)?,
            },
            names.property_name(&table.name)?
        ));
    }
    content.raw("\n        public void LinkAll()\n        {\n");
    for table in model.tables.iter().filter(|table| table.has_relations()) {
        if table.kind == CodeTableKind::Collection {
            content.raw_fmt(format_args!(
                "            {}.Link(this);\n",
                names.property_name(&table.name)?
            ));
        }
    }
    content.raw("        }\n");
    content.raw("\n        private GameData(\n");
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "            {} {}{}\n",
            match table.kind {
                CodeTableKind::Object => names.row_type_name(&table.name)?,
                CodeTableKind::Collection => names.repository_type_name(&table.name)?,
            },
            names.local_name(&table.name)?,
            comma
        ));
    }
    content.raw("        )\n        {\n");
    for table in loading.tables() {
        content.raw_fmt(format_args!(
            "            {} = {};\n",
            names.property_name(&table.name)?,
            names.local_name(&table.name)?
        ));
    }
    content.raw("        }\n\n");
    content.raw_fmt(format_args!(
        "        internal static {} FromLoaded(\n",
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "            {} {}{}\n",
            csharp_table_data_type(table, &names)?,
            names.local_name(&table.name)?,
            comma
        ));
    }
    content.raw_fmt(format_args!(
        "        )\n        {{\n            var data = new {}(\n",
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
    content.raw(
        "            );\n            data.LinkAll();\n            return data;\n        }\n\n",
    );
    content.raw_fmt(format_args!(
        "        public static {} Load(IConfigForgeRuntimeDataLoader loader)\n        {{\n            return FromLoaded(\n",
        names.game_data_class_name()
    ));
    for (table, last) in loading.arguments() {
        let comma = if last { "" } else { "," };
        content.raw_fmt(format_args!(
            "                {}.Load(loader){}\n",
            csharp_table_data_type(table, &names)?,
            comma
        ));
    }
    content.raw("            );\n        }\n    }\n\n");
    render_lazy_game_data_class(content, &model, names.access_modifier(), partial, &names)?;
    content.raw("}\n");
    Ok(())
}

fn render_csharp_i18n_using(content: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if !matches!(i18n.mode, I18nMode::GlobalFunction) {
        return;
    }
    if let Some(using) = i18n.csharp_using.as_deref() {
        let trimmed = using.trim();
        if trimmed.starts_with("using ") {
            content.raw(trimmed);
            if !trimmed.ends_with(';') {
                content.raw(";");
            }
            content.newline();
        } else {
            content.raw_fmt(format_args!("using {trimmed};\n"));
        }
    }
}

fn render_custom_csharp_usings(content: &mut impl CodeWriterLike, usings: &[String]) {
    for using in usings {
        content.raw_fmt(format_args!("using {};\n", using.trim()));
    }
}

fn render_csharp_i18n_prelude(content: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if matches!(i18n.mode, I18nMode::Generic) {
        content.raw(
            "    public interface ITextTranslator\n    {\n        string? Translate(string context, string text);\n    }\n\n",
        );
    }
}

fn render_csharp_class(
    content: &mut impl CodeWriterLike,
    class_modifier: &str,
    type_name: &str,
    (fields, lookups): (&[CodeField], &[crate::code_artifact::ir::MemberLookup]),
    names: &CSharpNames,
    i18n: &I18nOptions,
    text_context: &str,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "    {class_modifier} class {type_name}\n    {{\n"
    ));
    for field in fields {
        content.raw_fmt(format_args!(
            "        public {} {} {{ get; init; }}{}\n",
            names.csharp_field_type(field)?,
            names.property_name(&field.name)?,
            names.field_initializer(field)?
        ));
    }
    for lookup in lookups {
        let method = names.lookup_name(&lookup.name)?;
        if let Some(tag) = &lookup.discriminator {
            render_dispatch(content, lookup, tag, names)?;
            continue;
        }
        let row = names.row_type_name(&lookup.targets[0].table)?;
        let getter = names.index_function_name(&lookup.targets[0].index)?;
        let repo = names.property_name(&lookup.targets[0].table)?;
        content.raw_fmt(format_args!(
            "\n        public {row}? {method}(IGameDataAccess data)\n        {{\n"
        ));
        let args = render_lookup_args(content, lookup, names)?;
        content.raw_fmt(format_args!(
            "            return data.{repo}.{getter}({args});\n        }}\n"
        ));
    }
    render_csharp_text_helpers(content, text_context, fields, names, i18n)?;
    content.raw("    }\n\n");
    Ok(())
}

fn render_read_method(
    content: &mut impl CodeWriterLike,
    type_name: &str,
    fields: &[CodeField],
    names: &CSharpNames,
) -> Result<()> {
    let reader_shape = ReaderShapePlan::for_fields(fields);
    content.raw_fmt(format_args!(
        "    internal static partial class {type_name}Reader\n    {{\n        public static {type_name} Read(IConfigForgeRuntimeDataReader reader)\n        {{\n            reader.BeginRecord({});\n            try\n            {{\n                return new {type_name}\n                {{\n",
        reader_shape.optional_slot_count
    ));
    for read in reader_shape.field_reads() {
        content.raw_fmt(format_args!(
            "                    {} = {},\n",
            names.property_name(&read.field.name)?,
            names.read_field_expression(read)?
        ));
    }
    content.raw("                };\n            }\n            finally\n            {\n                reader.EndRecord();\n            }\n        }\n    }\n\n");
    Ok(())
}

fn render_csharp_row_class(
    content: &mut impl CodeWriterLike,
    access_modifier: &str,
    partial: &str,
    type_name: &str,
    table: &CodeTable,
    names: &CSharpNames,
    i18n: &I18nOptions,
) -> Result<()> {
    content.raw_fmt(format_args!(
        "    {access_modifier}{partial} class {type_name}\n    {{\n"
    ));
    for field in &table.fields {
        content.raw_fmt(format_args!(
            "        public {} {} {{ get; init; }}{}\n",
            names.csharp_field_type(field)?,
            names.property_name(&field.name)?,
            names.field_initializer(field)?
        ));
    }
    for fragment in &table.fragments {
        content.raw_fmt(format_args!(
            "        public {} {} {{ get; init; }} = new();\n",
            names.fragment_payload_type_name(table, fragment)?,
            names.property_name(&fragment.name)?
        ));
    }
    render_csharp_text_helpers(content, &table.name, &table.fields, names, i18n)?;
    if table.kind == CodeTableKind::Object {
        content.raw_fmt(format_args!(
            "\n        internal const string DataFile = {:?};\n",
            table.data_file
        ));
        if let Some(revision) = table.schema_revision {
            content.raw_fmt(format_args!(
                "        internal const ulong ExpectedSchemaRevision = {revision}UL;\n"
            ));
        }
        content.raw_fmt(format_args!(
            "\n        internal static {type_name} Load(IConfigForgeRuntimeDataLoader loader)\n        {{\n            var reader = loader.Open(DataFile);\n"
        ));
        if table.schema_revision.is_some() {
            content.raw(
                "            var schemaRevision = reader.SchemaRevision();\n            if (schemaRevision.HasValue && schemaRevision.Value != ExpectedSchemaRevision)\n            {\n                throw new ConfigForgeRuntimeException($\"Schema revision mismatch for '{DataFile}': expected {ExpectedSchemaRevision}, got {schemaRevision.Value}\");\n            }\n",
            );
        }
        content.raw_fmt(format_args!(
            "            var value = {type_name}Reader.Read(reader);\n            reader.EnsureExhausted();\n            return value;\n        }}\n"
        ));
    }
    content.raw("    }\n\n");
    Ok(())
}

fn render_csharp_text_helpers(
    content: &mut impl CodeWriterLike,
    context_prefix: &str,
    fields: &[CodeField],
    names: &CSharpNames,
    i18n: &I18nOptions,
) -> Result<()> {
    for field in fields
        .iter()
        .filter(|field| matches!(field.code_type, CodeTypeRef::Text))
    {
        let function_name = names.text_function_name(&field.name)?;
        let field_name = names.property_name(&field.name)?;
        let context = format!("{context_prefix}.{}", field.name);
        match i18n.mode {
            I18nMode::Generic if field.required => {
                content.raw_fmt(format_args!(
                    "\n        public string {function_name}(ITextTranslator translator)\n        {{\n            var translated = translator.Translate({context:?}, {field_name});\n            return translated ?? {field_name};\n        }}\n"
                ));
            }
            I18nMode::Generic => {
                content.raw_fmt(format_args!(
                    "\n        public string? {function_name}(ITextTranslator translator)\n        {{\n            if ({field_name} is null)\n            {{\n                return null;\n            }}\n            var translated = translator.Translate({context:?}, {field_name});\n            return translated ?? {field_name};\n        }}\n"
                ));
            }
            I18nMode::GlobalFunction if field.required => {
                content.raw_fmt(format_args!(
                    "\n        public string {function_name}()\n        {{\n            {statement}\n        }}\n",
                    statement = csharp_global_i18n_statement(i18n, &context, &field_name, &field_name)
                ));
            }
            I18nMode::GlobalFunction => {
                content.raw_fmt(format_args!(
                    "\n        public string? {function_name}()\n        {{\n            if ({field_name} is null)\n            {{\n                return null;\n            }}\n            {statement}\n        }}\n",
                    statement = csharp_global_i18n_statement(i18n, &context, &field_name, &field_name)
                ));
            }
        }
    }
    Ok(())
}

fn csharp_global_i18n_statement(
    i18n: &I18nOptions,
    context: &str,
    msgid_expr: &str,
    fallback_expr: &str,
) -> String {
    let function = i18n.function.as_deref().expect("global i18n function");
    match i18n.returns {
        I18nFunctionReturn::String => format!("return {function}({context:?}, {msgid_expr});"),
        I18nFunctionReturn::Optional => format!(
            "var translated = {function}({context:?}, {msgid_expr});\n            return translated ?? {fallback_expr};"
        ),
    }
}

fn render_row_read_method(
    content: &mut impl CodeWriterLike,
    type_name: &str,
    table: &CodeTable,
    names: &CSharpNames,
) -> Result<()> {
    let reader_shape = ReaderShapePlan::for_table(table);
    content.raw_fmt(format_args!(
        "    internal static partial class {type_name}Reader\n    {{\n        public static {type_name} Read(IConfigForgeRuntimeDataReader reader)\n        {{\n            reader.BeginRecord({});\n            try\n            {{\n                return new {type_name}\n                {{\n",
        reader_shape.optional_slot_count
    ));
    for read in reader_shape.field_reads() {
        content.raw_fmt(format_args!(
            "                    {} = {},\n",
            names.property_name(&read.field.name)?,
            names.read_field_expression(read)?
        ));
    }
    for fragment in reader_shape.fragments {
        let payload_type = names.fragment_payload_type_name(table, fragment)?;
        content.raw_fmt(format_args!(
            "                    {} = ConfigForgeRuntimeReader.ReadOptionalClassField(reader, {:?}, {}Reader.Read) ?? new {}(),\n",
            names.property_name(&fragment.name)?,
            fragment.name,
            payload_type,
            payload_type
        ));
    }
    content.raw("                };\n            }\n            finally\n            {\n                reader.EndRecord();\n            }\n        }\n    }\n\n");
    Ok(())
}

fn render_dispatch(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    tag: &CodeField,
    names: &CSharpNames,
) -> Result<()> {
    use crate::code_artifact::ir::BranchValue;
    let result = names.type_name(&format!("{}_target", lookup.name))?;
    let method = names.lookup_name(&lookup.name)?;

    let tag = names.property_name(&tag.name)?;
    content.raw_fmt(format_args!(
        "        public sealed class {result}\n        {{\n"
    ));
    for table in lookup.destinations() {
        let row = names.row_type_name(table)?;
        let slot = names.property_name(table)?;
        content.raw_fmt(format_args!("            public {row}? {slot} {{ get; }}\n            internal {result}({row} row) {{ this.{slot} = row; }}\n"));
    }
    content.raw_fmt(format_args!(
        "        }}\n        public {result}? {method}(IGameDataAccess data)\n        {{\n"
    ));
    let args = render_lookup_args(content, lookup, names)?;
    for branch in &lookup.targets {
        let literal = match branch.value.as_ref().expect("dispatch case") {
            BranchValue::Text(s) => serde_json::to_string(s).expect("string"),
            BranchValue::Integer(n) => format!("{n}L"),
            BranchValue::Variant(ty, v) => {
                format!("{}.{}", names.type_name(ty)?, names.enum_value_name(v)?)
            }
        };
        let getter = names.index_function_name(&branch.index)?;
        let repo = names.property_name(&branch.table)?;
        content.raw_fmt(format_args!("            if (this.{tag} == {literal})\n            {{\n                var row = data.{repo}.{getter}({args});\n                return row is null ? null : new {result}(row);\n            }}\n"));
    }
    content.raw("            return null;\n        }\n");
    Ok(())
}

fn render_lookup_args(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    names: &CSharpNames,
) -> Result<String> {
    let mut args = Vec::new();
    for field in &lookup.fields {
        let key = names.property_name(&field.name)?;
        if !field.required {
            content.raw_fmt(format_args!(
                "            if (this.{key} is null) return null;\n"
            ));
        }
        let suffix = if !field.required && names.is_value_type(&field.code_type) {
            ".Value"
        } else {
            ""
        };
        args.push(format!("this.{key}{suffix}"));
    }
    Ok(args.join(", "))
}
