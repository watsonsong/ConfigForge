// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Project-scoped publication. Standalone writers have no target ownership.
mod reuse;
mod transaction;

pub(crate) use reuse::FragmentIndexes;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::{
    ArtifactWriteEntry, ArtifactWriteMode, PublicationSummary,
    path::{
        ConflictRoot, artifact_conflict_key, artifact_path_error, batch_conflict_key,
        case_fold_conflict_key,
    },
};
use crate::{
    ConfigForgeError, Result,
    diagnostic::code::CF_ARTIFACT_PUBLICATION_CONFLICT,
    path_util::{filesystem_aware_path_key, lexical_normalize_path},
};
use transaction::{Change, Source};

const STATE: &str = ".configforge";
const MANIFESTS: &str = ".configforge/manifests";
const INLINE_BUDGET: usize = 8 * 1024 * 1024;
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

struct InspectedFile<'a> {
    target: &'a str,
    path: PathBuf,
    before: Option<String>,
    record: Record,
}

// Build installs its local pool for publication. Wait for every worker before
// returning an error: rollback must never race a replacement still being written.
pub(super) fn ordered_results<T: Sync, U: Send>(
    items: &[T],
    operation: impl Fn(usize, &T) -> Result<U> + Sync,
) -> Result<Vec<U>> {
    let run = |(index, item)| operation(index, item);
    if items.len() < 2
        || rayon::current_thread_index().is_none()
        || rayon::current_num_threads() == 1
    {
        return items.iter().enumerate().map(run).collect();
    }
    let results = items.par_iter().enumerate().map(run).collect::<Vec<_>>();
    results.into_iter().collect()
}

// Extra worker handoffs for input metadata only paid off on Windows.
// Do not change how output inspection or transaction work is scheduled.
pub(super) fn input_results<T: Sync, U: Send>(
    paths: &[T],
    check: impl Fn(&T) -> Result<U> + Sync,
) -> Result<Vec<U>> {
    if cfg!(windows) {
        ordered_results(paths, |_, path| check(path))
    } else {
        paths.iter().map(check).collect()
    }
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

pub(crate) fn hex(bytes: &[u8]) -> String {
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
    Ok(regular_metadata(path)?.is_some())
}

fn regular_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let Some(meta) = metadata(path)? else {
        return Ok(None);
    };
    if !meta.is_file() || is_link(&meta) {
        return Err(conflict(path, "expected a regular file without aliases"));
    }
    Ok(Some(meta))
}

const CHECKSUM_BUFFER: usize = 32 * 1024;

fn checksum(path: &Path) -> Result<Option<String>> {
    if !regular(path)? {
        return Ok(None);
    }
    let file = File::open(path).map_err(io_error(path))?;
    checksum_file(path, file).map(Some)
}

fn checksum_file(path: &Path, mut file: File) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; CHECKSUM_BUFFER];
    loop {
        let n = file.read(&mut buffer).map_err(io_error(path))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex(&hash.finalize()))
}

fn read_state<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    decode_state(path, None)
}

// Bind the initial digest to the bytes actually decoded. Finish still reopens
// the file for a fresh check before committing.
fn decode_state<T: serde::de::DeserializeOwned>(
    path: &Path,
    hash: Option<&mut Sha256>,
) -> Result<T> {
    struct Reader<'a>(File, Option<&'a mut Sha256>);
    impl Read for Reader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            if let Some(h) = &mut self.1 {
                h.update(&buf[..n]);
            }
            Ok(n)
        }
    }
    if !regular(path)? {
        return Err(conflict(path, "missing publication state"));
    }
    // Decode small manifests directly from a slice. Never trust the length
    // from stat: a concurrent append must still be checked for trailing data.
    const LIMIT: u64 = 64 * 1024;
    let mut file = Reader(File::open(path).map_err(io_error(path))?, hash);
    let mut bytes = Vec::new();
    file.by_ref()
        .take(LIMIT)
        .read_to_end(&mut bytes)
        .map_err(io_error(path))?;
    if bytes.len() < LIMIT as usize {
        serde_json::from_slice(&bytes)
    } else {
        serde_json::from_reader(bytes.as_slice().chain(io::BufReader::new(file)))
    }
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
fn check_output(root: &Path, path: &Path) -> Result<Option<fs::Metadata>> {
    check_relative(path)?;
    let mut parent = root.to_owned();
    for part in path.parent().into_iter().flat_map(Path::components) {
        parent.push(part);
        directory(&parent, false)?;
    }
    regular_metadata(&root.join(path))
}

