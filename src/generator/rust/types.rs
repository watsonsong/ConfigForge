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

pub(super) struct RustNames<'a> {
    options: &'a CodeArtifactOptions,
}

impl<'a> RustNames<'a> {
    pub(super) fn new(options: &'a CodeArtifactOptions) -> Self {
        Self { options }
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

    pub(super) fn index_storage_name(&self, index: &CodeIndex) -> Result<String> {
        self.field_name(index.storage_owner.as_deref().unwrap_or(&index.name))
    }

    pub(super) fn lookup_name(&self, field: &str) -> Result<String> {
        self.identifier(&format!("lookup_{field}"), self.options.naming.function)
    }

    pub(super) fn index_function_name(&self, index: &CodeIndex) -> Result<String> {
        let prefix = if index.unique { "get_by" } else { "find_by" };
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("{prefix}_{suffix}"), self.options.naming.function)
    }

    pub(super) fn query_name(&self, index: &CodeIndex, prefix: &str) -> Result<String> {
        self.identifier(
            &format!("{prefix}_by_{}", index.name.trim_start_matches("by_")),
            self.options.naming.function,
        )
    }

    pub(super) fn weighted_names(&self, index: &CodeIndex) -> Result<[String; 3]> {
        let suffix = index.name.trim_start_matches("by_");
        let method = |prefix: &str| {
            self.identifier(
                &format!("{prefix}_by_{suffix}"),
                self.options.naming.function,
            )
        };
        Ok([
            method("total_weight")?,
            method("choose")?,
            method("sum_weights")?,
        ])
    }

