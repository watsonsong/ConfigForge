// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::i18n::render_java_text_helpers;
use super::options::{JavaCodegenOptions, JavaTypeMappings};
use super::relations::render_relation_members;
use super::repository::render_object_loader;
use super::table::{render_compound_key_type, render_java_table, render_ordered_entry_type};
use super::types::JavaNames;
use crate::Result;
use crate::generator::{
    CodeField, CodeFragmentPayload, CodeModel, CodeTable, CodeTableKind, CodeTypeRef,
    CodeWriterLike, I18nOptions, ReaderShapePlan,
};

pub(super) fn render_builtin_value_types(
    content: &mut impl CodeWriterLike,
    options: &JavaCodegenOptions,
) {
    content.raw(concat!(
        "    public static final class ConfigForgeColor {\n",
        "        private final double r;\n",
        "        private final double g;\n",
        "        private final double b;\n",
        "        private final double a;\n\n",
        "        public ConfigForgeColor(double r, double g, double b, double a) { this.r = r; this.g = g; this.b = b; this.a = a; }\n",
        "        public double r() { return r; }\n",
        "        public double g() { return g; }\n",
        "        public double b() { return b; }\n",
        "        public double a() { return a; }\n",
        "    }\n\n",
    ));
    render_builtin_vector_type(content, "ConfigForgeVector2", "double", &["x", "y"]);
    render_builtin_vector_type(content, "ConfigForgeVector3", "double", &["x", "y", "z"]);
    render_builtin_vector_type(
        content,
        "ConfigForgeVector4",
        "double",
        &["x", "y", "z", "w"],
    );
    render_builtin_vector_type(content, "ConfigForgeVector2Int", "long", &["x", "y"]);
    render_builtin_vector_type(content, "ConfigForgeVector3Int", "long", &["x", "y", "z"]);
    render_builtin_vector_type(
        content,
        "ConfigForgeVector4Int",
        "long",
        &["x", "y", "z", "w"],
    );
    render_custom_type_constructor_note(content, options);
}

fn render_custom_type_constructor_note(
    content: &mut impl CodeWriterLike,
    options: &JavaCodegenOptions,
) {
    if options.type_mappings != JavaTypeMappings::default() {
        content.raw("    // Custom builtin type mappings are expected to expose compatible constructors.\n\n");
    }
}

fn render_builtin_vector_type(
    content: &mut impl CodeWriterLike,
    type_name: &str,
    java_type: &str,
    fields: &[&str],
) {
    content.raw_fmt(format_args!(
        "    public static final class {type_name} {{\n"
    ));
    for field in fields {
        content.raw_fmt(format_args!("        private final {java_type} {field};\n"));
    }
    content.raw("\n");
    content.raw_fmt(format_args!("        public {type_name}("));
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            content.raw(", ");
        }
        content.raw_fmt(format_args!("{java_type} {field}"));
    }
    content.raw(") {");
    for field in fields {
        content.raw_fmt(format_args!(" this.{field} = {field};"));
    }
    content.raw(" }\n");
    for field in fields {
        content.raw_fmt(format_args!(
            "        public {java_type} {field}() {{ return {field}; }}\n"
        ));
    }
    content.raw("    }\n\n");
}

