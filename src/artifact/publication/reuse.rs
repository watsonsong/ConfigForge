// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Optional hints. Only the existing publication manifest owns files. A hint
//! binds the exact input recipe to the previously published path and bytes.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use super::{Publication, Record, STATE, digest, regular};

const INDEX_LIMIT: usize = 128 * 1024;
const INDEX_SEPARATOR: &str = "\nXLSX1 ";
type IndexMap = BTreeMap<String, String>;

#[derive(Debug, Clone, Default)]
pub(crate) struct FragmentIndexes(std::sync::Arc<std::sync::Mutex<IndexMap>>);

impl FragmentIndexes {
    pub(crate) fn get(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }

    pub(crate) fn insert(&self, key: String, value: String) {
        if let Ok(mut map) = self.0.lock() {
            let size = map
                .iter()
                .filter(|(k, _)| **k != key)
                .map(|(k, v)| k.len() + v.len() + 6)
                .sum::<usize>();
            if size + key.len() + value.len() + 8 <= INDEX_LIMIT {
                map.insert(key, value);
            }
        }
    }
}

const MAGIC: &str = "ConfigForge reuse v1\n";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Default)]
pub(super) struct Reuse {
    path: Option<PathBuf>,
    previous: BTreeSet<String>,
    indexes: FragmentIndexes,
    original: Option<String>,
    pending: BTreeMap<PathBuf, Vec<u8>>,
    hits: BTreeMap<PathBuf, usize>,
}

fn binding(path: &Path, recipe: &[u8], record: &Record) -> Option<String> {
    serde_json::to_vec(&(path, recipe, record))
        .ok()
        .map(|v| digest(&v))
}

impl Reuse {
    fn load(&mut self, path: PathBuf) {
        // A damaged or missing hint costs work but cannot fail a build.
        match regular(&path) {
            Ok(false) => {
                self.path = Some(path);
                return;
            }
            Err(_) => return,
            Ok(true) => {}
        }
        let mut data = String::new();
        if File::open(&path)
            .and_then(|f| f.take(LIMIT as u64 + 1).read_to_string(&mut data))
            .is_err()
            || data.len() > LIMIT
        {
            return;
        }
        let Some(body) = data.strip_prefix(MAGIC) else {
            return;
        };
        let (body, appendix) = body.split_once(INDEX_SEPARATOR).unwrap_or((body, ""));
        if appendix.len() <= INDEX_LIMIT
            && let Ok(indexes) = serde_json::from_str::<IndexMap>(appendix)
        {
            self.indexes = FragmentIndexes(std::sync::Arc::new(std::sync::Mutex::new(indexes)));
        }
        if body.lines().all(super::valid_digest) {
            self.previous = body.lines().map(str::to_owned).collect();
        }
        self.original = Some(digest(data.as_bytes()));
        self.path = Some(path);
    }

    pub(super) fn save(&self, records: &BTreeMap<PathBuf, Record>) {
        let Some(path) = &self.path else {
            return;
        };
        if self.pending.is_empty() || self.pending.len() > (LIMIT - MAGIC.len()) / 65 {
            return;
        }
        let mut keys = BTreeSet::new();
        for (name, recipe) in &self.pending {
            let Some(key) = records.get(name).and_then(|r| binding(name, recipe, r)) else {
                return;
            };
            keys.insert(key);
        }
        if keys == self.previous {
            return;
        }
        let Ok(mut tmp) = tempfile::NamedTempFile::new_in(path.parent().unwrap()) else {
            return;
        };
        let mut data = MAGIC.to_owned();
        for key in keys {
            data.push_str(&key);
            data.push('\n');
        }
        if let Ok(indexes) = self.indexes.0.lock()
            && !indexes.is_empty()
            && let Ok(body) = serde_json::to_string(&*indexes)
            && body.len() <= INDEX_LIMIT
            && data.len() + INDEX_SEPARATOR.len() + body.len() <= LIMIT
        {
            data.push_str(INDEX_SEPARATOR);
            data.push_str(&body);
        }
        if tmp.write_all(data.as_bytes()).is_err() {
            return;
        }
        match &self.original {
            None => {
                let _ = tmp.persist_noclobber(path);
            }
            Some(original) if super::checksum(path).ok().flatten().as_ref() == Some(original) => {
                let _ = tmp.persist(path);
            }
            _ => {}
        }
    }
}