    pub(super) fn index_iter_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(&format!("iter_by_{suffix}"), self.options.naming.function)
    }

    pub(super) fn index_of_function_name(&self, index: &CodeIndex) -> Result<String> {
        let suffix = index.name.trim_start_matches("by_");
        self.identifier(
            &format!("index_of_by_{suffix}"),
            self.options.naming.function,
        )
    }

    pub(super) fn reverse_name(&self, name: &str) -> Result<String> {
        self.identifier(name, self.options.naming.function)
    }

    pub(super) fn relation_function_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        self.identifier(
            foreign_key
                .linked_field
                .as_ref()
                .map(|linked_field| linked_field.name.as_str())
                .unwrap_or(foreign_key.name.as_str()),
            self.options.naming.function,
        )
    }

    pub(super) fn relation_cache_field_name(&self, foreign_key: &CodeForeignKey) -> Result<String> {
        self.field_name(&format!(
            "{}_link",
            self.relation_function_name(foreign_key)?
        ))
    }

    pub(super) fn rust_type(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match code_type {
            CodeTypeRef::Int32 => "i32".to_owned(),
            CodeTypeRef::UInt32 => "u32".to_owned(),
            CodeTypeRef::Int64 => "i64".to_owned(),
            CodeTypeRef::UInt64 => "u64".to_owned(),
            CodeTypeRef::UInt => "u64".to_owned(),
            CodeTypeRef::Int => "i64".to_owned(),
            CodeTypeRef::Float => "f64".to_owned(),
            CodeTypeRef::Bool => "bool".to_owned(),
            CodeTypeRef::String | CodeTypeRef::Text | CodeTypeRef::Asset => "String".to_owned(),
            CodeTypeRef::Color => "ConfigForgeColor".to_owned(),
            CodeTypeRef::Vector {
                dimension, element, ..
            } => rust_vector_type(*dimension, *element),
            CodeTypeRef::Enum { name } | CodeTypeRef::Struct { name } => self.type_name(name)?,
            CodeTypeRef::List(element) => format!("Vec<{}>", self.rust_type(element)?),
        })
    }

    pub(super) fn rust_field_type(&self, field: &CodeField) -> Result<String> {
        let base_type = self.rust_type(&field.code_type)?;
        if field.required {
            Ok(base_type)
        } else {
            Ok(format!("Option<{base_type}>"))
        }
    }

    pub(super) fn rust_read_field_expr(&self, read: FieldReadPlan<'_>) -> Result<String> {
        let source_name = format!("{:?}", read.field.name);
        let mode = if read.required() {
            "required"
        } else {
            "optional"
        };
        Ok(match read.operation() {
            ReadOperation::Integer(ty) => {
                let expr = self.rust_read_current_expr(ty)?;
                format!("with_{mode}_field(reader, {source_name}, |value| {expr})?")
            }
            ReadOperation::Int => format!("read_{mode}_i64(reader, {source_name})?"),
            ReadOperation::Float => format!("read_{mode}_f64(reader, {source_name})?"),
            ReadOperation::Bool => format!("read_{mode}_bool(reader, {source_name})?"),
            ReadOperation::String => {
                format!("read_{mode}_string(reader, {source_name})?")
            }
            ReadOperation::Color => format!("read_{mode}_color(reader, {source_name})?"),
            ReadOperation::Vector {
                dimension, element, ..
            } => format!(
                "read_{mode}_{}(reader, {source_name})?",
                rust_vector_reader_suffix(dimension, element)
            ),
            ReadOperation::Named(name) => {
                let type_name = self.type_name(name)?;
                format!("with_{mode}_field(reader, {source_name}, {type_name}::read_from_reader)?")
            }
            ReadOperation::List(element) => {
                let read_element = self.rust_read_current_expr(element)?;
                format!("read_{mode}_list(reader, {source_name}, |value| {read_element})?")
            }
        })
    }

    fn rust_read_current_expr(&self, code_type: &CodeTypeRef) -> Result<String> {
        Ok(match ReadOperation::from(code_type) {
            ReadOperation::Integer(ty) => {
                let name = self.rust_type(ty)?;
                if matches!(ty, CodeTypeRef::Int32 | CodeTypeRef::UInt32) {
                    format!(
                        "{name}::try_from(value.as_i64()?).map_err(|e| RuntimeDataError::decode(e.to_string()))"
                    )
                } else {
                    format!(
                        "value.as_string()?.parse::<{name}>().map_err(|e| RuntimeDataError::decode(e.to_string()))"
                    )
                }
            }
            ReadOperation::Int => "value.as_i64()".to_owned(),
            ReadOperation::Float => "value.as_f64()".to_owned(),
            ReadOperation::Bool => "value.as_bool()".to_owned(),
            ReadOperation::String => "value.as_string()".to_owned(),
            ReadOperation::Color => "read_color(value)".to_owned(),
            ReadOperation::Vector {
                dimension, element, ..
            } => format!(
                "read_{}(value)",
                rust_vector_reader_suffix(dimension, element)
            ),
            ReadOperation::Named(name) => {
                format!("{}::read_from_reader(value)", self.type_name(name)?)
            }
            ReadOperation::List(element) => {
                let nested = self.rust_read_current_expr(element)?;
                format!("read_list(value, |value| {nested})")
            }
        })
    }

    pub(super) fn rust_index_storage(&self, index: &CodeIndex) -> Result<String> {
        if index.dense {
            return Ok("(i128, Vec<usize>)".to_owned());
        }
        let key_type = self.rust_key_type(index)?;
        if index.unique {
            Ok(format!("HashMap<{key_type}, usize>"))
        } else {
            Ok(format!("HashMap<{key_type}, Vec<usize>>"))
        }
    }

    pub(super) fn rust_key_type(&self, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.rust_field_type(&index.fields[0])
        } else {
            Ok(format!(
                "({})",
                index
                    .fields
                    .iter()
                    .map(|field| self.rust_field_type(field))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn rust_key_expr(&self, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            Ok(format!(
                "row.{}.clone()",
                self.field_name(&index.fields[0].name)?
            ))
        } else {
            Ok(format!(
                "({})",
                index
                    .fields
                    .iter()
                    .map(|field| Ok(format!("row.{}.clone()", self.field_name(&field.name)?)))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn rust_lookup_key(&self, index: &CodeIndex) -> Result<String> {
        if index.fields.len() == 1 {
            self.field_name(&index.fields[0].name)
        } else {
            Ok(format!(
                "({})",
                index
                    .fields
                    .iter()
                    .map(|field| self.field_name(&field.name))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ))
        }
    }

    pub(super) fn rust_relation_lookup_key(
        &self,
        foreign_key: &CodeForeignKey,
        target_index: &CodeIndex,
        value_exprs: &[String],
    ) -> Result<String> {
        if target_index.fields.len() == 1 {
            Ok(value_exprs[0].clone())
        } else if value_exprs.len() == foreign_key.fields.len() {
            Ok(format!("({})", value_exprs.join(", ")))
        } else {
            Err(crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.rust.relations",
                format!(
                    "rust codegen: foreign key `{}` source field count does not match target index `{}`",
                    foreign_key.name, target_index.name
                ),
                format!(
                    "{} source fields for {} target index fields",
                    value_exprs.len(),
                    target_index.fields.len()
                ),
                "foreign key source field count matching target index field count",
                "Check foreign key linked fields and target index declarations before Rust codegen.",
            ))
        }
    }

    pub(super) fn identifier(&self, value: &str, style: CaseStyle) -> Result<String> {
        naming::make_identifier(
            value,
            style,
            self.options.keyword_conflict,
            naming::is_rust_keyword,
            |identifier| Some(format!("r#{identifier}")),
        )
        .map_err(|message| {
            crate::code_artifact::generator_option_error(
                CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
                "generator.rust.naming",
                format!("rust codegen: {message}"),
                value,
                "valid Rust generated identifier",
                "Adjust source names or naming options so Rust identifiers can be generated.",
            )
        })
    }
}

fn rust_vector_type(dimension: usize, element: CodeVectorElementType) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => "",
        CodeVectorElementType::Int => "Int",
    };
    format!("ConfigForgeVector{dimension}{suffix}")
}

fn rust_vector_reader_suffix(dimension: usize, element: CodeVectorElementType) -> String {
    let suffix = match element {
        CodeVectorElementType::Float => String::new(),
        CodeVectorElementType::Int => "_int".to_owned(),
    };
    format!("vector{dimension}{suffix}")
}
