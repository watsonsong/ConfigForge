// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! One journal per locked root. A rename from pending to committed is the
//! decision point. Before it we undo, afterwards we only reclaim backups.
use std::io::Write;

use super::{
    BTreeMap, BTreeSet, Deserialize, File, MANIFESTS, Path, PathBuf, Result, STATE, Serialize,
    check_output, check_protected, checksum, conflict, directory, fs, internal, io, io_error,
    metadata, protected_keys, read_state, regular, valid_digest,
};

const BATCH: usize = 64;
const PENDING: &str = ".configforge/pending.json";
const COMMITTED: &str = ".configforge/committed.json";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}

impl Change {
    pub(super) fn new(path: &Path, before: Option<String>, after: Option<String>) -> Self {
        Self {
            path: path.into(),
            before,
            after,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u32,
    id: String,
    changes: Vec<Change>,
}

pub(super) enum Source {
    File(PathBuf),
    Memory(Box<[u8]>),
}

struct Paths {
    dest: PathBuf,
    old: PathBuf,
    new: PathBuf,
}

#[cfg(target_os = "macos")]
fn clone_file(input: &File, path: &Path) -> bool {
    rustix::fs::fclonefileat(
        input,
        rustix::fs::CWD,
        path,
        rustix::fs::CloneFlags::NOOWNERCOPY,
    )
    .is_ok()
}

#[cfg(target_os = "macos")]
fn sync_clone(path: &Path) -> Result<()> {
    File::open(path)
        .and_then(|file| file.sync_all())
        .map_err(io_error(path))
}

fn prepare_replacement(input: File, path: &Path) -> Result<()> {
    // Clones have independent inodes. Never hard-link a staging file.
    #[cfg(target_os = "macos")]
    if clone_file(&input, path) {
        return sync_clone(path);
    }
    copy_replacement(input, path)
}

fn copy_replacement(mut input: File, path: &Path) -> Result<()> {
    let mut output = File::create_new(path).map_err(io_error(path))?;
    io::copy(&mut input, &mut output).map_err(io_error(path))?;
    output.sync_all().map_err(io_error(path))
}

// Small replacements fit in one checksum buffer. Keep verification
// interleaved for these, and for any partially cloned batch.
#[cfg(any(test, target_os = "macos"))]
fn separate_sync(cloned: &[Option<u64>]) -> bool {
    cloned.len() >= 2
        && cloned.iter().all(Option::is_some)
        && cloned
            .iter()
            .flatten()
            .map(|&n| u128::from(n))
            .sum::<u128>()
            >= cloned.len() as u128 * super::CHECKSUM_BUFFER as u128
}

fn verify_file(path: &Path, file: File) -> Result<Option<String>> {
    #[cfg(unix)]
    {
        use std::io::Seek;
        use std::os::unix::fs::MetadataExt;
        let mut file = file;
        let original = file.metadata().map_err(io_error(path))?;
        if let Some(meta) = super::regular_metadata(path)?
            && meta.dev() == original.dev()
            && meta.ino() == original.ino()
        {
            file.rewind().map_err(io_error(path))?;
            return super::checksum_file(path, file).map(Some);
        }
        Err(conflict(path, "replacement was redirected"))
    }
    #[cfg(not(unix))]
    {
        drop(file);
        checksum(path)
    }
}

impl Journal {
    fn backup(&self, root: &Path, index: usize) -> PathBuf {
        let mut path = root.join(&self.changes[index].path);
        path.set_file_name(format!(".configforge-{}-{index}.old", self.id));
        path
    }

    fn paths(&self, root: &Path, index: usize) -> Paths {
        let dest = root.join(&self.changes[index].path);
        Paths {
            old: self.backup(root, index),
            new: dest.with_file_name(format!(".configforge-{}-{index}.new", self.id)),
            dest,
        }
    }

    fn validate(&self, root: &Path, protected: &BTreeSet<PathBuf>, starting: bool) -> Result<()> {
        if self.version != 1 || !super::valid_id(&self.id) {
            return Err(conflict(&root.join(STATE), "invalid transaction identity"));
        }
        let protected = protected_keys(protected)?;
        let mut seen = BTreeSet::new();
        let mut in_manifests = false;
        for (i, change) in self.changes.iter().enumerate() {
            let path = &change.path;
            if internal(path) {
                in_manifests = true;
                if path.parent() != Some(Path::new(MANIFESTS))
                    || path.extension().is_none_or(|s| s != "json")
                    || !path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(valid_digest)
                    || change.after.is_none()
                {
                    return Err(conflict(path, "invalid manifest in journal"));
                }
            } else {
                if in_manifests {
                    return Err(conflict(path, "artifact after manifest in journal"));
                }
                super::check_relative(path)?;
            }
            if change.before == change.after
                || !change
                    .before
                    .iter()
                    .chain(&change.after)
                    .all(|s| valid_digest(s))
            {
                return Err(conflict(path, "invalid journal checksums"));
            }
            let paths = self.paths(root, i);
            for candidate in [&paths.dest, &paths.old, &paths.new] {
                if !seen.insert(super::case_fold_conflict_key(candidate.clone())) {
                    return Err(conflict(candidate, "duplicate transaction path"));
                }
            }
        }
        // Keep journal-wide constraints serial. Each worker validates its own
        // filesystem paths before reading the destination, without mutating state.
        super::ordered_results(&self.changes, |index, change| {
            if !internal(&change.path) {
                check_output(root, &change.path)?;
            }
            let paths = self.paths(root, index);
            for candidate in [&paths.dest, &paths.old, &paths.new] {
                check_protected(candidate, &protected)?;
            }
            if starting
                && (metadata(&paths.old)?.is_some()
                    || metadata(&paths.new)?.is_some()
                    || checksum(&paths.dest)? != change.before)
            {
                return Err(conflict(
                    &change.path,
                    "destination changed during preflight",
                ));
            }
            Ok(())
        })?;
        Ok(())
    }

    // Separate clone creation from the expensive durability barriers on
    // fresh builds. Failures take the normal exclusive path below, in journal
    // order. A clone never replaces a name that was already occupied.
    #[cfg(target_os = "macos")]
    fn clone_new_files(
        &self,
        root: &Path,
        sources: &BTreeMap<PathBuf, Source>,
    ) -> Result<Vec<Option<u64>>> {
        if self.changes.len() < 2 || self.changes.iter().any(|change| change.before.is_some()) {
            return Ok(Vec::new());
        }
        super::ordered_results(&self.changes, |i, change| {
            let Some(Source::File(source)) = sources.get(&change.path) else {
                return Ok(None);
            };
            let paths = self.paths(root, i);
            let cloned = directory(paths.dest.parent().unwrap(), true)
                .ok()
                .and_then(|()| File::open(source).ok())
                .filter(|input| clone_file(input, &paths.new));
            // Size is a scheduling hint only. Never retry an existing clone.
            Ok(cloned.map(|input| input.metadata().map_or(0, |m| m.len())))
        })
    }

    // Bound live replacement handles independently of the number of outputs.
    // Finish each batch before advancing, but install only after all batches.
    fn prepare_batches(
        &self,
        root: &Path,
        sources: &BTreeMap<PathBuf, Source>,
        mark: &mut dyn FnMut(&'static str),
    ) -> Result<()> {
        use rayon::prelude::*;

        for (batch, changes) in self.changes.chunks(BATCH).enumerate() {
            let mut files = super::ordered_results(changes, |i, change| {
                let paths = self.paths(root, batch * BATCH + i);
                let source = &sources[&change.path];
                let write = || {
                    directory(paths.dest.parent().unwrap(), true)?;
                    let create = || File::create_new(&paths.new).map_err(io_error(&paths.new));
                    match source {
                        Source::Memory(bytes) => {
                            let mut file = create()?;
                            file.write_all(bytes).map_err(io_error(&paths.new))?;
                            Ok(file)
                        }
                        Source::File(path) => {
                            let mut input = File::open(path).map_err(io_error(path))?;
                            #[cfg(target_os = "macos")]
                            if clone_file(&input, &paths.new) {
                                return File::open(&paths.new).map_err(io_error(&paths.new));
                            }
                            let mut file = create()?;
                            io::copy(&mut input, &mut file).map_err(io_error(&paths.new))?;
                            Ok(file)
                        }
                    }
                };
                // Keep errors in their slots so a later write error cannot hide
                // an earlier sync or content failure.
                let result: Result<File> = write();
                Ok((paths.new, result))
            })?;
            mark("publication_write");
            // On macOS, submit dirty data for the entire batch first. Still
            // require sync_all on each handle before reading any bytes back.
            #[cfg(target_os = "macos")]
            {
                files.par_iter_mut().for_each(|(path, result)| {
                    if let Ok(file) = result
                        && let Err(e) = rustix::fs::fsync(&*file)
                    {
                        *result = Err(io_error(path)(e.into()));
                    }
                });
            }
            files.par_iter_mut().for_each(|(path, result)| {
                if let Ok(file) = result
                    && let Err(e) = file.sync_all()
                {
                    *result = Err(io_error(path)(e));
                }
            });
            mark("publication_sync");
            let checked = files
                .into_par_iter()
                .zip(changes)
                .map(|((path, result), change)| {
                    let file = result?;
                    if verify_file(&path, file)? != change.after {
                        return Err(conflict(&path, "staged content changed"));
                    }
                    Ok(())
                })
                .collect::<Vec<_>>();
            checked.into_iter().collect::<Result<()>>()?;
            mark("publication_prepare");
        }
        Ok(())
    }

    // All replacement copies finish before the first published file moves.
    fn prepare(
        &self,
        root: &Path,
        sources: &BTreeMap<PathBuf, Source>,
        mark: &mut dyn FnMut(&'static str),
    ) -> Result<()> {
        let in_memory = |c: &Change| matches!(sources.get(&c.path), Some(Source::Memory(_)));
        let batched = if cfg!(target_os = "macos") {
            self.changes.iter().any(in_memory)
        } else {
            self.changes.len() <= BATCH && self.changes.iter().all(in_memory)
        };
        if batched
            && self.changes.len() >= 2
            && rayon::current_thread_index().is_some()
            && self.changes.iter().all(|c| c.after.is_some())
            && (cfg!(target_os = "macos") || rayon::current_num_threads() > 1)
        {
            return self.prepare_batches(root, sources, mark);
        }
        #[cfg(target_os = "macos")]
        let cloned = self.clone_new_files(root, sources)?;
        #[cfg(target_os = "macos")]
        if !cloned.is_empty() {
            mark("publication_clone");
        }
        // On a fully cloned release, issue durability barriers back to
        // back. Distributing verification separately avoids leaving some
        // workers hashing large replacements while others wait on sync.
        #[cfg(target_os = "macos")]
        let synced = separate_sync(&cloned);
        #[cfg(target_os = "macos")]
        if synced {
            super::ordered_results(&self.changes, |i, _| sync_clone(&self.paths(root, i).new))?;
            mark("publication_sync");
        }
        super::ordered_results(&self.changes, |i, change| {
            if change.after.is_none() {
                return Ok(());
            }
            let paths = self.paths(root, i);
            let source = match &sources[&change.path] {
                #[cfg(target_os = "macos")]
                Source::File(source) if cloned.get(i).is_some_and(Option::is_some) => {
                    if !synced {
                        sync_clone(&paths.new)?;
                    }
                    source
                }
                Source::File(source) => {
                    directory(paths.dest.parent().unwrap(), true)?;
                    let input = File::open(source).map_err(io_error(source))?;
                    prepare_replacement(input, &paths.new)?;
                    source
                }
                Source::Memory(bytes) => {
                    directory(paths.dest.parent().unwrap(), true)?;
                    let mut file = File::create_new(&paths.new).map_err(io_error(&paths.new))?;
                    file.write_all(bytes)
                        .and_then(|()| file.sync_all())
                        .map_err(io_error(&paths.new))?;
                    &paths.new
                }
            };
            if checksum(&paths.new)? != change.after {
                return Err(conflict(source, "staged content changed"));
            }
            Ok(())
        })?;
        mark("publication_prepare");
        Ok(())
    }

    fn apply_all(&self, root: &Path) -> Result<()> {
        let mut start = 0;
        // Preflight reserved disjoint destination and backup names. Keep
        // each backup + install on one worker. Join all workers before
        // touching a manifest or rolling back a non-contiguous subset.
        let fresh = self.changes.iter().all(|change| change.before.is_none());
        let replacing = self
            .changes
            .iter()
            .all(|c| c.before.is_some() && c.after.is_some());
        if fresh || replacing {
            start = self
                .changes
                .iter()
                .take_while(|c| !internal(&c.path))
                .count();
            super::ordered_results(&self.changes[..start], |i, _| self.apply(root, i))?;
        }
        for index in start..self.changes.len() {
            self.apply(root, index)?;
        }
        Ok(())
    }

    fn apply(&self, root: &Path, index: usize) -> Result<()> {
        let paths = self.paths(root, index);
        let change = &self.changes[index];
        #[cfg(target_os = "macos")]
        if change.before.is_none() && change.after.is_some() {
            use rustix::{
                fs::{CWD, RenameFlags, renameat_with},
                io::Errno,
            };
            if metadata(&paths.old)?.is_some() {
                return Err(conflict(&paths.dest, "destination changed during commit"));
            }
            // Atomically refuse a name occupied after preflight. Filesystems
            // without exclusive rename retain the checked portable path.
            match renameat_with(CWD, &paths.new, CWD, &paths.dest, RenameFlags::NOREPLACE) {
                Ok(()) => return Ok(()),
                Err(Errno::EXIST) => {
                    return Err(conflict(&paths.dest, "destination changed during commit"));
                }
                Err(Errno::NOTSUP | Errno::INVAL | Errno::NOSYS) => {}
                Err(e) => return Err(io_error(&paths.dest)(e.into())),
            }
        }
        if checksum(&paths.dest)? != change.before || metadata(&paths.old)?.is_some() {
            return Err(conflict(&paths.dest, "destination changed during commit"));
        }
        if change.before.is_some() {
            fs::rename(&paths.dest, &paths.old).map_err(io_error(&paths.dest))?;
        }
        if change.after.is_some() {
            fs::rename(&paths.new, &paths.dest).map_err(io_error(&paths.dest))?;
        }
        Ok(())
    }

    fn undo(&self, root: &Path, index: usize) -> Result<()> {
        let paths = self.paths(root, index);
        let change = &self.changes[index];
        let backup = checksum(&paths.old)?;
        let current = checksum(&paths.dest)?;
        if backup.is_some() && backup != change.before {
            return Err(conflict(&paths.old, "backup checksum mismatch"));
        }
        if current != change.before {
            if current.is_some() && current != change.after {
                return Err(conflict(
                    &paths.dest,
                    "recovery stopped to protect external changes",
                ));
            }
            if backup != change.before {
                return Err(conflict(&paths.dest, "required backup missing"));
            }
            if current.is_some() {
                fs::remove_file(&paths.dest).map_err(io_error(&paths.dest))?;
            }
            if backup.is_some() {
                fs::rename(&paths.old, &paths.dest).map_err(io_error(&paths.dest))?;
            }
        } else if backup.is_some() {
            fs::remove_file(&paths.old).map_err(io_error(&paths.old))?;
        }
        if regular(&paths.new)? {
            fs::remove_file(&paths.new).map_err(io_error(&paths.new))?;
        }
        Ok(())
    }

    fn rollback(&self, root: &Path) -> Result<()> {
        let mut error = None;
        for index in (0..self.changes.len()).rev() {
            if let Err(err) = self.undo(root, index) {
                error.get_or_insert(err);
            }
        }
        if let Some(err) = error {
            return Err(err);
        }
        remove_journal(root, PENDING)
    }

    fn clean(&self, root: &Path) -> Result<()> {
        // The commit decision is final. Backups are independent, and recovery
        // can retry any remaining files if a sibling fails verification.
        let check = |index: usize, change: &Change| {
            let old = self.backup(root, index);
            if let Some(before) = &change.before {
                if let Some(hash) = checksum(&old)? {
                    if &hash != before {
                        return Err(conflict(&old, "refusing to delete modified backup"));
                    }
                    fs::remove_file(&old).map_err(io_error(&old))?;
                }
            } else if regular(&old)? {
                // No backup is legitimate for an addition, irrespective of
                // its contents. Never read or remove an unexpected file.
                return Err(conflict(&old, "refusing to delete modified backup"));
            }
            Ok(())
        };
        if self
            .changes
            .iter()
            .filter(|c| c.before.is_some())
            .nth(1)
            .is_some()
        {
            super::ordered_results(&self.changes, check)?;
        } else {
            for (i, change) in self.changes.iter().enumerate() {
                check(i, change)?;
            }
        }
        remove_journal(root, COMMITTED)
    }
}

fn remove_journal(root: &Path, name: &str) -> Result<()> {
    let path = root.join(name);
    fs::remove_file(&path).map_err(io_error(&path))
}

pub(super) fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let file = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(io_error(path))?;
    persist(file, path, bytes)
}

fn persist(mut file: tempfile::NamedTempFile, path: &Path, bytes: &[u8]) -> Result<()> {
    file.write_all(bytes).map_err(io_error(path))?;
    file.as_file().sync_all().map_err(io_error(path))?;
    file.persist(path).map_err(|e| io_error(path)(e.error))?;
    Ok(())
}

pub(super) fn recover(root: &Path, protected: &BTreeSet<PathBuf>) -> Result<()> {
    let pending = root.join(PENDING);
    let committed = root.join(COMMITTED);
    match (regular(&pending)?, regular(&committed)?) {
        (true, true) => Err(conflict(root, "ambiguous publication journals")),
        (false, false) => Ok(()),
        (true, false) => {
            let journal: Journal = read_state(&pending)?;
            journal.validate(root, protected, false)?;
            journal.rollback(root)
        }
        (false, true) => {
            let journal: Journal = read_state(&committed)?;
            journal.validate(root, protected, false)?;
            journal.clean(root)
        }
    }
}

pub(super) fn commit(
    root: &Path,
    changes: Vec<Change>,
    sources: &BTreeMap<PathBuf, Source>,
    protected: &BTreeSet<PathBuf>,
    mark: &mut dyn FnMut(&'static str),
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    // Use the pending journal's unique temporary name for sibling paths.
    // Inline transactions need no staging directory or ownership marker.
    let pending = root.join(PENDING);
    let file = tempfile::Builder::new()
        .prefix("build-")
        .rand_bytes(16)
        .tempfile_in(pending.parent().unwrap())
        .map_err(io_error(&pending))?;
    let journal = Journal {
        version: 1,
        id: file
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        changes,
    };
    journal.validate(root, protected, true)?;
    mark("publication_preflight");
    persist(file, &pending, &serde_json::to_vec(&journal)?)?;
    mark("publication_journal");
    publish(root, &journal, journal.prepare(root, sources, mark), mark)
}

fn publish(
    root: &Path,
    journal: &Journal,
    prepared: Result<()>,
    mark: &mut dyn FnMut(&'static str),
) -> Result<()> {
    let pending = root.join(PENDING);
    let committed = root.join(COMMITTED);
    let result = prepared.and_then(|()| {
        journal.apply_all(root)?;
        fs::rename(&pending, &committed).map_err(io_error(&pending))
    });
    if let Err(error) = result {
        return Err(match journal.rollback(root) {
            Ok(()) => error,
            Err(recovery) => error.with_diagnostics(recovery.diagnostics()),
        });
    }
    mark("publication_apply");
    journal.clean(root).map_err(|error| {
        super::artifact_path_error(
            crate::diagnostic::code::CF_ARTIFACT_WRITE_STATE,
            format!("target committed but backup cleanup failed ({error})"),
            &committed,
            "keep the journal and retry cleanup on the next build",
        )
    })?;
    mark("publication_cleanup");
    Ok(())
}

#[cfg(test)]
mod tests;