pub(super) fn render_java_types(
    content: &mut impl CodeWriterLike,
    model: &CodeModel,
    names: &JavaNames,
    options: &JavaCodegenOptions,
    i18n: &I18nOptions,
) -> Result<()> {
    for code_enum in &model.enums {
        content.raw_fmt(format_args!(
            "    public enum {} {{\n",
            names.type_name(&code_enum.name)?
        ));
        for (index, value) in code_enum.values.iter().enumerate() {
            let suffix = if index + 1 == code_enum.values.len() {
                ";"
            } else {
                ","
            };
            content.raw_fmt(format_args!(
                "        {}{}\n",
                names.enum_value_name(&value.name)?,
                suffix
            ));
        }
        content.raw("    }\n\n");
    }

    for code_struct in &model.structs {
        render_java_class(
            content,
            &names.type_name(&code_struct.name)?,
            (&code_struct.fields, &code_struct.lookups),
            names,
            options,
            i18n,
            &code_struct.name,
        )?;
        render_read_method(
            content,
            &names.read_type_function_name(&code_struct.name)?,
            &names.type_name(&code_struct.name)?,
            &code_struct.fields,
            names,
        )?;
    }

    for table in &model.tables {
        for fragment in &table.fragments {
            if matches!(fragment.payload, CodeFragmentPayload::Struct { .. }) {
                continue;
            }
            render_java_class(
                content,
                &names.fragment_type_name(&table.name, &fragment.name)?,
                (&fragment.fields, &[]),
                names,
                options,
                i18n,
                &format!("{}.{}", table.name, fragment.name),
            )?;
            render_read_method(
                content,
                &names.read_type_function_name(&format!(
                    "{}_{}_fragment",
                    table.name, fragment.name
                ))?,
                &names.fragment_type_name(&table.name, &fragment.name)?,
                &fragment.fields,
                names,
            )?;
        }

        let mut row_fields = table.fields.clone();
        for fragment in &table.fragments {
            row_fields.push(CodeField {
                name: fragment.name.clone(),
                code_type: CodeTypeRef::Struct {
                    name: names.fragment_payload_type_name(table, fragment)?,
                },
                builtin_options: None,
                desc: fragment.desc.clone(),
                required: false,
            });
        }
        render_java_row_class(content, &row_fields, table, model, names, options, i18n)?;
        render_row_read_method(content, table, names)?;

        if table.kind == CodeTableKind::Collection {
            for index in table.indexes.iter().filter(|index| index.fields.len() > 1) {
                render_compound_key_type(content, &table.name, index, names, options)?;
            }
            for index in table.indexes.iter().filter(|index| index.ordered) {
                render_ordered_entry_type(content, &table.name, index, names, options)?;
            }
            render_java_table(content, table, names, options)?;
        } else {
            render_object_loader(content, table, names)?;
        }
    }
    Ok(())
}

fn render_read_method(
    content: &mut impl CodeWriterLike,
    method_name: &str,
    type_name: &str,
    fields: &[CodeField],
    names: &JavaNames,
) -> Result<()> {
    let reader_shape = ReaderShapePlan::for_fields(fields);
    content.raw_fmt(format_args!(
        "    private static {type_name} {method_name}(ConfigForgeRuntimeDataReader reader) {{\n"
    ));
    content.raw_fmt(format_args!(
        "        reader.beginRecord({});\n        try {{\n            return new {type_name}(\n",
        reader_shape.optional_slot_count
    ));
    for (index, read) in reader_shape.field_reads().enumerate() {
        let comma = if index + 1 == fields.len() { "" } else { "," };
        content.raw_fmt(format_args!(
            "                {}{}\n",
            names.read_field_expression(read)?,
            comma
        ));
    }
    content
        .raw("            );\n        } finally {\n            reader.endRecord();\n        }\n");
    content.raw("    }\n\n");
    Ok(())
}

fn render_row_read_method(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &JavaNames,
) -> Result<()> {
    let row_type = names.row_type_name(&table.name)?;
    let method_name = names.read_type_function_name(&format!("{}_row", table.name))?;
    let reader_shape = ReaderShapePlan::for_table(table);
    content.raw_fmt(format_args!(
        "    private static {row_type} {method_name}(ConfigForgeRuntimeDataReader reader) {{\n"
    ));
    content.raw_fmt(format_args!(
        "        reader.beginRecord({});\n        try {{\n            return new {row_type}(\n",
        reader_shape.optional_slot_count
    ));
    let mut expressions = Vec::new();
    for read in reader_shape.field_reads() {
        expressions.push(names.read_field_expression(read)?);
    }
    for fragment in reader_shape.fragments {
        expressions.push(format!(
            "ConfigForgeRuntimeReader.readOptionalField(reader, {:?}, {}::{})",
            fragment.name,
            names.root_class_name(),
            names.read_type_function_name(&match &fragment.payload {
                CodeFragmentPayload::InlineFields => {
                    format!("{}_{}_fragment", table.name, fragment.name)
                }
                CodeFragmentPayload::Struct { name } => name.clone(),
            })?
        ));
    }
    for (index, expression) in expressions.iter().enumerate() {
        let comma = if index + 1 == expressions.len() {
            ""
        } else {
            ","
        };
        content.raw_fmt(format_args!("                {expression}{comma}\n"));
    }
    content
        .raw("            );\n        } finally {\n            reader.endRecord();\n        }\n");
    content.raw("    }\n\n");
    Ok(())
}

