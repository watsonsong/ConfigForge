// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use crate::path_util::lexical_normalize_path;
use crate::{ConfigForgeError, Result};

use super::{
    Publication,
    model::{
        Artifact, ArtifactContent, ArtifactPlan, ArtifactWriteEntry, ArtifactWriteMode,
        ArtifactWriteResult, ArtifactWriter,
    },
    path::{
        ConflictRoot, artifact_collision_code, artifact_collision_error,
        artifact_collision_message, artifact_conflict_key, artifact_state_error,
        batch_conflict_key, cleanup_temp_files, commit_temp_files, normalize_artifact_path,
        open_file_for_write, temp_path_for,
    },
};

const STAGING_BUFFER_BYTES: usize = 128 * 1024;

pub trait ArtifactProducer {
    fn plan(&self) -> &ArtifactPlan;

    fn produce(self, stream: &mut ArtifactWriteStream) -> Result<()>
    where
        Self: Sized;
}

impl ArtifactWriter {
    pub fn new(mode: ArtifactWriteMode) -> Self {
        Self {
            mode,
            output_root: None,
        }
    }

    pub fn with_output_root(mut self, output_root: impl Into<PathBuf>) -> Self {
        self.output_root = Some(output_root.into());
        self
    }

    pub fn mode(self) -> ArtifactWriteMode {
        self.mode
    }

    pub fn open_sink(self) -> ArtifactSink {
        ArtifactSink::new(self.mode, self.output_root)
    }

    pub fn write(self, artifacts: Vec<Artifact>) -> Result<ArtifactWriteResult> {
        let planned = super::path::plan_artifacts(artifacts)?;
        let sink = self.open_sink();
        sink.reserve_paths(planned.iter().map(|artifact| artifact.path.clone()))?;
        for artifact in planned {
            match artifact.content {
                ArtifactContent::Text(content) => sink.write_text(artifact.path, &content)?,
                ArtifactContent::Binary(content) => sink.write_binary(artifact.path, &content)?,
            }
        }
        sink.finish()
    }
}

#[derive(Debug, Clone)]
pub struct ArtifactSink {
    mode: ArtifactWriteMode,
    output_root: Option<PathBuf>,
    inner: Arc<ArtifactSinkInner>,
}

impl ArtifactSink {
    fn new(mode: ArtifactWriteMode, output_root: Option<PathBuf>) -> Self {
        Self {
            mode,
            output_root: output_root.map(|path| lexical_normalize_path(&path)),
            inner: Arc::new(ArtifactSinkInner {
                state: Mutex::new(ArtifactSinkState::default()),
            }),
        }
    }

    pub(crate) fn protect_paths(
        &self,
        inputs: impl IntoIterator<Item = PathBuf>,
        trace: Option<&Path>,
    ) -> Result<()> {
        // Resolve before locking. A worker waiting for peers can run other
        // tasks in the same pool, including tasks that need the sink.
        let inputs = inputs.into_iter().collect::<Vec<_>>();
        let keys =
            super::publication::input_results(&inputs, |path| artifact_conflict_key(None, path))?;
        let mut state = self.inner.lock_state();
        state.conflict_keys.extend(keys.into_iter().zip(inputs));
        if let Some(trace) = trace {
            // CLI trace paths are relative to the process working directory.
            let path =
                std::path::absolute(trace).map_err(|source| ConfigForgeError::WriteFile {
                    path: trace.to_owned(),
                    source,
                })?;
            let key = artifact_conflict_key(None, &path)?;
            if let Some(input) = state.conflict_keys.get(&key) {
                return Err(artifact_collision_error(
                    artifact_collision_code(&path, input, &key),
                    &format!(
                        "trace `{}` conflicts with protected input `{}`",
                        path.display(),
                        input.display()
                    ),
                    &path,
                    input,
                ));
            }
            state.conflict_keys.insert(key, path.clone());
            state.trace_path = Some(path);
        }
        Ok(())
    }

    pub(crate) fn set_publication(&self, publication: Publication) {
        self.inner.lock_state().publication = Some(publication);
    }

    pub(crate) fn reservation(&self) -> Reservation {
        self.inner.lock_state().reservation
    }

