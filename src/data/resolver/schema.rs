// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{ResolveContext, resolver_schema_error};
use crate::Result;
use crate::data::source_path::{is_expanded_vector_component, parse_list_element_path};
use crate::data::{DataRow, RowSource};
use crate::meta::{LinkedField, LinkedStructType, LinkedTableMeta, TableKind};

pub(super) fn validate_source_schema(
    meta: &LinkedTableMeta<'_>,
    context: &ResolveContext<'_>,
    active_fragments: &[String],
) -> Result<()> {
    for key in context.row.keys().filter(|key| key.contains('.')) {
        validate_dotted_source_key(meta, key, context, active_fragments)?;
    }
    if meta.meta.kind == TableKind::Object {
        for key in context.row.keys().filter(|key| !key.contains('.')) {
            if validate_top_level_source_key(meta, key) {
                continue;
            }
            if meta.field(key).is_none() {
                return Err(resolver_schema_error(
                    meta.meta.name.as_str(),
                    context.row_number,
                    Some(key),
                    context.row_source,
                    format!(
                        "object table `{}` row {} references unknown field key `{}`",
                        meta.meta.name, context.row_number, key
                    ),
                    key.as_str(),
                    "declared object table field key",
                    "Remove the unknown key or declare the field in Meta.",
                ));
            }
        }
    }

    for field in &meta.fields {
        if let LinkedField::Struct(struct_type) = &field.linked_field {
            validate_struct_layout_mixing_for_row(
                meta.meta.name.as_str(),
                context.row,
                context.row_number,
                context.row_source,
                field.meta.name.as_str(),
                struct_type,
            )?;
        }
    }
    for fragment_name in active_fragments {
        let Some(fragment) = meta.fragment(fragment_name) else {
            continue;
        };
        let Some(struct_type) = fragment.struct_type() else {
            continue;
        };
        validate_struct_layout_mixing_for_row(
            meta.meta.name.as_str(),
            context.row,
            context.row_number,
            context.row_source,
            fragment.meta.name.as_str(),
            struct_type,
        )?;
    }
    Ok(())
}

fn validate_top_level_source_key(meta: &LinkedTableMeta<'_>, key: &str) -> bool {
    let Some((field_name, _)) = parse_list_element_path(key) else {
        return false;
    };
    meta.field(field_name)
        .is_some_and(|field| matches!(field.linked_field, LinkedField::List(_)))
}

fn validate_dotted_source_key(
    meta: &LinkedTableMeta<'_>,
    key: &str,
    context: &ResolveContext<'_>,
    active_fragments: &[String],
) -> Result<()> {
    let Some((first_segment, rest)) = key.split_once('.') else {
        return Ok(());
    };

    if let Some((root, _)) = parse_list_element_path(first_segment)
        && let Some(field) = meta.field(root)
        && let LinkedField::List(element) = &field.linked_field
        && let LinkedField::Struct(ty) = element.as_ref()
    {
        return validate_struct_child_path(
            &meta.meta.name,
            context.row_number,
            key,
            context.row_source,
            ty,
            rest,
        );
    }
    if let Some(field) = meta.field(first_segment) {
        if is_expanded_vector_component(field, rest) {
            return Ok(());
        }
        let LinkedField::Struct(struct_type) = &field.linked_field else {
            return Err(resolver_schema_error(
                meta.meta.name.as_str(),
                context.row_number,
                Some(key),
                context.row_source,
                format!(
                    "table `{}` row {} field `{}` uses child path but `{}` is not a struct field",
                    meta.meta.name, context.row_number, key, first_segment
                ),
                first_segment,
                "struct field",
                "Only struct fields can use expanded child paths.",
            ));
        };
        validate_struct_child_path(
            meta.meta.name.as_str(),
            context.row_number,
            key,
            context.row_source,
            struct_type,
            rest,
        )?;
        return Ok(());
    }

    if let Some(fragment) = meta.fragment(first_segment) {
        if !active_fragments
            .iter()
            .any(|active| active == first_segment)
        {
            return Err(resolver_schema_error(
                meta.meta.name.as_str(),
                context.row_number,
                Some(key),
                context.row_source,
                format!(
                    "table `{}` row {} field `{}` belongs to inactive fragment `{}`",
                    meta.meta.name, context.row_number, key, first_segment
                ),
                first_segment,
                "active source fragment",
                "Ensure the source row declares the fragment before using its fields.",
            ));
        }
        if let Some(struct_type) = fragment.struct_type() {
            validate_struct_child_path(
                meta.meta.name.as_str(),
                context.row_number,
                key,
                context.row_source,
                struct_type,
                rest,
            )?;
        } else if fragment.field(rest).is_none() {
            return Err(resolver_schema_error(
                meta.meta.name.as_str(),
                context.row_number,
                Some(key),
                context.row_source,
                format!(
                    "table `{}` row {} field `{}` references unknown fragment field `{}`",
                    meta.meta.name, context.row_number, key, rest
                ),
                rest,
                format!("declared field of fragment `{first_segment}`"),
                "Remove the unknown fragment field or declare it in Meta.",
            ));
        }
        return Ok(());
    }

    Err(resolver_schema_error(
        meta.meta.name.as_str(),
        context.row_number,
        Some(key),
        context.row_source,
        format!(
            "table `{}` row {} field `{}` references unknown dotted field path",
            meta.meta.name, context.row_number, key
        ),
        key,
        "declared struct field path or active fragment field path",
        "Check the field path spelling and active fragment configuration.",
    ))
}