// The project root is canonical. check_output rejects non-relative paths,
// symlinks at every level and non-files, so a verified Unix file already
// has the exact identity used by batch_conflict_key, including hard links.
// Do not cache this across phases or reuse it for an unverified spelling.
fn checked_output_key(
    boundary: &ConflictRoot<'_>,
    root: &Path,
    relative: &Path,
    dest: &Path,
    meta: Option<&fs::Metadata>,
) -> Result<PathBuf> {
    #[cfg(unix)]
    if let Some(meta) = meta
        && dest.strip_prefix(root).ok() == Some(relative)
    {
        return Ok(super::path::file_identity_key(meta));
    }
    #[cfg(not(unix))]
    let _ = (root, relative, meta);
    batch_conflict_key(Some(boundary), dest)
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("build-").is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

// Reclaim abandoned owned directories under the publication lock even
// on cache hits. A clean build does not need a new directory or marker.
fn prepare_stage(root: &Path) -> Result<Stage> {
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
    Ok(Stage { base, dir: None })
}

#[derive(Debug)]
struct Stage {
    base: PathBuf,
    dir: Option<TempDir>,
}

impl Stage {
    fn dir(&mut self) -> Result<&TempDir> {
        if self.dir.is_none() {
            directory(&self.base, false)?;
            self.dir = Some(create_stage(&self.base)?);
        }
        Ok(self.dir.as_ref().unwrap())
    }
}

#[cfg(test)]
fn stage(root: &Path) -> Result<TempDir> {
    create_stage(&prepare_stage(root)?.base)
}

fn create_stage(base: &Path) -> Result<TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("build-")
        .rand_bytes(16)
        .tempdir_in(base)
        .map_err(io_error(base))?;
    fs::write(dir.path().join(".owner"), MARKER).map_err(io_error(dir.path()))?;
    Ok(dir)
}

