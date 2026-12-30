// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! A table can skip loading only when its own input, all direct validation
//! dependencies and every consuming output match. A miss recursively pulls
//! its references into validation, even if their JSON is already reusable.
use super::{JsonRecipe, NormalizedTargetConfig, field};
use crate::{
    Result,
    artifact::ArtifactSink,
    data::{DataLoader, DataProvider, DataSourcePlan, DataTable, SourceReadPlan},
    meta::{LinkedMetaModel, TableKind, ValidationSeverity},
};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Book {
    reader: crate::data::WorkbookSnapshot,
    digest: [u8; 32],
}

pub(in crate::build) struct Workbooks {
    files: BTreeMap<PathBuf, Book>,
    covered: BTreeSet<String>,
    skipped: BTreeSet<String>,
    fragments: BTreeSet<String>,
    indexes: Option<crate::artifact::FragmentIndexes>,
    hits: AtomicUsize,
    neighbors: BTreeSet<String>,
    neighbor_hits: AtomicUsize,
}

struct Dependencies<'a> {
    links: BTreeMap<&'a str, BTreeSet<&'a str>>,
    required: BTreeSet<&'a str>,
}

fn dependencies<'a>(model: &'a LinkedMetaModel<'_>) -> Option<Dependencies<'a>> {
    let mut links = BTreeMap::<&str, BTreeSet<&str>>::new();
    let mut required = BTreeSet::new();
    for table in &model.tables {
        let name = table.meta.name.as_str();
        let edges = links.entry(name).or_default();
        let mut connect = |other: &'a str| {
            edges.insert(other);
        };
        for fk in &table.foreign_keys {
            connect(fk.target_table_name);
        }
        // Include nested and fragment references from the same linked view
        // used by validation. Unknown dependency semantics disable this path.
        for (_, v) in table.field_validators() {
            match v.kind.as_str() {
                "range" | "string_length" | "unique_within_list" => {}
                "foreign_key"
                    if !v.params.contains_key("cases")
                        && !v.params.contains_key("discriminator") =>
                {
                    connect(v.params.get("target_table")?.as_str()?)
                }
                _ => return None,
            }
            if v.severity != ValidationSeverity::Error {
                required.insert(name);
            }
        }
        if table.meta.kind != TableKind::Collection {
            required.insert(name);
        }
        for v in &table.meta.validators {
            match v.kind.as_str() {
                "arithmetic" | "fragment_presence" | "compare" | "cross_table_compare" => {}
                "continuous" | "group_count" => {
                    required.insert(name);
                }
                _ => return None,
            }
            if v.severity != ValidationSeverity::Error {
                required.insert(name);
            }
        }
    }
    Some(Dependencies { links, required })
}