    pub(crate) fn reserve_paths(&self, paths: impl IntoIterator<Item = PathBuf>) -> Result<()> {
        self.reserve_task_paths(
            paths
                .into_iter()
                .map(|path| (path, Some((String::new(), String::new())))),
        )
    }

    pub(crate) fn reserve_task_paths(
        &self,
        paths: impl IntoIterator<Item = (PathBuf, Option<(String, String)>)>,
    ) -> Result<()> {
        // Source readers can probe the same sink while planning runs.
        // Never yield to other pool work while holding the sink lock.
        let paths = paths.into_iter().collect::<Vec<_>>();
        let root = self.output_root.as_deref();
        let boundary = root.map(ConflictRoot::new);
        let resolved = super::publication::ordered_results(&paths, |_, (path, _)| {
            Ok(normalize_artifact_path(root, path).and_then(|path| {
                batch_conflict_key(boundary.as_ref(), &path).map(|key| (path, key))
            }))
        })?;
        let mut state = self.inner.lock_state();
        if state.closed
            || state.reservation != Reservation::Unplanned
            || !state.paths.is_empty()
            || state.first_error.is_some()
        {
            return Err(artifact_state_error(
                "artifact paths must be reserved before writing".to_owned(),
                "artifact sink already used",
                "unused artifact sink",
            ));
        }
        state.reservation = Reservation::Rejected;
        state.first_error = Some(artifact_state_error(
            "artifact path reservation did not complete".to_owned(),
            "incomplete artifact plan",
            "all artifact paths successfully reserved",
        ));
        let mut reserved = BTreeMap::<PathBuf, ArtifactPathState>::new();
        let mut conflict_keys = std::mem::take(&mut state.conflict_keys);
        for ((_, task), result) in paths.into_iter().zip(resolved) {
            let (path, key) = result?;
            if let Some(existing) = conflict_keys
                .get(&key)
                .or_else(|| reserved.get_key_value(&path).map(|(path, _)| path))
            {
                let message = if reserved.contains_key(existing) {
                    artifact_collision_message(&path, existing)
                } else {
                    let role = if state.trace_path.as_ref() == Some(existing) {
                        "trace"
                    } else {
                        "protected input"
                    };
                    format!(
                        "artifact `{}` conflicts with {role} `{}`",
                        path.display(),
                        existing.display()
                    )
                };
                let code = artifact_collision_code(&path, existing, &key);
                let error = artifact_collision_error(code, &message, &path, existing);
                state.first_error = Some(ConfigForgeError::from_diagnostics(error.diagnostics()));
                return Err(error);
            }
            state.tasks.insert(path.clone(), task);
            reserved.insert(path.clone(), ArtifactPathState::Reserved);
            conflict_keys.insert(key, path);
        }
        // A file cannot also be an output directory. Detect this before Direct writes.
        // Windows absolute trace paths and canonical project paths can have different
        // prefixes. Keep lexical checks too, since Unix inode keys have no path hierarchy.
        let is_output =
            |path: &Path| reserved.contains_key(path) || state.trace_path.as_deref() == Some(path);
        for (key, file) in &conflict_keys {
            if !is_output(file) {
                continue;
            }
            let lexical = file.ancestors().skip(1).find(|parent| is_output(parent));
            let parent = lexical.or_else(|| {
                key.ancestors()
                    .skip(1)
                    .filter_map(|ancestor| conflict_keys.get(ancestor))
                    .map(PathBuf::as_path)
                    .find(|parent| is_output(parent))
            });
            if let Some(parent) = parent {
                return Err(artifact_collision_error(
                    crate::diagnostic::code::CF_ARTIFACT_PATH_COLLISION,
                    &format!(
                        "output file `{}` is also a directory of `{}`",
                        parent.display(),
                        file.display()
                    ),
                    file,
                    parent,
                ));
            }
        }
        if let Some(publication) = &state.publication {
            // All collisions have been rejected, so each path has one key.
            let keys = conflict_keys
                .iter()
                .map(|(key, path)| (path, key))
                .collect::<BTreeMap<_, _>>();
            for (path, task) in &state.tasks {
                publication.check_plan(
                    path,
                    task.as_ref().map(|(target, _)| target.as_str()),
                    root.zip(keys.get(path).copied()),
                )?;
            }
        }
        state.reservation = Reservation::Reserved;
        state.paths = reserved;
        state.conflict_keys = conflict_keys;
        state.first_error = None;
        Ok(())
    }

