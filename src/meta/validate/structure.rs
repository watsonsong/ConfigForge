// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::field::{validate_field_names, validate_field_options};
use super::options::validate_validator_meta;
use crate::meta::{MetaDiagnostic, MetaModel, StructMeta};

pub(super) fn validate_struct_meta(
    model: &MetaModel,
    struct_meta: &StructMeta,
    diagnostics: &mut Vec<MetaDiagnostic>,
) {
    let owner = format!("struct `{}`", struct_meta.name);
    let names = validate_field_names(
        &owner,
        struct_meta.fields.iter().map(|field| field.name.as_str()),
        diagnostics,
    );

    super::foreign_key::validate_struct_keys(model, struct_meta, &names, diagnostics);
    for field in &struct_meta.fields {
        for validator in &field.validators {
            validate_validator_meta(
                &format!(
                    "struct `{}` field `{}` validator",
                    struct_meta.name, field.name
                ),
                validator,
                diagnostics,
            );
        }
        validate_field_options(model, &owner, field, diagnostics);
    }
}
