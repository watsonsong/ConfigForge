// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::default_value::validate_default_value;
use crate::meta::{
    ColorFormat, FieldMeta, MetaDiagnostic, MetaDiagnosticCode, MetaModel, ValueLayout,
    list_element_type_name,
};

pub(super) fn validate_field_options(
    model: &MetaModel,
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    validate_deprecated_field_export_flags(owner, field, diagnostics);
    validate_unsupported_field_options(owner, field, diagnostics);
    validate_asset_field_options(model, owner, field, diagnostics);
    validate_builtin_value_field_options(owner, field, diagnostics);
    validate_field_layout(model, owner, field, diagnostics);
    validate_default_value(model, owner, field, diagnostics);
}

fn validate_field_layout(
    model: &MetaModel,
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let is_struct = model.struct_meta(&field.field_type).is_some();
    let list_element_type = list_element_type_name(&field.field_type);
    if let Some(element_type) = list_element_type
        && list_element_type_name(element_type).is_some()
    {
        diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{} field `{}` uses unsupported list element type `{}`; list fields currently support primitive, enum or named struct elements",
                    owner, field.name, element_type
                ),
            ));
    }
    let is_list = list_element_type.is_some();
    match (is_struct, is_list, field.layout) {
        (true, _, None) => {}
        (true, _, Some(_)) => diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{} field `{}` uses struct type `{}` with explicit layout; struct source layout is decided by CSV headers or object keys, so remove `layout`",
                owner, field.name, field.field_type
            ),
        )),
        (false, true, None | Some(ValueLayout::JsonCell)) => {}
        (false, true, Some(ValueLayout::ScalarCell | ValueLayout::ExpandedValue)) => {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{} field `{}` uses unsupported layout; list fields must use JSON cell values in this phase",
                    owner, field.name
                ),
            ));
        }
        (false, false, Some(ValueLayout::JsonCell | ValueLayout::ExpandedValue)) => {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{} field `{}` uses layout `{:?}`, but non-struct fields only support scalar_cell in this phase",
                    owner,
                    field.name,
                    field.layout.expect("layout exists")
                ),
            ));
        }
        (false, false, None | Some(ValueLayout::ScalarCell)) => {}
    }

    if is_struct && field.default.is_some() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{} field `{}` uses struct type `{}` with a default value, but whole-struct defaults are not implemented yet",
                owner, field.name, field.field_type
            ),
        ));
    }
}

fn validate_deprecated_field_export_flags(
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    for deprecated in [
        ("tool_only", field.tool_only),
        ("validator_only", field.validator_only),
        ("filter_field", field.filter_field),
    ] {
        if deprecated.1.is_some() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} field `{}` uses deprecated `{}`; use `export = false`, `export_when`, or `row_export` instead",
                    field.name, deprecated.0
                ),
            ));
        }
    }
}

fn validate_unsupported_field_options(
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if field.field_number.is_some() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} field `{}` uses `field_number`, but field numbers are reserved for future schema/codegen formats and are not implemented yet",
                field.name
            ),
        ));
    }
}

fn validate_asset_field_options(
    model: &MetaModel,
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let Some(asset_kind) = field.asset_kind.as_deref() else {
        if field.is_asset_scalar() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::InvalidAssetKindDeclaration,
                format!(
                    "{owner} field `{}` uses type `asset` but does not declare `asset_kind`",
                    field.name
                ),
            ));
        }
        return;
    };

    if asset_kind.trim().is_empty() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidAssetKindDeclaration,
            format!(
                "{owner} field `{}` asset_kind must be non-empty",
                field.name
            ),
        ));
    }
    if !field.is_asset_scalar()
        && crate::meta::list_element_type_name(&field.field_type) != Some("asset")
    {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidAssetKindDeclaration,
            format!(
                "{owner} field `{}` declares `asset_kind`, but only `asset` and asset list fields may use it",
                field.name
            ),
        ));
        return;
    }
    if model.asset_kind(asset_kind).is_none() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::InvalidAssetKindDeclaration,
            format!(
                "{owner} field `{}` references unknown asset_kind `{asset_kind}`",
                field.name
            ),
        ));
    }
}

fn validate_builtin_value_field_options(
    owner: &str,
    field: &FieldMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    if field.has_color_options() && !field.is_color_scalar() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} field `{}` declares color options, but only type `color` fields may use them",
                field.name
            ),
        ));
    }
    if field.has_vector_options() && field.vector_dimension().is_none() {
        diagnostics.push(MetaDiagnostic::new(
            MetaDiagnosticCode::UnsupportedFeature,
            format!(
                "{owner} field `{}` declares vector options, but only vector2/vector3/vector4/vector*_int fields may use them",
                field.name
            ),
        ));
    }

    if field.is_color_scalar() {
        if field.color_channel.is_none() {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} field `{}` uses type `color` but does not declare `color_channel`; set it to `byte` or `normalized`",
                    field.name
                ),
            ));
        }
        if matches!(
            field.color_format,
            Some(ColorFormat::HexRgb | ColorFormat::RgbTuple)
        ) && field.color_alpha.is_none()
        {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} field `{}` uses RGB color format without alpha; set `alpha = \"default_opaque\"` or use an RGBA format",
                    field.name
                ),
            ));
        }
    }

    if let Some(dimension) = field.vector_dimension()
        && let Some(components) = &field.vector_components
    {
        if components.len() != dimension {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{owner} field `{}` declares {} vector components but type `{}` requires {}",
                    field.name,
                    components.len(),
                    field.field_type,
                    dimension
                ),
            ));
        }
        let mut seen = BTreeSet::new();
        for component in components {
            if component.trim().is_empty() || !seen.insert(component.as_str()) {
                diagnostics.push(MetaDiagnostic::new(
                        MetaDiagnosticCode::UnsupportedFeature,
                        format!(
                            "{owner} field `{}` declares invalid vector_components; component names must be non-empty and unique",
                            field.name
                        ),
                    ));
                break;
            }
        }
    }
}

pub(super) fn validate_field_names<'a>(
    owner: &str,
    names: impl Iterator<Item = &'a str>,
    diagnostics: &mut Vec<MetaDiagnostic>,
) -> BTreeSet<&'a str> {
    let mut seen = BTreeSet::new();
    for name in names {
        let start = diagnostics.len();
        if !seen.insert(name) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::DuplicateFieldName,
                format!("{} field `{}` is defined more than once", owner, name),
            ));
        }
        if name.contains(['.', '[', ']']) {
            diagnostics.push(MetaDiagnostic::new(
                MetaDiagnosticCode::UnsupportedFeature,
                format!(
                    "{} field `{}` contains reserved field path characters `.`, `[` or `]`",
                    owner, name
                ),
            ));
        }
        for diagnostic in &mut diagnostics[start..] {
            diagnostic.location.field = Some(name.to_owned());
        }
    }
    seen
}