    pub(crate) fn reused_count(&self) -> usize {
        self.inner
            .lock_state()
            .publication
            .as_ref()
            .map_or(0, Publication::reused_count)
    }

    pub(crate) fn fragment_indexes(&self) -> Option<super::FragmentIndexes> {
        self.inner
            .lock_state()
            .publication
            .as_ref()?
            .fragment_indexes()
    }

    pub(crate) fn enable_reuse(&self, target: &str) -> bool {
        self.inner
            .lock_state()
            .publication
            .as_mut()
            .is_some_and(|p| p.enable_reuse(target))
    }

    pub(crate) fn probe_task(&self, target: &str, name: &str, recipe: &[u8]) {
        let mut state = self.inner.lock_state();
        let paths = state
            .tasks
            .iter()
            .filter_map(|(path, task)| {
                let (owner, task) = task.as_ref()?;
                (owner == target && task == name).then(|| path.clone())
            })
            .collect::<Vec<_>>();
        if let Some(publication) = &mut state.publication {
            publication.probe(target, &paths, recipe);
        }
    }

    // Workbook planning probes disjoint single-file recipes. Leave file
    // access outside the sink lock and preserve all-or-nothing group probes.
    pub(crate) fn probe_table(&self, target: &str, output: &Path, recipe: &[u8]) -> bool {
        let Ok(path) = normalize_artifact_path(self.output_root.as_deref(), output) else {
            return false;
        };
        let hit = self
            .inner
            .lock_state()
            .publication
            .as_mut()
            .is_some_and(|p| p.matches_recipe(target, &path, recipe));
        if hit
            && let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && let Ok(size) = usize::try_from(meta.len())
            && let Some(p) = self.inner.lock_state().publication.as_mut()
        {
            p.register_hits(target, [(path, size)]);
            return true;
        }
        false
    }

    pub(crate) fn probe_reuse(&self, target: &str, outputs: &[PathBuf], recipe: &[u8]) -> bool {
        let paths = outputs
            .iter()
            .map(|path| normalize_artifact_path(self.output_root.as_deref(), path))
            .collect::<Result<Vec<_>>>();
        let Ok(paths) = paths else {
            return false;
        };
        self.inner
            .lock_state()
            .publication
            .as_mut()
            .is_some_and(|p| p.probe(target, &paths, recipe))
    }

    pub fn create(&self, path: impl Into<PathBuf>) -> Result<ArtifactWriteStream> {
        let path = path.into();
        let normalized_path = normalize_artifact_path(self.output_root.as_deref(), &path)?;
        let conflict_key = artifact_conflict_key(self.output_root.as_deref(), &normalized_path)?;
        self.create_resolved(normalized_path, conflict_key)
    }

    // Only for managed TempCommit documents. The final names are untouched
    // while staging. Keep registration, write failures and inline allocation
    // in page order. Never carry a resolved key across publication phases.
    pub(crate) fn stage_pages<T: Sync>(
        &self,
        pages: &[T],
        page: impl Fn(&T) -> (&Path, &str) + Sync,
    ) -> Result<()> {
        let root = self.output_root.as_deref();
        for batch in pages.chunks(64) {
            let boundary = root.map(ConflictRoot::new);
            let keys = super::publication::ordered_results(batch, |_, item| {
                Ok(
                    normalize_artifact_path(root, page(item).0).and_then(|path| {
                        batch_conflict_key(boundary.as_ref(), &path).map(|key| (path, key))
                    }),
                )
            })?;
            for (item, resolved) in batch.iter().zip(keys) {
                let (path, key) = resolved?;
                let mut stream = self.create_resolved(path, key)?;
                stream.write_all_artifact(page(item).1.as_bytes())?;
                stream.finish()?;
            }
        }
        Ok(())
    }

