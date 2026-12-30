// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    ValueContext, resolver_value_error,
    structure::{resolve_struct_json_value, resolve_struct_occurrence_value},
};
use crate::{
    Result,
    data::{
        ArrayElementValue, DataValue, ResolvedStruct, ResolvedValue,
        source_path::parse_list_element_path,
    },
    diagnostic::code::{
        CF_DATA_INVALID_TYPE, CF_DATA_MISSING_REQUIRED_FIELD, CF_DATA_SOURCE_SCHEMA_INVALID,
    },
    meta::{LinkedField, LinkedStructType},
};
use std::{cell::OnceCell, collections::BTreeMap};

fn required(
    ctx: ValueContext<'_, '_>,
    ty: &LinkedStructType<'_>,
    children: &ResolvedStruct,
) -> Result<()> {
    for (field, path) in ctx.path.children(&ty.fields, ctx.target_tags) {
        let child = ctx.at(path);
        match children.get(&field.meta.name).map(|v| &v.value) {
            None if field.meta.required => {
                return Err(resolver_value_error(
                    child,
                    CF_DATA_MISSING_REQUIRED_FIELD,
                    format!(
                        "table `{}` row {} field `{}` is required",
                        ctx.table_name, ctx.row_number, child.field_path
                    ),
                    "",
                    "required struct member",
                    "Fill the missing list element field.",
                ));
            }
            Some(DataValue::Struct(values)) => {
                if let LinkedField::Struct(nested) = &field.linked_field {
                    required(child, nested, values)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn parse(
    ctx: ValueContext<'_, '_>,
    ty: &LinkedStructType<'_>,
    raw: &str,
) -> Result<Vec<ArrayElementValue>> {
    let elements: Vec<&serde_json::value::RawValue> = serde_json::from_str(raw).map_err(|err| {
        resolver_value_error(
            ctx,
            CF_DATA_INVALID_TYPE,
            format!(
                "field `{}` expected an array of objects: {err}",
                ctx.field_path
            ),
            raw,
            "JSON array",
            "Use a JSON array of objects.",
        )
    })?;
    resolve_elements(ctx, ty, elements.into_iter().map(Element::Raw))
}

enum Element<'a> {
    Raw(&'a serde_json::value::RawValue),
    Parsed(&'a serde_json::Value),
}

pub(super) fn parsed(
    ctx: ValueContext<'_, '_>,
    ty: &LinkedStructType<'_>,
    values: &[serde_json::Value],
) -> Result<Vec<ArrayElementValue>> {
    resolve_elements(ctx, ty, values.iter().map(Element::Parsed))
}

fn resolve_elements<'a>(
    ctx: ValueContext<'_, '_>,
    ty: &LinkedStructType<'_>,
    elements: impl ExactSizeIterator<Item = Element<'a>>,
) -> Result<Vec<ArrayElementValue>> {
    let parsed = elements
        .enumerate()
        .map(|(i, element)| -> Result<ArrayElementValue> {
            let fallback = OnceCell::new();
            let path = ctx.path.element(i, &fallback);
            let child = ctx.at(path);
            let owned;
            let (value, raw) = match element {
                Element::Parsed(value) => (value, None),
                Element::Raw(text) => {
                    owned = serde_json::from_str(text.get()).map_err(|err| {
                        resolver_value_error(
                            child,
                            CF_DATA_INVALID_TYPE,
                            format!("invalid element {}: {err}", path.text),
                            text.get(),
                            "JSON object",
                            "Check element values.",
                        )
                    })?;
                    (&owned, Some(text.get()))
                }
            };
            let children = resolve_struct_json_value(child, ty, value, raw)?;
            required(child, ty, &children)?;
            Ok(ArrayElementValue {
                value: DataValue::Struct(children),
                raw_value: None,
            })
        });
    let mut result = Vec::with_capacity(parsed.len());
    let mut diagnostics = Vec::new();
    for element in parsed {
        match element {
            Ok(v) => result.push(v),
            Err(e) => diagnostics.extend(e.diagnostics()),
        }
    }
    if diagnostics.is_empty() {
        Ok(result)
    } else {
        Err(crate::ConfigForgeError::from_diagnostics(diagnostics))
    }
}

pub(super) fn expanded(
    ctx: ValueContext<'_, '_>,
    ty: &LinkedStructType<'_>,
) -> Result<Option<ResolvedValue>> {
    use std::ops::Bound::{Included, Unbounded};
    let prefix = format!("{}[", ctx.field_path);
    // Record which indices have populated child columns. A blank trailing slot
    // must not materialize an element just because its members have defaults.
    let mut indices = BTreeMap::new();
    for (key, value) in ctx
        .row
        .range::<str, _>((Included(prefix.as_str()), Unbounded))
        .take_while(|(k, _)| k.starts_with(&prefix))
    {
        let head = key[ctx.field_path.len()..]
            .split('.')
            .next()
            .unwrap_or_default();
        let element = &key[..ctx.field_path.len() + head.len()];
        let Some((_, index)) =
            parse_list_element_path(element).filter(|(_, i)| head.len() == i.to_string().len() + 2)
        else {
            return Err(resolver_value_error(
                ctx,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!("invalid list path {key}"),
                key,
                "canonical zero-based index",
                "Use field[0].member.",
            ));
        };
        if !value.trim().is_empty() {
            *indices.entry(index).or_insert(false) |= key.len() > element.len();
        }
    }
    if indices.is_empty() {
        return Ok(None);
    }
    if ctx.row.non_empty_cell(ctx.field_path).is_some() {
        return Err(resolver_value_error(
            ctx,
            CF_DATA_SOURCE_SCHEMA_INVALID,
            format!("{} mixes JSON and expanded list cells", ctx.field_path),
            ctx.field_path,
            "one layout per row",
            "Remove either the array or the expanded values.",
        ));
    }
    let mut array = Vec::with_capacity(indices.len());
    for (expected, (i, has_children)) in indices.into_iter().enumerate() {
        let fallback = OnceCell::new();
        let path = ctx.path.element(i, &fallback);
        let child = ctx.at(path);
        if i != expected {
            return Err(resolver_value_error(
                child,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!(
                    "non-contiguous list {}, expected index {expected}",
                    path.text
                ),
                i.to_string(),
                expected.to_string(),
                "Start at zero and remove gaps.",
            ));
        }
        if has_children && ctx.row.non_empty_cell(child.field_path).is_some() {
            return Err(resolver_value_error(
                child,
                CF_DATA_SOURCE_SCHEMA_INVALID,
                format!("{} mixes object and expanded fields", path.text),
                child.field_path,
                "one object layout",
                "Remove duplicate child cells.",
            ));
        }
        // Target filtering may remove all populated members, but never renumber elements.
        let resolved = resolve_struct_occurrence_value(child, ty)?.unwrap_or_else(|| {
            child.computed_empty_object(DataValue::Struct(ResolvedStruct::default()))
        });
        if let DataValue::Struct(fields) = &resolved.value {
            required(child, ty, fields)?;
        }
        array.push(ArrayElementValue {
            value: resolved.value,
            raw_value: None,
        });
    }
    Ok(Some(ctx.resolved(
        DataValue::Array(array),
        crate::data::ValueSourceKind::ExplicitCell,
        None,
    )))
}
