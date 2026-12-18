// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::write_file_header;
use serde::{Deserialize, Serialize};

use crate::{
    ConfigForgeError, Result,
    artifact::ArtifactSink,
    code_artifact::runtime_interface::{
        RuntimeInterfaceManifest, recommended_runtime_reader_adapters,
        runtime_interface_manifest_path as shared_runtime_interface_manifest_path,
    },
    diagnostic::code::CF_GENERATOR_INVALID_OPTION,
};

use super::{
    ArtifactGenerator, CaseStyle, CodeExportInput, CodeField, CodeFragmentPayload, CodeGenerator,
    CodeModel, CodeTableKind, CodeWriterConfig, CodeWriterLike, GeneratorCommonInput,
    GeneratorRequirements, I18nFunctionReturn, I18nMode, I18nOptions, NamingConfig,
    RuntimeInterfaceEmit, RuntimeInterfaceMode, build_code_model,
    ir::require_non_empty_index_fields,
};

mod reader;
mod repository;
mod runtime;
mod symbols;
mod types;

use reader::{
    render_enum_reader_source, render_fragment_reader_source, render_row_reader_source,
    render_struct_reader_source,
};
use repository::{
    render_compound_index_key_structs, render_game_data_load_source, render_lazy_game_data_source,
    render_row_relation_cache_members, render_row_relation_declarations,
    render_row_relation_methods, render_table, render_table_source,
};
use runtime::{
    render_reader_helpers_source, render_runtime_interface_include, render_runtime_interfaces,
};
use symbols::validate_generated_symbols;
use types::CppNames;

#[cfg(test)]
mod tests;

pub const LANGUAGE: &str = "cpp";

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CppCodegenOptions {
    #[serde(default)]
    pub namespace: Option<String>,
    #[serde(default)]
    pub runtime_interface: RuntimeInterfaceMode,
    #[serde(default)]
    pub runtime_interface_emit: RuntimeInterfaceEmit,
    #[serde(default)]
    pub runtime_core_header: Option<String>,
    #[serde(default)]
    pub runtime_core_namespace: Option<String>,
    #[serde(default)]
    pub type_mappings: CppTypeMappings,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CppTypeMappings {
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

pub(crate) struct CppCodeGenerator;

impl CodeGenerator for CppCodeGenerator {
    fn language(&self) -> &'static str {
        LANGUAGE
    }

    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::PascalCase,
            field: CaseStyle::SnakeCase,
            function: CaseStyle::PascalCase,
            constant: CaseStyle::PascalCase,
        }
    }

    fn default_formatting(&self) -> CodeWriterConfig {
        CodeWriterConfig::default().with_indent_width(4)
    }

    #[cfg(test)]
    fn generate(&self, input: &CodeExportInput<'_>) -> Result<Vec<super::GeneratedFile>> {
        let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
        require_non_empty_index_fields(&model)?;
        let cpp_options = input
            .target
            .options
            .language_options::<CppCodegenOptions>(LANGUAGE)?;
        validate_runtime_interface_options(&cpp_options)?;
        let names = CppNames::new(&input.target.options, &cpp_options);
        validate_generated_symbols(&model, &names)?;
        let mut header = super::CodeWriter::new(input.target.options.formatting);
        let namespace = cpp_options
            .namespace
            .as_ref()
            .or(input.target.namespace.as_ref());
        let namespace = namespace.map(String::as_str);
        let header_file_name = input.target.single_file_name("generated", "hpp");
        let source_file_name = format!("{}.cpp", input.target.file_stem("generated"));
        render_header_file(
            self,
            &mut header,
            input,
            &model,
            namespace,
            &names,
            &cpp_options,
        )?;
        let mut source = super::CodeWriter::new(input.target.options.formatting);
        render_source_file(
            self,
            &mut source,
            input,
            &model,
            namespace,
            &names,
            &header_file_name,
        )?;

        let mut files = vec![
            super::GeneratedFile {
                path: input.target.out_dir.join(header_file_name),
                content: header.finish(),
            },
            super::GeneratedFile {
                path: input.target.out_dir.join(source_file_name),
                content: source.finish(),
            },
        ];
        if matches!(
            cpp_options.runtime_interface_emit,
            RuntimeInterfaceEmit::Reference
        ) {
            files.push(super::GeneratedFile {
                path: runtime_interface_manifest_path(input),
                content: cpp_runtime_interface_manifest(input, &cpp_options)?,
            });
        }
        Ok(files)
    }

    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
        require_non_empty_index_fields(&model)?;
        let cpp_options = input
            .target
            .options
            .language_options::<CppCodegenOptions>(LANGUAGE)?;
        validate_runtime_interface_options(&cpp_options)?;
        let names = CppNames::new(&input.target.options, &cpp_options);
        validate_generated_symbols(&model, &names)?;
        let namespace = cpp_options
            .namespace
            .as_ref()
            .or(input.target.namespace.as_ref());
        let namespace = namespace.map(String::as_str);
        let header_file_name = input.target.single_file_name("generated", "hpp");
        let source_file_name = format!("{}.cpp", input.target.file_stem("generated"));
        let header_path = input.target.out_dir.join(&header_file_name);
        let source_path = input.target.out_dir.join(source_file_name);

        super::write_code_to_sink(
            sink,
            header_path,
            input.target.options.formatting,
            |header| {
                render_header_file(self, header, input, &model, namespace, &names, &cpp_options)?;
                Ok(())
            },
        )?;

        super::write_code_to_sink(
            sink,
            source_path,
            input.target.options.formatting,
            |source| {
                render_source_file(
                    self,
                    source,
                    input,
                    &model,
                    namespace,
                    &names,
                    &header_file_name,
                )?;
                Ok(())
            },
        )?;

        if matches!(
            cpp_options.runtime_interface_emit,
            RuntimeInterfaceEmit::Reference
        ) {
            let manifest_path = runtime_interface_manifest_path(input);
            super::write_code_to_sink(
                sink,
                manifest_path,
                CodeWriterConfig::default().with_indent_width(2),
                |manifest| {
                    let manifest_content = cpp_runtime_interface_manifest(input, &cpp_options)?;
                    manifest.raw(&manifest_content);
                    Ok(())
                },
            )?;
        }

        Ok(())
    }
}

