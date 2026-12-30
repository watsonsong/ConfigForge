// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{collections::BTreeMap, path::PathBuf};

use rayon::ThreadPool;

use crate::{
    ArtifactProjectInfo, ConfigForgeError, Diagnostic, DiagnosticLocation, DiagnosticSeverity,
    Result,
    code_artifact::{
        CodeExportInput, CodeExportProject, CodeExportTarget, CodeGenerator, CodegenTaskConfig,
    },
    data::TypedExportView,
    data_artifact::TargetDataConfig,
    diagnostic::code::CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
    meta::{LinkedMetaModel, TargetTags},
    validation::{ValidatedExportView, ValidationReport},
};

/// Task-local schema, target and options shared by planning and execution.
#[cfg_attr(test, derive(Clone))]
pub(crate) struct GeneratorCommonInput<'meta> {
    pub(crate) meta: &'meta LinkedMetaModel<'meta>,
    pub(crate) target_tags: TargetTags,
    pub(crate) project: ArtifactProjectInfo,
    pub(crate) project_root: PathBuf,
    pub(crate) target_name: String,
    pub(crate) task_name: String,
    pub(crate) type_id: String,
    pub(crate) output: PathBuf,
    pub(crate) options: BTreeMap<String, crate::ConfigValue>,
    pub(crate) generated_at: String,
}

pub(crate) struct GeneratorDataInput<'a, 'meta> {
    pub(crate) common: &'a GeneratorCommonInput<'meta>,
    pub(crate) view: &'a TypedExportView<'a, 'a>,
    pub(crate) pool: &'a ThreadPool,
}

impl GeneratorCommonInput<'_> {
    pub(crate) fn reject_options(&self, source: &'static str) -> Result<()> {
        super::options::GeneratorOptionParser::new(self.options.clone(), source)
            .with_target(&self.target_name)
            .reject_unknown(
                |key| {
                    format!(
                        "export type `{}` does not support option `{key}`",
                        self.type_id
                    )
                },
                "no generator options for this runtime data format",
                Some("Remove the unsupported option from the export task.".to_owned()),
            )
    }

    pub(crate) fn target_data_config(&self) -> TargetDataConfig {
        let mut options = self.options.clone();
        if self.type_id == "lua_table" {
            options.remove("policies");
        }
        TargetDataConfig {
            name: Some(self.task_name.clone()),
            format: self.type_id.clone(),
            output: self.output.clone(),
            options,
        }
    }
}

impl<'meta> GeneratorCommonInput<'meta> {
    pub(crate) fn from_task_context(
        context: GeneratorCommonInputContext<'_, 'meta>,
        task_name: &str,
        type_id: &str,
        output: &std::path::Path,
        options: &BTreeMap<String, crate::ConfigValue>,
    ) -> Self {
        Self {
            meta: context.linked_meta,
            target_tags: context.target_tags.clone(),
            project: context.project_info.clone(),
            project_root: context.project_root.to_path_buf(),
            target_name: context.target_name.to_owned(),
            task_name: task_name.to_owned(),
            type_id: type_id.to_owned(),
            output: context.project_root.join(output),
            options: options.clone(),
            generated_at: context.generated_at.to_owned(),
        }
    }

