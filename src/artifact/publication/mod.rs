// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Project-scoped publication. Standalone writers have no target ownership.
mod transaction;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::{
    ArtifactWriteEntry, ArtifactWriteMode, PublicationSummary,
    path::{artifact_conflict_key, artifact_path_error, case_fold_conflict_key},
};
use crate::{
    ConfigForgeError, Result,
    diagnostic::code::CF_ARTIFACT_PUBLICATION_CONFLICT,
    path_util::{filesystem_aware_path_key, lexical_normalize_path},
};
use transaction::Change;

const STATE: &str = ".configforge";
const MANIFESTS: &str = ".configforge/manifests";
const MARKER: &str = "ConfigForge staging v1";

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Record {
    task: String,
    sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    project: String,
    target: String,
    files: BTreeMap<PathBuf, Record>,
}

impl Manifest {
    fn path(&self) -> PathBuf {
        let key = digest(format!("{}\0{}", self.project, self.target).as_bytes());
        Path::new(MANIFESTS).join(format!("{key}.json"))
    }
}

fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("string write");
    }
    out
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit())
}

fn conflict(path: &Path, reason: &str) -> ConfigForgeError {
    artifact_path_error(
        CF_ARTIFACT_PUBLICATION_CONFLICT,
        format!("cannot publish `{}`: {reason}", path.display()),
        path,
        "a safe, uniquely owned output or intact ConfigForge publication state",
    )
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ConfigForgeError + '_ {
    |source| ConfigForgeError::WriteFile {
        path: path.into(),
        source,
    }
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path)(err)),
    }
}

fn directory(path: &Path, create: bool) -> Result<()> {
    match metadata(path)? {
        Some(meta) if !meta.is_dir() && !is_link(&meta) => {
            Err(io_error(path)(io::ErrorKind::NotADirectory.into()))
        }
        Some(meta) if is_link(&meta) => Err(conflict(path, "expected a directory without aliases")),
        None if create => fs::create_dir_all(path).map_err(io_error(path)),
        _ => Ok(()),
    }
}

#[cfg(windows)]
fn is_link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[cfg(not(windows))]
fn is_link(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
}

fn regular(path: &Path) -> Result<bool> {
    let Some(meta) = metadata(path)? else {
        return Ok(false);
    };
    if !meta.is_file() || is_link(&meta) {
        return Err(conflict(path, "expected a regular file without aliases"));
    }
    Ok(true)
}

fn checksum(path: &Path) -> Result<Option<String>> {
    if !regular(path)? {
        return Ok(None);
    }
    let mut file = File::open(path).map_err(io_error(path))?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(io_error(path))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(Some(hex(&hash.finalize())))
}

fn read_state<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    if !regular(path)? {
        return Err(conflict(path, "missing publication state"));
    }
    serde_json::from_reader(File::open(path).map_err(io_error(path))?)
        .map_err(|err| conflict(path, &format!("invalid publication state ({err})")))
}

fn internal(path: &Path) -> bool {
    case_fold_conflict_key(path.to_owned()).starts_with(STATE)
}

fn check_relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path.to_str().is_none()
        || internal(path)
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(conflict(path, "invalid or reserved project-relative path"));
    }
    Ok(())
}

