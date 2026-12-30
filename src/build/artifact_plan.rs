// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use rayon::{ThreadPool, prelude::*};

use crate::{
    Result,
    generator::{GeneratorCommonInput, GeneratorCommonInputContext, GeneratorRegistry},
};

use super::target::NormalizedExportTask;

type PlannedPath = (std::path::PathBuf, Option<(String, String)>);

pub(super) fn target_paths(
    export_tasks: &[&NormalizedExportTask],
    context: GeneratorCommonInputContext<'_, '_>,
    registry: &GeneratorRegistry,
    pool: &ThreadPool,
    diagnostics: &mut Vec<crate::Diagnostic>,
) -> Result<Vec<PlannedPath>> {
    let planned_by_task = pool.install(|| {
        export_tasks
            .par_iter()
            .map(|task| {
                let generator = registry.require_generator(&task.type_id)?;
                let input = GeneratorCommonInput::from_task_context(
                    context,
                    &task.name,
                    &task.type_id,
                    &task.output,
                    &task.options,
                );
                let notes = input.policy_diagnostics()?;
                Ok::<_, crate::ConfigForgeError>((generator.plan_artifacts(&input)?, notes))
            })
            .collect::<Vec<_>>()
    });
    let mut paths = Vec::new();
    for (task, task_paths) in export_tasks.iter().zip(planned_by_task) {
        let owner = (!task.requirements.supports_report_only)
            .then(|| (context.target_name.to_owned(), task.name.clone()));
        let (task_paths, notes) = task_paths?;
        diagnostics.extend(notes);
        paths.extend(task_paths.into_iter().map(|path| (path, owner.clone())));
    }
    Ok(paths)
}

pub(super) fn plan_target_artifacts(
    export_tasks: &[&NormalizedExportTask],
    context: GeneratorCommonInputContext<'_, '_>,
    registry: &GeneratorRegistry,
    pool: &ThreadPool,
    sink: &crate::artifact::ArtifactSink,
) -> Result<Vec<crate::Diagnostic>> {
    let mut notes = Vec::new();
    let paths = target_paths(export_tasks, context, registry, pool, &mut notes)?;
    pool.install(|| sink.reserve_task_paths(paths))?;
    Ok(notes)
}
