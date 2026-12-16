// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod adapter;
mod i18n;
mod options;
mod relations;
mod render;
mod repository;
mod runtime;
mod symbols;
mod table;
mod types;

use crate::Result;
use crate::artifact::ArtifactSink;
use crate::generator::ir::require_non_empty_index_fields;
use crate::generator::{
    ArtifactGenerator, CaseStyle, CodeExportInput, CodeGenerator, CodeWriterConfig, CodeWriterLike,
    GeneratorCommonInput, GeneratorRequirements, NamingConfig, build_code_model, write_file_header,
};
use adapter::render_standard_runtime_adapters;
use i18n::{render_java_i18n_import, render_java_i18n_prelude};
pub use options::{JavaCodegenOptions, JavaTypeMappings};
use options::{validate_runtime_interface_options, validation_error};
use render::{render_builtin_value_types, render_java_types};
use repository::{
    render_game_data_access_interface, render_game_data_class, render_lazy_game_data_class,
};
use runtime::render_runtime_contract;
use symbols::validate_generated_symbols;
use types::JavaNames;

#[cfg(test)]
mod tests;

pub const LANGUAGE: &str = "java";

pub(crate) struct JavaCodeGenerator;

impl CodeGenerator for JavaCodeGenerator {
    fn language(&self) -> &'static str {
        LANGUAGE
    }

    fn default_module_name(&self) -> &'static str {
        "configforge.generated"
    }

    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::ScreamingSnakeCase,
            field: CaseStyle::CamelCase,
            function: CaseStyle::CamelCase,
            constant: CaseStyle::ScreamingSnakeCase,
        }
    }

    fn default_formatting(&self) -> CodeWriterConfig {
        CodeWriterConfig::default().with_indent_width(4)
    }

    #[cfg(test)]
    fn generate(&self, input: &CodeExportInput<'_>) -> Result<Vec<super::GeneratedFile>> {
        let options = input
            .target
            .options
            .language_options::<JavaCodegenOptions>(LANGUAGE)?;
        let output_path = java_output_path(input, &options)?;
        let mut content = super::CodeWriter::new(input.target.options.formatting);
        render_java_code(self, &mut content, input, &options)?;
        Ok(vec![super::GeneratedFile {
            path: output_path,
            content: content.finish(),
        }])
    }

    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let options = input
            .target
            .options
            .language_options::<JavaCodegenOptions>(LANGUAGE)?;
        let output_path = java_output_path(input, &options)?;
        super::write_code_to_sink(
            sink,
            output_path,
            input.target.options.formatting,
            |content| {
                render_java_code(self, content, input, &options)?;
                Ok(())
            },
        )
    }
}

impl ArtifactGenerator for JavaCodeGenerator {
    fn type_id(&self) -> &'static str {
        LANGUAGE
    }

    fn aliases(&self) -> &'static [&'static str] {
        &["jvm"]
    }

    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }

    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<std::path::PathBuf>> {
        let input = input.code_export_input(self)?;
        let options = input
            .target
            .options
            .language_options::<JavaCodegenOptions>(LANGUAGE)?;
        Ok(vec![java_output_path(&input, &options)?])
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

fn java_output_path(
    input: &CodeExportInput<'_>,
    options: &JavaCodegenOptions,
) -> Result<std::path::PathBuf> {
    let root_class_name = JavaNames::resolve_root_class_name(input, options)?;
    let file_name = match &input.target.file_name {
        Some(file_name) if std::path::Path::new(file_name).extension().is_some() => {
            let stem = std::path::Path::new(file_name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(file_name);
            if stem != root_class_name {
                return Err(validation_error(format!(
                    "java codegen: file_name stem `{stem}` must match root_class_name `{root_class_name}`"
                )));
            }
            file_name.clone()
        }
        Some(file_name) => {
            if file_name != &root_class_name {
                return Err(validation_error(format!(
                    "java codegen: file_name `{file_name}` must match root_class_name `{root_class_name}`"
                )));
            }
            format!("{file_name}.java")
        }
        None => format!("{root_class_name}.java"),
    };
    Ok(input.target.out_dir.join(file_name))
}

fn render_java_code(
    generator: &JavaCodeGenerator,
    content: &mut impl CodeWriterLike,
    input: &CodeExportInput<'_>,
    options: &JavaCodegenOptions,
) -> Result<()> {
    validate_runtime_interface_options(options)?;
    let names = JavaNames::new(input, options)?;
    let model = build_code_model(input.meta, &input.target_tags, &input.runtime_data_files)?;
    require_non_empty_index_fields(&model)?;
    validate_generated_symbols(&model, &names)?;

    write_file_header(generator, content, input);
    content.newline();
    if !names.package().is_empty() {
        content.raw_fmt(format_args!("package {};\n\n", names.package()));
    }
    content.raw("import java.util.*;\n\n");
    render_java_i18n_import(content, &input.target.options.i18n);
    if input.target.options.i18n.java_import.is_some() {
        content.raw("\n");
    }
    let root_modifier = names.root_access_modifier();
    let final_modifier = if options.emit_final { " final" } else { "" };
    let prefix = if root_modifier.is_empty() {
        final_modifier.to_owned()
    } else {
        format!("{root_modifier}{final_modifier}")
    };
    content.raw_fmt(format_args!(
        "{} class {} {{\n",
        prefix.trim_start(),
        names.root_class_name()
    ));
    content.raw("    private ");
    content.raw_fmt(format_args!("{}() {{}}\n\n", names.root_class_name()));
    render_java_i18n_prelude(content, &input.target.options.i18n);
    render_builtin_value_types(content, options);
    render_runtime_contract(content, &model.enums, &names)?;
    if options.emit_runtime_adapters {
        render_standard_runtime_adapters(content);
    }
    render_java_types(content, &model, &names, options, &input.target.options.i18n)?;
    render_game_data_access_interface(content, &model, &names)?;
    render_game_data_class(content, &model, &names, options)?;
    render_lazy_game_data_class(content, &model, &names, options)?;
    content.raw("}\n");
    Ok(())
}