// Validate each component before reading, backing up or deleting a recorded path.
// Canonicalizing a stale path could silently redirect deletion into another tree.
fn check_output(root: &Path, path: &Path) -> Result<()> {
    check_relative(path)?;
    let mut parent = root.to_owned();
    for part in path.parent().into_iter().flat_map(Path::components) {
        parent.push(part);
        directory(&parent, false)?;
    }
    regular(&root.join(path))?;
    Ok(())
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("build-").is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn stage(root: &Path) -> Result<TempDir> {
    let base = root.join(STATE).join("staging");
    directory(&base, true)?;
    for entry in fs::read_dir(&base).map_err(io_error(&base))? {
        let path = entry.map_err(io_error(&base))?.path();
        let marker = path.join(".owner");
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(valid_id)
            && metadata(&path)?.is_some_and(|m| m.is_dir() && !is_link(&m))
            && metadata(&marker)?
                .is_some_and(|m| m.is_file() && m.len() == MARKER.len() as u64 && !is_link(&m))
            && fs::read_to_string(&marker).as_deref().ok() == Some(MARKER)
        {
            fs::remove_dir_all(&path).map_err(io_error(&path))?;
        }
    }
    let dir = tempfile::Builder::new()
        .prefix("build-")
        .rand_bytes(16)
        .tempdir_in(&base)
        .map_err(io_error(&base))?;
    fs::write(dir.path().join(".owner"), MARKER).map_err(io_error(dir.path()))?;
    Ok(dir)
}

#[derive(Debug)]
pub(crate) struct Publication {
    root: PathBuf,
    stage: Option<TempDir>,
    previous: BTreeMap<String, (Manifest, Option<String>)>,
    // Keyed by physical identity as well as checking literal ownership.
    owners: BTreeMap<PathBuf, (PathBuf, Option<String>)>,
    protected: BTreeSet<PathBuf>,
}

impl Publication {
    // A failed project load can still request a create-only trace. Never turn
    // such a trace into a journal that the next invocation would try to read.
    pub(crate) fn reserved_trace(path: &Path) -> bool {
        let Ok(path) = std::path::absolute(path) else {
            return true;
        };
        let resolved =
            filesystem_aware_path_key(&path).unwrap_or_else(|| lexical_normalize_path(&path));
        case_fold_conflict_key(resolved)
            .iter()
            .any(|part| part == STATE)
    }

    pub(crate) fn open(
        project: &Path,
        targets: &[&str],
        mode: ArtifactWriteMode,
        protected: BTreeSet<PathBuf>,
        trace: Option<&Path>,
        lock: &mut Option<File>,
    ) -> Result<Self> {
        let root = project.parent().expect("canonical project file").to_owned();
        let write = mode != ArtifactWriteMode::DryRun;
        let state = root.join(STATE);
        let absolute_trace = trace
            .map(|path| std::path::absolute(path).map_err(io_error(path)))
            .transpose()?;
        let trace = absolute_trace.as_deref();
        for path in protected.iter().map(PathBuf::as_path).chain(trace) {
            let resolved =
                filesystem_aware_path_key(path).unwrap_or_else(|| lexical_normalize_path(path));
            if case_fold_conflict_key(resolved).starts_with(case_fold_conflict_key(state.clone())) {
                return Err(conflict(path, "reserved ConfigForge state directory"));
            }
        }
        directory(&state, write)?;
        let lock_path = state.join("publish.lock");
        if regular(&lock_path)? || write {
            let file = File::options()
                .read(true)
                .write(write)
                .create(write)
                .truncate(false)
                .open(&lock_path)
                .map_err(io_error(&lock_path))?;
            file.lock().map_err(io_error(&lock_path))?;
            *lock = Some(file);
        }
        let manifests = root.join(MANIFESTS);
        directory(&manifests, write)?;
        if write {
            transaction::recover(&root, &protected)?;
        } else if trace.is_some() && metadata(&state.join("pending.json"))?.is_some() {
            return Err(conflict(
                &state,
                "recover interrupted publication before writing a dry-run trace",
            ));
        }
        let mut previous = BTreeMap::new();
        for &target in targets {
            let empty = Manifest {
                version: 1,
                project: project
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| conflict(project, "expected UTF-8 project filename"))?
                    .to_owned(),
                target: target.to_owned(),
                files: BTreeMap::new(),
            };
            let hash = checksum(&root.join(empty.path()))?;
            previous.insert(target.to_owned(), (empty, hash));
        }
        let mut owners = BTreeMap::new();
        // Also reserve inode aliases of state files against direct writes.
        owners.insert(artifact_conflict_key(None, &lock_path)?, (lock_path, None));
        if metadata(&manifests)?.is_some() {
            for item in fs::read_dir(&manifests).map_err(io_error(&manifests))? {
                let path = item.map_err(io_error(&manifests))?.path();
                if path.extension().is_none_or(|ext| ext != "json") {
                    continue;
                }
                let state_key = artifact_conflict_key(None, &path)?;
                if owners.insert(state_key, (path.clone(), None)).is_some() {
                    return Err(conflict(&path, "aliased manifest"));
                }
                let manifest: Manifest = read_state(&path)?;
                if manifest.version != 1 || root.join(manifest.path()) != path {
                    return Err(conflict(&path, "unknown manifest version or owner"));
                }
                let selected = previous
                    .get_mut(&manifest.target)
                    .filter(|(expected, _)| expected.project == manifest.project);
                let ours = selected.is_some().then(|| manifest.target.clone());
                for (relative, record) in &manifest.files {
                    check_output(&root, relative)?;
                    if !valid_digest(&record.sha256) {
                        return Err(conflict(&path, "invalid manifest checksum"));
                    }
                    let key = artifact_conflict_key(Some(&root), &root.join(relative))?;
                    if owners
                        .insert(key, (relative.clone(), ours.clone()))
                        .is_some()
                    {
                        return Err(conflict(relative, "multiple manifest owners"));
                    }
                }
                if let Some((old, _)) = selected {
                    *old = manifest;
                }
            }
        }
        if let Some(path) = trace {
            if owners.contains_key(&artifact_conflict_key(None, path)?) {
                return Err(conflict(path, "trace overlaps a managed artifact"));
            }
            // A dangling link would evade canonicalization and redirect a later write.
            if path.is_symlink() {
                return Err(conflict(path, "trace must not be a symbolic link"));
            }
        }

        let stage = (mode == ArtifactWriteMode::TempCommit)
            .then(|| stage(&root))
            .transpose()?;
        Ok(Self {
            root,
            stage,
            previous,

            owners,
            protected,
        })
    }

    fn relative(&self, path: &Path) -> Result<PathBuf> {
        // Absolute CLI paths may use a platform spelling such as /var vs /private/var.
        let relative = path
            .strip_prefix(&self.root)
            .map(Path::to_owned)
            .ok()
            .or_else(|| {
                filesystem_aware_path_key(path)?
                    .strip_prefix(&self.root)
                    .ok()
                    .map(Path::to_owned)
            })
            .ok_or_else(|| conflict(path, "outside the project"))?;
        check_relative(&relative)?;
        Ok(relative)
    }

    pub(super) fn check_plan(&self, path: &Path, target: Option<&str>) -> Result<()> {
        let relative = self.relative(path)?;
        let key = artifact_conflict_key(Some(&self.root), path)?;
        if let Some((owner, ours)) = self.owners.get(&key)
            && (target.is_none() || ours.as_deref() != target || *owner != relative)
        {
            return Err(conflict(
                path,
                "path already managed by a target or aliased to a managed file",
            ));
        }
        if target.is_none() {
            // Defer I/O errors (e.g. a blocked parent) to each independent report.
            if let Some(real) = filesystem_aware_path_key(path) {
                self.relative(&real)?;
            }
        } else if self.stage.is_none() {
            check_output(&self.root, &relative)?;
        }
        Ok(())
    }

    pub(super) fn staged_path(&self, path: &Path) -> Result<PathBuf> {
        Ok(self
            .stage
            .as_ref()
            .expect("temp-commit stage")
            .path()
            .join("files")
            .join(self.relative(path)?))
    }

    pub(super) fn finish(
        mut self,
        entries: &mut [ArtifactWriteEntry],
        tasks: &BTreeMap<PathBuf, Option<(String, String)>>,
        staged: &BTreeMap<PathBuf, PathBuf>,
    ) -> Result<Option<PublicationSummary>> {
        let mut summary = PublicationSummary::default();
        let mut changes = Vec::new();
        let mut by_target = BTreeMap::<String, BTreeMap<PathBuf, Record>>::new();
        let mut sources = BTreeMap::new();
        let protected = protected_keys(&self.protected)?;
        let direct = self.stage.is_none();
        for entry in entries {
            let Some((target, task)) = &tasks[&entry.path] else {
                summary.reports += 1;
                continue;
            };
            self.check_plan(&entry.path, Some(target))?;
            let path = self.relative(&entry.path)?;
            check_output(&self.root, &path)?;
            let dest = self.root.join(&path);
            check_protected(&dest, &protected)?;
            let source = if direct { &dest } else { &staged[&entry.path] };
            let sha256 =
                checksum(source)?.ok_or_else(|| conflict(source, "missing generated file"))?;
            if !direct {
                let before = checksum(&dest)?;
                if before.as_ref() == Some(&sha256) {
                    summary.unchanged += 1;
                    entry.written = false;
                } else {
                    if let Some(hash) = &before {
                        self.previous[target].0.require_owned(&path, hash)?;
                        summary.updated += 1;
                    } else {
                        summary.added += 1;
                    }
                    changes.push(Change::new(&path, before, Some(sha256.clone())));
                    sources.insert(path.clone(), source.clone());
                }
            }
            by_target.entry(target.clone()).or_default().insert(
                path,
                Record {
                    task: task.clone(),
                    sha256,
                },
            );
        }

        let mut manifests = Vec::new();
        for (target, (previous, previous_hash)) in std::mem::take(&mut self.previous) {
            let mut previous = previous;
            let records = by_target.remove(&target).unwrap_or_default();
            if direct {
                // Explicit direct mode tracks successful writes, but never prunes.
                previous.files.extend(records);
            } else {
                for path in previous.files.keys() {
                    if records.contains_key(path) {
                        continue;
                    }
                    check_output(&self.root, path)?;
                    let dest = self.root.join(path);
                    check_protected(&dest, &protected)?;
                    if let Some(hash) = checksum(&dest)? {
                        previous.require_owned(path, &hash)?;
                        changes.push(Change::new(path, Some(hash), None));
                        summary.removed += 1;
                    }
                }
                previous.files = records;
            }
            let manifest = previous.path();
            let dest = self.root.join(&manifest);
            if checksum(&dest)? != previous_hash {
                return Err(conflict(&dest, "manifest changed during build"));
            }
            let bytes = serde_json::to_vec_pretty(&previous)?;
            let hash = digest(&bytes);
            if previous_hash.as_ref() != Some(&hash) {
                if direct {
                    transaction::save(&dest, &bytes)?;
                } else {
                    let source = self
                        .stage
                        .as_ref()
                        .unwrap()
                        .path()
                        .join(&manifest)
                        .with_extension("staged");
                    fs::create_dir_all(source.parent().unwrap()).map_err(io_error(&source))?;
                    fs::write(&source, bytes).map_err(io_error(&source))?;
                    manifests.push(Change::new(&manifest, previous_hash, Some(hash)));
                    sources.insert(manifest, source);
                }
            }
        }
        changes.extend(manifests);
        if let Some(stage) = self.stage {
            transaction::commit(&self.root, &stage, changes, &sources, &self.protected)?;
            Ok(Some(summary))
        } else {
            Ok(None)
        }
    }
}
impl Manifest {
    fn require_owned(&self, path: &Path, hash: &str) -> Result<()> {
        match self.files.get(path) {
            Some(record) if record.sha256 == hash => Ok(()),
            Some(_) => Err(conflict(
                path,
                "managed file was modified outside ConfigForge",
            )),
            None => Err(conflict(
                path,
                "existing file is unmanaged and differs from the generated content",
            )),
        }
    }
}