    fn create_resolved(
        &self,
        normalized_path: PathBuf,
        conflict_key: PathBuf,
    ) -> Result<ArtifactWriteStream> {
        let (index, temp_path, report, buffer_stage, reused) = {
            let mut state = self.inner.lock_state();
            if state.closed {
                return Err(artifact_state_error(
                    "artifact sink is already closed".to_owned(),
                    normalized_path.display().to_string(),
                    "open artifact sink",
                ));
            }
            let reserved = state.paths.get(&normalized_path) == Some(&ArtifactPathState::Reserved);
            if (state.paths.contains_key(&normalized_path) && !reserved)
                || state
                    .conflict_keys
                    .get(&conflict_key)
                    .is_some_and(|existing| !reserved || existing != &normalized_path)
            {
                let existing = state
                    .conflict_keys
                    .get(&conflict_key)
                    .unwrap_or(&normalized_path)
                    .clone();
                let code = artifact_collision_code(&normalized_path, &existing, &conflict_key);
                let message = artifact_collision_message(&normalized_path, &existing);
                if state.first_error.is_none() {
                    state.first_error = Some(artifact_collision_error(
                        code,
                        &message,
                        &normalized_path,
                        &existing,
                    ));
                }
                return Err(artifact_collision_error(
                    code,
                    &message,
                    &normalized_path,
                    &existing,
                ));
            }
            let report = state
                .tasks
                .get(&normalized_path)
                .is_some_and(Option::is_none);
            if state.first_error.is_some() && !report {
                return Err(artifact_state_error(
                    "artifact sink is already failed".to_owned(),
                    normalized_path.display().to_string(),
                    "artifact sink without prior write failure",
                ));
            }

            if state.reservation != Reservation::Unplanned && !reserved {
                let error = artifact_state_error(
                    "generator attempted to write an unplanned artifact".to_owned(),
                    normalized_path.display().to_string(),
                    "artifact path declared during planning",
                );
                state.first_error = Some(artifact_state_error(
                    "generator attempted to write an unplanned artifact".to_owned(),
                    normalized_path.display().to_string(),
                    "artifact path declared during planning",
                ));
                return Err(error);
            }

            let index = state.next_index;
            state.next_index += 1;
            state
                .paths
                .insert(normalized_path.clone(), ArtifactPathState::Open);
            state
                .conflict_keys
                .insert(conflict_key, normalized_path.clone());
            let buffer_stage = state.publication.is_some()
                && state
                    .tasks
                    .get(&normalized_path)
                    .is_some_and(Option::is_some);
            let reused = state
                .publication
                .as_ref()
                .and_then(|p| p.reused_size(&normalized_path));
            let temp_path = match (&mut state.publication, self.mode, report) {
                (Some(_), ArtifactWriteMode::TempCommit, false)
                    if buffer_stage || reused.is_some() =>
                {
                    None
                }
                (Some(publication), ArtifactWriteMode::TempCommit, false) => {
                    Some(publication.staged_path(&normalized_path)?)
                }
                (None, ArtifactWriteMode::TempCommit, false) => {
                    Some(temp_path_for(&normalized_path, index))
                }
                _ => None,
            };
            (index, temp_path, report, buffer_stage, reused)
        };

        let target = match self.mode {
            ArtifactWriteMode::DryRun => ArtifactWriteTarget::Count,
            ArtifactWriteMode::TempCommit if reused.is_some() => ArtifactWriteTarget::Count,
            _ if report => {
                let parent = normalized_path.parent().unwrap_or_else(|| Path::new("."));
                let file = fs::create_dir_all(parent)
                    .and_then(|()| tempfile::NamedTempFile::new_in(parent))
                    .map_err(|source| {
                        self.inner.record_path_error(
                            &normalized_path,
                            format!("failed to open report `{}`", normalized_path.display()),
                        );
                        ConfigForgeError::WriteFile {
                            path: normalized_path.clone(),
                            source,
                        }
                    })?;
                ArtifactWriteTarget::Report(file)
            }
            ArtifactWriteMode::Direct => match open_file_for_write(&normalized_path, false) {
                Ok(file) => ArtifactWriteTarget::File(BufWriter::new(file)),
                Err(error) => {
                    self.inner.record_path_error(
                        &normalized_path,
                        format!("failed to open artifact `{}`", normalized_path.display()),
                    );
                    return Err(error);
                }
            },
            ArtifactWriteMode::TempCommit if buffer_stage => {
                ArtifactWriteTarget::Staging(BufWriter::with_capacity(
                    STAGING_BUFFER_BYTES,
                    StagingFile {
                        sink: self.inner.clone(),
                        destination: normalized_path.clone(),
                        file: None,
                    },
                ))
            }
            ArtifactWriteMode::TempCommit => {
                let Some(temp_path) = temp_path.clone() else {
                    return Err(artifact_state_error(
                        format!(
                            "artifact `{}` is missing a temporary path in temp-commit mode",
                            normalized_path.display()
                        ),
                        "missing temp path",
                        "temp-commit artifact streams must have an allocated temporary path",
                    ));
                };
                // Batch small serializer writes without buffering the whole artifact.
                match open_file_for_write(&temp_path, true) {
                    Ok(file) => ArtifactWriteTarget::File(BufWriter::with_capacity(
                        STAGING_BUFFER_BYTES,
                        file,
                    )),
                    Err(error) => {
                        self.inner.record_path_error(
                            &normalized_path,
                            format!("failed to open artifact `{}`", temp_path.display()),
                        );
                        return Err(error);
                    }
                }
            }
        };

        Ok(ArtifactWriteStream {
            sink: self.inner.clone(),
            mode: self.mode,
            path: normalized_path,
            temp_path: if reused.is_some() { None } else { temp_path },
            target,
            reused: reused.is_some(),
            bytes: reused.unwrap_or_default(),
            finished: false,
            _index: index,
        })
    }

