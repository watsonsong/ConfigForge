// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{Result, diagnostic::code::CF_GENERATOR_UNSUPPORTED_DATA_INPUT};

use super::{
    JavaCodegenOptions, JavaTypeMappings,
    symbols::{is_java_keyword, validate_java_identifier, validate_java_package},
};
use crate::code_artifact::{
    CaseStyle, CodeExportInput, CodeField, CodeFragment, CodeFragmentPayload, CodeIndex, CodeTable,
    CodeTypeRef, CodeVectorElementType, KeywordConflictPolicy, NamingConfig, ir::CodeForeignKey,
    naming,
};

pub(super) struct JavaNames {
    package: String,
    root_access_modifier: String,
    root_class_name: String,
    game_data_class_name: String,
    lazy_game_data_class_name: String,
    naming: NamingConfig,
    keyword_conflict: KeywordConflictPolicy,
    type_mappings: JavaTypeMappings,
}

impl JavaNames {
    pub(super) fn new(input: &CodeExportInput<'_>, options: &JavaCodegenOptions) -> Result<Self> {
        let package = options
            .package
            .as_deref()
            .or(input.target.namespace.as_deref())
            .unwrap_or(input.target.module_name.as_str())
            .to_owned();
        validate_java_package(&package)?;

        let root_access_modifier = options.access_modifier.trim().to_owned();
        if !matches!(root_access_modifier.as_str(), "public" | "package" | "") {
            return Err(super::validation_error(format!(
                "invalid access_modifier `{root_access_modifier}`; expected `public` or `package`"
            )));
        }
        let root_access_modifier = if root_access_modifier == "package" {
            String::new()
        } else {
            root_access_modifier
        };

        let root_class_name = Self::resolve_root_class_name(input, options)?;
        validate_java_identifier("root_class_name", &root_class_name)?;
        let game_data_class_name = options
            .game_data_class_name
            .as_deref()
            .unwrap_or("GameData")
            .to_owned();
        validate_java_identifier("game_data_class_name", &game_data_class_name)?;
        let lazy_game_data_class_name = options
            .lazy_class_name
            .as_deref()
            .unwrap_or("LazyGameData")
            .to_owned();
        validate_java_identifier("lazy_class_name", &lazy_game_data_class_name)?;

        Ok(Self {
            package,
            root_access_modifier,
            root_class_name,
            game_data_class_name,
            lazy_game_data_class_name,
            naming: input.target.options.naming.clone(),
            keyword_conflict: input.target.options.keyword_conflict,
            type_mappings: options.type_mappings.clone(),
        })
    }

    pub(super) fn resolve_root_class_name(
        input: &CodeExportInput<'_>,
        options: &JavaCodegenOptions,
    ) -> Result<String> {
        let root_class_name = options
            .root_class_name
            .clone()
            .unwrap_or_else(|| input.target.file_stem("GeneratedGameConfig"));
        validate_java_identifier("root_class_name", &root_class_name)?;
        Ok(root_class_name)
    }

    pub(super) fn package(&self) -> &str {
        &self.package
    }

    pub(super) fn root_access_modifier(&self) -> &str {
        &self.root_access_modifier
    }

    pub(super) fn root_class_name(&self) -> &str {
        &self.root_class_name
    }

    #[allow(dead_code)]
    pub(super) fn game_data_class_name(&self) -> &str {
        &self.game_data_class_name
    }

    #[allow(dead_code)]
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

    pub(super) fn compound_key_type_name(
        &self,
        table_name: &str,
        index: &CodeIndex,
    ) -> Result<String> {
        self.type_name(&format!("{table_name}_{}_key", index.name))
    }