#[derive(Debug)]
pub(crate) struct Publication {
    root: PathBuf,
    stage: Option<Stage>,
    inline: BTreeMap<PathBuf, Box<[u8]>>,
    inline_bytes: usize,
    reuse: BTreeMap<String, reuse::Reuse>,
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
        let reserved = case_fold_conflict_key(state.clone());
        let paths = protected
            .iter()
            .map(PathBuf::as_path)
            .chain(trace)
            .collect::<Vec<_>>();
        input_results(&paths, |&path| {
            let resolved =
                filesystem_aware_path_key(path).unwrap_or_else(|| lexical_normalize_path(path));
            if case_fold_conflict_key(resolved).starts_with(&reserved) {
                return Err(conflict(path, "reserved ConfigForge state directory"));
            }
            Ok(())
        })?;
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
            previous.insert(target.to_owned(), (empty, None));
        }
        let mut owners = BTreeMap::new();
        // Also reserve inode aliases of state files against direct writes.
        owners.insert(artifact_conflict_key(None, &lock_path)?, (lock_path, None));
        if metadata(&manifests)?.is_some() {
            let boundary = ConflictRoot::new(&root);
            for item in fs::read_dir(&manifests).map_err(io_error(&manifests))? {
                let path = item.map_err(io_error(&manifests))?.path();
                if path.extension().is_none_or(|ext| ext != "json") {
                    continue;
                }
                let state_key = artifact_conflict_key(None, &path)?;
                if owners.insert(state_key, (path.clone(), None)).is_some() {
                    return Err(conflict(&path, "aliased manifest"));
                }
                let mut hash = Sha256::new();
                let manifest: Manifest = decode_state(&path, Some(&mut hash))?;
                if manifest.version != 1 || root.join(manifest.path()) != path {
                    return Err(conflict(&path, "unknown manifest version or owner"));
                }
                let selected = previous
                    .get_mut(&manifest.target)
                    .filter(|(expected, _)| expected.project == manifest.project);
                let ours = selected.is_some().then(|| manifest.target.clone());
                let files = manifest.files.iter().collect::<Vec<_>>();
                // Fold in manifest order, including ownership errors.
                let keys = ordered_results(&files, |_, &(relative, record)| {
                    Ok(check_output(&root, relative)
                        .and_then(|meta| {
                            checked_output_key(
                                &boundary,
                                &root,
                                relative,
                                &root.join(relative),
                                meta.as_ref(),
                            )
                        })
                        .and_then(|key| {
                            if !valid_digest(&record.sha256) {
                                return Err(conflict(&path, "invalid manifest checksum"));
                            }
                            Ok(key)
                        }))
                })?;
                for ((relative, _), key) in files.into_iter().zip(keys) {
                    let key = key?;
                    if owners
                        .insert(key, (relative.clone(), ours.clone()))
                        .is_some()
                    {
                        return Err(conflict(relative, "multiple manifest owners"));
                    }
                }
                if let Some((old, original)) = selected {
                    *original = Some(hex(&hash.finalize()));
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
            .then(|| prepare_stage(&root))
            .transpose()?;
        Ok(Self {
            root,
            stage,
            inline: BTreeMap::new(),
            inline_bytes: 0,
            reuse: BTreeMap::new(),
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

    pub(super) fn check_plan(
        &self,
        path: &Path,
        target: Option<&str>,
        reserved: Option<(&Path, &PathBuf)>,
    ) -> Result<()> {
        let relative = self.relative(path)?;
        // Only reuse a key resolved within the current batch and root.
        // Finish starts a new batch after generators have run.
        let fresh;
        let key = match reserved {
            Some((root, key)) if root == self.root => key,
            _ => {
                fresh = artifact_conflict_key(Some(&self.root), path)?;
                &fresh
            }
        };
        if let Some((owner, ours)) = self.owners.get(key)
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

    pub(super) fn try_inline(&mut self, path: &Path, bytes: &[u8]) -> bool {
        if bytes.len() > INLINE_BUDGET - self.inline_bytes {
            return false;
        }
        self.inline_bytes += bytes.len();
        self.inline.insert(path.to_owned(), bytes.into());
        true
    }

    pub(super) fn staged_path(&mut self, path: &Path) -> Result<PathBuf> {
        let relative = self.relative(path)?;
        Ok(self
            .stage
            .as_mut()
            .expect("temp-commit stage")
            .dir()?
            .path()
            .join("files")
            .join(relative))
    }

    pub(super) fn finish(
        mut self,
        entries: &mut [ArtifactWriteEntry],
        tasks: &BTreeMap<PathBuf, Option<(String, String)>>,
        staged: &BTreeMap<PathBuf, PathBuf>,
        mark: &mut dyn FnMut(&'static str),
    ) -> Result<Option<PublicationSummary>> {
        let mut summary = PublicationSummary::default();
        let mut changes = Vec::new();
        let mut by_target = BTreeMap::<String, BTreeMap<PathBuf, Record>>::new();
        let mut sources = BTreeMap::new();
        let protected = protected_keys(&self.protected)?;
        let direct = self.stage.is_none();
        // A reused table has no loaded rows. Never publish empty output
        // if a generator's path convention diverges from its reuse probe.
        if self.reused_count() > 0
            && entries
                .iter()
                .filter(|e| self.reused_size(&e.path).is_some())
                .count()
                != self.reused_count()
        {
            return Err(conflict(&self.root, "incremental output plan changed"));
        }
        let boundary = ConflictRoot::new(&self.root);
        if !direct {
            mark("publication_inputs");
        }
        let inspected = ordered_results(entries, |_, entry| {
            let Some((target, task)) = &tasks[&entry.path] else {
                return Ok(None);
            };
            let path = self.relative(&entry.path)?;
            let meta = check_output(&self.root, &path)?;
            let dest = self.root.join(&path);
            // The only owner on a fresh Unix publication is the lock.
            // An absent destination cannot alias its inode. Still check
            // every parent, protected input and the journal preflight.
            let fresh = cfg!(unix)
                && !direct
                && meta.is_none()
                && self.owners.len() == 1
                && dest == entry.path;
            if !fresh {
                let key =
                    checked_output_key(&boundary, &self.root, &path, &entry.path, meta.as_ref())?;
                self.check_plan(&entry.path, Some(target), Some((&self.root, &key)))?;
                // Windows input and ownership keys use the same folded
                // canonical name. Never reuse a key across batches.
                #[cfg(windows)]
                if dest == entry.path {
                    let ProtectedKeys::Paths(paths) = &protected;
                    if paths.contains(&key) {
                        return Err(conflict(&dest, "managed path overlaps a protected input"));
                    }
                } else {
                    check_protected_output(&dest, &protected, meta.as_ref())?;
                }
            }
            #[cfg(not(windows))]
            check_protected_output(&dest, &protected, meta.as_ref())?;
            let reused = self.reused_size(&entry.path).is_some();
            let sha256 = if reused {
                self.previous[target].0.files[&path].sha256.clone()
            } else if let Some(bytes) = self.inline.get(&entry.path) {
                digest(bytes)
            } else {
                let source = if direct { &dest } else { &staged[&entry.path] };
                checksum(source)?.ok_or_else(|| conflict(source, "missing generated file"))?
            };
            // The destination already had its components and file type
            // checked. Missing names are checked again during preflight.
            let before = if direct || meta.is_none() {
                None
            } else {
                checksum(&dest)?
            };
            if reused && before.as_ref() != Some(&sha256) {
                return Err(conflict(
                    &dest,
                    "managed file was modified outside ConfigForge",
                ));
            }
            if let Some(hash) = &before
                && hash != &sha256
            {
                self.previous[target].0.require_owned(&path, hash)?;
            }
            Ok(Some(InspectedFile {
                target,
                path,
                before,
                record: Record {
                    task: task.clone(),
                    sha256,
                },
            }))
        })?;
        if !direct {
            mark("publication_inspect");
        }
        for (entry, file) in entries.iter_mut().zip(inspected) {
            let Some(InspectedFile {
                target,
                path,
                before,
                record,
            }) = file
            else {
                summary.reports += 1;
                continue;
            };
            if !direct {
                if before.as_ref() == Some(&record.sha256) {
                    summary.unchanged += 1;
                    entry.written = false;
                } else {
                    if before.is_some() {
                        summary.updated += 1;
                    } else {
                        summary.added += 1;
                    }
                    changes.push(Change::new(&path, before, Some(record.sha256.clone())));
                    let source = match self.inline.remove(&entry.path) {
                        Some(bytes) => Source::Memory(bytes),
                        None => Source::File(staged[&entry.path].clone()),
                    };
                    sources.insert(path.clone(), source);
                }
            }
            by_target
                .entry(target.to_owned())
                .or_default()
                .insert(path, record);
        }

        let mut manifests = Vec::new();
        let mut reuse_records = Vec::new();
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
                    let source = if bytes.len() <= INLINE_BUDGET - self.inline_bytes {
                        self.inline_bytes += bytes.len();
                        Source::Memory(bytes.into_boxed_slice())
                    } else {
                        let path = self
                            .stage
                            .as_mut()
                            .unwrap()
                            .dir()?
                            .path()
                            .join(&manifest)
                            .with_extension("staged");
                        fs::create_dir_all(path.parent().unwrap()).map_err(io_error(&path))?;
                        fs::write(&path, bytes).map_err(io_error(&path))?;
                        Source::File(path)
                    };
                    manifests.push(Change::new(&manifest, previous_hash, Some(hash)));
                    sources.insert(manifest, source);
                }
            }
            if let Some(hints) = self.reuse.remove(&target) {
                reuse_records.push((hints, previous.files));
            }
        }
        changes.extend(manifests);
        if let Some(stage) = self.stage {
            mark("publication_records");
            mark("publication_diff");
            if !changes.is_empty() {
                transaction::commit(&self.root, changes, &sources, &self.protected, mark)?;
            }
            // Distinct target manifests have independent hint files. Only
            // publish hints after the transaction and cleanup both succeed.
            if reuse_records.len() > 1 && rayon::current_thread_index().is_some() {
                reuse_records
                    .into_par_iter()
                    .for_each(|(hints, records)| hints.save(&records));
            } else {
                for (hints, records) in reuse_records {
                    hints.save(&records);
                }
            }
            mark("publication_hints");
            drop(stage);
            mark("publication_release");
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

// Existing files on Unix are compared by identity, even across hard links.
// A missing destination cannot match any of them. Only resolve parent aliases
// for the slower case that also protects a missing or non-file path.
enum ProtectedKeys {
    #[cfg(unix)]
    Files(BTreeSet<(u64, u64)>),
    Paths(BTreeSet<PathBuf>),
}

#[cfg(unix)]
fn file_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(path).ok()?;
    m.is_file().then(|| (m.dev(), m.ino()))
}

fn protected_keys(paths: &BTreeSet<PathBuf>) -> Result<ProtectedKeys> {
    #[cfg(unix)]
    if let Some(files) = paths.iter().map(|p| file_id(p)).collect::<Option<_>>() {
        return Ok(ProtectedKeys::Files(files));
    }
    let paths = paths.iter().map(PathBuf::as_path).collect::<Vec<_>>();
    let keys = input_results(&paths, |path| artifact_conflict_key(None, path))?;
    Ok(ProtectedKeys::Paths(keys.into_iter().collect()))
}

fn check_protected_output(
    path: &Path,
    protected: &ProtectedKeys,
    _meta: Option<&fs::Metadata>,
) -> Result<()> {
    #[cfg(unix)]
    if let ProtectedKeys::Files(ids) = protected {
        use std::os::unix::fs::MetadataExt;
        if _meta.is_some_and(|m| ids.contains(&(m.dev(), m.ino()))) {
            return Err(conflict(path, "managed path overlaps a protected input"));
        }
        return Ok(());
    }
    check_protected(path, protected)
}

fn check_protected(path: &Path, protected: &ProtectedKeys) -> Result<()> {
    let overlaps = match protected {
        #[cfg(unix)]
        ProtectedKeys::Files(ids) => file_id(path).is_some_and(|id| ids.contains(&id)),
        ProtectedKeys::Paths(paths) => paths.contains(&artifact_conflict_key(None, path)?),
    };
    if overlaps {
        return Err(conflict(path, "managed path overlaps a protected input"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Keep filesystem calls out of the CPU-only Criterion suite. The portable
    // branch retains the previous identity + canonical path implementation.
    #[cfg(unix)]
    #[test]
    #[ignore = "release timing for publication path checks"]
    fn benchmark_protected_paths() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let input = root.join("input");
        let out = root.join("output");
        fs::write(&input, "protected").unwrap();
        fs::create_dir(&out).unwrap();
        let fast = protected_keys(&BTreeSet::from([input.clone()])).unwrap();
        let portable = ProtectedKeys::Paths(BTreeSet::from([
            artifact_conflict_key(None, &input).unwrap()
        ]));
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        for update in [false, true] {
            let destinations = (0..100)
                .map(|i| {
                    let path = out.join(format!("items-{i}.json"));
                    if update {
                        fs::write(&path, "data").unwrap();
                    }
                    [
                        path,
                        out.join(format!(".configforge-build-0123456789abcdef-{i}.new")),
                        out.join(format!(".configforge-build-0123456789abcdef-{i}.old")),
                    ]
                })
                .collect::<Vec<_>>();
            let timed = |keys: &ProtectedKeys| {
                let start = std::time::Instant::now();
                pool.install(|| {
                    ordered_results(&destinations, |_, paths| {
                        for path in paths {
                            check_protected(path, keys)?;
                        }
                        Ok(())
                    })
                })
                .unwrap();
                start.elapsed().as_nanos()
            };
            for i in 0..51 {
                let (before, after) = if i % 2 == 0 {
                    (timed(&portable), timed(&fast))
                } else {
                    let after = timed(&fast);
                    (timed(&portable), after)
                };
                println!("paths {update} {i} {before} {after}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn protected_keys_cover_hard_links_and_future_inputs() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("input");
        let alias = tmp.path().join("alias");
        let missing = tmp.path().join("missing");
        fs::write(&input, "source").unwrap();
        fs::hard_link(&input, &alias).unwrap();
        let files = protected_keys(&BTreeSet::from([input.clone()])).unwrap();
        assert!(matches!(files, ProtectedKeys::Files(_)));
        assert!(check_protected(&alias, &files).is_err());
        check_protected(&missing, &files).unwrap();
        let mixed = protected_keys(&BTreeSet::from([input, missing.clone()])).unwrap();
        assert!(matches!(mixed, ProtectedKeys::Paths(_)));
        assert!(check_protected(&missing, &mixed).is_err());
        assert!(check_protected(&alias, &mixed).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn parallel_reservation_preserves_order_and_rechecks_new_aliases_at_finish() {
        use crate::artifact::ArtifactWriter;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let input = root.join("input");
        fs::write(&input, "original").unwrap();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let mode = ArtifactWriteMode::TempCommit;
        let make_sink = || {
            ArtifactWriter::new(mode)
                .with_output_root(&root)
                .open_sink()
        };
        let sink = make_sink();
        let first = root.join("alias");
        fs::hard_link(&input, &first).unwrap();
        sink.protect_paths([input.clone()], None).unwrap();
        let error = pool
            .install(|| sink.reserve_paths([first, root.join("../escape")]))
            .unwrap_err();
        assert!(error.to_string().contains("alias"), "{error}");

        let sink = make_sink();
        let mut lock = None;
        sink.set_publication(
            Publication::open(
                &root.join("project.toml"),
                &["client"],
                mode,
                BTreeSet::from([input.clone()]),
                None,
                &mut lock,
            )
            .unwrap(),
        );
        let files = [root.join("a"), root.join("b")];
        pool.install(|| {
            sink.reserve_task_paths(
                files
                    .iter()
                    .map(|p| (p.clone(), Some(("client".to_owned(), "json".to_owned())))),
            )
        })
        .unwrap();
        for file in &files {
            sink.write_text(file, "generated").unwrap();
        }
        fs::hard_link(&input, &files[1]).unwrap();
        let error = pool.install(|| sink.finish()).unwrap_err();
        assert!(error.to_string().contains("protected input"), "{error}");
        assert!(!files[0].exists());
        assert_eq!(fs::read_to_string(input).unwrap(), "original");
    }

    #[test]
    fn parallel_input_checks_report_the_first_reserved_path() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let reserved = root.join(STATE);
        let paths = BTreeSet::from([
            reserved.join("b.csv"),
            root.join("input.csv"),
            reserved.join("a.csv"),
        ]);
        for jobs in [1, 4] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(jobs)
                .build()
                .unwrap();
            let error = pool
                .install(|| {
                    Publication::open(
                        &root.join("project.toml"),
                        &["target"],
                        ArtifactWriteMode::TempCommit,
                        paths.clone(),
                        None,
                        &mut None,
                    )
                })
                .unwrap_err();
            assert!(error.to_string().contains("a.csv"), "{error}");
            assert!(!reserved.exists());
        }
    }

    #[test]
    fn concurrent_table_probes_keep_misses_and_recheck_same_size_edits() {
        use crate::artifact::ArtifactWriter;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let paths = [root.join("a.json"), root.join("b.json")];
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let run = |expected: [bool; 2]| {
            let mode = ArtifactWriteMode::TempCommit;
            let mut lock = None;
            let sink = ArtifactWriter::new(mode)
                .with_output_root(&root)
                .open_sink();
            sink.set_publication(Publication::open(
                &root.join("project.toml"),
                &["client"],
                mode,
                BTreeSet::new(),
                None,
                &mut lock,
            )?);
            sink.reserve_task_paths(
                paths
                    .iter()
                    .map(|path| (path.clone(), Some(("client".to_owned(), "json".to_owned())))),
            )?;
            assert!(sink.enable_reuse("client"));
            let hits = pool.install(|| {
                paths
                    .par_iter()
                    .map(|path| sink.probe_table("client", path, b"recipe"))
                    .collect::<Vec<_>>()
            });
            assert_eq!(hits, expected);
            for (path, hit) in paths.iter().zip(hits) {
                if hit {
                    sink.create(path)?.finish()?;
                } else {
                    sink.write_text(path, "[]")?;
                }
            }
            sink.finish()
        };
        run([false, false]).unwrap();
        fs::remove_file(&paths[0]).unwrap();
        run([false, true]).unwrap();
        assert_eq!(fs::read(&paths[0]).unwrap(), b"[]");
        fs::write(&paths[1], "{}").unwrap();
        let error = run([true, true]).unwrap_err();
        assert!(error.to_string().contains("modified outside"), "{error}");
        assert_eq!(fs::read(&paths[1]).unwrap(), b"{}");
    }

    #[test]
    fn batched_pages_preserve_order_and_reject_external_edits() {
        use crate::artifact::ArtifactWriter;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let pages = (0..67)
            .rev()
            .map(|i| {
                (
                    root.join(format!("docs/{i:03}.html")),
                    format!("page {i:03}"),
                )
            })
            .collect::<Vec<_>>();
        let run = |jobs| {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(jobs)
                .build()
                .unwrap();
            let mode = ArtifactWriteMode::TempCommit;
            let mut lock = None;
            pool.install(|| {
                let sink = ArtifactWriter::new(mode)
                    .with_output_root(&root)
                    .open_sink();
                sink.set_publication(Publication::open(
                    &root.join("project.toml"),
                    &["client"],
                    mode,
                    BTreeSet::new(),
                    None,
                    &mut lock,
                )?);
                sink.reserve_task_paths(pages.iter().map(|(path, _)| {
                    (path.clone(), Some(("client".to_owned(), "docs".to_owned())))
                }))?;
                sink.stage_pages(&pages, |(path, content)| (path, content))?;
                sink.finish()
            })
        };
        let first = run(1).unwrap();
        let second = run(4).unwrap();
        assert_eq!(first.entries.len(), pages.len());
        for (entry, (path, content)) in second.entries.iter().zip(pages.iter().rev()) {
            assert_eq!(&entry.path, path);
            assert!(!entry.written);
            assert_eq!(fs::read(path).unwrap(), content.as_bytes());
        }
        let changed = &pages[64].0;
        fs::write(changed, "external").unwrap();
        let err = run(4).unwrap_err();
        assert!(err.to_string().contains("modified outside"), "{err}");
        assert_eq!(fs::read(changed).unwrap(), b"external");
    }

    #[test]
    fn state_boundary_preserves_trailing_data_checks() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.json");
        for size in [65535, 65536, 65537, 200_000] {
            let text = "x".repeat(size - 2);
            let mut bytes = serde_json::to_vec(&text).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert_eq!(read_state::<String>(&path).unwrap(), text);
            bytes.extend_from_slice(b" null");
            fs::write(&path, bytes).unwrap();
            assert!(read_state::<String>(&path).is_err());
        }
    }

    #[test]
    fn buffered_state_handles_long_documents_and_rejects_trailing_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        let value = "配置".repeat(8192);
        let mut bytes = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(read_state::<String>(&path).unwrap(), value);
        bytes.push(b'!');
        fs::write(&path, bytes).unwrap();
        assert!(read_state::<String>(&path).is_err());
    }

    #[test]
    fn failed_spill_never_overwrites_a_taken_name_or_publishes_retained_bytes() {
        use crate::artifact::ArtifactWriter;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mut lock = None;
        let mode = ArtifactWriteMode::TempCommit;
        let sink = ArtifactWriter::new(mode).open_sink();
        let mut publication = Publication::open(
            &root.join("project.toml"),
            &["client"],
            mode,
            BTreeSet::new(),
            None,
            &mut lock,
        )
        .unwrap();
        // Force the managed rebuild path without needing an existing target.
        publication.previous.get_mut("client").unwrap().1 = Some(digest(b"earlier"));
        let taken = publication.staged_path(&root.join("big")).unwrap();
        fs::create_dir_all(taken.parent().unwrap()).unwrap();
        fs::write(&taken, b"original").unwrap();
        sink.set_publication(publication);
        sink.reserve_task_paths(
            ["small", "big"].map(|name| (root.join(name), Some(("client".into(), "json".into())))),
        )
        .unwrap();
        sink.write_binary(root.join("small"), b"kept").unwrap();
        assert!(
            sink.write_binary(root.join("big"), vec![0; 200_000])
                .is_err()
        );
        assert_eq!(fs::read(taken).unwrap(), b"original");
        assert!(sink.finish().is_err());
        assert!(!root.join("small").exists());
        assert!(!root.join("big").exists());
    }

    #[test]
    fn managed_staging_retains_small_files_and_spills_on_budget_flush_or_overflow() {
        use crate::artifact::ArtifactWriter;
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mut lock = None;
        let mode = ArtifactWriteMode::TempCommit;
        let sink = ArtifactWriter::new(mode).open_sink();
        let open = |lock: &mut Option<File>| {
            Publication::open(
                &root.join("project.toml"),
                &["client"],
                mode,
                BTreeSet::new(),
                None,
                lock,
            )
            .unwrap()
        };
        let first = open(&mut lock);
        first
            .finish(&mut [], &BTreeMap::new(), &BTreeMap::new(), &mut |_| {})
            .unwrap();
        drop(lock.take());
        let mut publication = open(&mut lock);
        // Leave four retained bytes for this test, then exercise disk fallback.
        publication.inline_bytes = INLINE_BUDGET - 4;
        let stage = publication
            .stage
            .as_mut()
            .unwrap()
            .dir()
            .unwrap()
            .path()
            .join("files");
        sink.set_publication(publication);
        let names = ["empty", "flushed", "big", "kept", "spill"];
        sink.reserve_task_paths(
            names
                .iter()
                .map(|name| (root.join(name), Some(("client".into(), "json".into())))),
        )
        .unwrap();
        sink.write_binary(root.join("empty"), []).unwrap();
        let mut out = sink.create(root.join("flushed")).unwrap();
        out.write_all(b"a").unwrap();
        out.flush().unwrap();
        out.write_all(b"b").unwrap();
        out.finish().unwrap();
        let big = vec![7; 200_000];
        sink.write_binary(root.join("big"), &big).unwrap();
        sink.write_binary(root.join("kept"), b"kept").unwrap();
        sink.write_binary(root.join("spill"), b"s").unwrap();
        assert!(!stage.join("empty").exists());
        assert!(!stage.join("kept").exists());
        assert_eq!(fs::read(stage.join("flushed")).unwrap(), b"ab");
        assert_eq!(fs::read(stage.join("big")).unwrap(), big);
        assert_eq!(fs::read(stage.join("spill")).unwrap(), b"s");
        assert!(names.iter().all(|name| !root.join(name).exists()));
        let result = sink.finish().unwrap();
        assert_eq!(result.publication.unwrap().added, 5);
        assert_eq!(fs::read(root.join("empty")).unwrap(), b"");
        assert_eq!(fs::read(root.join("kept")).unwrap(), b"kept");
        assert_eq!(fs::read(root.join("big")).unwrap(), big);
        assert_eq!(fs::read(root.join("flushed")).unwrap(), b"ab");
        assert_eq!(fs::read(root.join("spill")).unwrap(), b"s");
        assert!(!stage.exists());
    }

    #[test]
    fn parallel_diff_keeps_mixed_entries_and_summary_in_path_order() {
        use crate::artifact::ArtifactWriter;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .unwrap();
        let publish = |files: &[(&str, &str)]| {
            let mut lock = None;
            let mode = ArtifactWriteMode::TempCommit;
            let sink = ArtifactWriter::new(mode).open_sink();
            sink.set_publication(
                Publication::open(
                    &root.join("project.toml"),
                    &["client"],
                    mode,
                    BTreeSet::new(),
                    None,
                    &mut lock,
                )
                .unwrap(),
            );
            sink.reserve_task_paths(
                files
                    .iter()
                    .map(|(name, _)| (root.join(name), Some(("client".into(), "json".into())))),
            )
            .unwrap();
            for &(name, value) in files {
                sink.write_text(root.join(name), value).unwrap();
            }
            pool.install(|| {
                sink.finish_traced(&mut |step| {
                    if step == "publication_journal" {
                        let staging = root.join(STATE).join("staging");
                        assert_eq!(fs::read_dir(staging).unwrap().count(), 0);
                    }
                })
            })
            .unwrap()
        };
        publish(&[("same", "a"), ("update", "b"), ("remove", "c")]);
        let result = publish(&[("update", "new"), ("same", "a"), ("add", "d")]);
        let summary = result.publication.unwrap();
        assert_eq!(
            (
                summary.added,
                summary.updated,
                summary.unchanged,
                summary.removed
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(
            result
                .entries
                .iter()
                .map(|e| (&e.path, e.written))
                .collect::<Vec<_>>(),
            vec![
                (&root.join("add"), true),
                (&root.join("same"), false),
                (&root.join("update"), true)
            ]
        );
        assert!(!root.join("remove").exists());
        assert_eq!(fs::read(root.join("update")).unwrap(), b"new");
    }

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
        let mut publication = publication;
        let stage = publication.stage.as_mut().unwrap();
        assert!(stage.dir.is_none());
        assert_eq!(fs::read_dir(&stage.base).unwrap().count(), 1);
        let active = stage.dir().unwrap().path().to_owned();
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

#[cfg(test)]
#[test]
#[ignore = "release comparison of incremental path checks and state reads"]
fn benchmark_incremental_costs() {
    use std::hint::black_box;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let paths = (0..100)
        .map(|i| root.join(format!("items-{i}.json")))
        .collect::<Vec<_>>();
    let mut manifest = Manifest {
        version: 1,
        project: "ConfigForge.toml".into(),
        target: "client".into(),
        files: BTreeMap::new(),
    };
    for path in &paths {
        fs::write(path, b"data").unwrap();
        manifest.files.insert(
            path.file_name().unwrap().into(),
            Record {
                task: "json".into(),
                sha256: digest(b"data"),
            },
        );
    }
    let path = root.join("state.json");
    fs::write(&path, serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let keys = |batch: bool| {
        pool.install(|| {
            let boundary = batch.then(|| ConflictRoot::new(&root));
            ordered_results(&paths, |_, p| match boundary.as_ref() {
                Some(r) => batch_conflict_key(Some(r), p),
                None => artifact_conflict_key(Some(&root), p),
            })
            .unwrap()
        })
    };
    let read = |slice: bool| -> Manifest {
        if slice {
            return read_state(&path).unwrap();
        }
        assert!(regular(&path).unwrap());
        serde_json::from_reader(io::BufReader::new(File::open(&path).unwrap())).unwrap()
    };
    assert_eq!(keys(false), keys(true));
    for fast in [true, false] {
        assert_eq!(read(fast).files, manifest.files);
    }
    for k in ["keys", "manifest"] {
        let sample = |fast| {
            let start = std::time::Instant::now();
            if k == "keys" {
                black_box(keys(fast));
            } else {
                black_box(read(fast));
            }
            start.elapsed().as_nanos()
        };
        for i in 0..51 {
            let (a, b) = if i % 2 == 0 {
                (sample(false), sample(true))
            } else {
                let b = sample(true);
                (sample(false), b)
            };
            println!("cost {k} {i} {a} {b}");
        }
    }
}
