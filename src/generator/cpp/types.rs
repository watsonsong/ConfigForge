// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use crate::{
    Result,
    code_artifact::{
        CaseStyle, CodeArtifactOptions, CodeField, CodeFragment, CodeFragmentPayload, CodeIndex,
        CodeTable, CodeTableKind, CodeTypeRef, CodeVectorElementType, FieldReadPlan, ReadOperation,
        ir::CodeForeignKey, naming,
    },
    diagnostic::code::CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
};

use super::CppCodegenOptions;

pub(super) struct CppNames<'a> {
    options: &'a CodeArtifactOptions,
    cpp_options: &'a CppCodegenOptions,
}

impl<'a> CppNames<'a> {
    pub(super) fn new(
        options: &'a CodeArtifactOptions,
        cpp_options: &'a CppCodegenOptions,
    ) -> Self {
        Self {
            options,
            cpp_options,
        }
    }

    pub(super) fn cpp_options(&self) -> &CppCodegenOptions {
        self.cpp_options
    }

    pub(super) fn type_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.type_name)
    }

    pub(super) fn row_type_name(&self, table_name: &str) -> Result<String> {
        self.type_name(&format!("{table_name}_row"))
    }

    pub(super) fn repository_type_name(&self, table_name: &str) -> Result<String> {
        self.type_name(&format!("{table_name}_table"))
    }

    pub(super) fn table_data_type_name(&self, table: &CodeTable) -> Result<String> {
        match table.kind {
            CodeTableKind::Object => self.row_type_name(&table.name),
            CodeTableKind::Collection => self.repository_type_name(&table.name),
        }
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
        self.fragment_payload_type_name_for_type_name(&table.name, fragment)
    }

    pub(super) fn fragment_payload_type_name_for_type_name(
        &self,
        table_name: &str,
        fragment: &CodeFragment,
    ) -> Result<String> {
        match &fragment.payload {
            CodeFragmentPayload::InlineFields => {
                self.fragment_type_name(table_name, &fragment.name)
            }
            CodeFragmentPayload::Struct { name } => self.type_name(name),
        }
    }

    pub(super) fn enum_variant_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.enum_value)
    }

    pub(super) fn field_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.field)
    }

    pub(super) fn text_function_name(&self, field_name: &str) -> Result<String> {
        self.identifier(&format!("{field_name}_text"), self.options.naming.function)
    }

    pub(super) fn member_name(&self, name: &str) -> Result<String> {
        Ok(format!("{}_", self.field_name(name)?))
    }

    pub(super) fn index_storage_name(&self, index: &CodeIndex) -> Result<String> {
        Ok(format!("{}_", self.field_name(&index.name)?))
    }

    pub(super) fn lookup_name(&self, field: &str) -> Result<String> {
        self.identifier(&format!("lookup_{field}"), self.options.naming.function)
    }

    pub(super) fn index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let prefix = if index.unique { "get_by" } else { "find_by" };
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("{prefix}_{suffix}"), self.options.naming.function)
    }

    pub(super) fn lower_bound_index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(
            &format!("lower_bound_by_{suffix}"),
            self.options.naming.function,
        )
    }

    pub(super) fn upper_bound_index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(
            &format!("upper_bound_by_{suffix}"),
            self.options.naming.function,
        )
    }

    pub(super) fn range_index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("range_by_{suffix}"), self.options.naming.function)
    }

    pub(super) fn relation_function_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        let name = foreign_key
            .linked_field
            .as_ref()
            .map(|linked_field| linked_field.name.as_str())
            .unwrap_or(foreign_key.name.as_str());
        self.identifier(&format!("get_{name}"), self.options.naming.function)
    }

    pub(super) fn relation_cache_member_name(
        &self,
        foreign_key: &CodeForeignKey,
    ) -> Result<String> {
        Ok(format!(
            "{}{}",
            self.field_name(
                foreign_key
                    .linked_field
                    .as_ref()
                    .map(|linked_field| linked_field.name.as_str())
                    .unwrap_or(foreign_key.name.as_str())
            )?,
            "_link"
        ))
    }

    pub(super) fn reader_function_name(&self, type_name: &str) -> Result<String> {
        self.identifier(&format!("read_{type_name}"), self.options.naming.function)
    }

    pub(super) fn cpp_index_params(&self, index: &CodeIndex) -> Result<String> {
        index
            .fields
            .iter()
            .map(|field| {
                Ok(format!(
                    "{} {}",
                    self.cpp_field_type(field)?,
                    self.field_name(&field.name)?
                ))
            })
            .collect::<Result<Vec<_>>>()
            .map(|params| params.join(", "))
    }

    pub(super) fn cpp_range_index_params(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
    ) -> Result<String> {
        let key_type = self.cpp_key_type(table, index)?;
        Ok(format!("{} lower, {} upper", key_type, key_type))
    }

    pub(super) fn cpp_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "std::int32_t".to_owned(),
            CodeTypeRef::UInt32 => "std::uint32_t".to_owned(),
            CodeTypeRef::Int64 => "std::int64_t".to_owned(),
            CodeTypeRef::UInt64 => "std::uint64_t".to_owned(),
            CodeTypeRef::UInt => "std::uint64_t".to_owned(),
            CodeTypeRef::Int => "std::int64_t".to_owned(),
            CodeTypeRef::Float => "double".to_owned(),
            CodeTypeRef::Bool => "bool".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => {
                "std::string".to_owned()
            }
            CodeTypeRef::Color => self
                .cpp_options
                .type_mappings
                .color
                .clone()
                .unwrap_or_else(|| "ConfigForgeColor".to_owned()),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.cpp_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("std::vector<{}>", self.cpp_type(element)?),
        })
    }

    pub(super) fn cpp_field_type(&self, field: &CodeField) -> Result<String> {
        let base_type = self.cpp_type(&field.code_type)?;
        if field.required {
            Ok(base_type)
        } else {
            Ok(format!("std::optional<{base_type}>"))
        }
    }

    pub(super) fn cpp_read_field_expr(&self, read: FieldReadPlan<'_>) -> Result<String> {
        let source_name = format!("{:?}", read.field.name);
        let mode = if read.required() {
            "Required"
        } else {
            "Optional"
        };
        Ok(match read.operation() {
            ReadOperation::Integer(ty) => {
                let expr = self.cpp_read_current_expr(ty)?;
                format!(
                    "{mode}Field(reader, {source_name}, [](IRuntimeDataReader& value) {{ return {expr}; }})"
                )
            }
            ReadOperation::Int => format!("Read{mode}Int64(reader, {source_name})"),
            ReadOperation::Float => format!("Read{mode}Double(reader, {source_name})"),
            ReadOperation::Bool => format!("Read{mode}Bool(reader, {source_name})"),
            ReadOperation::String => {
                format!("Read{mode}String(reader, {source_name})")
            }
            ReadOperation::Color => format!("Read{mode}Color(reader, {source_name})"),
            ReadOperation::Vector {
                dimension, element, ..
            } => format!(
                "Read{mode}{}(reader, {source_name})",
                cpp_vector_reader_suffix(dimension, element)
            ),
            ReadOperation::Named(name) => {
                let type_name = self.type_name(name)?;
                let reader_function = self.reader_function_name(&type_name)?;
                format!(
                    concat!(
                        "{mode}Field(reader, {source_name}, [](IRuntimeDataReader& value) {{\n",
                        "            return {reader_function}(value);\n",
                        "        }})",
                    ),
                    reader_function = reader_function,
                    source_name = source_name,
                    mode = mode,
                )
            }
            ReadOperation::List(element) => {
                let read_element = self.cpp_read_current_expr(element)?;
                format!(
                    concat!(
                        "Read{mode}List(reader, {source_name}, [](IRuntimeDataReader& value) {{\n",
                        "            return {read_element};\n",
                        "        }})",
                    ),
                    read_element = read_element,
                    source_name = source_name,
                    mode = mode,
                )
            }
        })
    }

    fn cpp_read_current_expr(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match ReadOperation::from(code_type) {
            ReadOperation::Integer(ty) => {
                let name = self.cpp_type(ty)?;
                let expr = match ty {
                    CodeTypeRef::Int32 | CodeTypeRef::UInt32 => "value.AsInt64()",
                    CodeTypeRef::Int64 => "std::stoll(value.AsString())",
                    _ => "std::stoull(value.AsString())",
                };
                format!("static_cast<{name}>({expr})")
            }
            ReadOperation::Int => "value.AsInt64()".to_owned(),
            ReadOperation::Float => "value.AsDouble()".to_owned(),
            ReadOperation::Bool => "value.AsBool()".to_owned(),
            ReadOperation::String => "value.AsString()".to_owned(),
            ReadOperation::Color => "ReadColor(value)".to_owned(),
            ReadOperation::Vector {
                dimension, element, ..
            } => format!(
                "Read{}(value)",
                cpp_vector_reader_suffix(dimension, element)
            ),
            ReadOperation::Named(name) => {
                format!(
                    "{}(value)",
                    self.reader_function_name(&self.type_name(name)?)?
                )
            }
            ReadOperation::List(element) => {
                let nested = self.cpp_read_current_expr(element)?;
                format!(
                    concat!(
                        "ReadList(value, [](IRuntimeDataReader& value) {{\n",
                        "                return {nested};\n",
                        "            }})",
                    ),
                    nested = nested,
                )
            }
        })
    }

    pub(super) fn cpp_index_storage(&self, table: &CodeTable, index: &CodeIndex) -> Result<String> {
        let key = self.cpp_key_type(table, index)?;
        if index.ordered {
            return Ok(format!("std::vector<std::pair<{key}, std::size_t>>"));
        }
        let hash = if index.fields.len() == 1 {
            String::new()
        } else {
            format!(
                ", {}",
                self.compound_index_key_hash_type_name(table, index)?
            )
        };
        if index.unique {
            Ok(format!("std::unordered_map<{key}, std::size_t{hash}>"))
        } else {
            Ok(format!(
                "std::unordered_map<{key}, std::vector<std::size_t>{hash}>"
            ))
        }
    }

    pub(super) fn cpp_key_type(&self, table: &CodeTable, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.cpp_field_type(&index.fields[0])
        } else {
            self.compound_index_key_type_name(table, index)
        }
    }

    pub(super) fn cpp_row_key_expr(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
        row_expr: &str,
    ) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(format!(
                "{}.{}",
                row_expr,
                self.field_name(&index.fields[0].name)?
            ))
        } else {
            self.cpp_compound_key_expr(
                table,
                index,
                index
                    .fields
                    .iter()
                    .map(|field| Ok(format!("{}.{}", row_expr, self.field_name(&field.name)?))),
            )
        }
    }

    pub(super) fn cpp_lookup_key_expr(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
    ) -> Result<String> {
        if index.fields.len() == 1 {
            self.field_name(&index.fields[0].name)
        } else {
            self.cpp_compound_key_expr(
                table,
                index,
                index
                    .fields
                    .iter()
                    .map(|field| self.field_name(&field.name)),
            )
        }
    }

    pub(super) fn cpp_compound_key_expr(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
        values: impl Iterator<Item = Result<String>>,
    ) -> Result<String> {
        Ok(format!(
            "{}{{{}}}",
            self.compound_index_key_type_name(table, index)?,
            values.collect::<Result<Vec<_>>>()?.join(", ")
        ))
    }

    pub(super) fn compound_index_key_type_name(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
    ) -> Result<String> {
        self.type_name(&format!("{}_{}_key", table.name, index.name))
    }

    pub(super) fn compound_index_key_hash_type_name(
        &self,
        table: &CodeTable,
        index: &CodeIndex,
    ) -> Result<String> {
        self.type_name(&format!("{}_{}_key_hash", table.name, index.name))
    }

    pub(super) fn identifier(&self, value: &str, style: CaseStyle) -> Result<String> {
        naming::make_identifier(
            value,
            style,
            self.options.keyword_conflict,
            naming::is_cpp_keyword,
            |_| None,
        )
        .map_err(|message| {
            crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.cpp.naming",
                format!("cpp codegen: {message}"),
                value,
                "valid C++ generated identifier",
                "Adjust source names or naming options so C++ identifiers can be generated.",
            )
        })
    }

    pub(super) fn cpp_vector_type(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
    ) -> String {
        let mapped = match (dimension, element) {
            (2, CodeVectorElementType::Float) => self.cpp_options.type_mappings.vector2.as_ref(),
            (3, CodeVectorElementType::Float) => self.cpp_options.type_mappings.vector3.as_ref(),
            (4, CodeVectorElementType::Float) => self.cpp_options.type_mappings.vector4.as_ref(),
            (2, CodeVectorElementType::Int) => self.cpp_options.type_mappings.vector2_int.as_ref(),
            (3, CodeVectorElementType::Int) => self.cpp_options.type_mappings.vector3_int.as_ref(),
            (4, CodeVectorElementType::Int) => self.cpp_options.type_mappings.vector4_int.as_ref(),
            _ => None,
        };
        mapped
            .cloned()
            .unwrap_or_else(|| cpp_vector_reader_suffix(dimension, element))
    }
}

pub(super) fn cpp_vector_reader_suffix(dimension: usize, element: CodeVectorElementType) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => "",
        CodeVectorElementType::Int => "Int",
    };
    format!("ConfigForgeVector{dimension}{suffix}")
}