fn protected_keys(paths: &BTreeSet<PathBuf>) -> Result<BTreeSet<PathBuf>> {
    paths
        .iter()
        .map(|path| artifact_conflict_key(None, path))
        .collect()
}

fn check_protected(path: &Path, protected: &BTreeSet<PathBuf>) -> Result<()> {
    if protected.contains(&artifact_conflict_key(None, path)?) {
        return Err(conflict(path, "managed path overlaps a protected input"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_build_reclaims_only_owned_stages() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let state = root.join(STATE);
        fs::create_dir(&state).unwrap();
        let abandoned = stage(&root).unwrap().keep();
        let foreign = state.join("staging/build-0123456789abcdef");
        fs::create_dir(&foreign).unwrap();
        fs::write(foreign.join("keep"), "foreign").unwrap();
        let mut lock = None;
        let publication = Publication::open(
            &root.join("project.toml"),
            &["client"],
            ArtifactWriteMode::default(),
            BTreeSet::new(),
            None,
            &mut lock,
        )
        .unwrap();
        let other = File::options()
            .read(true)
            .write(true)
            .open(state.join("publish.lock"))
            .unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        assert!(!abandoned.exists());
        assert!(foreign.join("keep").exists());
        let active = publication.stage.as_ref().unwrap().path().to_owned();
        assert!(active.exists());
        drop(publication);
        assert!(!active.exists());
        drop(lock);
        other.try_lock().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn recorded_paths_cannot_be_redirected_through_a_symlink() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("other")).unwrap();
        std::os::unix::fs::symlink(root.join("other"), root.join("out")).unwrap();
        assert!(check_output(root, Path::new("out/old.json")).is_err());
        assert!(check_output(root, Path::new(".configforge/publish.lock")).is_err());
        assert!(check_output(root, Path::new("../outside")).is_err());
    }
}