impl ArtifactGenerator for CppCodeGenerator {
    fn type_id(&self) -> &'static str {
        LANGUAGE
    }

    fn aliases(&self) -> &'static [&'static str] {
        &["c++"]
    }

    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }

    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<std::path::PathBuf>> {
        let input = input.code_export_input(self)?;
        let options = input
            .target
            .options
            .language_options::<CppCodegenOptions>(LANGUAGE)?;
        validate_runtime_interface_options(&options)?;
        let mut paths = vec![
            input
                .target
                .out_dir
                .join(input.target.single_file_name("generated", "hpp")),
            input
                .target
                .out_dir
                .join(format!("{}.cpp", input.target.file_stem("generated"))),
        ];
        if matches!(
            options.runtime_interface_emit,
            RuntimeInterfaceEmit::Reference
        ) {
            paths.push(runtime_interface_manifest_path(&input));
        }
        Ok(paths)
    }

    fn generate(
        &self,
        input: &crate::generator::GeneratorTaskInput<'_, '_>,
        sink: &ArtifactSink,
    ) -> Result<()> {
        let input = &input.common;
        super::generate_code_artifact_to_sink(self, input, sink)
    }
}

fn validate_runtime_interface_options(options: &CppCodegenOptions) -> Result<()> {
    if matches!(options.runtime_interface, RuntimeInterfaceMode::External) {
        validate_optional_single_line("runtime_core_header", &options.runtime_core_header)?;
        validate_optional_single_line("runtime_core_namespace", &options.runtime_core_namespace)?;
    }
    if matches!(
        options.runtime_interface_emit,
        RuntimeInterfaceEmit::Reference
    ) && !matches!(options.runtime_interface, RuntimeInterfaceMode::External)
    {
        return Err(crate::code_artifact::generator_option_error(
            CF_GENERATOR_INVALID_OPTION,
            "generator.cpp.options",
            "cpp runtime_interface_emit=reference requires runtime_interface=external".to_owned(),
            "runtime_interface_emit=reference",
            "runtime_interface=external",
            "Set cpp.runtime_interface to external when referencing a packaged runtime reader contract.",
        ));
    }
    validate_type_mappings(&options.type_mappings)?;
    Ok(())
}