impl Publication {
    pub(in crate::artifact) fn fragment_indexes(&self) -> Option<FragmentIndexes> {
        Some(self.reuse.values().next()?.indexes.clone())
    }

    pub(in crate::artifact) fn enable_reuse(&mut self, target: &str) -> bool {
        if self.stage.is_none() {
            return false;
        }
        let Some((manifest, _)) = self.previous.get(target) else {
            return false;
        };
        let id = manifest.path();
        let name = id.file_stem().unwrap().to_string_lossy();
        let hints = self.reuse.entry(target.to_owned()).or_insert_with(|| {
            let mut hints = Reuse::default();
            hints.load(self.root.join(STATE).join(format!("reuse-{name}.txt")));
            hints
        });
        hints.path.is_some()
    }

    pub(in crate::artifact) fn matches_recipe(
        &mut self,
        target: &str,
        path: &Path,
        recipe: &[u8],
    ) -> bool {
        let Some((manifest, _)) = self.previous.get(target) else {
            return false;
        };
        let Ok(relative) = self.relative(path) else {
            return false;
        };
        let Some(hints) = self.reuse.get_mut(target) else {
            return false;
        };
        let hit = manifest
            .files
            .get(&relative)
            .and_then(|r| binding(&relative, recipe, r))
            .is_some_and(|key| hints.previous.contains(&key));
        hints.pending.insert(relative, recipe.to_owned());
        hit
    }

    pub(in crate::artifact) fn register_hits(
        &mut self,
        target: &str,
        sizes: impl IntoIterator<Item = (PathBuf, usize)>,
    ) {
        self.reuse
            .get_mut(target)
            .expect("enabled target")
            .hits
            .extend(sizes);
    }

    pub(in crate::artifact) fn probe(
        &mut self,
        target: &str,
        paths: &[PathBuf],
        recipe: &[u8],
    ) -> bool {
        if paths.is_empty() {
            return self.previous.contains_key(target) && self.reuse.contains_key(target);
        }
        let mut sizes = Vec::new();
        for path in paths {
            if self.matches_recipe(target, path, recipe)
                && let Ok(meta) = fs::symlink_metadata(path)
                && meta.is_file()
                && let Ok(size) = usize::try_from(meta.len())
            {
                sizes.push((path.clone(), size));
            }
        }
        if sizes.len() != paths.len() {
            return false;
        }
        self.register_hits(target, sizes);
        true
    }

    pub(in crate::artifact) fn reused_count(&self) -> usize {
        self.reuse.values().map(|h| h.hits.len()).sum()
    }

    pub(in crate::artifact) fn reused_size(&self, path: &Path) -> Option<usize> {
        self.reuse.values().find_map(|h| h.hits.get(path).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_hints_respects_external_changes_and_size_limits() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("hint");
        let output = PathBuf::from("out/items.json");
        let records = BTreeMap::from([(
            output.clone(),
            Record {
                task: "json".into(),
                sha256: digest(b"content"),
            },
        )]);
        for initial in [None, Some(MAGIC)] {
            if let Some(initial) = initial {
                fs::write(&path, initial).unwrap();
            }
            let mut hints = Reuse::default();
            hints.load(path.clone());
            hints.pending.insert(output.clone(), vec![0; 32]);
            fs::write(&path, "external").unwrap();
            hints.save(&records);
            assert_eq!(fs::read(&path).unwrap(), b"external");
        }
        File::create(&path)
            .unwrap()
            .set_len(LIMIT as u64 + 1)
            .unwrap();
        let mut hints = Reuse::default();
        hints.load(path);
        assert!(hints.path.is_none());
    }
}