    pub(super) fn ordered_entry_type_name(
        &self,
        table_name: &str,
        index: &CodeIndex,
    ) -> Result<String> {
        self.type_name(&format!("{table_name}_{}_entry", index.name))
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

    pub(super) fn field_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.naming.field)
    }

    pub(super) fn local_name(&self, name: &str) -> Result<String> {
        self.identifier(name, CaseStyle::CamelCase)
    }

    pub(super) fn index_storage_name(&self, index: &CodeIndex) -> Result<String> {
        Ok(format!("{}Index", self.local_name(&index.name)?))
    }

    pub(super) fn lookup_name(&self, field: &str) -> Result<String> {
        self.identifier(&format!("lookup_{field}"), self.naming.function)
    }

    pub(super) fn index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let prefix = if index.unique { "get_by" } else { "find_by" };
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("{prefix}_{suffix}"), self.naming.function)
    }

    pub(super) fn index_row_index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("index_of_by_{suffix}"), self.naming.function)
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
        Ok(format!("{}Link", self.local_name(&foreign_key.name)?))
    }

    pub(super) fn text_function_name(&self, field_name: &str) -> Result<String> {
        self.identifier(&format!("{field_name}_text"), self.naming.function)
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

    pub(super) fn getter_name(&self, name: &str) -> Result<String> {
        let field = self.field_name(name)?;
        let mut chars = field.chars();
        let suffix = match chars.next() {
            Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
            None => "Value".to_owned(),
        };
        let getter = format!("get{suffix}");
        validate_java_identifier("getter", &getter)?;
        Ok(getter)
    }

    pub(super) fn java_type(&self, field: &CodeField) -> Result<String> {
        self.java_type_ref(&field.code_type, field.required)
    }

    pub(super) fn java_type_ref(&self, code_type: &CodeTypeRef, required: bool) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 if required => "int".to_owned(),
            CodeTypeRef::UInt32 | CodeTypeRef::Int64 | CodeTypeRef::Int if required => {
                "long".to_owned()
            }
            CodeTypeRef::Int32 => "Integer".to_owned(),
            CodeTypeRef::UInt | CodeTypeRef::UInt64 => "java.math.BigInteger".to_owned(),
            CodeTypeRef::UInt32 | CodeTypeRef::Int64 | CodeTypeRef::Int => "Long".to_owned(),
            CodeTypeRef::Float if required => "double".to_owned(),
            CodeTypeRef::Float => "Double".to_owned(),
            CodeTypeRef::Bool if required => "boolean".to_owned(),
            CodeTypeRef::Bool => "Boolean".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "String".to_owned(),
            CodeTypeRef::Color => self.java_color_type(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.java_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("{}[]", self.java_array_element_type(element)?),
        })
    }

    pub(super) fn java_key_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "Integer".to_owned(),
            CodeTypeRef::UInt | CodeTypeRef::UInt64 => "java.math.BigInteger".to_owned(),
            CodeTypeRef::UInt32 | CodeTypeRef::Int64 | CodeTypeRef::Int => "Long".to_owned(),
            CodeTypeRef::Float => "Double".to_owned(),
            CodeTypeRef::Bool => "Boolean".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "String".to_owned(),
            CodeTypeRef::Color => self.java_color_type(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.java_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("{}[]", self.java_array_element_type(element)?),
        })
    }

    pub(super) fn index_key_type(&self, table_name: &str, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.java_key_type(&index.fields[0].code_type)
        } else {
            self.compound_key_type_name(table_name, index)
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
                    self.java_type_ref(&field.code_type, true)?,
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

    pub(super) fn index_key_from_row(
        &self,
        table_name: &str,
        index: &CodeIndex,
        row_var: &str,
    ) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(format!(
                "{row_var}.{}()",
                self.getter_name(&index.fields[0].name)?
            ))
        } else {
            Ok(format!(
                "new {}({})",
                self.compound_key_type_name(table_name, index)?,
                index
                    .fields
                    .iter()
                    .map(|field| Ok(format!("{row_var}.{}()", self.getter_name(&field.name)?)))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn read_type_function_name(&self, type_name: &str) -> Result<String> {
        Ok(format!("read{}", self.type_name(type_name)?))
    }

    pub(super) fn read_enum_function_name(&self, enum_name: &str) -> Result<String> {
        Ok(format!("read{}Value", self.type_name(enum_name)?))
    }

    pub(super) fn read_field_expression(
        &self,
        read: crate::code_artifact::FieldReadPlan<'_>,
    ) -> Result<String> {
        let helper = if read.required() {
            "readRequiredField"
        } else {
            "readOptionalField"
        };
        Ok(format!(
            "ConfigForgeRuntimeReader.{helper}(reader, {:?}, {})",
            read.field.name,
            self.read_value_expression(&read.field.code_type)?
        ))
    }

    pub(super) fn read_value_expression(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "v -> Math.toIntExact(v.readInt())".to_owned(),
            CodeTypeRef::UInt32 => "ConfigForgeRuntimeReader::readIntValue".to_owned(),
            CodeTypeRef::Int64 => "v -> Long.parseLong(v.readString())".to_owned(),
            CodeTypeRef::UInt | CodeTypeRef::UInt64 => {
                "v -> new java.math.BigInteger(v.readString())".to_owned()
            }
            CodeTypeRef::Int => "ConfigForgeRuntimeReader::readIntValue".to_owned(),
            CodeTypeRef::Float => "ConfigForgeRuntimeReader::readFloatValue".to_owned(),
            CodeTypeRef::Bool => "ConfigForgeRuntimeReader::readBoolValue".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => {
                "ConfigForgeRuntimeReader::readStringValue".to_owned()
            }
            CodeTypeRef::Color => "ConfigForgeRuntimeReader::readColorValue".to_owned(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => format!(
                "ConfigForgeRuntimeReader::read{}Value",
                java_vector_reader_suffix(*dimension, *element)
            ),
            CodeTypeRef::Enum { name } => format!(
                "ConfigForgeRuntimeReader::{}",
                self.read_enum_function_name(name)?
            ),
            CodeTypeRef::Struct { name } => {
                format!(
                    "{}::{}",
                    self.root_class_name,
                    self.read_type_function_name(name)?
                )
            }
            CodeTypeRef::List(element) => {
                format!(
                    "listReader -> {}",
                    self.read_list_expression(element, "listReader")?
                )
            }
        })
    }

    fn read_list_expression(&self, element: &CodeTypeRef, reader: &str) -> Result<String> {
        Ok(match element {
            CodeTypeRef::Int32
            | CodeTypeRef::UInt32
            | CodeTypeRef::Int64
            | CodeTypeRef::UInt64
            | CodeTypeRef::UInt => {
                let ty = self.java_array_element_type(element)?;
                let read = self.read_value_expression(element)?;
                format!("ConfigForgeRuntimeReader.readObjectList({reader}, {ty}[]::new, {read})")
            }
            CodeTypeRef::Int => format!("ConfigForgeRuntimeReader.readIntList({reader})"),
            CodeTypeRef::Float => format!("ConfigForgeRuntimeReader.readFloatList({reader})"),
            CodeTypeRef::Bool => format!("ConfigForgeRuntimeReader.readBoolList({reader})"),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => format!(
                "ConfigForgeRuntimeReader.readObjectList({reader}, String[]::new, ConfigForgeRuntimeReader::readStringValue)"
            ),
            CodeTypeRef::Color => format!(
                "ConfigForgeRuntimeReader.readObjectList({reader}, {}[]::new, ConfigForgeRuntimeReader::readColorValue)",
                self.java_color_type()
            ),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => {
                let type_name = self.java_vector_type(*dimension, *element);
                let reader_suffix = java_vector_reader_suffix(*dimension, *element);
                format!(
                    "ConfigForgeRuntimeReader.readObjectList({reader}, {type_name}[]::new, ConfigForgeRuntimeReader::read{reader_suffix}Value)"
                )
            }
            CodeTypeRef::Enum { name } => format!(
                "ConfigForgeRuntimeReader.readObjectList({reader}, {}[]::new, ConfigForgeRuntimeReader::{})",
                self.type_name(name)?,
                self.read_enum_function_name(name)?
            ),
            CodeTypeRef::Struct { name } => format!(
                "ConfigForgeRuntimeReader.readObjectList({reader}, {}[]::new, {}::{})",
                self.type_name(name)?,
                self.root_class_name,
                self.read_type_function_name(name)?
            ),
            CodeTypeRef::List(nested) => format!(
                "ConfigForgeRuntimeReader.readObjectList({reader}, {}[]::new, nestedReader -> {})",
                self.java_array_element_type(element)?,
                self.read_list_expression(nested, "nestedReader")?
            ),
        })
    }

    fn java_array_element_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32
            | CodeTypeRef::UInt32
            | CodeTypeRef::Int64
            | CodeTypeRef::UInt64
            | CodeTypeRef::UInt => self.java_type_ref(code_type, false)?,
            CodeTypeRef::Int => "long".to_owned(),
            CodeTypeRef::Float => "double".to_owned(),
            CodeTypeRef::Bool => "boolean".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "String".to_owned(),
            CodeTypeRef::Color => self.java_color_type(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.java_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("{}[]", self.java_array_element_type(element)?),
        })
    }

    fn identifier(&self, name: &str, style: CaseStyle) -> Result<String> {
        naming::make_identifier(name, style, self.keyword_conflict, is_java_keyword, |_| {
            None
        })
        .map_err(|message| {
            crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.java.naming",
                format!("java codegen: {message}"),
                name,
                "valid Java generated identifier",
                "Adjust source names or naming options so Java identifiers can be generated.",
            )
        })
    }

    pub(super) fn java_color_type(&self) -> String {
        self.type_mappings
            .color
            .clone()
            .unwrap_or_else(|| "ConfigForgeColor".to_owned())
    }

    pub(super) fn java_vector_type(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
    ) -> String {
        let mapped = match (dimension, element) {
            (2, CodeVectorElementType::Float) => self.type_mappings.vector2.as_ref(),
            (3, CodeVectorElementType::Float) => self.type_mappings.vector3.as_ref(),
            (4, CodeVectorElementType::Float) => self.type_mappings.vector4.as_ref(),
            (2, CodeVectorElementType::Int) => self.type_mappings.vector2_int.as_ref(),
            (3, CodeVectorElementType::Int) => self.type_mappings.vector3_int.as_ref(),
            (4, CodeVectorElementType::Int) => self.type_mappings.vector4_int.as_ref(),
            _ => None,
        };
        mapped
            .cloned()
            .unwrap_or_else(|| java_vector_reader_suffix(dimension, element))
    }
}

fn suffixed_name(name: String, suffix: &str) -> String {
    if suffix.is_empty() {
        name
    } else {
        format!("{name}{suffix}")
    }
}

pub(super) fn java_vector_reader_suffix(
    dimension: usize,
    element: CodeVectorElementType,
) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => "",
        CodeVectorElementType::Int => "Int",
    };
    format!("ConfigForgeVector{dimension}{suffix}")
}
