// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod adapter;
mod options;
mod relations;
mod render;
mod repository;
mod runtime;
mod symbols;
mod types;

use super::{
    ArtifactGenerator, CaseStyle, CodeExportInput, CodeGenerator, CodeWriterConfig,
    GeneratorCommonInput, GeneratorRequirements, NamingConfig,
};
use crate::{
    ConfigForgeError, Result, artifact::ArtifactSink, diagnostic::code::CF_GENERATOR_INVALID_OPTION,
};
pub use options::CSharpCodegenOptions;
use options::{CSharpProfile, CSharpTypeMappings};
use render::render_csharp_code;
use symbols::{validate_csharp_identifier, validate_csharp_namespace};

#[cfg(test)]
mod tests;

pub const LANGUAGE: &str = "csharp";

pub(crate) struct CSharpCodeGenerator;

impl CodeGenerator for CSharpCodeGenerator {
    fn language(&self) -> &'static str {
        LANGUAGE
    }

    fn default_module_name(&self) -> &'static str {
        "ConfigForge.Generated"
    }

    fn default_naming(&self) -> NamingConfig {
        NamingConfig {
            type_name: CaseStyle::PascalCase,
            enum_value: CaseStyle::PascalCase,
            field: CaseStyle::PascalCase,
            function: CaseStyle::PascalCase,
            constant: CaseStyle::PascalCase,
        }
    }

    fn default_formatting(&self) -> CodeWriterConfig {
        CodeWriterConfig::default().with_indent_width(4)
    }

    #[cfg(test)]
    fn generate(&self, input: &CodeExportInput<'_>) -> Result<Vec<super::GeneratedFile>> {
        let mut content = super::CodeWriter::new(input.target.options.formatting);
        render_csharp_code(self, &mut content, input)?;
        Ok(vec![super::GeneratedFile {
            path: csharp_output_path(input),
            content: content.finish(),
        }])
    }

    fn generate_to_sink(&self, input: &CodeExportInput<'_>, sink: &ArtifactSink) -> Result<()> {
        let output_path = csharp_output_path(input);
        super::write_code_to_sink(
            sink,
            output_path,
            input.target.options.formatting,
            |content| {
                render_csharp_code(self, content, input)?;
                Ok(())
            },
        )
    }
}

impl ArtifactGenerator for CSharpCodeGenerator {
    fn type_id(&self) -> &'static str {
        LANGUAGE
    }

    fn aliases(&self) -> &'static [&'static str] {
        &["cs"]
    }

    fn requirements(&self) -> GeneratorRequirements {
        GeneratorRequirements::meta_only()
    }

    fn plan_artifacts(&self, input: &GeneratorCommonInput<'_>) -> Result<Vec<std::path::PathBuf>> {
        let input = input.code_export_input(self)?;
        Ok(vec![csharp_output_path(&input)])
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

fn csharp_output_path(input: &CodeExportInput<'_>) -> std::path::PathBuf {
    input
        .target
        .out_dir
        .join(input.target.single_file_name("generated", "cs"))
}

fn validation_error(message: impl Into<String>) -> ConfigForgeError {
    let message = format!("csharp codegen: {}", message.into());
    crate::code_artifact::generator_option_error(
        CF_GENERATOR_INVALID_OPTION,
        "generator.csharp.options",
        message.clone(),
        message,
        "valid C# codegen option value",
        "Check the csharp export task options and generated identifier settings.",
    )
}
