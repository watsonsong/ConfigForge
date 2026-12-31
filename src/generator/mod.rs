// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod angelscript;
mod artifact_generator;
mod asset_manifest;
mod binary;
mod cpp;
mod cpp_unreal;
mod csharp;
mod gdscript;
mod gettext_pot;
mod go;
#[cfg(test)]
mod index_tests;
mod input;
mod java;
mod json;
mod lua;
mod messagepack;
mod options;
mod policies;
pub(crate) use policies::POLICY_TARGETS;
mod python;
mod registry;
mod requirements;
mod review;
mod rust;
mod schema_doc;
mod typescript;
mod validation_report;

/// Exercise the production stream without filesystem I/O. This opt-in
/// entry point belongs to the benchmark harness, not the runtime API.
#[cfg(feature = "bench-internals")]
pub fn bench_encode(
    table: &crate::ExportTableView<'_, '_>,
    tags: &crate::TargetTags,
    format: &str,
    workers: usize,
) -> crate::Result<usize> {
    let encoder: &dyn crate::data_artifact::RuntimeTableFormat = match format {
        "json" => &json::JsonDataExporter,
        "bin" => &binary::BinaryDataExporter,
        "messagepack" => &messagepack::MessagePackDataExporter,
        _ => panic!("unknown benchmark format"),
    };
    let sink = crate::ArtifactWriter::new(crate::ArtifactWriteMode::DryRun).open_sink();
    let mut stream = sink.create("bench")?;
    encoder.serialize_table_to_stream(table, tags, &mut stream, workers)?;
    Ok(stream.finish()?.bytes)
}

pub(crate) use crate::code_artifact::{
    CaseStyle, CodeEnum, CodeExportInput, CodeField, CodeFragmentPayload, CodeGenerator, CodeIndex,
    CodeModel, CodeStruct, CodeTable, CodeTableKind, CodeTypeRef, CodeWriterConfig, CodeWriterLike,
    I18nFunctionReturn, I18nMode, I18nOptions, NamingConfig, ReaderShapePlan, RuntimeInterfaceEmit,
    RuntimeInterfaceMode, build_code_model, ir, write_code_to_sink, write_file_header,
};
pub(crate) use artifact_generator::{ArtifactGenerator, generate_code_artifact_to_sink};
#[cfg(test)]
pub(crate) use binary::BinaryDataExporter;
#[cfg(test)]
pub(crate) use cpp::CppCodeGenerator;
pub use cpp::CppCodegenOptions;
#[cfg(test)]
pub(crate) use cpp_unreal::CppUnrealCodeGenerator;
pub use cpp_unreal::{CppUnrealCodegenOptions, CppUnrealSupportLevel};
#[cfg(test)]
pub(crate) use csharp::CSharpCodeGenerator;
pub use csharp::CSharpCodegenOptions;
pub(crate) use input::{
    GeneratorCommonInput, GeneratorCommonInputContext, GeneratorTaskInput, PreparedGeneratorInputs,
};
pub use java::JavaCodegenOptions;
pub(crate) use options::GeneratorOptionParser;
pub(crate) use registry::GeneratorRegistry;
pub(crate) use requirements::{GeneratorDescriptor, GeneratorRequirements};
pub(crate) use review::{Snapshot, snapshot};
#[cfg(test)]
pub(crate) use rust::RustCodeGenerator;
pub use rust::RustCodegenOptions;
pub use schema_doc::{SchemaDoc, SchemaDocExportConfig, SchemaDocFormat, SchemaDocOptions};
#[cfg(test)]
pub(crate) use typescript::TypeScriptCodeGenerator;
pub use typescript::TypeScriptCodegenOptions;
