// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::symbols::validate_java_package;
use crate::diagnostic::code::CF_GENERATOR_INVALID_OPTION;
use crate::generator::{RuntimeInterfaceEmit, RuntimeInterfaceMode};
use crate::{ConfigForgeError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JavaCodegenOptions {
    #[serde(default)]
    pub package: Option<String>,
    #[serde(default)]
    pub root_class_name: Option<String>,
    #[serde(default)]
    pub game_data_class_name: Option<String>,
    #[serde(default)]
    pub lazy_class_name: Option<String>,
    #[serde(default = "default_access_modifier")]
    pub access_modifier: String,
    #[serde(default = "default_emit_final")]
    pub emit_final: bool,
    #[serde(default)]
    pub runtime_interface: RuntimeInterfaceMode,
    #[serde(default)]
    pub runtime_interface_emit: RuntimeInterfaceEmit,
    #[serde(default)]
    pub runtime_package: Option<String>,
    #[serde(default)]
    pub emit_runtime_adapters: bool,
    #[serde(default)]
    pub runtime_adapter_formats: Option<Vec<String>>,
    #[serde(default)]
    pub type_mappings: JavaTypeMappings,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JavaTypeMappings {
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

impl Default for JavaCodegenOptions {
    fn default() -> Self {
        Self {
            package: None,
            root_class_name: None,
            game_data_class_name: None,
            lazy_class_name: None,
            access_modifier: default_access_modifier(),
            emit_final: default_emit_final(),
            runtime_interface: RuntimeInterfaceMode::Inline,
            runtime_interface_emit: RuntimeInterfaceEmit::Copy,
            runtime_package: None,
            emit_runtime_adapters: false,
            runtime_adapter_formats: None,
            type_mappings: JavaTypeMappings::default(),
        }
    }
}

fn default_access_modifier() -> String {
    "public".to_owned()
}

fn default_emit_final() -> bool {
    true
}

pub(super) fn validate_runtime_interface_options(options: &JavaCodegenOptions) -> Result<()> {
    if matches!(
        options.runtime_interface_emit,
        RuntimeInterfaceEmit::Reference
    ) {
        return Err(validation_error(
            "runtime_interface_emit=reference is not supported for Java yet; use copy or none. Java JSON and MessagePack copy adapters use JDK-only parsers with limited format support."
                .to_owned(),
        ));
    }
    if matches!(options.runtime_interface, RuntimeInterfaceMode::External)
        && let Some(package) = &options.runtime_package
    {
        validate_java_package(package)?;
    }
    if let Some(formats) = &options.runtime_adapter_formats {
        if !options.emit_runtime_adapters || formats.is_empty() {
            return Err(validation_error(
                "runtime_adapter_formats requires emit_runtime_adapters = true and a non-empty list".into(),
            ));
        }
        for (index, format) in formats.iter().enumerate() {
            if !matches!(format.as_str(), "json" | "messagepack" | "bin")
                || formats[..index].contains(format)
            {
                return Err(validation_error(format!(
                    "invalid or duplicate runtime_adapter_formats entry `{format}`; use json, messagepack or bin once each"
                )));
            }
        }
    }
    validate_type_mappings(&options.type_mappings)?;
    Ok(())
}

fn validate_type_mappings(mappings: &JavaTypeMappings) -> Result<()> {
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
            validate_java_type_reference(key, value)?;
        }
    }
    Ok(())
}

fn validate_java_type_reference(option: &str, value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.contains(';')
        || trimmed.contains('(')
        || trimmed.contains(')')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(validation_error(format!(
            "invalid {option} `{value}`; expected a Java type reference"
        )));
    }
    Ok(())
}

pub(super) fn validation_error(message: String) -> ConfigForgeError {
    crate::code_artifact::generator_option_error(
        CF_GENERATOR_INVALID_OPTION,
        "generator.java.options",
        message.clone(),
        message,
        "valid Java codegen option value",
        "Check the java export task options and generated identifier settings.",
    )
}