impl Workbooks {
    pub(in crate::build) fn prepare(
        model: &LinkedMetaModel<'_>,
        targets: &[NormalizedTargetConfig],
        plans: &[Option<SourceReadPlan>],
        recipes: &[Vec<JsonRecipe<'_>>],
        sink: &ArtifactSink,
        loader: &DataLoader,
        pool: &rayon::ThreadPool,
    ) -> Option<Self> {
        if targets.iter().zip(recipes).any(|(target, r)| {
            r.len() != 1
                || target
                    .exports
                    .iter()
                    .filter(|t| t.requirements.needs_data)
                    .count()
                    != 1
        }) {
            return None;
        }
        let mut paths = BTreeMap::new();
        let mut consumers = BTreeMap::<&str, BTreeSet<usize>>::new();
        let mut inputs = BTreeMap::<&str, BTreeSet<&PathBuf>>::new();
        for (i, plan) in plans.iter().enumerate() {
            for s in plan.as_ref()?.sources() {
                if s.provider != DataProvider::Xlsx {
                    return None;
                }
                paths.insert(&s.path, s);
                consumers.entry(&s.table_name).or_default().insert(i);
                inputs.entry(&s.table_name).or_default().insert(&s.path);
            }
        }
        let Dependencies {
            links,
            mut required,
        } = dependencies(model)?;
        if required.len() == links.len() || paths.is_empty() || paths.len() > 128 {
            return None;
        }
        // Bound total additional compressed input, including concurrent reads.
        let limit = 32 * 1024 * 1024 / paths.len() as u64;
        let snapshot = loader.snapshot_batch(limit)?;
        let files = pool.install(|| {
            paths
                .into_par_iter()
                .map(|(key, s)| {
                    let (path, bytes) = snapshot(s)?;
                    let digest = Sha256::digest(&bytes).into();
                    Some((
                        key.clone(),
                        Book {
                            reader: crate::data::WorkbookSnapshot::new(path, bytes),
                            digest,
                        },
                    ))
                })
                .collect::<Option<BTreeMap<_, _>>>()
        })?;
        let digests = inputs
            .iter()
            .map(|(&name, paths)| {
                let mut hash = Sha256::new();
                field(&mut hash, name);
                for path in paths {
                    hash.update(files[*path].digest);
                }
                (name, hash.finalize())
            })
            .collect::<BTreeMap<_, _>>();
        let mut covered = BTreeSet::new();
        let check = |name: &str, targets: &BTreeSet<usize>| {
            let mut complete = true;
            let mut hash = Sha256::new()
                .chain_update(b"workbook-links-v1")
                .chain_update(digests[name]);
            for &other in &links[name] {
                field(&mut hash, other);
                if let Some(digest) = digests.get(other) {
                    hash.update([1]);
                    hash.update(digest);
                } else {
                    hash.update([0]);
                }
            }
            let input = hash.finalize();
            for &i in targets {
                let r = &recipes[i][0];
                let key = r.key.clone().chain_update(input).finalize();
                let path = r.task.output.join(format!("{name}.json"));
                // A miss must not prevent later consumers from registering their recipes.
                complete &= if cfg!(windows) {
                    sink.probe_table(r.target, &path, &key)
                } else {
                    sink.probe_reuse(r.target, &[path], &key)
                };
            }
            complete
        };
        // Keep the serial walk on Unix. Windows benefits from overlapping
        // the independent file queries before expanding required tables.
        if cfg!(windows) {
            let batch = consumers
                .iter()
                .filter(|(name, _)| !required.contains(**name))
                .collect::<Vec<_>>();
            let probed = pool.install(|| {
                batch
                    .into_par_iter()
                    .map(|(&name, targets)| (name, check(name, targets)))
                    .collect::<Vec<_>>()
            });
            for (name, complete) in probed {
                if !complete {
                    required.insert(name);
                }
                covered.insert(name.to_owned());
            }
        } else {
            for (&name, targets) in &consumers {
                if !required.contains(name) {
                    if !check(name, targets) {
                        required.insert(name);
                    }
                    covered.insert(name.to_owned());
                }
            }
        }
        let mut pending = required.iter().copied().collect::<Vec<_>>();
        while let Some(name) = pending.pop() {
            for &other in links.get(name).into_iter().flatten() {
                if required.insert(other) {
                    pending.push(other);
                }
            }
        }
        let skipped = covered
            .iter()
            .filter(|name| !required.contains(name.as_str()))
            .cloned()
            .collect();
        let fragments: BTreeSet<String> = inputs
            .iter()
            .filter(|(_, paths)| paths.len() > 1)
            .map(|(&name, _)| name.to_owned())
            .collect();
        // Revalidating a fragment can require both its referenced tables
        // and direct consumers. Reuse only their raw rows, never a prior
        // validation verdict. Bound the index to one hop in either direction.
        let mut neighbors = BTreeSet::new();
        for (&name, refs) in &links {
            if fragments.contains(name) {
                neighbors.extend(
                    refs.iter()
                        .filter(|&&r| !fragments.contains(r))
                        .map(|&r| r.to_owned()),
                );
            } else if refs.iter().any(|&r| fragments.contains(r)) {
                neighbors.insert(name.to_owned());
            }
        }
        Some(Self {
            neighbors,
            neighbor_hits: AtomicUsize::new(0),
            fragments,
            hits: AtomicUsize::new(0),
            indexes: sink.fragment_indexes(),
            files,
            covered,
            skipped,
        })
    }

    pub(in crate::build) fn read(&self, source: &DataSourcePlan) -> Result<DataTable> {
        if self.skipped.contains(&source.table_name) {
            return Ok(DataTable::new(
                &source.table_name,
                Vec::<crate::data::DataRow>::new(),
            ));
        }
        let book = &self.files[&source.path];
        let neighbor = self.neighbors.contains(&source.table_name);
        if let Some(indexes) = &self.indexes
            && (neighbor
                || (self.fragments.contains(&source.table_name) && !source.fragments.is_empty()))
            && source.layout == crate::data::DataSourceLayout::CollectionRecords
            && source.role == crate::data::SourceRole::Base
            && let Some(sheet) = &source.sheet
            && let Ok(plan) = serde_json::to_vec(&(
                "xlsx-index-v1",
                env!("CARGO_PKG_VERSION"),
                &source.path,
                sheet,
                source.header_row,
                source.data_start_row,
            ))
            && let Some(xml) = book.reader.fragment_xml()
        {
            let key = crate::artifact::hex(&Sha256::digest(plan));
            let binding = |text: &str| {
                crate::artifact::hex(
                    &Sha256::new()
                        .chain_update(&key)
                        .chain_update(book.digest)
                        .chain_update(text)
                        .finalize(),
                )
            };
            if let Some(entry) = indexes.get(&key)
                && let Some((hash, text)) = entry.split_once(' ')
                && binding(text) == hash
                && let Some(table) = book.reader.read_fragment(source, &xml, text)
            {
                let counter = if neighbor {
                    &self.neighbor_hits
                } else {
                    &self.hits
                };
                counter.fetch_add(1, Ordering::Relaxed);
                return Ok(table);
            }
            let table = book.reader.read(source)?;
            if let Some(text) = crate::data::WorkbookSnapshot::index_fragment(&xml, &table) {
                let hash = binding(&text);
                indexes.insert(key, format!("{hash} {text}"));
            }
            return Ok(table);
        }
        book.reader.read(source)
    }

    pub(super) fn covered(&self, name: &str) -> bool {
        self.covered.contains(name)
    }

    pub(in crate::build) fn finish_read(&mut self) -> String {
        let count = self.files.len();
        self.files.clear();
        let mut detail = format!("workbooks={count}, skipped_tables={}", self.skipped.len());
        if !self.neighbors.is_empty() {
            detail.push_str(&format!(
                ", reused_dependencies={}",
                self.neighbor_hits.load(Ordering::Relaxed)
            ));
        }
        if !self.fragments.is_empty() {
            detail.push_str(&format!(
                ", reused_fragments={}",
                self.hits.load(Ordering::Relaxed)
            ));
        }
        detail
    }
}
