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
    generator::typescript::TypeScriptProfile,
};

pub(super) struct TypeScriptNames<'a> {
    options: &'a CodeArtifactOptions,
    profile: TypeScriptProfile,
    uint_policy: super::UIntPolicy,
}

impl<'a> TypeScriptNames<'a> {
    pub(super) fn new(
        options: &'a CodeArtifactOptions,
        profile: TypeScriptProfile,
        uint_policy: super::UIntPolicy,
    ) -> Self {
        Self {
            options,
            profile,
            uint_policy,
        }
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

    pub(super) fn enum_value_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.enum_value)
    }

    pub(super) fn field_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.field)
    }

    pub(super) fn text_function_name(&self, owner_name: &str, field_name: &str) -> Result<String> {
        self.identifier(
            &format!("{owner_name}_{field_name}_text"),
            self.options.naming.function,
        )
    }

    pub(super) fn index_storage_name(&self, index: &CodeIndex) -> Result<String> {
        self.identifier(
            &format!("{}_index", self.index_function_name(index)?),
            self.options.naming.field,
        )
    }

    pub(super) fn lookup_name(&self, field: &str) -> Result<String> {
        self.identifier(&format!("lookup_{field}"), self.options.naming.function)
    }

    pub(super) fn index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let prefix = if index.unique { "get_by" } else { "find_by" };
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("{prefix}_{suffix}"), self.options.naming.function)
    }

    pub(super) fn index_of_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(
            &format!("index_of_by_{suffix}"),
            self.options.naming.function,
        )
    }

    pub(super) fn relation_function_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        let name = foreign_key
            .linked_field
            .as_ref()
            .map(|linked_field| linked_field.name.as_str())
            .unwrap_or(foreign_key.name.as_str());
        self.identifier(name, self.options.naming.function)
    }

    pub(super) fn relation_cache_field_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        let name = foreign_key
            .linked_field
            .as_ref()
            .map(|linked_field| linked_field.name.as_str())
            .unwrap_or(foreign_key.name.as_str());
        self.field_name(&format!("{name}_link"))
    }

    pub(super) fn ts_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "number".to_owned(),
            CodeTypeRef::UInt32 => "number".to_owned(),
            CodeTypeRef::Int64 => "Long".to_owned(),
            CodeTypeRef::UInt64 => "Long".to_owned(),
            CodeTypeRef::UInt if self.uint_policy == super::UIntPolicy::Bigint => {
                "bigint".to_owned()
            }
            CodeTypeRef::UInt => "number".to_owned(),
            CodeTypeRef::Int | CodeTypeRef::Float => "number".to_owned(),
            CodeTypeRef::Bool => "boolean".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "string".to_owned(),
            CodeTypeRef::Color => self.ts_color_type(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => self.ts_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("{}[]", self.ts_type(element)?),
        })
    }

    pub(super) fn ts_field_type(&self, field: &CodeField) -> Result<String> {
        let base_type = self.ts_type(&field.code_type)?;
        if field.required {
            Ok(base_type)
        } else {
            Ok(format!("{base_type} | undefined"))
        }
    }

    pub(super) fn ts_optional_property_suffix(&self, field: &CodeField) -> &'static str {
        if field.required { "" } else { "?" }
    }

    pub(super) fn reader_function_name(&self, type_name: &str) -> Result<String> {
        if self.options.naming.function == CaseStyle::CamelCase {
            return naming::resolve_keyword_conflict(
                format!("read{type_name}"),
                self.options.keyword_conflict,
                naming::is_ts_keyword,
                |_| None,
            )
            .map_err(|message| {
                crate::code_artifact::generator_option_error(
                    CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                    "generator.typescript.naming",
                    format!("typescript codegen: {message}"),
                    type_name,
                    "valid TypeScript reader function identifier",
                    "Adjust source names or naming options so TypeScript reader identifiers can be generated.",
                )
            });
        }
        self.identifier(&format!("read_{type_name}"), self.options.naming.function)
    }

    pub(super) fn ts_read_field_expr(&self, read: FieldReadPlan<'_>) -> Result<String> {
        let source_name = format!("{:?}", read.field.name);
        let mode = if read.required() {
            "Required"
        } else {
            "Optional"
        };
        Ok(match read.operation() {
            ReadOperation::Integer(ty) => {
                let expr = self.ts_read_current_expr(ty)?;
                let mode = mode.to_lowercase();
                format!("{mode}Field(reader, {source_name}, (value) => {expr})")
            }
            ReadOperation::Int => format!("read{mode}Int64(reader, {source_name})"),
            ReadOperation::Float => format!("read{mode}Float64(reader, {source_name})"),
            ReadOperation::Bool => format!("read{mode}Bool(reader, {source_name})"),
            ReadOperation::String => {
                format!("read{mode}String(reader, {source_name})")
            }
            ReadOperation::Color => {
                if read.required() {
                    self.read_required_color_expr(&source_name)
                } else {
                    self.read_optional_color_expr(&source_name)
                }
            }
            ReadOperation::Vector {
                dimension,
                element,
                components,
            } => {
                if read.required() {
                    self.read_required_vector_expr(dimension, element, components, &source_name)
                } else {
                    self.read_optional_vector_expr(dimension, element, components, &source_name)
                }
            }
            ReadOperation::Named(name) => {
                let type_name = self.type_name(name)?;
                let field_mode = if read.required() {
                    "required"
                } else {
                    "optional"
                };
                let reader_function = self.reader_function_name(&type_name)?;
                format!(
                    "{field_mode}Field(reader, {source_name}, (value) => {reader_function}(value))"
                )
            }
            ReadOperation::List(element) => {
                let read_element = self.ts_read_current_expr(element)?;
                format!("read{mode}List(reader, {source_name}, (value) => {read_element})")
            }
        })
    }

    fn ts_read_current_expr(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match ReadOperation::from(code_type) {
            ReadOperation::Integer(ty) => match ty {
                CodeTypeRef::Int32 | CodeTypeRef::UInt32 => "value.asInt64()".to_owned(),
                CodeTypeRef::UInt if self.uint_policy == super::UIntPolicy::Bigint => concat!(
                    "(() => { const s = value.asString(); ",
                    "if (!/^[0-9]+$/.test(s) || s.length > 20) throw RuntimeDataError.decode('invalid uint'); ",
                    "const n = BigInt(s); if (n > 18446744073709551615n) throw RuntimeDataError.decode('uint overflow'); return n; })()"
                ).to_owned(),
                CodeTypeRef::UInt => concat!(
                    "(() => { const n = Number(value.asString()); ",
                    "if (!Number.isSafeInteger(n) || n < 0) throw RuntimeDataError.decode('unsafe uint'); ",
                    "return n; })()"
                ).to_owned(),
                _ => "BigInt(value.asString())".to_owned(),
            },
            ReadOperation::Int => "value.asInt64()".to_owned(),
            ReadOperation::Float => "value.asFloat64()".to_owned(),
            ReadOperation::Bool => "value.asBool()".to_owned(),
            ReadOperation::String => "value.asString()".to_owned(),
            ReadOperation::Color => self.read_color_expr("value"),
            ReadOperation::Vector {
                dimension,
                element,
                components,
            } => self.read_vector_expr(dimension, element, components, "value"),
            ReadOperation::Named(name) => {
                let type_name = self.type_name(name)?;
                let reader_function = self.reader_function_name(&type_name)?;
                format!("{reader_function}(value)")
            }
            ReadOperation::List(element) => {
                let nested = self.ts_read_current_expr(element)?;
                format!("readList(value, (value) => {nested})")
            }
        })
    }

    pub(super) fn ts_index_storage(&self, index: &CodeIndex, _table: &CodeTable) -> Result<String> {
        let key_type = if index.fields.len() == 1 {
            self.ts_field_type(&index.fields[0])?
        } else {
            "string".to_owned()
        };
        if index.unique {
            Ok(format!("Map<{key_type}, number>"))
        } else {
            Ok(format!("Map<{key_type}, number[]>"))
        }
    }

    pub(super) fn ts_key_expr(&self, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(format!("row.{}", self.field_name(&index.fields[0].name)?))
        } else {
            Ok(format!(
                "JSON.stringify([{}], (_, v) => typeof v === \"bigint\" ? v.toString() : v)",
                index
                    .fields
                    .iter()
                    .map(|field| Ok(format!("row.{}", self.field_name(&field.name)?)))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn ts_lookup_key(&self, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.field_name(&index.fields[0].name)
        } else {
            Ok(format!(
                "JSON.stringify([{}], (_, v) => typeof v === \"bigint\" ? v.toString() : v)",
                index
                    .fields
                    .iter()
                    .map(|field| self.field_name(&field.name))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn ts_relation_lookup_key(
        &self,
        target_index: &CodeIndex,
        values: &[String],
    ) -> Result<String> {
        if target_index.fields.len() == 1 {
            Ok(values.first().cloned().unwrap_or_default())
        } else {
            Ok(format!(
                "JSON.stringify([{}], (_, v) => typeof v === \"bigint\" ? v.toString() : v)",
                values.join(", ")
            ))
        }
    }

    pub(super) fn identifier(&self, value: &str, style: CaseStyle) -> Result<String> {
        naming::make_identifier(
            value,
            style,
            self.options.keyword_conflict,
            naming::is_ts_keyword,
            |_| None,
        )
        .map_err(|message| {
            crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.typescript.naming",
                format!("typescript codegen: {message}"),
                value,
                "valid TypeScript generated identifier",
                "Adjust source names or naming options so TypeScript identifiers can be generated.",
            )
        })
    }

    fn ts_color_type(&self) -> String {
        match self.profile {
            TypeScriptProfile::Standard => "ConfigForgeColor".to_owned(),
            TypeScriptProfile::CocosCreator => "Color".to_owned(),
        }
    }

    fn ts_vector_type(&self, dimension: usize, element: CodeVectorElementType) -> String {
        match (self.profile, dimension, element) {
            (TypeScriptProfile::CocosCreator, 2, CodeVectorElementType::Float) => "Vec2".to_owned(),
            (TypeScriptProfile::CocosCreator, 3, CodeVectorElementType::Float) => "Vec3".to_owned(),
            (TypeScriptProfile::CocosCreator, 4, CodeVectorElementType::Float) => "Vec4".to_owned(),
            _ => ts_fallback_vector_type(dimension, element),
        }
    }

    fn read_required_color_expr(&self, source_name: &str) -> String {
        format!(
            "requiredField(reader, {source_name}, (value) => {})",
            self.read_color_expr("value")
        )
    }

    fn read_optional_color_expr(&self, source_name: &str) -> String {
        format!(
            "optionalField(reader, {source_name}, (value) => {})",
            self.read_color_expr("value")
        )
    }

    fn read_color_expr(&self, reader: &str) -> String {
        match self.profile {
            TypeScriptProfile::Standard => format!("readColor({reader})"),
            TypeScriptProfile::CocosCreator => {
                format!("readColor({reader}, (r, g, b, a) => new Color(r, g, b, a))")
            }
        }
    }

    fn read_required_vector_expr(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
        components: &[String],
        source_name: &str,
    ) -> String {
        format!(
            "requiredField(reader, {source_name}, (value) => {})",
            self.read_vector_expr(dimension, element, components, "value")
        )
    }

    fn read_optional_vector_expr(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
        components: &[String],
        source_name: &str,
    ) -> String {
        format!(
            "optionalField(reader, {source_name}, (value) => {})",
            self.read_vector_expr(dimension, element, components, "value")
        )
    }

    fn read_vector_expr(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
        components: &[String],
        reader: &str,
    ) -> String {
        let helper = format!("read{}", ts_fallback_vector_type(dimension, element));
        let component_array = ts_string_array(components);
        let Some(constructor) = self.vector_constructor(dimension, element) else {
            return format!("{helper}({reader}, {component_array})");
        };
        format!("{helper}({reader}, {component_array}, {constructor})")
    }

    fn vector_constructor(
        &self,
        dimension: usize,
        element: CodeVectorElementType,
    ) -> Option<String> {
        if !matches!(self.profile, TypeScriptProfile::CocosCreator)
            || !matches!(element, CodeVectorElementType::Float)
            || !(2..=4).contains(&dimension)
        {
            return None;
        }
        let args = (0..dimension)
            .map(|index| format!("v{}", index + 1))
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!("({args}) => new Vec{dimension}({args})"))
    }
}

fn ts_fallback_vector_type(dimension: usize, element: CodeVectorElementType) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => "",
        CodeVectorElementType::Int => "Int",
    };
    format!("ConfigForgeVector{dimension}{suffix}")
}

fn ts_string_array(values: &[String]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|value| format!("{value:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
