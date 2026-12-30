// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;

use rayon::{ThreadPool, prelude::*};

use crate::{
    ArtifactProjectInfo, ConfigForgeError, Result,
    artifact::ArtifactSink,
    data::{DataLoader, RawSourceData, SourceReadPlan},
    diagnostic::code::CF_BUILD_EXPORT_TASK_FAILED,
    generator::{
        GeneratorCommonInput, GeneratorCommonInputContext, GeneratorRegistry, GeneratorTaskInput,
        PreparedGeneratorInputs,
    },
    meta::{LinkedMetaModel, MetaModel, TargetTags},
};

use super::{
    artifact_plan::plan_target_artifacts,
    build_diagnostic_error, input_required_error,
    plan::{TargetBuildPlan, build_execution_view_detail},
    runtime::{RuntimeInputs, export_meta_and_data_tasks},
    target::{NormalizedExportTask, NormalizedTargetConfig},
    trace::{BuildTraceRecorder, generated_at},
};

pub(super) struct TargetPipelineExecutionContext<'a, 'meta> {
    pub(super) project_root: &'a Path,
    pub(super) project_info: &'a ArtifactProjectInfo,
    pub(super) assets: &'a crate::project::AssetsConfig,
    pub(super) raw_meta: &'meta MetaModel,
    pub(super) data_root: Option<&'a Path>,
    pub(super) pool: &'a ThreadPool,
    pub(super) sink: &'a ArtifactSink,
    pub(super) trace: &'a mut BuildTraceRecorder,
}

pub(super) struct BuildInputPreparation<'a> {
    pub(super) read_sources: Option<Box<dyn FnOnce() -> Result<RawSourceData> + Send + 'a>>,
}

pub(super) struct TargetPipelineOutput {
    pub(super) warnings: Vec<String>,
    pub(super) diagnostics: Vec<crate::Diagnostic>,
}

pub(super) struct ExportBranchOutput {
    pub(super) warnings: Vec<String>,
    pub(super) diagnostics: Vec<crate::Diagnostic>,
}

pub(super) fn execute_target_pipeline(
    context: TargetPipelineExecutionContext<'_, '_>,
    target: &NormalizedTargetConfig,
    target_tags: &TargetTags,
) -> Result<TargetPipelineOutput> {
    let target_plan = context.trace.record("plan_dependencies", None, || {
        Ok(TargetBuildPlan::new(target))
    })?;
    let execution_view_detail = build_execution_view_detail(target, &target_plan);
    context
        .trace
        .record("build_execution_view", Some(execution_view_detail), || {
            Ok(())
        })?;
    let meta_and_data_exports = target_plan.meta_and_data_export_tasks(target);
    let meta_only_exports = target_plan.meta_only_export_tasks(target);
    let incremental = super::incremental::prepare(&context, target, target_tags);
    let mut prepared_inputs = context.trace.record("prepare_build_inputs", None, || {
        if let Some(prepared) = incremental {
            return Ok(prepared);
        }
        prepare_build_inputs(
            context.raw_meta,
            &target_plan,
            target_tags,
            context.data_root,
            context.pool,
        )
    })?;

    let generated_at = generated_at();
    let generator_registry = GeneratorRegistry::with_builtin_generators();

    let (runtime_output, meta_only_output) =
        context.trace.record_group("run_exporters", |trace| {
            execute_export_pipeline(
                trace,
                ExportPipelineContext {
                    raw_meta: context.raw_meta,
                    read_sources: prepared_inputs.read_sources.take(),
                    runtime_exports: &meta_and_data_exports,
                    meta_only_exports: &meta_only_exports,
                    project_root: context.project_root,
                    project_info: context.project_info,
                    target_name: &target.name,
                    assets: context.assets,
                    target_tags,
                    generated_at: &generated_at,
                    generator_registry: &generator_registry,
                    pool: context.pool,
                    sink: context.sink,
                },
            )
        })?;
    let warnings = context
        .trace
        .record("collect_export_diagnostics", None, || {
            let mut warnings = runtime_output.warnings;
            warnings.extend(meta_only_output.warnings);
            Ok(warnings)
        })?;

    Ok(TargetPipelineOutput {
        warnings,
        diagnostics: runtime_output
            .diagnostics
            .into_iter()
            .chain(meta_only_output.diagnostics)
            .collect(),
    })
}