    pub fn write_text(&self, path: impl Into<PathBuf>, content: impl AsRef<str>) -> Result<()> {
        let mut stream = self.create(path)?;
        stream.write_all_artifact(content.as_ref().as_bytes())?;
        stream.finish().map(|_| ())
    }

    pub fn write_binary(&self, path: impl Into<PathBuf>, content: impl AsRef<[u8]>) -> Result<()> {
        let mut stream = self.create(path)?;
        stream.write_all_artifact(content.as_ref())?;
        stream.finish().map(|_| ())
    }

    pub fn write_producer<P>(&self, producer: P) -> Result<ArtifactWriteEntry>
    where
        P: ArtifactProducer,
    {
        let path = producer.plan().path.clone();
        let mut stream = self.create(path)?;
        producer.produce(&mut stream)?;
        stream.finish()
    }

    pub fn finish(self) -> Result<ArtifactWriteResult> {
        self.finish_traced(&mut |_| {})
    }

    pub(crate) fn finish_traced(
        self,
        mark: &mut dyn FnMut(&'static str),
    ) -> Result<ArtifactWriteResult> {
        let (mut entries, temp_files, first_error, publication, tasks) = {
            let mut state = self.inner.lock_state();
            state.closed = true;
            let open_paths = state
                .paths
                .iter()
                .filter(|(_, status)| {
                    matches!(
                        status,
                        ArtifactPathState::Open | ArtifactPathState::Reserved
                    )
                })
                .map(|(path, _)| path.display().to_string())
                .collect::<Vec<_>>();
            if !open_paths.is_empty() && state.first_error.is_none() {
                state.first_error = Some(artifact_state_error(
                    format!("planned artifact `{}` was not finished", open_paths[0]),
                    &open_paths[0],
                    "all artifact streams finished before sink.finish",
                ));
            }
            let failed_paths = state
                .paths
                .iter()
                .filter(|(_, status)| **status == ArtifactPathState::Failed)
                .map(|(path, _)| path.display().to_string())
                .collect::<Vec<_>>();
            if !failed_paths.is_empty() && state.first_error.is_none() {
                state.first_error = Some(artifact_state_error(
                    format!("artifact `{}` failed before finish", failed_paths[0]),
                    &failed_paths[0],
                    "all artifact writes successful before sink.finish",
                ));
            }
            (
                state.entries.values().cloned().collect::<Vec<_>>(),
                state.temp_files.clone(),
                state.first_error.take(),
                state.publication.take(),
                std::mem::take(&mut state.tasks),
            )
        };

        if let Some(error) = first_error {
            cleanup_temp_files(temp_files.values());
            self.inner.clear_temp_files();
            return Err(error);
        }

        let mut summary = None;
        if let Some(publication) = publication {
            if self.mode != ArtifactWriteMode::DryRun {
                self.inner.clear_temp_files();
                summary = publication.finish(&mut entries, &tasks, &temp_files, mark)?;
            }
        } else if self.mode == ArtifactWriteMode::TempCommit {
            let result = commit_temp_files(&temp_files);
            if result.is_err() {
                cleanup_temp_files(temp_files.values());
                self.inner.clear_temp_files();
            }
            result?;
            self.inner.clear_temp_files();
        }

        Ok(ArtifactWriteResult {
            mode: self.mode,
            entries,
            publication: summary,
        })
    }
}

#[derive(Debug)]
pub struct ArtifactWriteStream {
    sink: Arc<ArtifactSinkInner>,
    mode: ArtifactWriteMode,
    path: PathBuf,
    temp_path: Option<PathBuf>,
    pub(super) target: ArtifactWriteTarget,
    bytes: usize,
    reused: bool,
    finished: bool,
    _index: usize,
}

impl ArtifactWriteStream {
    pub(crate) fn reused(&self) -> bool {
        self.reused
    }