fn render_java_class(
    content: &mut impl CodeWriterLike,
    class_name: &str,
    (fields, lookups): (&[CodeField], &[crate::code_artifact::ir::MemberLookup]),
    names: &JavaNames,
    options: &JavaCodegenOptions,
    i18n: &I18nOptions,
    text_context: &str,
) -> Result<()> {
    let final_modifier = if options.emit_final { " final" } else { "" };
    content.raw_fmt(format_args!(
        "    public static{} class {} {{\n",
        final_modifier, class_name
    ));
    for field in fields {
        content.raw_fmt(format_args!(
            "        private final {} {};\n",
            names.java_type(field)?,
            names.field_name(&field.name)?
        ));
    }
    if !fields.is_empty() {
        content.raw("\n");
    }
    content.raw_fmt(format_args!("        private {}(", class_name));
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            content.raw(", ");
        }
        content.raw_fmt(format_args!(
            "{} {}",
            names.java_type(field)?,
            names.field_name(&field.name)?
        ));
    }
    content.raw(") {\n");
    for field in fields {
        let field_name = names.field_name(&field.name)?;
        content.raw_fmt(format_args!(
            "            this.{field_name} = {field_name};\n"
        ));
    }
    content.raw("        }\n");
    for field in fields {
        content.raw("\n");
        render_getter(content, names, field)?;
    }
    for lookup in lookups {
        let method = names.lookup_name(&lookup.name)?;
        if let Some(tag) = &lookup.discriminator {
            render_dispatch(content, lookup, tag, names)?;
            continue;
        }
        let row = names.row_type_name(&lookup.targets[0].table)?;
        let getter = names.index_function_name(&lookup.targets[0].index)?;
        let repo = names.getter_name(&lookup.targets[0].table)?;
        content.raw_fmt(format_args!(
            "\n        public {row} {method}(GameDataAccess data) {{\n"
        ));
        let args = render_lookup_args(content, lookup, names)?;
        content.raw_fmt(format_args!(
            "            return data.{repo}().{getter}({args});\n        }}\n"
        ));
    }
    render_java_text_helpers(content, text_context, fields, names, i18n)?;
    content.raw("    }\n\n");
    Ok(())
}

fn render_java_row_class(
    content: &mut impl CodeWriterLike,
    fields: &[CodeField],
    table: &CodeTable,
    model: &CodeModel,
    names: &JavaNames,
    options: &JavaCodegenOptions,
    i18n: &I18nOptions,
) -> Result<()> {
    let class_name = names.row_type_name(&table.name)?;
    let final_modifier = if options.emit_final { " final" } else { "" };
    content.raw_fmt(format_args!(
        "    public static{} class {} {{\n",
        final_modifier, class_name
    ));
    for field in fields {
        content.raw_fmt(format_args!(
            "        private final {} {};\n",
            names.java_type(field)?,
            names.field_name(&field.name)?
        ));
    }
    render_relation_members(content, table, model, names)?;
    if !fields.is_empty() {
        content.raw("\n");
    }
    content.raw_fmt(format_args!("        private {}(", class_name));
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            content.raw(", ");
        }
        content.raw_fmt(format_args!(
            "{} {}",
            names.java_type(field)?,
            names.field_name(&field.name)?
        ));
    }
    content.raw(") {\n");
    for field in fields {
        let field_name = names.field_name(&field.name)?;
        content.raw_fmt(format_args!(
            "            this.{field_name} = {field_name};\n"
        ));
    }
    content.raw("        }\n");
    for field in fields {
        content.raw("\n");
        render_getter(content, names, field)?;
    }
    render_java_text_helpers(content, &table.name, fields, names, i18n)?;
    content.raw("    }\n\n");
    Ok(())
}