pub(super) fn prepare_build_inputs<'a>(
    raw_meta: &MetaModel,
    target_plan: &TargetBuildPlan,
    target_tags: &TargetTags,
    data_root: Option<&Path>,
    pool: &'a ThreadPool,
) -> Result<BuildInputPreparation<'a>> {
    let read_sources = target_plan
        .requires_data()
        .then(|| source_reader_for_target(raw_meta, data_root, target_tags, pool))
        .transpose()?;
    Ok(BuildInputPreparation { read_sources })
}

struct ExportPipelineContext<'a, 'meta> {
    raw_meta: &'meta MetaModel,
    read_sources: Option<Box<dyn FnOnce() -> Result<RawSourceData> + Send + 'a>>,
    runtime_exports: &'a [(usize, &'a NormalizedExportTask)],
    meta_only_exports: &'a [(usize, &'a NormalizedExportTask)],
    project_root: &'a Path,
    project_info: &'a ArtifactProjectInfo,
    target_name: &'a str,
    assets: &'a crate::project::AssetsConfig,
    target_tags: &'a TargetTags,
    generated_at: &'a str,
    generator_registry: &'a GeneratorRegistry,
    pool: &'a ThreadPool,
    sink: &'a ArtifactSink,
}

fn execute_export_pipeline<'meta>(
    trace: &mut BuildTraceRecorder,
    context: ExportPipelineContext<'_, 'meta>,
) -> Result<(ExportBranchOutput, ExportBranchOutput)> {
    let ExportPipelineContext {
        raw_meta,
        read_sources,
        runtime_exports,
        meta_only_exports,
        project_root,
        project_info,
        target_name,
        assets,
        target_tags,
        generated_at,
        generator_registry,
        pool,
        sink,
    } = context;
    let ((linked_meta, meta_only_output), raw_sources) =
        trace.record("prepare_export_branches", None, || {
            join_link_meta_only_and_source_read(
                || {
                    let linked_meta = raw_meta
                        .link()
                        .map_err(crate::meta::meta_diagnostics_to_report)
                        .map_err(ConfigForgeError::MetaValidation)?;
                    let mut all_exports = runtime_exports
                        .iter()
                        .chain(meta_only_exports)
                        .copied()
                        .collect::<Vec<_>>();
                    all_exports.sort_by_key(|(index, _)| *index);
                    let notes = plan_target_artifacts(
                        &all_exports
                            .into_iter()
                            .map(|(_, task)| task)
                            .collect::<Vec<_>>(),
                        GeneratorCommonInputContext {
                            linked_meta: &linked_meta,
                            target_tags,
                            project_root,
                            project_info,
                            target_name,
                            generated_at,
                        },
                        generator_registry,
                        pool,
                        sink,
                    )?;
                    let meta_only_context = MetaOnlyGeneratorContext {
                        project_root,
                        project_info,
                        target_name,
                        target_tags,
                        linked_meta: &linked_meta,
                        generated_at,
                        generator_registry,
                        sink,
                    };
                    let mut meta_only_output = execute_meta_only_generator_nodes(
                        &meta_only_context,
                        meta_only_exports,
                        pool,
                    )?;
                    meta_only_output
                        .warnings
                        .extend(notes.iter().map(|n| n.message.clone()));
                    meta_only_output.diagnostics.extend(notes);
                    Ok((linked_meta, meta_only_output))
                },
                read_sources,
                pool,
            )
        })?;

    let runtime_output = execute_runtime_export_nodes(
        trace,
        raw_sources,
        &mut RuntimeInputs::new(&std::cell::OnceCell::new()),
        runtime_exports,
        &linked_meta,
        assets,
        target_tags,
        project_root,
        project_info,
        target_name,
        generated_at,
        generator_registry,
        pool,
        sink,
    )?;
    Ok((runtime_output, meta_only_output))
}

