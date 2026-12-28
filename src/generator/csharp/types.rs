// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{Result, diagnostic::code::CF_GENERATOR_UNSUPPORTED_DATA_INPUT};

use super::{
    CSharpCodegenOptions, CSharpProfile, CSharpTypeMappings, validate_csharp_identifier,
    validate_csharp_namespace, validation_error,
};
use crate::code_artifact::{
    CodeExportInput, CodeField, CodeFragment, CodeFragmentPayload, CodeIndex, CodeTable,
    CodeTypeRef, CodeVectorElementType, KeywordConflictPolicy, NamingConfig, ir::CodeForeignKey,
    naming,
};

pub(super) struct CSharpNames {
    namespace: String,
    access_modifier: String,
    game_data_class_name: String,
    lazy_game_data_class_name: String,
    naming: NamingConfig,
    keyword_conflict: KeywordConflictPolicy,
    nullable: bool,
    profile: CSharpProfile,
    type_mappings: CSharpTypeMappings,
}

impl CSharpNames {
    pub(super) fn new(input: &CodeExportInput<'_>, options: &CSharpCodegenOptions) -> Result<Self> {
        let namespace = options
            .namespace
            .as_deref()
            .or(input.target.namespace.as_deref())
            .unwrap_or(input.target.module_name.as_str())
            .to_owned();
        validate_csharp_namespace(&namespace)?;

        let access_modifier = options.access_modifier.trim().to_owned();
        if !matches!(access_modifier.as_str(), "public" | "internal") {
            return Err(validation_error(format!(
                "invalid access_modifier `{access_modifier}`; expected `public` or `internal`"
            )));
        }

        let game_data_class_name = options
            .class_name
            .as_deref()
            .unwrap_or("GameData")
            .to_owned();
        validate_csharp_identifier("class_name", &game_data_class_name)?;
        let lazy_game_data_class_name = options
            .lazy_class_name
            .as_deref()
            .unwrap_or("LazyGameData")
            .to_owned();
        validate_csharp_identifier("lazy_class_name", &lazy_game_data_class_name)?;

        Ok(Self {
            namespace,
            access_modifier,
            game_data_class_name,
            lazy_game_data_class_name,
            naming: input.target.options.naming.clone(),
            keyword_conflict: input.target.options.keyword_conflict,
            nullable: options.nullable,
            profile: options.profile,
            type_mappings: options.type_mappings.clone(),
        })
    }

    pub(super) fn namespace(&self) -> &str {
        &self.namespace
    }

    pub(super) fn access_modifier(&self) -> &str {
        &self.access_modifier
    }

    pub(super) fn game_data_class_name(&self) -> &str {
        &self.game_data_class_name
    }

    pub(super) fn lazy_game_data_class_name(&self) -> &str {
        &self.lazy_game_data_class_name
    }