fn render_dispatch(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    tag: &CodeField,
    names: &JavaNames,
) -> Result<()> {
    use crate::code_artifact::ir::BranchValue;
    let result = names.type_name(&format!("{}_target", lookup.name))?;
    let method = names.lookup_name(&lookup.name)?;

    let tag = names.getter_name(&tag.name)?;
    content.raw_fmt(format_args!(
        "        public static final class {result} {{\n"
    ));
    for table in lookup.destinations() {
        let row = names.row_type_name(table)?;
        let getter = names.getter_name(table)?;
        let slot = names.field_name(table)?;
        content.raw_fmt(format_args!("            private {row} {slot};\n            public {row} {getter}() {{ return this.{slot}; }}\n            private {result}({row} row) {{ this.{slot} = row; }}\n"));
    }
    content.raw_fmt(format_args!(
        "        }}\n        public {result} {method}(GameDataAccess data) {{\n"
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
        let repo = names.getter_name(&branch.table)?;
        let row = names.row_type_name(&branch.table)?;
        let test = if matches!(branch.value, Some(BranchValue::Text(_))) {
            format!("{literal}.equals(this.{tag}())")
        } else {
            format!("this.{tag}() == {literal}")
        };
        content.raw_fmt(format_args!("            if ({test}) {{\n                {row} row = data.{repo}().{getter}({args});\n                return row == null ? null : new {result}(row);\n            }}\n"));
    }
    content.raw("            return null;\n        }\n");
    Ok(())
}

fn render_lookup_args(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    names: &JavaNames,
) -> Result<String> {
    let mut args = Vec::new();
    for field in &lookup.fields {
        let key = names.getter_name(&field.name)?;
        if !field.required {
            content.raw_fmt(format_args!(
                "            if (this.{key}() == null) return null;\n"
            ));
        }
        args.push(format!("this.{key}()"));
    }
    Ok(args.join(", "))
}

// Clone every array dimension. Generated element objects expose only read-only accessors.
fn render_getter(
    content: &mut impl CodeWriterLike,
    names: &JavaNames,
    field: &CodeField,
) -> Result<()> {
    let name = names.field_name(&field.name)?;
    let ty = names.java_type(field)?;
    let getter = names.getter_name(&field.name)?;
    if let CodeTypeRef::List(element) = &field.code_type {
        content.raw_fmt(format_args!("        public {ty} {getter}() {{\n            if (this.{name} == null) return null;\n            {ty} copy = this.{name}.clone();\n"));
        let mut element = element.as_ref();
        let mut path = String::from("copy");
        let mut depth = 0;
        while let CodeTypeRef::List(inner) = element {
            let pad = "    ".repeat(3 + depth);
            content.raw_fmt(format_args!(
                "{pad}for (int i{depth} = 0; i{depth} < {path}.length; i{depth}++) {{\n"
            ));
            path.push_str(&format!("[i{depth}]"));
            content.raw_fmt(format_args!(
                "{pad}    if ({path} == null) continue;\n{pad}    {path} = {path}.clone();\n"
            ));
            element = inner;
            depth += 1;
        }
        for level in (0..depth).rev() {
            content.raw_fmt(format_args!("{}}}\n", "    ".repeat(3 + level)));
        }
        content.raw("            return copy;\n        }\n");
    } else {
        content.raw_fmt(format_args!(
            "        public {ty} {getter}() {{ return {name}; }}\n"
        ));
    }
    Ok(())
}