pub(super) fn join_link_meta_only_and_source_read<'meta, LinkMetaOnlyFn, SourceFn>(
    link_and_generate_meta_only: LinkMetaOnlyFn,
    read_sources: Option<SourceFn>,
    pool: &ThreadPool,
) -> Result<(
    (LinkedMetaModel<'meta>, ExportBranchOutput),
    Option<RawSourceData>,
)>
where
    LinkMetaOnlyFn: FnOnce() -> Result<(LinkedMetaModel<'meta>, ExportBranchOutput)> + Send,
    SourceFn: FnOnce() -> Result<RawSourceData> + Send,
{
    if let Some(read_sources) = read_sources {
        let (link_meta_only_result, source_result) =
            pool.install(|| rayon::join(link_and_generate_meta_only, read_sources));
        let link_meta_only = link_meta_only_result?;
        let raw_sources = source_result?;
        Ok((link_meta_only, Some(raw_sources)))
    } else {
        Ok((link_and_generate_meta_only()?, None))
    }
}

pub(super) fn source_reader_for_target<'a>(
    raw_meta: &MetaModel,
    data_root: Option<&Path>,
    target_tags: &TargetTags,
    pool: &'a ThreadPool,
) -> Result<Box<dyn FnOnce() -> Result<RawSourceData> + Send + 'a>> {
    let data_root = data_root.ok_or_else(|| input_required_error(target_tags))?;
    let source_read_plan = SourceReadPlan::from_tables(
        raw_meta
            .tables
            .iter()
            .filter(|table| table.is_exported_for(target_tags)),
        Some(target_tags),
    )?;
    let data_root = data_root.to_path_buf();
    Ok(Box::new(move || {
        DataLoader::new(&data_root).read_sources_with_pool(&source_read_plan, pool)
    }))
}

#[allow(clippy::too_many_arguments)]
fn execute_runtime_export_nodes<'meta>(
    trace: &mut BuildTraceRecorder,
    raw_sources: Option<RawSourceData>,
    inputs: &mut RuntimeInputs<'meta, '_>,
    export_tasks: &[(usize, &NormalizedExportTask)],
    linked_meta: &'meta crate::meta::LinkedMetaModel<'meta>,
    assets: &crate::project::AssetsConfig,
    target_tags: &TargetTags,
    project_root: &Path,
    project_info: &ArtifactProjectInfo,
    target_name: &str,
    generated_at: &str,
    generator_registry: &GeneratorRegistry,
    pool: &ThreadPool,
    sink: &ArtifactSink,
) -> Result<ExportBranchOutput> {
    let meta_and_data_tasks = export_tasks
        .iter()
        .map(|(_, task)| *task)
        .collect::<Vec<_>>();
    let output = export_meta_and_data_tasks(
        trace,
        raw_sources,
        inputs,
        &meta_and_data_tasks,
        linked_meta,
        assets,
        target_tags,
        project_root,
        project_info,
        target_name,
        generated_at,
        generator_registry,
        pool,
        sink,
    )?;
    Ok(ExportBranchOutput {
        warnings: output.warnings,
        diagnostics: output.diagnostics,
    })
}

fn execute_meta_only_generator_nodes(
    context: &MetaOnlyGeneratorContext<'_, '_>,
    export_tasks: &[(usize, &NormalizedExportTask)],
    pool: &ThreadPool,
) -> Result<ExportBranchOutput> {
    let generated_by_task = pool.install(|| {
        export_tasks
            .par_iter()
            .map(|(_, export_task)| generate_and_write_meta_only_task(context, export_task))
            .collect::<Vec<_>>()
    });
    for result in generated_by_task {
        result?;
    }

    Ok(ExportBranchOutput {
        warnings: Vec::new(),
        diagnostics: Vec::new(),
    })
}