    pub(super) fn type_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.naming.type_name)
    }

    pub(super) fn row_type_name(&self, table_name: &str) -> Result<String> {
        self.type_name(&format!("{table_name}_row"))
    }

    pub(super) fn repository_type_name(&self, table_name: &str) -> Result<String> {
        self.type_name(&format!("{table_name}_table"))
    }

    pub(super) fn fragment_type_name(
        &self,
        table_name: &str,
        fragment_name: &str,
    ) -> Result<String> {
        self.type_name(&format!("{table_name}_{fragment_name}_fragment"))
    }

    pub(super) fn fragment_payload_type_name(
        &self,
        table: &CodeTable,
        fragment: &CodeFragment,
    ) -> Result<String> {
        match &fragment.payload {
            CodeFragmentPayload::InlineFields => {
                self.fragment_type_name(&table.name, &fragment.name)
            }
            CodeFragmentPayload::Struct { name } => self.type_name(name),
        }
    }

    pub(super) fn enum_value_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.naming.enum_value)
    }

    pub(super) fn property_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.naming.field)
    }

    pub(super) fn local_name(&self, name: &str) -> Result<String> {
        self.identifier(name, crate::code_artifact::CaseStyle::CamelCase)
    }

    pub(super) fn index_storage_name(&self, index: &CodeIndex) -> Result<String> {
        Ok(format!("_{}Index", self.local_name(&index.name)?))
    }

    pub(super) fn lookup_name(&self, field: &str) -> Result<String> {
        self.identifier(&format!("lookup_{field}"), self.naming.function)
    }

    pub(super) fn index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let prefix = if index.unique { "get_by" } else { "find_by" };
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("{prefix}_{suffix}"), self.naming.function)
    }

    pub(super) fn ordered_lower_bound_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("lower_bound_by_{suffix}"), self.naming.function)
    }

    pub(super) fn ordered_upper_bound_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("upper_bound_by_{suffix}"), self.naming.function)
    }

    pub(super) fn ordered_range_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("range_by_{suffix}"), self.naming.function)
    }

    pub(super) fn relation_function_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        let name = foreign_key
            .linked_field
            .as_ref()
            .map(|linked_field| linked_field.name.as_str())
            .unwrap_or(foreign_key.name.as_str());
        self.identifier(name, self.naming.function)
    }

    pub(super) fn relation_cache_field_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        Ok(format!("_{}Link", self.local_name(&foreign_key.name)?))
    }

    pub(super) fn text_function_name(&self, field_name: &str) -> Result<String> {
        self.identifier(&format!("{field_name}_text"), self.naming.function)
    }

    pub(super) fn compound_key_type_name(
        &self,
        table_name: &str,
        index: &CodeIndex,
    ) -> Result<String> {
        self.type_name(&format!("{table_name}_{}_key", index.name))
    }

    pub(super) fn index_key_type(&self, table_name: &str, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.csharp_type(&index.fields[0].code_type)
        } else {
            self.compound_key_type_name(table_name, index)
        }
    }

    pub(super) fn index_key_from_row(
        &self,
        table_name: &str,
        index: &CodeIndex,
        row_var: &str,
    ) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(format!(
                "{row_var}.{}",
                self.property_name(&index.fields[0].name)?
            ))
        } else {
            Ok(format!(
                "new {}({})",
                self.compound_key_type_name(table_name, index)?,
                index
                    .fields
                    .iter()
                    .map(|field| Ok(format!("{row_var}.{}", self.property_name(&field.name)?)))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn index_parameters(&self, index: &CodeIndex) -> Result<String> {
        self.index_parameters_with_suffix(index, "")
    }

    pub(super) fn index_parameters_with_suffix(
        &self,
        index: &CodeIndex,
        suffix: &str,
    ) -> Result<String> {
        index
            .fields
            .iter()
            .map(|field| {
                Ok(format!(
                    "{} {}",
                    self.csharp_type(&field.code_type)?,
                    suffixed_name(self.local_name(&field.name)?, suffix)
                ))
            })
            .collect::<Result<Vec<_>>>()
            .map(|parts| parts.join(", "))
    }

    pub(super) fn index_key_from_parameters(
        &self,
        table_name: &str,
        index: &CodeIndex,
    ) -> Result<String> {
        self.index_key_from_parameter_suffix(table_name, index, "")
    }

    pub(super) fn index_key_from_parameter_suffix(
        &self,
        table_name: &str,
        index: &CodeIndex,
        suffix: &str,
    ) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(suffixed_name(
                self.local_name(&index.fields[0].name)?,
                suffix,
            ))
        } else {
            Ok(format!(
                "new {}({})",
                self.compound_key_type_name(table_name, index)?,
                index
                    .fields
                    .iter()
                    .map(|field| Ok(suffixed_name(self.local_name(&field.name)?, suffix)))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn csharp_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "int".to_owned(),
            CodeTypeRef::UInt32 => "uint".to_owned(),
            CodeTypeRef::Int64 => "long".to_owned(),
            CodeTypeRef::UInt64 => "ulong".to_owned(),
            CodeTypeRef::UInt => "ulong".to_owned(),
            CodeTypeRef::Int => "long".to_owned(),
            CodeTypeRef::Float => "double".to_owned(),
            CodeTypeRef::Bool => "bool".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "string".to_owned(),
            CodeTypeRef::Color => self.csharp_color_type(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.csharp_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("{}[]", self.csharp_type(element)?),
        })
    }

    pub(super) fn csharp_field_type(&self, field: &CodeField) -> Result<String> {
        let base_type = self.csharp_type(&field.code_type)?;
        if field.required {
            Ok(base_type)
        } else if self.is_value_type(&field.code_type) || self.nullable {
            Ok(format!("{base_type}?"))
        } else {
            Ok(base_type)
        }
    }

    pub(super) fn is_value_type(&self, code_type: &CodeTypeRef) -> bool {
        matches!(
            code_type,
            CodeTypeRef::Int32
                | CodeTypeRef::UInt32
                | CodeTypeRef::Int64
                | CodeTypeRef::UInt64
                | CodeTypeRef::UInt
                | CodeTypeRef::Int
                | CodeTypeRef::Float
                | CodeTypeRef::Bool
                | CodeTypeRef::Color
                | CodeTypeRef::Vector { .. }
                | CodeTypeRef::Enum { .. }
        )
    }

    pub(super) fn read_value_function(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "v => checked((int)v.ReadInt())".to_owned(),
            CodeTypeRef::UInt32 => "v => checked((uint)v.ReadInt())".to_owned(),
            CodeTypeRef::Int64 | CodeTypeRef::UInt | CodeTypeRef::UInt64 => {
                let ty = self.csharp_type(code_type)?;
                format!(
                    "v => {ty}.Parse(v.ReadString(), System.Globalization.CultureInfo.InvariantCulture)"
                )
            }
            CodeTypeRef::Int => "ConfigForgeRuntimeReader.ReadIntValue".to_owned(),
            CodeTypeRef::Float => "ConfigForgeRuntimeReader.ReadFloatValue".to_owned(),
            CodeTypeRef::Bool => "ConfigForgeRuntimeReader.ReadBoolValue".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => {
                "ConfigForgeRuntimeReader.ReadStringValue".to_owned()
            }
            CodeTypeRef::Color => self.read_color_function(None),
            CodeTypeRef::Vector {
                dimension,
                element,
                components,
            } => self.read_vector_function(*dimension, *element, components),
            CodeTypeRef::Enum { name } => format!(
                "ConfigForgeRuntimeReader.Read{}Value",
                self.type_name(name)?
            ),
            CodeTypeRef::Struct { name } => format!("{}Reader.Read", self.type_name(name)?),
            CodeTypeRef::List(element) => format!(
                "reader => ConfigForgeRuntimeReader.ReadListValue(reader, {})",
                self.read_value_function(element)?
            ),
        })
    }

    fn csharp_color_type(&self) -> String {
        if let Some(mapped) = &self.type_mappings.color {
            return mapped.clone();
        }
        match self.profile {
            CSharpProfile::Dotnet => "ConfigForgeColor".to_owned(),
            CSharpProfile::Unity => "UnityEngine.Color".to_owned(),
            CSharpProfile::Godot => "Godot.Color".to_owned(),
        }
    }

    fn csharp_vector_type(&self, dimension: usize, element: CodeVectorElementType) -> String {
        if let Some(mapped) = self.mapped_vector_type(dimension, element) {
            return mapped.clone();
        }
        match (self.profile, dimension, element) {
            (CSharpProfile::Dotnet, 2, CodeVectorElementType::Float) => {
                "System.Numerics.Vector2".to_owned()
            }
            (CSharpProfile::Dotnet, 3, CodeVectorElementType::Float) => {
                "System.Numerics.Vector3".to_owned()
            }
            (CSharpProfile::Dotnet, 4, CodeVectorElementType::Float) => {
                "System.Numerics.Vector4".to_owned()
            }
            (CSharpProfile::Unity, 2, CodeVectorElementType::Float) => {
                "UnityEngine.Vector2".to_owned()
            }
            (CSharpProfile::Unity, 3, CodeVectorElementType::Float) => {
                "UnityEngine.Vector3".to_owned()
            }
            (CSharpProfile::Unity, 4, CodeVectorElementType::Float) => {
                "UnityEngine.Vector4".to_owned()
            }
            (CSharpProfile::Unity, 2, CodeVectorElementType::Int) => {
                "UnityEngine.Vector2Int".to_owned()
            }
            (CSharpProfile::Unity, 3, CodeVectorElementType::Int) => {
                "UnityEngine.Vector3Int".to_owned()
            }
            (CSharpProfile::Godot, 2, CodeVectorElementType::Float) => "Godot.Vector2".to_owned(),
            (CSharpProfile::Godot, 3, CodeVectorElementType::Float) => "Godot.Vector3".to_owned(),
            (CSharpProfile::Godot, 4, CodeVectorElementType::Float) => "Godot.Vector4".to_owned(),
            (CSharpProfile::Godot, 2, CodeVectorElementType::Int) => "Godot.Vector2I".to_owned(),
            (CSharpProfile::Godot, 3, CodeVectorElementType::Int) => "Godot.Vector3I".to_owned(),
            (CSharpProfile::Godot, 4, CodeVectorElementType::Int) => "Godot.Vector4I".to_owned(),
            _ => csharp_fallback_vector_type(dimension, element),
        }
    }

    fn read_color_function(&self, field: Option<&CodeField>) -> String {
        if self.type_mappings.color.is_some() {
            return "ConfigForgeRuntimeReader.ReadColorValue".to_owned();
        }
        let normalize_byte = field
            .and_then(|field| field.builtin_options.as_ref())
            .and_then(|options| match options {
                crate::code_artifact::CodeBuiltinFieldOptions::Color(color) => Some(color.channel),
                _ => None,
            })
            == Some(crate::meta::ColorChannel::Byte);
        let convert = if normalize_byte {
            "(float)(r / 255.0), (float)(g / 255.0), (float)(b / 255.0), (float)(a / 255.0)"
        } else {
            "(float)r, (float)g, (float)b, (float)a"
        };
        match self.profile {
            CSharpProfile::Dotnet => "ConfigForgeRuntimeReader.ReadColorValue".to_owned(),
            CSharpProfile::Unity => format!(
                "reader => ConfigForgeRuntimeReader.ReadColorValue(reader, (r, g, b, a) => new UnityEngine.Color({convert}))"
            ),
            CSharpProfile::Godot => format!(
                "reader => ConfigForgeRuntimeReader.ReadColorValue(reader, (r, g, b, a) => new Godot.Color({convert}))"
            ),
        }
    }

    fn mapped_vector_type(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
    ) -> Option<&String> {
        match (dimension, element) {
            (2, CodeVectorElementType::Float) => self.type_mappings.vector2.as_ref(),
            (3, CodeVectorElementType::Float) => self.type_mappings.vector3.as_ref(),
            (4, CodeVectorElementType::Float) => self.type_mappings.vector4.as_ref(),
            (2, CodeVectorElementType::Int) => self.type_mappings.vector2_int.as_ref(),
            (3, CodeVectorElementType::Int) => self.type_mappings.vector3_int.as_ref(),
            (4, CodeVectorElementType::Int) => self.type_mappings.vector4_int.as_ref(),
            _ => None,
        }
    }

    fn read_vector_function(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
        components: &[String],
    ) -> String {
        let helper = format!(
            "Read{}Value",
            csharp_fallback_vector_type(dimension, element)
        );
        let component_array = csharp_string_array(components);
        let Some(constructor) = self.vector_constructor(dimension, element) else {
            return format!(
                "reader => ConfigForgeRuntimeReader.{helper}(reader, {component_array})"
            );
        };
        format!(
            "reader => ConfigForgeRuntimeReader.{helper}(reader, {component_array}, {constructor})"
        )
    }

    fn vector_constructor(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
    ) -> Option<String> {
        let cast = match element {
            CodeVectorElementType::Float => "(float)",
            CodeVectorElementType::Int => "(int)",
        };
        let args = (0..dimension)
            .map(|index| format!("{cast}v{}", index + 1))
            .collect::<Vec<_>>()
            .join(", ");
        let parameters = (0..dimension)
            .map(|index| format!("v{}", index + 1))
            .collect::<Vec<_>>()
            .join(", ");
        Some(match (self.profile, dimension, element) {
            (CSharpProfile::Dotnet, 2..=4, CodeVectorElementType::Float) => {
                format!("({parameters}) => new System.Numerics.Vector{dimension}({args})")
            }
            (CSharpProfile::Unity, 2..=4, CodeVectorElementType::Float) => {
                format!("({parameters}) => new UnityEngine.Vector{dimension}({args})")
            }
            (CSharpProfile::Unity, 2..=3, CodeVectorElementType::Int) => {
                format!("({parameters}) => new UnityEngine.Vector{dimension}Int({args})")
            }
            (CSharpProfile::Godot, 2..=4, CodeVectorElementType::Float) => {
                format!("({parameters}) => new Godot.Vector{dimension}({args})")
            }
            (CSharpProfile::Godot, 2..=4, CodeVectorElementType::Int) => {
                format!("({parameters}) => new Godot.Vector{dimension}I({args})")
            }
            _ => return None,
        })
    }

    pub(super) fn read_field_expression(
        &self,
        read: crate::code_artifact::FieldReadPlan<'_>,
    ) -> Result<String> {
        let helper = if read.required() {
            "ReadRequiredField"
        } else if self.is_value_type(&read.field.code_type) {
            "ReadOptionalStructField"
        } else {
            "ReadOptionalClassField"
        };
        Ok(format!(
            "ConfigForgeRuntimeReader.{helper}(reader, {:?}, {})",
            read.field.name,
            match &read.field.code_type {
                CodeTypeRef::Color => self.read_color_function(Some(read.field)),
                _ => self.read_value_function(&read.field.code_type)?,
            }
        ))
    }

    pub(super) fn field_initializer(&self, field: &CodeField) -> Result<String> {
        if !field.required {
            return Ok(String::new());
        }
        match &field.code_type {
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => {
                Ok(" = string.Empty;".to_owned())
            }
            CodeTypeRef::Struct { .. } => Ok(" = new();".to_owned()),
            CodeTypeRef::List(element) => {
                Ok(format!(" = Array.Empty<{}>();", self.csharp_type(element)?))
            }
            _ => Ok(String::new()),
        }
    }

    fn identifier(&self, name: &str, style: crate::code_artifact::CaseStyle) -> Result<String> {
        naming::make_identifier(
            name,
            style,
            self.keyword_conflict,
            super::symbols::is_csharp_keyword,
            |identifier| Some(format!("@{identifier}")),
        )
        .map_err(|message| {
            crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.csharp.naming",
                format!("csharp codegen: {message}"),
                name,
                "valid C# generated identifier",
                "Adjust source names or naming options so C# identifiers can be generated.",
            )
        })
    }
}

fn suffixed_name(name: String, suffix: &str) -> String {
    if suffix.is_empty() {
        name
    } else {
        format!("{name}{suffix}")
    }
}

fn csharp_fallback_vector_type(dimension: usize, element: CodeVectorElementType) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => "",
        CodeVectorElementType::Int => "Int",
    };
    format!("ConfigForgeVector{dimension}{suffix}")
}

fn csharp_string_array(values: &[String]) -> String {
    format!(
        "new[] {{ {} }}",
        values
            .iter()
            .map(|value| format!("{value:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
