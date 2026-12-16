// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::symbols::validate_csharp_namespace;
use super::validation_error;
use crate::Result;
use crate::generator::{RuntimeInterfaceEmit, RuntimeInterfaceMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CSharpCodegenOptions {
    #[serde(default)]
    pub profile: CSharpProfile,
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default = "default_nullable")]
    pub nullable: bool,
    #[serde(default = "default_access_modifier")]
    pub access_modifier: String,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub lazy_class_name: Option<String>,
    #[serde(default = "default_emit_partial")]
    pub emit_partial: bool,
    #[serde(default)]
    pub runtime_interface: RuntimeInterfaceMode,
    #[serde(default)]
    pub runtime_interface_emit: RuntimeInterfaceEmit,
    #[serde(default)]
    pub runtime_namespace: Option<String>,
    #[serde(default)]
    pub emit_runtime_adapters: bool,
    #[serde(default)]
    pub type_mappings: CSharpTypeMappings,
    #[serde(default)]
    pub using: Vec<String>,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CSharpTypeMappings {
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub vector2: Option<String>,
    #[serde(default)]
    pub vector3: Option<String>,
    #[serde(default)]
    pub vector4: Option<String>,
    #[serde(default)]
    pub vector2_int: Option<String>,
    #[serde(default)]
    pub vector3_int: Option<String>,
    #[serde(default)]
    pub vector4_int: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CSharpProfile {
    #[default]
    Dotnet,
    Unity,
    Godot,
}

impl Default for CSharpCodegenOptions {
    fn default() -> Self {
        Self {
            profile: CSharpProfile::default(),
            namespace: None,
            nullable: default_nullable(),
            access_modifier: default_access_modifier(),
            class_name: None,
            lazy_class_name: None,
            emit_partial: default_emit_partial(),
            runtime_interface: RuntimeInterfaceMode::Inline,
            runtime_interface_emit: RuntimeInterfaceEmit::Copy,
            runtime_namespace: None,
            emit_runtime_adapters: false,
            type_mappings: CSharpTypeMappings::default(),
            using: Vec::new(),
        }
    }
}

fn default_nullable() -> bool {
    true
}

fn default_access_modifier() -> String {
    "public".to_owned()
}

fn default_emit_partial() -> bool {
    true
}

pub(super) fn validate_runtime_interface_options(options: &CSharpCodegenOptions) -> Result<()> {
    if matches!(
        options.runtime_interface_emit,
        RuntimeInterfaceEmit::Reference
    ) {
        return Err(validation_error(
            "runtime_interface_emit=reference is not supported for C# yet; use copy or none. C# JSON copy adapters target System.Text.Json; MessagePack copy adapters are legacy-bootstrap until runtime/csharp/messagepack_csharp_reader lands.",
        ));
    }
    if matches!(options.runtime_interface, RuntimeInterfaceMode::External)
        && let Some(namespace) = &options.runtime_namespace
    {
        validate_csharp_namespace(namespace)?;
    }
    validate_type_mappings(&options.type_mappings)?;
    for using in &options.using {
        validate_csharp_using(using)?;
    }
    Ok(())
}

fn validate_type_mappings(mappings: &CSharpTypeMappings) -> Result<()> {
    for (key, value) in [
        ("type_mappings.color", &mappings.color),
        ("type_mappings.vector2", &mappings.vector2),
        ("type_mappings.vector3", &mappings.vector3),
        ("type_mappings.vector4", &mappings.vector4),
        ("type_mappings.vector2_int", &mappings.vector2_int),
        ("type_mappings.vector3_int", &mappings.vector3_int),
        ("type_mappings.vector4_int", &mappings.vector4_int),
    ] {
        if let Some(value) = value {
            validate_csharp_type_reference(key, value)?;
        }
    }
    Ok(())
}

fn validate_csharp_type_reference(option: &str, value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.contains(';')
        || trimmed.contains('(')
        || trimmed.contains(')')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(validation_error(format!(
            "invalid {option} `{value}`; expected a C# type reference"
        )));
    }
    Ok(())
}

fn validate_csharp_using(value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.contains(';') || trimmed.starts_with("using ") {
        return Err(validation_error(format!(
            "invalid using `{value}`; expected a namespace without `using` or semicolon"
        )));
    }
    validate_csharp_namespace(trimmed)
}