fn validate_struct_child_path(
    table_name: &str,
    row_number: usize,
    full_path: &str,
    row_source: Option<&RowSource>,
    struct_type: &LinkedStructType<'_>,
    path: &str,
) -> Result<()> {
    let Some((segment, rest)) = path.split_once('.') else {
        if struct_type.field(path).is_some() {
            return Ok(());
        }
        if let Some((list_field_name, _)) = parse_list_element_path(path)
            && struct_type
                .field(list_field_name)
                .is_some_and(|field| matches!(field.linked_field, LinkedField::List(_)))
        {
            return Ok(());
        }
        return Err(resolver_schema_error(
            table_name,
            row_number,
            Some(full_path),
            row_source,
            format!(
                "table `{}` row {} field `{}` references unknown struct child `{}`",
                table_name, row_number, full_path, path
            ),
            path,
            format!("declared child of struct `{}`", struct_type.meta.name),
            "Remove the unknown child path or declare it in the struct Meta.",
        ));
    };

    if let Some((root, _)) = parse_list_element_path(segment)
        && let Some(field) = struct_type.field(root)
        && let LinkedField::List(element) = &field.linked_field
        && let LinkedField::Struct(ty) = element.as_ref()
    {
        return validate_struct_child_path(table_name, row_number, full_path, row_source, ty, rest);
    }
    let Some(child) = struct_type.field(segment) else {
        return Err(resolver_schema_error(
            table_name,
            row_number,
            Some(full_path),
            row_source,
            format!(
                "table `{}` row {} field `{}` references unknown struct child `{}`",
                table_name, row_number, full_path, segment
            ),
            segment,
            format!("declared child of struct `{}`", struct_type.meta.name),
            "Remove the unknown child path or declare it in the struct Meta.",
        ));
    };
    if is_expanded_vector_component(child, rest) {
        return Ok(());
    }
    let LinkedField::Struct(nested_struct) = &child.linked_field else {
        return Err(resolver_schema_error(
            table_name,
            row_number,
            Some(full_path),
            row_source,
            format!(
                "table `{}` row {} field `{}` uses child path but `{}` is not a struct field",
                table_name, row_number, full_path, segment
            ),
            segment,
            "struct field",
            "Only struct fields can use nested expanded child paths.",
        ));
    };
    validate_struct_child_path(
        table_name,
        row_number,
        full_path,
        row_source,
        nested_struct,
        rest,
    )
}

fn validate_struct_layout_mixing_for_row(
    table_name: &str,
    row: &DataRow,
    row_number: usize,
    row_source: Option<&RowSource>,
    field_path: &str,
    struct_type: &LinkedStructType<'_>,
) -> Result<()> {
    let parent_present = row.contains_key(field_path);
    let descendant_path = first_descendant_path(row, field_path);
    if parent_present {
        if let Some(descendant_path) = descendant_path {
            return Err(resolver_schema_error(
                table_name,
                row_number,
                Some(field_path),
                row_source,
                format!(
                    "table `{}` row {} field `{}` mixes struct JSON cell with expanded child path `{}`",
                    table_name, row_number, field_path, descendant_path
                ),
                format!("{} and {}", field_path, descendant_path),
                "either one struct JSON cell or expanded child fields",
                "Use only one struct source layout for the field in the same row.",
            ));
        }
        return Ok(());
    }

    if descendant_path.is_none() {
        return Ok(());
    }

    for child in &struct_type.fields {
        if let LinkedField::Struct(nested_struct) = &child.linked_field {
            let child_path = format!("{field_path}.{}", child.meta.name);
            validate_struct_layout_mixing_for_row(
                table_name,
                row,
                row_number,
                row_source,
                &child_path,
                nested_struct,
            )?;
        }
    }

    Ok(())
}

fn first_descendant_path<'a>(row: &'a DataRow, field_path: &str) -> Option<&'a str> {
    let prefix = format!("{field_path}.");
    row.keys()
        .find(|key| key.starts_with(&prefix))
        .map(String::as_str)
}
