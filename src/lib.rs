// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod artifact;
mod artifact_info;
mod asset;
mod build;
mod cli;
mod code_artifact;
mod config_schema;
mod config_value;
mod data;
mod data_artifact;
mod diagnostic;
mod frontend;
mod generator;
mod meta;
mod path_util;
mod project;
mod runtime_contract;
mod validation;

pub mod error {
    pub use crate::diagnostic::{ConfigForgeError, ImportChain, Result};
}

pub use artifact::{
    Artifact, ArtifactContent, ArtifactWriteEntry, ArtifactWriteMode, ArtifactWriteResult,
    ArtifactWriter, PublicationSummary,
};
pub use artifact_info::ArtifactProjectInfo;
pub use asset::{AssetResolver, EffectiveAssetKind, ResolvedAssetRef};
pub use build::{
    BuildOptions, BuildOutput, BuildTrace, BuildTraceStage, BuildTraceStageStatus,
    ExecutionOptions, build_target, build_target_with_registry,
};
pub use cli::run_with_registry;
pub use code_artifact::{
    CaseStyle, CodeArtifactOptions, CodeWriterConfig, I18nFunctionReturn, I18nMode, I18nOptions,
    IndentStyle, KeywordConflictPolicy, NamingConfig, PartialCodeWriterConfig, PartialNamingConfig,
    RuntimeInterfaceEmit, RuntimeInterfaceMode,
};
pub use config_value::{ConfigTable, ConfigValue};
pub use data::{
    AsyncSourceReadShell, CsvDataReader, DataLoadPlan, DataLoader, DataProvider, DataRow, DataSet,
    DataSourceLayout, DataSourcePlan, DataTable, LocalCsvSourceProvider, RawSourceData,
    RemoteProviderPolicy, RowSource, RowSourceInfo, RowSourceMetadata, RowSourceTrace,
    SourceProvider, SourceProviderConcurrency, SourceProviderResource, SourceReadPlan,
    TypedExportView,
};
pub use data_artifact::{ExportedTable, ExportedTablePayload, ExportedValue, RuntimeArtifactPlan};
pub use diagnostic::{
    ConfigForgeError, Diagnostic, DiagnosticEntry, DiagnosticLocation, DiagnosticReport,
    DiagnosticSeverity, Result,
};
pub use frontend::{
    CfsFrontend, ConfigFrontend, FormatPolicy, FrontendDescriptor, FrontendRegistry, InputPolicy,
    ProjectFragment, ProjectLoadPolicy, SourceFile, SourceSpan, TomlFrontend, YamlFrontend,
};
pub use generator::{
    CSharpCodegenOptions, CppCodegenOptions, CppUnrealCodegenOptions, CppUnrealSupportLevel,
    JavaCodegenOptions, RustCodegenOptions, SchemaDoc, SchemaDocExportConfig, SchemaDocFormat,
    SchemaDocOptions, TypeScriptCodegenOptions,
};
pub use meta::{
    EnumMeta, EnumValueMeta, ExportCondition, FieldForeignKeyMeta, FieldMeta,
    ForeignKeyDeclarationSite, ForeignKeyMeta, FragmentMeta, IndexMeta, LinkedField,
    LinkedFieldMeta, LinkedForeignKeyMeta, LinkedFragmentMeta, LinkedFragmentPayload,
    LinkedIndexMeta, LinkedMetaModel, LinkedStructMeta, LinkedStructType, LinkedTableMeta,
    MetaDiagnostic, MetaDiagnosticCode, MetaModel, PrimitiveFieldType, ResolvedForeignKeyMeta,
    RowExportPolicy, SourceRef, StructMeta, TableKind, TableMeta, TagMatchMode, TargetTags,
    ValidationSeverity, ValidatorMeta, ValueLayout,
};
pub use project::{
    AssetSearchPathConfig, AssetsConfig, ProjectConfig, ProjectConfigMeta, ProjectLoader,
    TargetConfig, TargetExportConfig,
};
pub use runtime_contract::RuntimeDataFile;
pub use validation::{
    CompiledValidationPlan, CompiledValidator, ExportTableView, ExportValidationView,
    ValidationContext, ValidationIssue, ValidationIssueLocation, ValidationReport,
    ValidatorFactory, ValidatorRegistry, VisibleRow, apply_field_defaults, normalize_data_set,
    normalize_data_set_with_pool, normalize_table, validate_data_set, validate_data_set_for_target,
    validate_data_set_for_target_with_report, validate_data_set_with_report,
    validate_normalized_data_set, validate_normalized_data_set_for_target,
    validate_normalized_data_set_for_target_with_assets_and_report,
    validate_normalized_data_set_for_target_with_assets_report_and_pool,
    validate_normalized_data_set_for_target_with_report,
    validate_normalized_data_set_for_target_with_report_and_pool,
    validate_normalized_data_set_with_assets_and_report,
    validate_normalized_data_set_with_report_and_pool,
};

pub fn run_cli() -> anyhow::Result<()> {
    cli::run()
}

pub fn run_cli_main() -> std::process::ExitCode {
    cli::run_main()
}