pub(super) struct MetaOnlyGeneratorContext<'a, 'meta> {
    pub(super) project_root: &'a Path,
    pub(super) project_info: &'a ArtifactProjectInfo,
    pub(super) target_name: &'a str,
    pub(super) target_tags: &'a TargetTags,
    pub(super) linked_meta: &'meta crate::meta::LinkedMetaModel<'meta>,
    pub(super) generated_at: &'a str,
    pub(super) generator_registry: &'a GeneratorRegistry,
    pub(super) sink: &'a ArtifactSink,
}

pub(super) fn generate_and_write_meta_only_task(
    context: &MetaOnlyGeneratorContext<'_, '_>,
    export_task: &NormalizedExportTask,
) -> Result<()> {
    debug_assert!(!export_task.requirements.needs_data);
    let generator = context
        .generator_registry
        .require_generator(&export_task.type_id)?;
    if generator.requirements().needs_data {
        return Err(build_diagnostic_error(
            CF_BUILD_EXPORT_TASK_FAILED,
            "build.meta_only.scheduler",
            format!(
                "target `{}` export task `{}` requires Data but was scheduled in the Meta-only branch",
                context.target_name, export_task.name
            ),
            format!("{}:{}", context.target_name, export_task.name),
            "Data-dependent export task scheduled in runtime branch",
            "Check generator requirements and target build plan classification.",
        ));
    }
    let input = GeneratorTaskInput {
        common: build_generator_common_input(context, export_task),
        prepared: PreparedGeneratorInputs::MetaOnly,
    };
    generator.generate(&input, context.sink)
}

fn build_generator_common_input<'meta>(
    context: &MetaOnlyGeneratorContext<'_, 'meta>,
    task: &NormalizedExportTask,
) -> GeneratorCommonInput<'meta> {
    GeneratorCommonInput::from_task_context(
        GeneratorCommonInputContext {
            linked_meta: context.linked_meta,
            target_tags: context.target_tags,
            project_root: context.project_root,
            project_info: context.project_info,
            target_name: context.target_name,
            generated_at: context.generated_at,
        },
        &task.name,
        &task.type_id,
        &task.output,
        &task.options,
    )
}