fn runtime_interface_manifest_path(input: &CodeExportInput<'_>) -> std::path::PathBuf {
    shared_runtime_interface_manifest_path(&input.target.out_dir)
}

fn cpp_runtime_interface_manifest(
    input: &CodeExportInput<'_>,
    options: &CppCodegenOptions,
) -> Result<String> {
    let runtime_core_header = options
        .runtime_core_header
        .as_deref()
        .unwrap_or("config_forge/runtime/reader.hpp");
    let runtime_core_namespace = options
        .runtime_core_namespace
        .as_deref()
        .unwrap_or("config_forge_runtime");
    RuntimeInterfaceManifest::reference(LANGUAGE)
        .with_runtime_readers(recommended_runtime_reader_adapters(
            LANGUAGE,
            &input.runtime_data_files,
        ))
        .with_language_field("runtime_core_header", runtime_core_header)
        .with_language_field("runtime_core_namespace", runtime_core_namespace)
        .to_json_pretty()
}

fn validate_type_mappings(mappings: &CppTypeMappings) -> Result<()> {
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
            validate_cpp_type_reference(key, value)?;
        }
    }
    Ok(())
}

fn validate_cpp_type_reference(option: &str, value: &str) -> Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.contains(';')
        || trimmed.contains('(')
        || trimmed.contains(')')
        || trimmed.contains('#')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(validation_error(format!(
            "invalid {option} `{value}`; expected a C++ type reference"
        )));
    }
    Ok(())
}

fn validation_error(message: String) -> ConfigForgeError {
    crate::code_artifact::generator_option_error(
        CF_GENERATOR_INVALID_OPTION,
        "generator.cpp.options",
        message,
        "cpp",
        "valid C++ generator option",
        "Check the cpp generator language options.",
    )
}

fn validate_optional_single_line(kind: &str, value: &Option<String>) -> Result<()> {
    if let Some(value) = value
        && (value.trim().is_empty() || value.chars().any(char::is_control))
    {
        let message =
            format!("invalid C++ {kind} `{value}`; value must be non-empty and single-line");
        return Err(crate::code_artifact::generator_option_error(
            CF_GENERATOR_INVALID_OPTION,
            "generator.cpp.options",
            message.clone(),
            value,
            format!("non-empty single-line C++ {kind}"),
            "Check the cpp external runtime interface options.",
        ));
    }
    Ok(())
}

