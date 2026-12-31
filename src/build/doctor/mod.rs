// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

mod tools;

use super::{build_config_error, input_required_error, plan::TargetBuildPlan};
use crate::{
    ArtifactProjectInfo, ConfigForgeError, Result,
    data::SourceReadPlan,
    generator::{GeneratorCommonInput, GeneratorCommonInputContext, GeneratorRegistry},
    project::ProjectConfig,
};
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Serialize)]
pub(crate) struct Check {
    pub target: String,
    pub task: String,
    pub name: String,
    pub status: &'static str,
    pub detail: String,
    pub hint: String,
    #[serde(skip)]
    pub warning: Option<crate::Diagnostic>,
}

#[derive(Default)]
struct Report {
    checks: Vec<Check>,
    probes: BTreeMap<&'static str, tools::Outcome>,
}

impl Report {
    fn record(&mut self, target: &str, task: &str, name: &str, result: tools::Outcome) {
        let (status, detail, hint) = match result {
            Ok(detail) => ("pass", detail, String::new()),
            Err((detail, hint)) => ("fail", detail, hint),
        };
        self.checks.push(Check {
            target: target.into(),
            task: task.into(),
            name: name.into(),
            status,
            detail,
            hint,
            warning: None,
        });
    }
}

fn output_directory(path: &Path) -> tools::Outcome {
    for parent in path.ancestors() {
        match parent.metadata() {
            Ok(m) if m.is_dir() && !m.permissions().readonly() => {
                return Ok(path.display().to_string());
            }
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => break,
        }
    }
    Err((
        path.display().to_string(),
        "Check output directory and parent permissions.".into(),
    ))
}

pub(crate) fn inspect(
    loader: crate::ProjectLoader<'_>,
    path: &Path,
    target: Option<&str>,
    all: bool,
    extra_tags: &[String],
    runtime: bool,
) -> Result<Vec<Check>> {
    let (project, imports) = ProjectConfig::inspect_imports(path, loader)?;
    let selected = match target {
        Some(name) => vec![project.target(name)?],
        None if project.targets.len() == 1 || (all && !project.targets.is_empty()) => {
            project.targets.iter().collect()
        }
        None => {
            let names = project
                .targets
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(build_config_error(
                "",
                if names.is_empty() {
                    "Project has no targets".into()
                } else {
                    format!("Choose --target or --all-targets. Available targets: {names}")
                },
                "doctor.target",
                "",
                names,
            ));
        }
    };
    let meta = project.raw_meta_model();
    let linked = meta
        .link()
        .map_err(crate::meta::meta_diagnostics_to_report)
        .map_err(ConfigForgeError::MetaValidation)?;
    let registry = GeneratorRegistry::with_builtin_generators();
    let info = ArtifactProjectInfo::from(&project.project);
    let root = path
        .canonicalize()
        .map_err(|source| ConfigForgeError::ReadFile {
            import_chain: None,
            path: path.into(),
            source,
        })?;
    let root = root.parent().unwrap_or(Path::new("."));
    let mut report = Report::default();
    let mut pending = Vec::new();
    for file in &imports.files {
        report.record("", "", "project", Ok(file.display().to_string()));
    }
    for config in selected {
        let target = config.normalize()?;
        let name = &target.name;
        let tags = target.effective_target_tags(extra_tags);
        report.record(
            name,
            "",
            "meta",
            Ok(format!(
                "{} tables linked, target declared in {}",
                meta.tables.len(),
                imports.origins[name].display()
            )),
        );
        if TargetBuildPlan::new(&target).requires_data() {
            let input = project
                .project
                .input
                .as_deref()
                .ok_or_else(|| input_required_error(&tags))?;
            let sources = SourceReadPlan::from_tables(
                meta.tables.iter().filter(|t| t.is_exported_for(&tags)),
                Some(&tags),
            )?;
            for source in sources.sources() {
                let file = crate::data::resolve_source_path(input, source)?;
                let result = if file.is_file() && fs::File::open(&file).is_ok() {
                    Ok(file.display().to_string())
                } else {
                    Err((
                        file.display().to_string(),
                        format!(
                            "Check {} source and read permissions for table {}.",
                            source.provider.as_str(),
                            source.table_name
                        ),
                    ))
                };
                report.record(name, "", &format!("source:{}", source.table_name), result);
            }
        }
        for task in &target.exports {
            let generator = registry.require_generator(&task.type_id)?;
            let input = GeneratorCommonInput::from_task_context(
                GeneratorCommonInputContext {
                    linked_meta: &linked,
                    target_tags: &tags,
                    project_root: root,
                    project_info: &info,
                    target_name: name,
                    generated_at: &super::trace::generated_at(),
                },
                &task.name,
                &task.type_id,
                &task.output,
                &task.options,
            );
            for warning in input.policy_diagnostics()? {
                report.checks.push(Check {
                    target: name.to_string(),
                    task: task.name.clone(),
                    name: "generator.policies".into(),
                    status: "warn",
                    detail: warning.message.clone(),
                    hint: String::new(),
                    warning: Some(warning),
                });
            }
            generator.plan_artifacts(&input)?;
            report.record(name, &task.name, "output", output_directory(&task.output));
            if runtime {
                let profile = task
                    .options
                    .get(generator.type_id())
                    .and_then(|v| v.get("profile"))
                    .and_then(|v| v.as_str());
                for &tool in tools::required(generator.type_id(), profile) {
                    pending.push((name.clone(), task.name.clone(), tool));
                }
            }
        }
    }
    // Do not start any tools until every selected target has a valid plan.
    for (name, task, tool) in pending {
        let result = report
            .probes
            .entry(tool)
            .or_insert_with(|| tools::probe(tool, root))
            .clone();
        report.record(&name, &task, tool, result);
    }
    report
        .checks
        .sort_by(|a, b| (&a.target, &a.task, &a.name).cmp(&(&b.target, &b.task, &b.name)));
    Ok(report.checks)
}