pub(super) fn execute_multiple(
    context: TargetPipelineExecutionContext<'_, '_>,
    targets: &[NormalizedTargetConfig],
    tags: &[TargetTags],
) -> Result<TargetPipelineOutput> {
    let TargetPipelineExecutionContext {
        project_root,
        project_info,
        assets,
        raw_meta,
        data_root,
        pool,
        sink,
        trace,
    } = context;
    let linked_meta = trace.record("link_meta", None, || {
        raw_meta
            .link()
            .map_err(crate::meta::meta_diagnostics_to_report)
            .map_err(ConfigForgeError::MetaValidation)
    })?;
    let registry = GeneratorRegistry::with_builtin_generators();
    let now = generated_at();
    let plans = targets.iter().map(TargetBuildPlan::new).collect::<Vec<_>>();
    let mut policy_notes = Vec::new();
    trace.record("plan_artifacts", None, || {
        let mut paths = Vec::new();
        for (target, target_tags) in targets.iter().zip(tags) {
            paths.extend(super::artifact_plan::target_paths(
                &target.exports.iter().collect::<Vec<_>>(),
                GeneratorCommonInputContext {
                    linked_meta: &linked_meta,
                    target_tags,
                    project_root,
                    project_info,
                    target_name: &target.name,
                    generated_at: &now,
                },
                &registry,
                pool,
                &mut policy_notes,
            )?);
        }
        pool.install(|| sink.reserve_task_paths(paths))
    })?;
    let mut books = None;
    let mut recipes = Vec::new();
    let load_stage = trace.stages.len();
    let (mut sources, groups) = trace.record_group("load_shared_sources", |children| {
        let mut reads = plans
            .iter()
            .zip(tags)
            .map(|(plan, tags)| {
                plan.requires_data()
                    .then(|| {
                        data_root.ok_or_else(|| input_required_error(tags))?;
                        SourceReadPlan::from_tables(
                            raw_meta
                                .tables
                                .iter()
                                .filter(|table| table.is_exported_for(tags)),
                            Some(tags),
                        )
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>>>()?;
        let loader = DataLoader::new(data_root.unwrap_or(Path::new(".")));
        if let Some(result) =
            super::incremental::shared_related(raw_meta, targets, tags, &reads, sink, &loader, pool)
        {
            let mut raw = Some(result?);
            let sources = (0..reads.len()).map(move |_| Ok(raw.take()));
            return Ok((
                rayon::iter::Either::Left(sources),
                std::iter::once(0..reads.len()).collect::<Vec<_>>(),
            ));
        }
        let probe = super::incremental::shared(raw_meta, targets, tags, &reads, sink);
        recipes = targets
            .iter()
            .zip(tags)
            .map(|(target, tags)| {
                super::mixed_reuse::prepare(sink, raw_meta, target, tags, project_info)
            })
            .collect();
        if probe.is_none() {
            books = super::mixed_reuse::Workbooks::prepare(
                &linked_meta,
                targets,
                &reads,
                &recipes,
                sink,
                &loader,
                pool,
            );
        }
        // Adjacent identical plans can share both the merge and defaults.
        // Never reorder targets or change the first failing target.
        let mut groups = Vec::new();
        let mut start = 0;
        while start < reads.len() {
            let mut end = start + 1;
            while end < reads.len() && reads[end] == reads[start] {
                reads[end] = None;
                end += 1;
            }
            groups.push(start..end);
            start = end;
        }
        let sources =
            rayon::iter::Either::Right(children.record("read_shared_rows", None, || {
                loader.read_shared(reads, pool, probe, &|s| books.as_ref().map(|b| b.read(s)))
            })?);
        Ok((sources, groups))
    })?;
    if let Some(books) = &mut books {
        trace.stages[load_stage].detail = Some(books.finish_read());
    }
    let mut output = TargetPipelineOutput {
        warnings: policy_notes.iter().map(|n| n.message.clone()).collect(),
        diagnostics: policy_notes,
    };
    for group in groups {
        let normalized = std::cell::OnceCell::new();
        let mut inputs = RuntimeInputs::new(&normalized);
        for i in group.clone() {
            let (target, target_tags, plan) = (&targets[i], &tags[i], &plans[i]);
            let target_name = &target.name;
            trace.record_group("run_exporters", |trace| {
                let raw = trace.record("merge_sources", Some(target_name.clone()), || {
                    sources.next().expect("one plan per target")
                })?;
                if let Some(raw) = &raw {
                    for j in group.clone() {
                        if let Some(recipe) = recipes.get(j) {
                            super::mixed_reuse::probe(
                                sink,
                                raw.as_data_set(),
                                recipe,
                                books.as_ref(),
                            );
                        }
                    }
                }
                let meta = trace.record("meta_only", Some(target_name.clone()), || {
                    execute_meta_only_generator_nodes(
                        &MetaOnlyGeneratorContext {
                            project_root,
                            project_info,
                            target_name,
                            target_tags,
                            linked_meta: &linked_meta,
                            generated_at: &now,
                            generator_registry: &registry,
                            sink,
                        },
                        &plan.meta_only_export_tasks(target),
                        pool,
                    )
                })?;
                let runtime = execute_runtime_export_nodes(
                    trace,
                    raw,
                    &mut inputs,
                    &plan.meta_and_data_export_tasks(target),
                    &linked_meta,
                    assets,
                    target_tags,
                    project_root,
                    project_info,
                    target_name,
                    &now,
                    &registry,
                    pool,
                    sink,
                )?;
                output.warnings.extend(runtime.warnings);
                output.warnings.extend(meta.warnings);
                output.diagnostics.extend(runtime.diagnostics);
                Ok(())
            })?;
        }
    }
    Ok(output)
}