    pub fn write_all_artifact(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_all(bytes)
            .map_err(|source| ConfigForgeError::WriteFile {
                path: self.write_error_path(),
                source,
            })
    }

    pub fn finish(mut self) -> Result<ArtifactWriteEntry> {
        // Reuse the serializer buffer for small managed files. A previous flush
        // or a full buffer has already committed this stream to disk staging.
        if let ArtifactWriteTarget::Staging(writer) = &self.target
            && writer.get_ref().file.is_none()
            && self
                .sink
                .lock_state()
                .publication
                .as_mut()
                .is_some_and(|p| p.try_inline(&self.path, writer.buffer()))
        {
            let ArtifactWriteTarget::Staging(writer) =
                std::mem::replace(&mut self.target, ArtifactWriteTarget::Count)
            else {
                unreachable!()
            };
            // Do not let BufWriter::drop flush the retained bytes to disk.
            let _ = writer.into_parts();
            self.temp_path = None;
        }
        if let Err(source) = self.target.flush() {
            let path = self.write_error_path();
            self.sink.fail_path_with_message(
                &self.path,
                format!("failed to flush `{}`: {source}", path.display()),
            );
            return Err(ConfigForgeError::WriteFile { path, source });
        }

        if let ArtifactWriteTarget::Staging(writer) = &self.target {
            self.temp_path = writer.get_ref().file.as_ref().map(|(_, path)| path.clone());
        }
        // Close staged files before publication (including on Windows).
        if let ArtifactWriteTarget::Report(file) =
            std::mem::replace(&mut self.target, ArtifactWriteTarget::Count)
        {
            file.persist(&self.path)
                .map_err(|error| ConfigForgeError::WriteFile {
                    path: self.path.clone(),
                    source: error.error,
                })?;
        }
        let entry = ArtifactWriteEntry {
            path: self.path.clone(),
            bytes: self.bytes,
            written: self.mode != ArtifactWriteMode::DryRun,
        };
        self.sink
            .mark_path_finished(self.path.clone(), self.temp_path.clone(), entry.clone());
        self.finished = true;
        Ok(entry)
    }

    fn write_error_path(&self) -> PathBuf {
        self.temp_path.clone().unwrap_or_else(|| self.path.clone())
    }
}

impl Write for ArtifactWriteStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let result = match &mut self.target {
            ArtifactWriteTarget::Count => Ok(buf.len()),
            ArtifactWriteTarget::File(file) => file.write(buf),
            ArtifactWriteTarget::Staging(file) => file.write(buf),
            ArtifactWriteTarget::Report(file) => file.write(buf),
            #[cfg(test)]
            ArtifactWriteTarget::FailFlush => Ok(buf.len()),
        };