fn render_header_file(
    generator: &dyn CodeGenerator,
    mut header: &mut impl CodeWriterLike,
    input: &CodeExportInput<'_>,
    model: &CodeModel,
    namespace: Option<&str>,
    names: &CppNames<'_>,
    options: &CppCodegenOptions,
) -> Result<()> {
    write_file_header(generator, header, input);
    header.raw("#pragma once\n\n");
    header.raw(concat!(
        "#include <algorithm>\n",
        "#include <cstdint>\n",
        "#include <cstddef>\n",
        "#include <memory>\n",
        "#include <optional>\n",
        "#include <stdexcept>\n",
        "#include <functional>\n",
        "#include <iterator>\n",
        "#include <string>\n",
        "#include <tuple>\n",
        "#include <type_traits>\n",
        "#include <unordered_map>\n",
        "#include <utility>\n",
        "#include <vector>\n\n",
    ));
    render_runtime_interface_include(&mut header, options);
    render_cpp_i18n_include(&mut header, &input.target.options.i18n);
    if let Some(namespace) = namespace {
        header.raw_fmt(format_args!("namespace {namespace} {{\n\n"));
    }
    render_runtime_interfaces(&mut header, options);
    render_cpp_i18n_prelude(&mut header, &input.target.options.i18n);
    header.raw("class GameDataAccess;\nclass GameData;\n\n");
    if model.tables.iter().any(|table| table.has_relations()) {
        header.raw(concat!(
            "struct LinkCache {\n",
            "    enum class State { Unresolved, Empty, RowIndex };\n",
            "    State state = State::Unresolved;\n",
            "    std::size_t row_index = 0;\n",
            "};\n\n",
            "struct LinkListCache {\n",
            "    bool resolved = false;\n",
            "    std::vector<std::size_t> row_indexes;\n",
            "};\n\n",
        ));
    }

    for code_enum in &model.enums {
        push_doc(&mut header, code_enum.desc.as_deref());
        header.raw_fmt(format_args!(
            "enum class {} {{\n",
            names.type_name(&code_enum.name)?
        ));
        for value in &code_enum.values {
            push_doc_indented(&mut header, value.desc.as_deref(), "    ");
            header.raw_fmt(format_args!(
                "    {},\n",
                names.enum_variant_name(&value.name)?
            ));
        }
        header.raw("};\n\n");
    }

    let mut declared = std::collections::BTreeSet::new();
    for lookup in model
        .structs
        .iter()
        .flat_map(|s| &s.lookups)
        .flat_map(|l| &l.targets)
    {
        if declared.insert(&lookup.table) {
            header.raw_fmt(format_args!(
                "struct {};\n",
                names.row_type_name(&lookup.table)?
            ));
        }
    }
    for code_struct in &model.structs {
        for lookup in code_struct
            .lookups
            .iter()
            .filter(|l| l.discriminator.is_some())
        {
            let result = names.type_name(&lookup.result_name(&code_struct.name))?;
            header.raw_fmt(format_args!("struct {result} {{\n"));
            for table in lookup.destinations() {
                let row = names.row_type_name(table)?;
                let slot = names.field_name(table)?;
                header.raw_fmt(format_args!("    const {row}* {slot} = nullptr;\n"));
            }
            header.raw("};\n\n");
        }
        push_doc(&mut header, code_struct.desc.as_deref());
        header.raw_fmt(format_args!(
            "struct {} {{\n",
            names.type_name(&code_struct.name)?
        ));
        for field in &code_struct.fields {
            push_doc_indented(&mut header, field.desc.as_deref(), "    ");
            header.raw_fmt(format_args!(
                "    {} {};\n",
                names.cpp_field_type(field)?,
                names.field_name(&field.name)?
            ));
        }
        for lookup in &code_struct.lookups {
            if lookup.discriminator.is_some() {
                let result = names.type_name(&lookup.result_name(&code_struct.name))?;
                let method = names.lookup_name(&lookup.name)?;
                let access = "GameDataAccess";
                header.raw_fmt(format_args!(
                    "    std::optional<{result}> {method}(const {access}& Data) const;\n"
                ));
                continue;
            }
            let row = names.row_type_name(&lookup.targets[0].table)?;
            let method = names.lookup_name(&lookup.name)?;
            let access = "GameDataAccess";
            header.raw_fmt(format_args!(
                "    const {row}* {method}(const {access}& Data) const;\n"
            ));
        }
        render_cpp_text_helper_declarations(
            &mut header,
            &code_struct.name,
            &code_struct.fields,
            names,
            &input.target.options.i18n,
        )?;
        header.raw("};\n\n");
    }

    render_compound_index_key_structs(&mut header, model, names)?;

    for table in &model.tables {
        for fragment in &table.fragments {
            if matches!(fragment.payload, CodeFragmentPayload::Struct { .. }) {
                continue;
            }
            push_doc(&mut header, fragment.desc.as_deref());
            header.raw_fmt(format_args!(
                "struct {} {{\n",
                names.fragment_type_name(&table.name, &fragment.name)?
            ));
            for field in &fragment.fields {
                push_doc_indented(&mut header, field.desc.as_deref(), "    ");
                header.raw_fmt(format_args!(
                    "    {} {};\n",
                    names.cpp_field_type(field)?,
                    names.field_name(&field.name)?
                ));
            }
            render_cpp_text_helper_declarations(
                &mut header,
                &format!("{}.{}", table.name, fragment.name),
                &fragment.fields,
                names,
                &input.target.options.i18n,
            )?;
            header.raw("};\n\n");
        }
    }

    for table in &model.tables {
        push_doc(&mut header, table.desc.as_deref());
        header.raw_fmt(format_args!(
            "struct {} {{\n",
            names.row_type_name(&table.name)?
        ));
        if table.kind == CodeTableKind::Object {
            header.raw_fmt(format_args!(
                "    static constexpr const char* DataFile = {:?};\n",
                table.data_file
            ));
            if let Some(revision) = table.schema_revision {
                header.raw_fmt(format_args!(
                    "    static constexpr std::uint64_t ExpectedSchemaRevision = {revision}ULL;\n"
                ));
            }
        }
        for field in &table.fields {
            push_doc_indented(&mut header, field.desc.as_deref(), "    ");
            header.raw_fmt(format_args!(
                "    {} {};\n",
                names.cpp_field_type(field)?,
                names.field_name(&field.name)?
            ));
        }
        for fragment in &table.fragments {
            header.raw_fmt(format_args!(
                "    std::optional<{}> {};\n",
                names.fragment_payload_type_name(table, fragment)?,
                names.field_name(&fragment.name)?
            ));
        }
        render_cpp_text_helper_declarations(
            &mut header,
            &table.name,
            &table.fields,
            names,
            &input.target.options.i18n,
        )?;
        render_row_relation_declarations(&mut header, model, table, names)?;
        render_row_relation_cache_members(&mut header, table, names)?;
        header.raw("};\n\n");
        if table.kind == CodeTableKind::Collection {
            render_table(&mut header, table, names)?;
        }
    }

    let loading = model.loading_plan();
    header.raw("class GameDataAccess {\npublic:\n");
    header.raw("    virtual ~GameDataAccess() = default;\n");
    for table in loading.tables() {
        header.raw_fmt(format_args!(
            "    virtual const {}& {}() const = 0;\n",
            names.table_data_type_name(table)?,
            names.type_name(&table.name)?
        ));
    }
    header.raw("};\n\n");

    header.raw("class GameData : public GameDataAccess {\npublic:\n");
    header.raw("    static GameData Load(IRuntimeDataLoader& loader);\n");
    header.raw("    void LinkAll() const;\n");
    for table in loading.tables() {
        header.raw_fmt(format_args!(
            "    const {}& {}() const override {{ return {}; }}\n",
            names.table_data_type_name(table)?,
            names.type_name(&table.name)?,
            names.member_name(&table.name)?
        ));
    }
    header.raw("private:\n");
    for table in loading.tables() {
        header.raw_fmt(format_args!(
            "    {} {};\n",
            names.table_data_type_name(table)?,
            names.member_name(&table.name)?
        ));
    }
    header.raw("};\n");

    header.raw("\nclass LazyGameData : public GameDataAccess {\npublic:\n");
    header.raw("    explicit LazyGameData(std::shared_ptr<IRuntimeDataLoader> loader);\n");
    header.raw("    void PreloadAll() const;\n");
    header.raw("    void LinkAll() const;\n");
    for table in loading.tables() {
        header.raw_fmt(format_args!(
            "    const {}& {}() const override;\n",
            names.table_data_type_name(table)?,
            names.type_name(&table.name)?
        ));
    }
    header.raw("private:\n");
    header.raw("    std::shared_ptr<IRuntimeDataLoader> loader_;\n");
    for table in loading.tables() {
        header.raw_fmt(format_args!(
            "    mutable std::optional<{}> {};\n",
            names.table_data_type_name(table)?,
            names.member_name(&table.name)?
        ));
    }
    header.raw("};\n");
    if let Some(namespace) = namespace {
        header.raw_fmt(format_args!("\n}} // namespace {namespace}\n"));
    }
    Ok(())
}