    pub(crate) fn code_export_input(
        &self,
        generator: &dyn CodeGenerator,
    ) -> Result<CodeExportInput<'meta>> {
        let mut options = self.options.clone();
        options.remove("policies");
        let task = CodegenTaskConfig::from_export_task_parts(
            self.type_id.clone(),
            self.output.clone(),
            options,
        )?;
        let code_target = CodeExportTarget::from_task(task, generator)?;
        Ok(CodeExportInput {
            meta: self.meta,
            target_tags: self.target_tags.clone(),
            project: CodeExportProject::from(&self.project),
            target: code_target,
            runtime_data_files: Vec::new(),
            generated_at: self.generated_at.clone(),
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct GeneratorCommonInputContext<'a, 'meta> {
    pub(crate) linked_meta: &'meta LinkedMetaModel<'meta>,
    pub(crate) target_tags: &'a TargetTags,
    pub(crate) project_root: &'a std::path::Path,
    pub(crate) project_info: &'a ArtifactProjectInfo,
    pub(crate) target_name: &'a str,
    pub(crate) generated_at: &'a str,
}

pub(crate) struct GeneratorTaskInput<'a, 'meta> {
    pub(crate) common: GeneratorCommonInput<'meta>,
    pub(crate) prepared: PreparedGeneratorInputs<'a>,
}

impl<'meta> GeneratorTaskInput<'_, 'meta> {
    pub(crate) fn data_input(&self, generator_type: &str) -> Result<GeneratorDataInput<'_, 'meta>> {
        Ok(GeneratorDataInput {
            common: &self.common,
            view: self.prepared.view(generator_type)?,
            pool: self.prepared.pool(generator_type)?,
        })
    }
}

pub(crate) enum PreparedGeneratorInputs<'a> {
    MetaOnly,
    MetaAndData {
        validated: &'a ValidatedExportView<'a, 'a>,
        pool: &'a ThreadPool,
    },
    ValidationReportOnly {
        validation_report: &'a ValidationReport,
    },
}

impl<'a> PreparedGeneratorInputs<'a> {
    pub(crate) fn view(&self, generator_type: &str) -> Result<&'a TypedExportView<'a, 'a>> {
        match self {
            Self::MetaAndData { validated, .. } => Ok(validated.view()),
            Self::MetaOnly | Self::ValidationReportOnly { .. } => {
                Err(unsupported_data_input_error(
                    generator_type,
                    self.kind_label(),
                    "Data-backed artifact input",
                ))
            }
        }
    }

    pub(crate) fn validation_report(&self, generator_type: &str) -> Result<&'a ValidationReport> {
        match self {
            Self::MetaAndData { validated, .. } => Ok(validated.report()),
            Self::ValidationReportOnly { validation_report } => Ok(*validation_report),
            Self::MetaOnly => Err(unsupported_data_input_error(
                generator_type,
                self.kind_label(),
                "validation report input",
            )),
        }
    }

    pub(crate) fn pool(&self, generator_type: &str) -> Result<&'a ThreadPool> {
        match self {
            Self::MetaAndData { pool, .. } => Ok(*pool),
            Self::MetaOnly | Self::ValidationReportOnly { .. } => {
                Err(unsupported_data_input_error(
                    generator_type,
                    self.kind_label(),
                    "Data-backed artifact input",
                ))
            }
        }
    }

    fn kind_label(&self) -> &'static str {
        match self {
            Self::MetaOnly => "MetaOnly",
            Self::MetaAndData { .. } => "MetaAndData",
            Self::ValidationReportOnly { .. } => "ValidationReportOnly",
        }
    }
}

fn unsupported_data_input_error(
    generator_type: &str,
    current_input: &str,
    expected_input: &str,
) -> ConfigForgeError {
    ConfigForgeError::from_diagnostic(
        Diagnostic::new(
            CF_GENERATOR_UNSUPPORTED_DATA_INPUT,
            DiagnosticSeverity::Error,
            format!("generator `{generator_type}` requires {expected_input}"),
            DiagnosticLocation::default(),
        )
        .with_source("generator.input")
        .with_current_value(current_input)
        .with_expected(expected_input),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_inputs_report_structured_data_requirement_errors() {
        let error = PreparedGeneratorInputs::MetaOnly
            .view("json")
            .err()
            .expect("requires data");
        let ConfigForgeError::ValidationReport(report) = error else {
            panic!("expected structured diagnostic report");
        };
        assert_eq!(
            report.diagnostics[0].code,
            CF_GENERATOR_UNSUPPORTED_DATA_INPUT
        );
        assert_eq!(
            report.diagnostics[0].source.as_deref(),
            Some("generator.input")
        );
        assert_eq!(
            report.diagnostics[0].current_value.as_deref(),
            Some("MetaOnly")
        );
    }
}