        match result {
            Ok(written) => {
                self.bytes = self.bytes.saturating_add(written);
                Ok(written)
            }
            Err(error) => {
                self.sink.fail_path_with_message(
                    &self.path,
                    format!(
                        "failed to write `{}`: {error}",
                        self.write_error_path().display()
                    ),
                );
                Err(error)
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.target.flush()
    }
}

impl Drop for ArtifactWriteStream {
    fn drop(&mut self) {
        if !self.finished {
            self.sink.fail_path_with_message(
                &self.path,
                format!(
                    "artifact stream `{}` was dropped before finish",
                    self.path.display()
                ),
            );
            if let ArtifactWriteTarget::Staging(writer) =
                std::mem::replace(&mut self.target, ArtifactWriteTarget::Count)
            {
                // Discard incomplete bytes without opening a new file on drop.
                let (stage, _) = writer.into_parts();
                self.temp_path = stage.file.map(|(_, path)| path);
            }
            if let Some(temp_path) = &self.temp_path {
                let _ = fs::remove_file(temp_path);
            }
        }
    }
}

// The publication owns a private staging directory. Open an exclusive
// file only on overflow, explicit flush, or exhaustion of its byte budget.
#[derive(Debug)]
pub(super) struct StagingFile {
    sink: Arc<ArtifactSinkInner>,
    destination: PathBuf,
    file: Option<(File, PathBuf)>,
}

impl Write for StagingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.file.is_none() {
            // Resolve once on spill. The lock protects lazy stage creation,
            // and is released before opening or writing the file.
            let path = self
                .sink
                .lock_state()
                .publication
                .as_mut()
                .ok_or_else(|| io::Error::other("publication already closed"))?
                .staged_path(&self.destination)
                .map_err(io::Error::other)?;
            fs::create_dir_all(path.parent().expect("private staging directory"))?;
            self.file = Some((File::create_new(&path)?, path));
        }
        self.file.as_mut().unwrap().0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some((file, _)) => file.flush(),
            None => Ok(()),
        }
    }
}

#[derive(Debug)]
pub(super) enum ArtifactWriteTarget {
    Count,
    // Streaming serializers issue many small writes. finish() flushes before publication.
    File(BufWriter<File>),
    Staging(BufWriter<StagingFile>),
    Report(tempfile::NamedTempFile),
    #[cfg(test)]
    FailFlush,
}

impl ArtifactWriteTarget {
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Count => Ok(()),
            Self::File(file) => file.flush(),
            Self::Staging(file) => file.flush(),
            Self::Report(file) => file.flush(),
            #[cfg(test)]
            Self::FailFlush => Err(io::Error::other("injected flush failure")),
        }
    }
}

#[derive(Debug)]
struct ArtifactSinkInner {
    state: Mutex<ArtifactSinkState>,
}

impl Drop for ArtifactSinkInner {
    fn drop(&mut self) {
        let state = self
            .state
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cleanup_temp_files(state.temp_files.values());
        state.temp_files.clear();
    }
}

impl ArtifactSinkInner {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, ArtifactSinkState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn mark_path_finished(
        &self,
        path: PathBuf,
        temp_path: Option<PathBuf>,
        entry: ArtifactWriteEntry,
    ) {
        let mut state = self.lock_state();
        state
            .paths
            .insert(path.clone(), ArtifactPathState::Finished);
        if let Some(temp_path) = temp_path {
            state.temp_files.insert(path.clone(), temp_path);
        }
        state.entries.insert(path, entry);
    }

    fn record_path_error(&self, path: &Path, message: String) {
        let mut state = self.lock_state();
        state
            .paths
            .insert(path.to_path_buf(), ArtifactPathState::Failed);
        if state.first_error.is_none() {
            state.first_error = Some(artifact_state_error(
                message,
                path.display().to_string(),
                "artifact path can be opened for writing",
            ));
        }
    }

    fn fail_path_with_message(&self, path: &Path, message: String) {
        let mut state = self.lock_state();
        state
            .paths
            .insert(path.to_path_buf(), ArtifactPathState::Failed);
        if state.first_error.is_none() {
            state.first_error = Some(artifact_state_error(
                message,
                path.display().to_string(),
                "artifact stream write and finish without IO errors",
            ));
        }
    }

    fn clear_temp_files(&self) {
        self.lock_state().temp_files.clear();
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reservation {
    #[default]
    Unplanned,
    Rejected,
    Reserved,
}

#[derive(Debug, Default)]
struct ArtifactSinkState {
    publication: Option<Publication>,
    tasks: BTreeMap<PathBuf, Option<(String, String)>>,
    next_index: usize,
    closed: bool,
    reservation: Reservation,
    trace_path: Option<PathBuf>,
    paths: BTreeMap<PathBuf, ArtifactPathState>,
    conflict_keys: BTreeMap<PathBuf, PathBuf>,
    entries: BTreeMap<PathBuf, ArtifactWriteEntry>,
    temp_files: BTreeMap<PathBuf, PathBuf>,
    first_error: Option<ConfigForgeError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArtifactPathState {
    Reserved,
    Open,
    Finished,
    Failed,
}