fn render_cpp_text_helper_declarations(
    header: &mut impl CodeWriterLike,
    context_prefix: &str,
    fields: &[CodeField],
    names: &CppNames<'_>,
    i18n: &I18nOptions,
) -> Result<()> {
    for field in fields
        .iter()
        .filter(|field| matches!(field.code_type, super::CodeTypeRef::Text))
    {
        let function_name = names.text_function_name(&field.name)?;
        let field_name = names.field_name(&field.name)?;
        let context = format!("{context_prefix}.{}", field.name);
        match i18n.mode {
            I18nMode::Generic if field.required => {
                header.raw_fmt(format_args!(
                    concat!(
                        "    std::string {function_name}(const TextTranslator& translator) const {{\n",
                        "        auto translated = translator({context:?}, {field_name});\n",
                        "        return translated.has_value() ? *translated : {field_name};\n",
                        "    }}\n",
                    ),
                    function_name = function_name,
                    context = context,
                    field_name = field_name,
                ));
            }
            I18nMode::Generic => {
                header.raw_fmt(format_args!(
                    concat!(
                        "    std::optional<std::string> {function_name}(const TextTranslator& translator) const {{\n",
                        "        if (!{field_name}.has_value()) {{ return std::nullopt; }}\n",
                        "        auto translated = translator({context:?}, *{field_name});\n",
                        "        return translated.has_value() ? translated : {field_name};\n",
                        "    }}\n",
                    ),
                    function_name = function_name,
                    context = context,
                    field_name = field_name,
                ));
            }
            I18nMode::GlobalFunction if field.required => {
                header.raw_fmt(format_args!(
                    concat!(
                        "    std::string {function_name}() const {{\n",
                        "        {statement}\n",
                        "    }}\n",
                    ),
                    function_name = function_name,
                    statement = cpp_global_i18n_statement(
                        i18n,
                        &context,
                        &format!("{field_name}.c_str()"),
                        &field_name,
                        false
                    ),
                ));
            }
            I18nMode::GlobalFunction => {
                header.raw_fmt(format_args!(
                    concat!(
                        "    std::optional<std::string> {function_name}() const {{\n",
                        "        if (!{field_name}.has_value()) {{ return std::nullopt; }}\n",
                        "        {statement}\n",
                        "    }}\n",
                    ),
                    function_name = function_name,
                    field_name = field_name,
                    statement = cpp_global_i18n_statement(
                        i18n,
                        &context,
                        &format!("{field_name}->c_str()"),
                        &field_name,
                        true
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn render_cpp_i18n_include(header: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if !matches!(i18n.mode, I18nMode::GlobalFunction) {
        return;
    }
    if let Some(include) = i18n.cpp_include.as_deref() {
        if include.trim_start().starts_with("#include") {
            header.raw(include);
            header.newline();
        } else {
            header.raw_fmt(format_args!("#include {include}\n"));
        }
        header.newline();
    }
}

fn render_cpp_i18n_prelude(header: &mut impl CodeWriterLike, i18n: &I18nOptions) {
    if matches!(i18n.mode, I18nMode::Generic) {
        header.raw("using TextTranslator = std::function<std::optional<std::string>(const char*, const std::string&)>;\n\n");
    }
}

fn cpp_global_i18n_statement(
    i18n: &I18nOptions,
    context: &str,
    msgid_expr: &str,
    fallback_expr: &str,
    returns_optional_text: bool,
) -> String {
    let function = i18n.function.as_deref().expect("global i18n function");
    match i18n.returns {
        I18nFunctionReturn::String => {
            format!("return {function}({context:?}, {msgid_expr});")
        }
        I18nFunctionReturn::Optional => {
            if returns_optional_text {
                format!(
                    "auto translated = {function}({context:?}, {msgid_expr}); return translated.has_value() ? translated : {fallback_expr};"
                )
            } else {
                format!(
                    "auto translated = {function}({context:?}, {msgid_expr}); return translated.has_value() ? *translated : {fallback_expr};"
                )
            }
        }
    }
}

fn render_source_file(
    generator: &dyn CodeGenerator,
    mut content: &mut impl CodeWriterLike,
    input: &CodeExportInput<'_>,
    model: &CodeModel,
    namespace: Option<&str>,
    names: &CppNames<'_>,
    header_file_name: &str,
) -> Result<()> {
    write_file_header(generator, content, input);
    content.raw_fmt(format_args!("#include {:?}\n\n", header_file_name));
    content.raw("#include <stdexcept>\n\n");
    if let Some(namespace) = namespace {
        content.raw_fmt(format_args!("namespace {namespace} {{\n\n"));
    }

    render_reader_helpers_source(&mut content, names.cpp_options());
    for code_enum in &model.enums {
        render_enum_reader_source(&mut content, code_enum, names)?;
    }
    for code_struct in &model.structs {
        render_struct_reader_source(&mut content, code_struct, names)?;
    }
    for table in &model.tables {
        for fragment in &table.fragments {
            if matches!(fragment.payload, CodeFragmentPayload::InlineFields) {
                render_fragment_reader_source(&mut content, table, fragment, names)?;
            }
        }
    }
    for table in &model.tables {
        render_row_reader_source(&mut content, table, names)?;
    }
    content.raw("} // namespace\n\n");

    for code_struct in &model.structs {
        for lookup in &code_struct.lookups {
            if let Some(tag) = &lookup.discriminator {
                use crate::code_artifact::ir::BranchValue;
                let result = names.type_name(&lookup.result_name(&code_struct.name))?;
                let method = names.lookup_name(&lookup.name)?;
                let owner = names.type_name(&code_struct.name)?;
                let access = "GameDataAccess";
                let tag = names.field_name(&tag.name)?;

                content.raw_fmt(format_args!(
                    "std::optional<{result}> {owner}::{method}(const {access}& Data) const {{\n"
                ));
                let key = render_lookup_args(content, lookup, names)?;
                for b in &lookup.targets {
                    let test = match b.value.as_ref().expect("dispatch case") {
                        BranchValue::Text(s) => {
                            let text = serde_json::to_string(s).expect("string");
                            format!("this->{tag} == {text}")
                        }
                        BranchValue::Integer(n) => {
                            let value = if *n == i64::MIN {
                                "(-9223372036854775807LL - 1)".into()
                            } else {
                                format!("{n}LL")
                            };
                            format!("this->{tag} == {value}")
                        }
                        BranchValue::Variant(ty, v) => format!(
                            "this->{tag} == {}::{}",
                            names.type_name(ty)?,
                            names.enum_variant_name(v)?
                        ),
                    };
                    let repo = names.type_name(&b.table)?;
                    let getter = names.index_function_name(&b.index)?;
                    let slot = names.field_name(&b.table)?;
                    content.raw_fmt(format_args!("    if ({test}) {{\n"));
                    content.raw_fmt(format_args!(
                        "        const auto* Row = Data.{repo}().{getter}({key});\n"
                    ));
                    content.raw_fmt(format_args!("        if (!Row) return {{}};\n        {result} Result{{}};\n        Result.{slot} = Row;\n        return Result;\n    }}\n"));
                }
                content.raw("    return {};\n}\n\n");
                continue;
            }
            let row = names.row_type_name(&lookup.targets[0].table)?;
            let method = names.lookup_name(&lookup.name)?;
            let access = "GameDataAccess";
            let getter = names.index_function_name(&lookup.targets[0].index)?;
            let owner = names.type_name(&code_struct.name)?;
            content.raw_fmt(format_args!(
                "const {row}* {owner}::{method}(const {access}& Data) const {{\n"
            ));
            let repo = names.type_name(&lookup.targets[0].table)?;
            let key = render_lookup_args(content, lookup, names)?;
            content.raw_fmt(format_args!(
                "    return Data.{repo}().{getter}({key});\n}}\n\n"
            ));
        }
    }
    for table in &model.tables {
        render_row_relation_methods(&mut content, model, table, names)?;
    }

    for table in &model.tables {
        if table.kind == CodeTableKind::Collection {
            render_table_source(&mut content, table, names)?;
        }
    }
    render_game_data_load_source(&mut content, model, names)?;
    render_lazy_game_data_source(&mut content, model, names)?;

    if let Some(namespace) = namespace {
        content.raw_fmt(format_args!("\n}} // namespace {namespace}\n"));
    }
    Ok(())
}

fn push_doc(content: &mut impl CodeWriterLike, desc: Option<&str>) {
    push_doc_indented(content, desc, "");
}

fn push_doc_indented(content: &mut impl CodeWriterLike, desc: Option<&str>, indent: &str) {
    if let Some(desc) = desc {
        for line in desc.lines() {
            content.raw(indent);
            content.raw("// ");
            content.raw(line);
            content.newline();
        }
    }
}

fn render_lookup_args(
    content: &mut impl CodeWriterLike,
    lookup: &crate::code_artifact::ir::MemberLookup,
    names: &CppNames<'_>,
) -> Result<String> {
    let mut args = Vec::new();
    for field in &lookup.fields {
        let mut key = format!("this->{}", names.field_name(&field.name)?);
        if !field.required {
            content.raw_fmt(format_args!(
                "    if (!{key}.has_value()) {{ return {{}}; }}\n"
            ));
            key.push_str(".value()");
        }
        args.push(key);
    }
    Ok(args.join(", "))
}
