// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    code_artifact::{
        CodeEnum, CodeField, CodeFragment, CodeStruct, CodeTable, CodeWriterLike, ReaderShapePlan,
    },
};

use super::{
    repository::{render_row_relation_cache_initializers, render_row_relation_method_initializers},
    types::TypeScriptNames,
};

pub(super) fn render_enum_reader_function(
    content: &mut impl CodeWriterLike,
    code_enum: &CodeEnum,
    names: &TypeScriptNames<'_>,
) -> Result<()> {
    let type_name = names.type_name(&code_enum.name)?;
    let function_name = names.reader_function_name(&type_name)?;
    content.raw_fmt(format_args!(
        "function {function_name}(reader: RuntimeDataReader): {type_name} {{\n"
    ));
    content.raw("  switch (readEnumIndex(reader, [\n");
    for value in &code_enum.values {
        content.raw_fmt(format_args!(
            "    {:?},\n",
            names.enum_value_name(&value.name)?
        ));
    }
    content.raw("  ])) {\n");
    for (ordinal, value) in code_enum.values.iter().enumerate() {
        content.raw_fmt(format_args!(
            "    case {ordinal}: return {:?};\n",
            names.enum_value_name(&value.name)?
        ));
    }
    content.raw_fmt(format_args!(
        "    default: throw RuntimeDataError.decode('unknown {} enum index');\n",
        code_enum.name
    ));
    content.raw("  }\n");
    content.raw("}\n\n");
    Ok(())
}

pub(super) fn render_struct_reader_function(
    content: &mut impl CodeWriterLike,
    code_struct: &CodeStruct,
    names: &TypeScriptNames<'_>,
) -> Result<()> {
    let type_name = names.type_name(&code_struct.name)?;
    render_reader_function_body(
        content,
        &type_name,
        &code_struct.fields,
        None,
        &code_struct.lookups,
        names,
    )?;
    Ok(())
}

pub(super) fn render_fragment_reader_function(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    fragment: &CodeFragment,
    names: &TypeScriptNames<'_>,
) -> Result<()> {
    let type_name = names.fragment_payload_type_name(table, fragment)?;
    render_reader_function_body(content, &type_name, &fragment.fields, None, &[], names)?;
    Ok(())
}

pub(super) fn render_row_reader_function(
    content: &mut impl CodeWriterLike,
    table: &CodeTable,
    names: &TypeScriptNames<'_>,
) -> Result<()> {
    let type_name = names.row_type_name(&table.name)?;
    render_reader_function_body(content, &type_name, &table.fields, Some(table), &[], names)?;
    Ok(())
}

fn render_reader_function_body(
    content: &mut impl CodeWriterLike,
    type_name: &str,
    fields: &[CodeField],
    table: Option<&CodeTable>,
    lookups: &[crate::code_artifact::ir::MemberLookup],
    names: &TypeScriptNames<'_>,
) -> Result<()> {
    let function_name = names.reader_function_name(type_name)?;
    let reader_shape = table
        .map(ReaderShapePlan::for_table)
        .unwrap_or_else(|| ReaderShapePlan::for_fields(fields));
    content.raw_fmt(format_args!(
        "function {function_name}(reader: RuntimeDataReader): {type_name} {{\n"
    ));
    content.raw_fmt(format_args!(
        "  reader.beginRecord?.({});\n",
        reader_shape.optional_slot_count
    ));
    content.raw_fmt(format_args!("  const value: {type_name} = {{\n"));
    for read in reader_shape.field_reads() {
        content.raw_fmt(format_args!(
            "    {}: {},\n",
            names.field_name(&read.field.name)?,
            names.ts_read_field_expr(read)?
        ));
    }
    for lookup in lookups {
        let method = names.lookup_name(&lookup.name)?;

        if let Some(tag) = &lookup.discriminator {
            use crate::code_artifact::ir::BranchValue;
            let (params, result) = dispatch_types(lookup, names)?;
            let tag = names.field_name(&tag.name)?;
            content.raw_fmt(format_args!("    {method}(data: {params}): {result} {{\n"));
            let args = render_lookup_args(content, lookup, names)?;
            content.raw_fmt(format_args!("      switch (this.{tag}) {{\n"));
            for b in &lookup.targets {
                let test = match b.value.as_ref().expect("dispatch case") {
                    BranchValue::Text(s) => serde_json::to_string(s).expect("string"),
                    BranchValue::Integer(n) => n.to_string(),
                    BranchValue::Variant(_, v) => format!("{:?}", names.enum_value_name(v)?),
                };
                let repo = names.field_name(&b.table)?;
                let getter = names.index_function_name(&b.index)?;
                let table = &b.table;
                content.raw_fmt(format_args!("        case {test}: {{\n          const row = data.{repo}.{getter}({args});\n          return row === undefined ? undefined : {{ table: {table:?}, row }};\n        }}\n"));
            }
            content.raw("        default: return undefined;\n      }\n    },\n");
            continue;
        }
        let repo = names.field_name(&lookup.targets[0].table)?;
        let getter = names.index_function_name(&lookup.targets[0].index)?;
        content.raw_fmt(format_args!(
            "    {method}(data: Pick<GameData, '{repo}'>) {{\n"
        ));
        let args = render_lookup_args(content, lookup, names)?;
        content.raw_fmt(format_args!(
            "      return data.{repo}.{getter}({args});\n    }},\n"
        ));
    }
    if let Some(table) = table {
        for fragment in reader_shape.fragments {
            let field_name = names.field_name(&fragment.name)?;
            let payload_type = names.fragment_payload_type_name(table, fragment)?;
            let reader_function = names.reader_function_name(&payload_type)?;
            content.raw_fmt(format_args!(
                concat!(
                    "    {field_name}: optionalField(reader, {source_name:?}, (value) => {reader_function}(value)),\n",
                ),
                field_name = field_name,
                source_name = fragment.name,
                reader_function = reader_function,
            ));
        }
        render_row_relation_cache_initializers(content, table, names)?;
        render_row_relation_method_initializers(content, table, names)?;
    }
    content.raw("  };\n");
    content.raw("  reader.endRecord?.();\n");
    content.raw("  return value;\n");
    content.raw("}\n\n");
    Ok(())
}

pub(super) fn dispatch_types(
    lookup: &crate::code_artifact::ir::MemberLookup,
    names: &TypeScriptNames<'_>,
) -> Result<(String, String)> {
    let mut repos = Vec::new();
    let mut cases = Vec::new();
    for table in lookup.destinations() {
        repos.push(format!("'{}'", names.field_name(table)?));
        cases.push(format!(
            "{{ readonly table: {table:?}; readonly row: {} }}",
            names.row_type_name(table)?
        ));
    }
    Ok((
        format!("Pick<GameData, {}>", repos.join(" | ")),
        format!("{} | undefined", cases.join(" | ")),
    ))
}

fn render_lookup_args(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    names: &TypeScriptNames<'_>,
) -> Result<String> {
    let mut args = Vec::new();
    for field in &lookup.fields {
        let key = names.field_name(&field.name)?;
        if !field.required {
            content.raw_fmt(format_args!(
                "      if (this.{key} === undefined) return undefined;\n"
            ));
        }
        args.push(format!("this.{key}"));
    }
    Ok(args.join(", "))
}
